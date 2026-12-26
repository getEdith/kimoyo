use std::fs;

use anyhow::{Context, Result};
use serde_json::json;

use super::common::{check_output_ext, invalid, same_file};
use super::frames::VIDEO;
use super::h264::{
    self, Clip, Frames, Parts, Picture, Settings, audio_tracks, encode_pictures, write_movie,
};
use super::out_codec::{tone_mapped, with_warning};
use super::reencode::{AUDIO, QUALITY, SPEED, container, qp_of};
use super::wide_ops::{Component, Planar};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, out};
use crate::{aliases, examples, params};

const ANALYSIS_WIDTH: usize = 480;
const BLOCK: usize = 16;
const MIN_BLOCKS: usize = 6;

type Point = (f64, f64);
type Pair = (Point, Point);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-stabilize",
            Category::Media,
            "Smooth out shaky handheld video: measures the camera's motion, smooths its path and moves each frame back onto it, like FFmpeg's deshake and vidstab; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)",
            params![
                VIDEO,
                choice("strength", "normal smooths the camera path over about a second; strong over about two and allows bigger corrections", &["normal", "strong"]).default("normal"),
                int("range", "Largest correction in pixels; defaults to 32, or 64 when strong", 4, 512).optional(),
                QUALITY,
                SPEED,
                AUDIO,
                out("Output video (.mp4 or .mov), or a folder"),
            ],
            video_stabilize,
        )
        .examples(examples![
            example("Steady a handheld clip", r##"{"input":"{h264}","speed":"fast","output":"{out}/steady.mp4"}"##).expect("re_encoded: true"),
        ])
        .writes()
        .aliases(aliases![
            alias("deshake", "Remove camera shake from a video"),
            alias("stabilize-video", "Steady shaky handheld footage"),
        ]),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Motion {
    pub dx: f64,
    pub dy: f64,
    pub angle: f64,
}

#[derive(Clone)]
pub(super) struct Luma {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Luma {
    pub(super) fn from_plane(plane: &[u8], width: usize, height: usize, step: usize) -> Self {
        let (w, h) = (width / step, height / step);
        let mut data = vec![0.0f32; w * h];
        let area = (step * step) as f32;
        for row in 0..h {
            for column in 0..w {
                let mut sum = 0u32;
                for dy in 0..step {
                    let line = (row * step + dy) * width + column * step;
                    for dx in 0..step {
                        sum += u32::from(plane[line + dx]);
                    }
                }
                data[row * w + column] = sum as f32 / area;
            }
        }
        Self {
            width: w,
            height: h,
            data,
        }
    }

    fn half(&self) -> Self {
        let (w, h) = (self.width / 2, self.height / 2);
        let mut data = vec![0.0f32; w * h];
        for row in 0..h {
            for column in 0..w {
                let at = |x: usize, y: usize| self.data[y * self.width + x];
                data[row * w + column] = (at(column * 2, row * 2)
                    + at(column * 2 + 1, row * 2)
                    + at(column * 2, row * 2 + 1)
                    + at(column * 2 + 1, row * 2 + 1))
                    / 4.0;
            }
        }
        Self {
            width: w,
            height: h,
            data,
        }
    }

    fn texture(&self, x: usize, y: usize, size: usize) -> f32 {
        let mut energy = 0.0;
        for row in y..y + size - 1 {
            for column in x..x + size - 1 {
                let here = self.data[row * self.width + column];
                energy += (self.data[row * self.width + column + 1] - here).abs()
                    + (self.data[(row + 1) * self.width + column] - here).abs();
            }
        }
        energy / (size * size) as f32
    }

    fn sad(
        &self,
        other: &Self,
        x: usize,
        y: usize,
        size: usize,
        dx: isize,
        dy: isize,
    ) -> Option<f32> {
        let (tx, ty) = (x as isize + dx, y as isize + dy);
        if tx < 0 || ty < 0 || tx as usize + size > other.width || ty as usize + size > other.height
        {
            return None;
        }
        let (tx, ty) = (tx as usize, ty as usize);
        let mut sum = 0.0;
        for row in 0..size {
            let a = &self.data[(y + row) * self.width + x..(y + row) * self.width + x + size];
            let b =
                &other.data[(ty + row) * other.width + tx..(ty + row) * other.width + tx + size];
            sum += a.iter().zip(b).map(|(p, q)| (p - q).abs()).sum::<f32>();
        }
        Some(sum)
    }

    fn search(
        &self,
        other: &Self,
        x: usize,
        y: usize,
        size: usize,
        center: (isize, isize),
        radius: isize,
    ) -> Option<(isize, isize, f32)> {
        let mut best: Option<(isize, isize, f32)> = None;
        for dy in center.1 - radius..=center.1 + radius {
            for dx in center.0 - radius..=center.0 + radius {
                if let Some(cost) = self.sad(other, x, y, size, dx, dy) {
                    if best.is_none_or(|(_, _, current)| cost < current) {
                        best = Some((dx, dy, cost));
                    }
                }
            }
        }
        best
    }
}

fn refine(minus: Option<f32>, middle: f32, plus: Option<f32>) -> f64 {
    match (minus, plus) {
        (Some(a), Some(c)) => {
            let curve = a - 2.0 * middle + c;
            if curve > 1e-6 {
                f64::from(((a - c) / (2.0 * curve)).clamp(-0.5, 0.5))
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

fn fit(pairs: &[Pair], center: Point) -> Motion {
    let n = pairs.len() as f64;
    let (mut ax, mut ay, mut bx, mut by) = (0.0, 0.0, 0.0, 0.0);
    for ((px, py), (qx, qy)) in pairs {
        ax += px - center.0;
        ay += py - center.1;
        bx += qx - center.0;
        by += qy - center.1;
    }
    let (ax, ay, bx, by) = (ax / n, ay / n, bx / n, by / n);
    let (mut cross, mut dot) = (0.0, 0.0);
    for ((px, py), (qx, qy)) in pairs {
        let (ux, uy) = (px - center.0 - ax, py - center.1 - ay);
        let (vx, vy) = (qx - center.0 - bx, qy - center.1 - by);
        dot += ux * vx + uy * vy;
        cross += ux * vy - uy * vx;
    }
    let angle = cross.atan2(dot);
    let (sin, cos) = angle.sin_cos();
    Motion {
        dx: bx - (cos * ax - sin * ay),
        dy: by - (sin * ax + cos * ay),
        angle,
    }
}

fn apply(motion: Motion, point: Point, center: Point) -> Point {
    let (sin, cos) = motion.angle.sin_cos();
    let (x, y) = (point.0 - center.0, point.1 - center.1);
    (
        cos * x - sin * y + center.0 + motion.dx,
        sin * x + cos * y + center.1 + motion.dy,
    )
}

pub(super) fn estimate(previous: &Luma, current: &Luma, radius: usize) -> Option<Motion> {
    if previous.width < BLOCK * 4 || previous.height < BLOCK * 4 {
        return None;
    }
    let coarse_previous = previous.half();
    let coarse_current = current.half();
    let margin = BLOCK;
    let stride = BLOCK + BLOCK / 2;
    let mut candidates = Vec::new();
    let mut y = margin;
    while y + BLOCK + margin <= previous.height {
        let mut x = margin;
        while x + BLOCK + margin <= previous.width {
            candidates.push((previous.texture(x, y, BLOCK), x, y));
            x += stride;
        }
        y += stride;
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let floor = candidates
        .first()
        .map_or(0.0, |best| best.0 * 0.15)
        .max(1.0);
    candidates.retain(|(energy, _, _)| *energy >= floor);
    candidates.truncate(96);
    let coarse_radius = (radius / 2).max(2) as isize;
    let mut pairs: Vec<Pair> = Vec::new();
    for (_, x, y) in candidates {
        let Some((cdx, cdy, _)) = coarse_previous.search(
            &coarse_current,
            x / 2,
            y / 2,
            BLOCK / 2,
            (0, 0),
            coarse_radius,
        ) else {
            continue;
        };
        let Some((dx, dy, cost)) = previous.search(current, x, y, BLOCK, (cdx * 2, cdy * 2), 2)
        else {
            continue;
        };
        let sub_x = refine(
            previous.sad(current, x, y, BLOCK, dx - 1, dy),
            cost,
            previous.sad(current, x, y, BLOCK, dx + 1, dy),
        );
        let sub_y = refine(
            previous.sad(current, x, y, BLOCK, dx, dy - 1),
            cost,
            previous.sad(current, x, y, BLOCK, dx, dy + 1),
        );
        let from = (x as f64 + BLOCK as f64 / 2.0, y as f64 + BLOCK as f64 / 2.0);
        pairs.push((
            from,
            (from.0 + dx as f64 + sub_x, from.1 + dy as f64 + sub_y),
        ));
    }
    let center = (previous.width as f64 / 2.0, previous.height as f64 / 2.0);
    for _ in 0..3 {
        if pairs.len() < MIN_BLOCKS {
            return None;
        }
        let motion = fit(&pairs, center);
        let mut residuals: Vec<f64> = pairs
            .iter()
            .map(|(from, to)| {
                let (x, y) = apply(motion, *from, center);
                ((x - to.0).powi(2) + (y - to.1).powi(2)).sqrt()
            })
            .collect();
        let mut sorted = residuals.clone();
        sorted.sort_by(f64::total_cmp);
        let limit = (sorted[sorted.len() / 2] * 2.5).max(0.75);
        let before = pairs.len();
        let mut index = 0;
        pairs.retain(|_| {
            let keep = residuals[index] <= limit;
            index += 1;
            keep
        });
        residuals.clear();
        if pairs.len() == before {
            return Some(motion);
        }
    }
    (pairs.len() >= MIN_BLOCKS).then(|| fit(&pairs, center))
}

pub(super) fn corrections(motions: &[Motion], sigma: f64, range: f64) -> Vec<Motion> {
    let mut path = Vec::with_capacity(motions.len());
    let mut total = Motion::default();
    for motion in motions {
        total.dx += motion.dx;
        total.dy += motion.dy;
        total.angle += motion.angle;
        path.push(total);
    }
    let count = path.len();
    let reach = (sigma * 3.0).ceil() as isize;
    let weights: Vec<f64> = (-reach..=reach)
        .map(|offset| (-(offset as f64).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let reflect = |index: isize| -> usize {
        if count == 1 {
            return 0;
        }
        let period = 2 * (count as isize - 1);
        let mut at = index.rem_euclid(period);
        if at >= count as isize {
            at = period - at;
        }
        at as usize
    };
    (0..count)
        .map(|index| {
            let mut smooth = Motion::default();
            let mut weight = 0.0;
            for (offset, w) in (-reach..=reach).zip(&weights) {
                let at = path[reflect(index as isize + offset)];
                smooth.dx += at.dx * w;
                smooth.dy += at.dy * w;
                smooth.angle += at.angle * w;
                weight += w;
            }
            let actual = path[index];
            Motion {
                dx: (smooth.dx / weight - actual.dx).clamp(-range, range),
                dy: (smooth.dy / weight - actual.dy).clamp(-range, range),
                angle: (smooth.angle / weight - actual.angle).clamp(-0.2, 0.2),
            }
        })
        .collect()
}

fn mirror(value: f64, limit: usize) -> f64 {
    let last = (limit - 1) as f64;
    if last <= 0.0 {
        return 0.0;
    }
    let period = 2.0 * last;
    let mut at = value.rem_euclid(period);
    if at > last {
        at = period - at;
    }
    at
}

pub(super) fn warp_plane<T: Component>(
    source: &[T],
    (width, height): (usize, usize),
    correction: Motion,
    (scale_x, scale_y): (f64, f64),
) -> Vec<T> {
    let mut out = vec![T::default(); width * height];
    let center = (width as f64 / 2.0, height as f64 / 2.0);
    let (sin, cos) = (-correction.angle).sin_cos();
    let (dx, dy) = (correction.dx * scale_x, correction.dy * scale_y);
    for row in 0..height {
        let y = row as f64 + 0.5 - center.1 - dy;
        for column in 0..width {
            let x = column as f64 + 0.5 - center.0 - dx;
            let sx = mirror(cos * x - sin * y + center.0 - 0.5, width);
            let sy = mirror(sin * x + cos * y + center.1 - 0.5, height);
            let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
            let (fx, fy) = (sx - x0 as f64, sy - y0 as f64);
            let at = |x: usize, y: usize| f64::from(source[y * width + x].value());
            let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
            let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
            out[row * width + column] = T::narrow(
                (top * (1.0 - fy) + bottom * fy)
                    .round()
                    .clamp(0.0, f64::from(T::MAX)) as u32,
            );
        }
    }
    out
}

pub(super) fn warp(picture: &Picture, correction: Motion) -> Picture {
    if correction == Motion::default() {
        return picture.clone();
    }
    let (chroma_w, chroma_h) = (picture.width.div_ceil(2), picture.height.div_ceil(2));
    Picture {
        width: picture.width,
        height: picture.height,
        y: warp_plane(
            &picture.y,
            (picture.width, picture.height),
            correction,
            (1.0, 1.0),
        ),
        u: warp_plane(&picture.u, (chroma_w, chroma_h), correction, (0.5, 0.5)),
        v: warp_plane(&picture.v, (chroma_w, chroma_h), correction, (0.5, 0.5)),
    }
}

struct Analysis {
    first: Option<(usize, Luma)>,
    last: Option<(usize, Luma)>,
    motions: Vec<(usize, Option<Motion>)>,
}

fn video_stabilize(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let strong = args.str("strength")? == "strong";
    let range = args
        .opt_int("range")
        .map_or(if strong { 64.0 } else { 32.0 }, |range| range as f64);
    let format = container(args, &clip, None)?;
    check_output_ext(args, &["mp4", "mov", "m4v"])?;
    let ext = match format.as_str() {
        "mov" => "mov",
        "m4v" => "m4v",
        _ => "mp4",
    };
    let mov = ext == "mov";
    let target = output::target(args, Some(&input), "video", "stabilized", ext);
    if same_file(&input, &target) || target == input {
        return Err(invalid("`output` must not be the input file"));
    }
    let (width, height) = (clip.width, clip.height);
    let step = width.div_ceil(ANALYSIS_WIDTH).max(1);
    let search = ((range / step as f64).ceil() as usize).max(2);
    let mut position = vec![usize::MAX; clip.pts.len()];
    for (at, &sample) in clip.order.iter().enumerate() {
        if let Some(slot) = position.get_mut(sample) {
            *slot = at;
        }
    }
    let position = &position;
    let color = clip.color;
    let (jobs, workers) = clip.segments(0, (clip.width, clip.height))?;
    let analyses = clip.run(&jobs, workers, &|_, frames: &mut Frames<'_>| {
        let mut analysis = Analysis {
            first: None,
            last: None,
            motions: Vec::new(),
        };
        while let Some((sample, picture)) = frames.next()? {
            let at = position.get(sample).copied().unwrap_or(usize::MAX);
            let picture = picture.limited(color);
            let luma = Luma::from_plane(&picture.y, picture.width, picture.height, step);
            if let Some((before, previous)) = &analysis.last {
                if *before + 1 == at {
                    analysis
                        .motions
                        .push((at, estimate(previous, &luma, search)));
                }
            }
            if analysis.first.is_none() {
                analysis.first = Some((at, luma.clone()));
            }
            analysis.last = Some((at, luma));
        }
        Ok(analysis)
    })?;
    let count = clip.order.len();
    let mut measured: Vec<Option<Motion>> = vec![Some(Motion::default()); count];
    let mut lost = 0usize;
    for analysis in &analyses {
        for (at, motion) in &analysis.motions {
            if let Some(slot) = measured.get_mut(*at) {
                *slot = *motion;
            }
        }
    }
    for pair in analyses.windows(2) {
        if let (Some((before, previous)), Some((at, current))) = (&pair[0].last, &pair[1].first) {
            if before + 1 == *at {
                if let Some(slot) = measured.get_mut(*at) {
                    *slot = estimate(previous, current, search);
                }
            }
        }
    }
    let motions: Vec<Motion> = measured
        .iter()
        .map(|motion| {
            motion.map_or_else(
                || {
                    lost += 1;
                    Motion::default()
                },
                |motion| Motion {
                    dx: motion.dx * step as f64,
                    dy: motion.dy * step as f64,
                    angle: motion.angle,
                },
            )
        })
        .collect();
    let fps = clip.fps().max(1.0);
    let sigma = if strong { fps * 2.0 / 3.0 } else { fps / 3.0 };
    let corrections = corrections(&motions, sigma.max(1.0), range);
    let corrections = &corrections;
    let keep = args.str("audio")? == "keep";
    let audio = if keep {
        audio_tracks(&clip, mov)?
    } else {
        Vec::new()
    };
    let audio_note = match (keep, audio.is_empty()) {
        (true, false) => "copied",
        (false, _) if clip.movie.tracks.iter().any(super::mp4::Track::is_audio) => "removed",
        _ => "none",
    };
    let warning = tone_mapped(&clip, "H.264");
    let clip = clip.encoded_at(8);
    let color = clip.color;
    let parts = Parts::new(&target, jobs.len());
    let settings = Settings {
        width,
        height,
        qp: qp_of(args.str("quality")?),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset(args.str("speed")?),
        fps: clip.fps(),
        hardware: h264::hardware(args.str("speed")?, width, height),
        codec: super::out_codec::Codec::H264,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        let mut next = || -> Result<Option<(usize, Picture)>> {
            let Some((sample, picture)) = frames.next()? else {
                return Ok(None);
            };
            let picture = picture.limited(color);
            let correction = position
                .get(sample)
                .and_then(|at| corrections.get(*at))
                .copied()
                .unwrap_or_default();
            Ok(Some((sample, picture.warped(correction))))
        };
        encode_pictures(&mut next, &settings, parts.path(index)?, &|picture| {
            Ok(picture)
        })
    })?;
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let written = write_movie(&clip, &segments, (width, height), audio, &target, mov)?;
    drop(parts);
    let largest = corrections
        .iter()
        .map(|motion| motion.dx.hypot(motion.dy))
        .fold(0.0, f64::max);
    Ok(Output::written(
        &[target],
        with_warning(
            json!({
                "width": written.width,
                "height": written.height,
                "frames": written.frames,
                "duration": (written.duration * 1000.0).round() / 1000.0,
                "fps": (clip.fps() * 1000.0).round() / 1000.0,
                "strength": if strong { "strong" } else { "normal" },
                "range": range,
                "largest_correction": (largest * 10.0).round() / 10.0,
                "unmeasured_frames": lost,
                "audio": audio_note,
                "re_encoded": true,
            }),
            warning,
        ),
    ))
}

#[cfg(test)]
#[path = "stabilize_tests.rs"]
mod tests;
