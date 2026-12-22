use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;

use super::common::invalid;
use super::linear::{Encoding, FrameTime, Layer, LinearCanvas, Region};
use super::zoom::Lens;

pub(super) const SPRITE: &[u8] =
    include_bytes!("../../../assets/cursor/pointer-64x96-rgba-premultiplied.raw");
const SPRITE_SIZE: (usize, usize) = (64, 96);
const HOTSPOT: f64 = 6.0;
const REFERENCE_WIDTH: f64 = 1920.0;
const SPRITE_SCALE: f64 = 0.5;
const SCALE_MIN: f64 = 0.5;
const SCALE_MAX: f64 = 4.0;
const STALE_MS: f64 = 150.0;
const SMOOTH_GAP_MS: f64 = 150.0;
const CLICK_MS: f64 = 300.0;
const TIME_SLACK_MS: f64 = 1e-6;
const HALO_SRGB: [f32; 3] = [1.0, 0.7, 0.1];
const HALO_ALPHA: f32 = 0.8;
const SPRITE_LEVELS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(test)]
impl FloatRect {
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneClip {
    pub source: String,
    pub layer: usize,
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub speed: f64,
    pub crop: FloatRect,
    pub drawn: FloatRect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub width: usize,
    pub height: usize,
    pub rate: (u32, u32),
    pub videos: Vec<(String, PathBuf)>,
    pub clips: Vec<SceneClip>,
}

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CursorSpec {
    tracks: Vec<TrackSpec>,
    #[serde(default = "yes")]
    pointer: bool,
    #[serde(default = "one")]
    scale: f64,
    #[serde(default)]
    smooth: bool,
    #[serde(default)]
    highlight: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackSpec {
    source: String,
    #[serde(default)]
    samples_file: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sample {
    pub time_ms: f64,
    pub x: f64,
    pub y: f64,
    pub visible: bool,
    pub click: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lookup {
    pub current: Option<Sample>,
    pub clicked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub layer: usize,
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub speed: f64,
    pub crop: FloatRect,
    pub drawn: FloatRect,
}

impl Placement {
    const fn covers(&self, frame: u64) -> bool {
        frame >= self.start && frame < self.end
    }

    pub(super) fn source_ms(&self, frame: u64, (num, den): (u32, u32)) -> f64 {
        let into = frame.saturating_sub(self.start) as f64;
        (self.from + into * f64::from(den) / f64::from(num) * self.speed) * 1000.0
    }

    pub(super) fn shows(&self, x: f64, y: f64) -> bool {
        let crop = self.crop;
        crop.x <= x && x < crop.x + crop.width && crop.y < y && y <= crop.y + crop.height
    }

    pub(super) fn to_canvas(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (crop, drawn) = (self.crop, self.drawn);
        if crop.width <= 0.0 || crop.height <= 0.0 {
            return None;
        }
        Some((
            drawn.x + (x - crop.x) / crop.width * drawn.width,
            drawn.y + (y - crop.y) / crop.height * drawn.height,
        ))
    }
}

#[derive(Debug)]
struct Track {
    placements: Vec<Placement>,
    samples: Vec<Sample>,
}

impl Track {
    fn at(&self, frame: u64, rate: (u32, u32)) -> Option<(&Placement, f64)> {
        self.placements
            .iter()
            .rev()
            .find(|placement| placement.covers(frame))
            .map(|placement| (placement, placement.source_ms(frame, rate)))
    }
}

#[derive(Debug)]
struct Cursor {
    width: usize,
    height: usize,
    rate: (u32, u32),
    scale: f64,
    smooth: bool,
    tracks: Vec<Track>,
    lens: Option<Arc<Lens>>,
}

pub struct PointerLayer {
    cursor: Arc<Cursor>,
    sprite: OnceLock<Vec<Level>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Level {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<[f32; 4]>,
}

impl Level {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return [0.0; 4];
        }
        self.texels[y as usize * self.width + x as usize]
    }

    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = (u - x0, v - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let mut out = [0.0f32; 4];
        for (texel, weight) in [
            (self.texel(x0, y0), (1.0 - fx) * (1.0 - fy)),
            (self.texel(x0 + 1, y0), fx * (1.0 - fy)),
            (self.texel(x0, y0 + 1), (1.0 - fx) * fy),
            (self.texel(x0 + 1, y0 + 1), fx * fy),
        ] {
            for (sum, value) in out.iter_mut().zip(texel) {
                *sum += value * weight;
            }
        }
        out
    }

    fn halved(&self) -> Self {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut texels = Vec::with_capacity(width * height);
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                let mut sum = [0.0f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let texel = self.texel(2 * x + dx, 2 * y + dy);
                    for (total, value) in sum.iter_mut().zip(texel) {
                        *total += value * 0.25;
                    }
                }
                texels.push(sum);
            }
        }
        Self {
            width,
            height,
            texels,
        }
    }

    fn linearized(&self, linearize: &dyn Fn([f32; 4]) -> [f32; 4]) -> Self {
        Self {
            texels: self.texels.iter().map(|&texel| linearize(texel)).collect(),
            ..self.clone()
        }
    }
}

pub(super) fn sprite_levels(linearize: &dyn Fn([f32; 4]) -> [f32; 4]) -> Vec<Level> {
    let encoded = Level {
        width: SPRITE_SIZE.0,
        height: SPRITE_SIZE.1,
        texels: SPRITE
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| px.map(|value| f32::from(value) / 255.0))
            .collect(),
    };
    let mut levels = vec![encoded.linearized(linearize)];
    let mut current = encoded.halved().linearized(linearize);
    for _ in 2..SPRITE_LEVELS {
        let next = current.halved();
        levels.push(std::mem::replace(&mut current, next));
    }
    levels.push(current);
    levels
}

pub(super) fn sprite_level(scale: f64) -> usize {
    let mut level = 0;
    while level + 1 < SPRITE_LEVELS && scale * f64::from(1u32 << level) <= 0.5 {
        level += 1;
    }
    level
}

pub struct HaloLayer {
    cursor: Arc<Cursor>,
}

pub type CursorLayers = (Option<Box<dyn Layer>>, Option<Box<dyn Layer>>);

fn checked(
    plan_cursor: &Value,
    videos: &[(String, PathBuf)],
) -> Result<(CursorSpec, Vec<PathBuf>)> {
    let spec: CursorSpec = serde_json::from_value(plan_cursor.clone())
        .map_err(|error| invalid(format!("`cursor` is not valid: {error}")))?;
    if spec.tracks.is_empty() {
        return Err(invalid("`cursor.tracks` needs at least one track"));
    }
    if !spec.scale.is_finite() || !(SCALE_MIN..=SCALE_MAX).contains(&spec.scale) {
        return Err(invalid(format!(
            "`cursor.scale` must be from {SCALE_MIN} to {SCALE_MAX}"
        )));
    }
    let mut seen = HashSet::new();
    let mut samples_files = Vec::with_capacity(spec.tracks.len());
    for (index, track) in spec.tracks.iter().enumerate() {
        let owner = format!("cursor track {index}");
        let path = videos
            .iter()
            .find(|(id, _)| *id == track.source)
            .map(|(_, path)| path)
            .ok_or_else(|| {
                invalid(format!(
                    "{owner}: no video source has the id `{}`",
                    track.source
                ))
            })?;
        if !seen.insert(track.source.as_str()) {
            return Err(invalid(format!(
                "{owner}: another track already follows source `{}`",
                track.source
            )));
        }
        samples_files.push(track.samples_file.clone().unwrap_or_else(|| sidecar(path)));
    }
    Ok((spec, samples_files))
}

pub fn check(plan_cursor: &Value, videos: &[(String, PathBuf)]) -> Result<()> {
    checked(plan_cursor, videos).map(drop)
}

pub(super) fn samples_files(
    plan_cursor: &Value,
    videos: &[(String, PathBuf)],
) -> Result<Vec<(String, PathBuf)>> {
    let (spec, files) = checked(plan_cursor, videos)?;
    Ok(spec
        .tracks
        .into_iter()
        .map(|track| track.source)
        .zip(files)
        .collect())
}

#[cfg(test)]
pub fn layers(plan_cursor: &Value, scene: &Scene) -> Result<CursorLayers> {
    layers_through(plan_cursor, scene, None)
}

pub(super) fn layers_through(
    plan_cursor: &Value,
    scene: &Scene,
    lens: Option<Arc<Lens>>,
) -> Result<CursorLayers> {
    let (spec, samples_files) = checked(plan_cursor, &scene.videos)?;
    if !spec.pointer && !spec.highlight {
        return Ok((None, None));
    }
    let mut tracks = Vec::with_capacity(spec.tracks.len());
    for (index, (track, samples_file)) in spec.tracks.iter().zip(&samples_files).enumerate() {
        let owner = format!("cursor track {index}");
        let placements = scene
            .clips
            .iter()
            .filter(|clip| clip.source == track.source)
            .map(|clip| Placement {
                layer: clip.layer,
                start: clip.start,
                end: clip.end,
                from: clip.from,
                speed: clip.speed,
                crop: clip.crop,
                drawn: clip.drawn,
            })
            .collect();
        tracks.push(Track {
            placements,
            samples: read_samples(samples_file, &owner)?,
        });
    }
    let cursor = Arc::new(Cursor {
        width: scene.width,
        height: scene.height,
        rate: scene.rate,
        scale: spec.scale,
        smooth: spec.smooth,
        tracks,
        lens,
    });
    let pointer: Option<Box<dyn Layer>> = if spec.pointer {
        Some(Box::new(PointerLayer {
            cursor: Arc::clone(&cursor),
            sprite: OnceLock::new(),
        }))
    } else {
        None
    };
    let halo: Option<Box<dyn Layer>> = spec
        .highlight
        .then(|| Box::new(HaloLayer { cursor }) as Box<dyn Layer>);
    Ok((pointer, halo))
}

pub(super) fn sidecar(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".cursor.json");
    PathBuf::from(name)
}

pub(super) fn read_samples(path: &Path, owner: &str) -> Result<Vec<Sample>> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        invalid(format!(
            "{owner}: cannot read the samples file {}: {error}",
            path.display()
        ))
    })?;
    let document: Value = serde_json::from_str(&text).map_err(|error| {
        invalid(format!(
            "{owner}: the samples file {} is not JSON: {error}",
            path.display()
        ))
    })?;
    parse_samples(&document).ok_or_else(|| {
        invalid(format!(
            "{owner}: the samples file {} has no `samples` list",
            path.display()
        ))
    })
}

pub(super) fn parse_samples(document: &Value) -> Option<Vec<Sample>> {
    let list = document.get("samples")?.as_array()?;
    let number = |sample: &Value, key: &str| {
        sample
            .get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
    };
    let mut samples: Vec<Sample> = list
        .iter()
        .filter_map(|sample| {
            let time_ms = number(sample, "timeMs")?;
            let x = number(sample, "cx")?;
            let y = number(sample, "cy")?;
            let click = sample
                .get("interactionType")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.contains("click"));
            Some(Sample {
                time_ms,
                x: x.clamp(0.0, 1.0),
                y: y.clamp(0.0, 1.0),
                visible: sample
                    .get("visible")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                click,
            })
        })
        .collect();
    samples.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    Some(samples)
}

pub(super) fn lookup(samples: &[Sample], time_ms: f64, smooth: bool) -> Lookup {
    let count = samples.partition_point(|sample| sample.time_ms <= time_ms + TIME_SLACK_MS);
    let Some(mut current) = count
        .checked_sub(1)
        .and_then(|last| samples.get(last))
        .copied()
    else {
        return Lookup {
            current: None,
            clicked: false,
        };
    };
    if smooth && let Some(next) = samples.get(count) {
        let gap = next.time_ms - current.time_ms;
        if gap > 0.0 && gap <= SMOOTH_GAP_MS && current.visible && next.visible {
            let fraction = ((time_ms - current.time_ms) / gap).clamp(0.0, 1.0);
            let weight = fraction * fraction * (3.0 - 2.0 * fraction);
            current.x += (next.x - current.x) * weight;
            current.y += (next.y - current.y) * weight;
        }
    }
    let clicked = samples[..count]
        .iter()
        .rev()
        .take_while(|sample| time_ms - sample.time_ms <= CLICK_MS + TIME_SLACK_MS)
        .any(|sample| sample.click);
    let fresh = time_ms - current.time_ms <= STALE_MS + TIME_SLACK_MS;
    Lookup {
        current: fresh.then_some(current),
        clicked,
    }
}

pub(super) fn sprite_scale(canvas_width: usize, scale: f64) -> f64 {
    canvas_width as f64 / REFERENCE_WIDTH * scale * SPRITE_SCALE
}

pub(super) fn halo_radii(canvas_width: usize) -> (f64, f64) {
    let width = canvas_width as f64;
    ((width / 120.0).max(2.0), (width / 40.0).max(8.0))
}

pub(super) fn halo_weight(distance: f64, (inner, outer): (f64, f64)) -> f32 {
    let t = ((distance - inner) / (outer - inner)).clamp(0.0, 1.0);
    (1.0 - t) as f32
}

impl Cursor {
    fn located(&self, frame: u64, smooth: bool) -> impl Iterator<Item = (&Placement, Lookup)> {
        self.tracks.iter().filter_map(move |track| {
            let (placement, time_ms) = track.at(frame, self.rate)?;
            Some((placement, lookup(&track.samples, time_ms, smooth)))
        })
    }
}

impl Cursor {
    fn placed(&self, placement: &Placement, frame: u64, x: f64, y: f64) -> Option<(f64, f64, f64)> {
        let through = self
            .lens
            .as_ref()
            .and_then(|lens| lens.placing(placement.layer, frame));
        match through {
            Some((fraction_to_canvas, zoom)) => {
                let (left, top) = fraction_to_canvas.apply(x as f32, y as f32);
                Some((f64::from(left), f64::from(top), zoom))
            }
            None => placement
                .to_canvas(x, y)
                .map(|(left, top)| (left, top, 1.0)),
        }
    }

    fn pointers(&self, frame: u64) -> impl Iterator<Item = (f64, f64, f64)> {
        self.located(frame, self.smooth)
            .filter_map(move |(placement, found)| {
                let sample = found.current.filter(|sample| sample.visible)?;
                if !placement.shows(sample.x, sample.y) {
                    return None;
                }
                self.placed(placement, frame, sample.x, sample.y)
            })
    }

    fn halos(&self, frame: u64) -> impl Iterator<Item = (f64, f64)> {
        self.located(frame, false)
            .filter_map(move |(placement, found)| {
                if !found.clicked {
                    return None;
                }
                let sample = found.current.filter(|sample| sample.visible)?;
                self.placed(placement, frame, sample.x, sample.y)
                    .map(|(x, y, _)| (x, y))
            })
    }
}

impl Layer for PointerLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.cursor.pointers(time.frame).next().is_some()
    }

    fn bounds(&self, time: FrameTime) -> Option<Region> {
        let cursor = &self.cursor;
        cursor
            .pointers(time.frame)
            .filter_map(|(x, y, zoom)| {
                let scale = sprite_scale(cursor.width, cursor.scale) * zoom;
                let (width, height) = (SPRITE_SIZE.0 as f64 * scale, SPRITE_SIZE.1 as f64 * scale);
                Region::covering(
                    x - HOTSPOT * scale - 1.0,
                    y - HOTSPOT * scale - 1.0,
                    width + 2.0,
                    height + 2.0,
                    (cursor.width, cursor.height),
                )
            })
            .reduce(Region::union)
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        let scale = sprite_scale(self.cursor.width, self.cursor.scale);
        let levels = self
            .sprite
            .get_or_init(|| sprite_levels(&|texel| canvas.linearize(texel, Encoding::Srgb)));
        for (x, y, zoom) in self.cursor.pointers(time.frame) {
            paint_pointer(canvas, levels, (x, y), scale * zoom);
        }
        Ok(())
    }
}

impl Layer for HaloLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.cursor.halos(time.frame).next().is_some()
    }

    fn bounds(&self, time: FrameTime) -> Option<Region> {
        let cursor = &self.cursor;
        let reach = halo_radii(cursor.width).1;
        cursor
            .halos(time.frame)
            .filter_map(|(x, y)| {
                Region::covering(
                    x - reach,
                    y - reach,
                    2.0 * reach,
                    2.0 * reach,
                    (cursor.width, cursor.height),
                )
            })
            .reduce(Region::union)
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        let radii = halo_radii(self.cursor.width);
        for centre in self.cursor.halos(time.frame) {
            paint_halo(canvas, centre, radii);
        }
        Ok(())
    }
}

fn paint_pointer(canvas: &mut LinearCanvas, levels: &[Level], (x, y): (f64, f64), scale: f64) {
    let index = sprite_level(scale);
    let Some(level) = levels.get(index) else {
        return;
    };
    let step = scale * f64::from(1u32 << index);
    let (left, top) = (x - HOTSPOT * scale, y - HOTSPOT * scale);
    let span = |start: f64, length: usize, limit: usize| {
        let low = (start.floor() - 1.0).clamp(0.0, limit as f64) as usize;
        let high = ((start + length as f64 * scale).ceil() + 1.0).clamp(0.0, limit as f64) as usize;
        low..high.max(low)
    };
    let columns = span(left, SPRITE_SIZE.0, canvas.width);
    let lines = span(top, SPRITE_SIZE.1, canvas.height);
    canvas.rows(lines, |row_index, row| {
        let v = ((row_index as f64 + 0.5 - top) / step - 0.5) as f32;
        for column in columns.clone() {
            let u = ((column as f64 + 0.5 - left) / step - 0.5) as f32;
            let over = level.sample(u, v);
            if over[3] <= 0.0 {
                continue;
            }
            let keep = 1.0 - over[3];
            for (under, value) in row[column].iter_mut().zip(over) {
                *under = value + *under * keep;
            }
        }
    });
}

fn paint_halo(canvas: &mut LinearCanvas, (x, y): (f64, f64), radii: (f64, f64)) {
    let reach = radii.1;
    let span = |centre: f64, limit: usize| {
        let low = ((centre - reach).floor() as i64).clamp(0, limit as i64);
        let high = ((centre + reach).ceil() as i64 + 1).clamp(0, limit as i64);
        (low, (high - low) as usize)
    };
    let (left, columns) = span(x, canvas.width);
    let (top, lines) = span(y, canvas.height);
    if columns == 0 || lines == 0 {
        return;
    }
    let mut coverage = Vec::with_capacity(columns * lines);
    for row in 0..lines {
        let dy = (top + row as i64) as f64 + 0.5 - y;
        for column in 0..columns {
            let dx = (left + column as i64) as f64 + 0.5 - x;
            coverage.push(halo_weight(dx.hypot(dy), radii));
        }
    }
    let colour = canvas
        .linearize(
            [HALO_SRGB[0], HALO_SRGB[1], HALO_SRGB[2], 1.0],
            Encoding::Srgb,
        )
        .map(|channel| channel * HALO_ALPHA);
    canvas.fill(&coverage, (columns, lines), (left, top), colour);
}

#[cfg(test)]
#[path = "cursor_layer_tests.rs"]
mod tests;
