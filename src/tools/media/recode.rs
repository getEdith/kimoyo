use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use super::h264::{
    self, Clip, Color, Frames, Orient, Parts, Picture, Settings, Timing, Written, encode_pictures,
    encode_wide, write_timed,
};
use super::mp4::OutTrack;
use super::out_codec::Codec;
use super::reencode::qp_of;
use super::wide_ops::{Op, Ops, Picks};
use super::wide_picture::Image;

const PACE_TIMESCALE: u64 = 90_000;
const MIN_TIMESCALE: u64 = 10_000;

pub(super) struct Recode<'a> {
    pub clip: &'a Clip,
    pub picks: Vec<usize>,
    pub size: (usize, usize),
    pub turn: Orient,
    pub letterbox: bool,
    pub fps: f64,
    pub codec: Codec,
    pub depth: u8,
}

impl Recode<'_> {
    pub(super) fn ops(&self, color: Color) -> Ops {
        let (width, height) = self.size;
        Ops::new()
            .then(Op::Orient(self.turn))
            .then(Op::Limit(color))
            .then(if self.letterbox {
                Op::Fit(width, height)
            } else {
                Op::Scale(width, height)
            })
    }
}

pub(super) fn even_size((width, height): (usize, usize)) -> (usize, usize) {
    ((width & !1).max(2), (height & !1).max(2))
}

pub(super) fn display_order(clip: &Clip, start: f64, end: f64) -> Vec<usize> {
    let times: Vec<f64> = clip.order.iter().map(|&index| clip.pts[index]).collect();
    let first = times.partition_point(|time| *time <= start + 1e-6).max(1) - 1;
    clip.order
        .iter()
        .zip(&times)
        .skip(first)
        .take_while(|(_, time)| **time < end - 1e-6)
        .map(|(&index, _)| index)
        .collect()
}

pub(super) fn reduce(num: u64, den: u64) -> (u64, u64) {
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let divisor = a.max(1);
    (num / divisor, den / divisor)
}

pub(super) fn rational(value: f64) -> (u64, u64) {
    reduce(((value * 1000.0).round() as u64).max(1), 1000)
}

pub(super) fn pace_timescale((num, den): (u64, u64)) -> Option<(u32, u32)> {
    let (timescale, ticks) = if PACE_TIMESCALE.is_multiple_of(num) {
        (PACE_TIMESCALE, den * (PACE_TIMESCALE / num))
    } else {
        let factor = MIN_TIMESCALE.div_ceil(num).max(1);
        (num * factor, den * factor)
    };
    Some((u32::try_from(timescale).ok()?, u32::try_from(ticks).ok()?))
}

pub(super) fn recode(
    plan: &Recode<'_>,
    audio: Vec<OutTrack>,
    target: &Path,
    mov: bool,
    timing: &Timing<'_>,
) -> Result<Written> {
    let clip = &plan.clip.encoded_at(plan.depth);
    let mut wanted: HashMap<usize, Vec<usize>> = HashMap::new();
    for (slot, &source) in plan.picks.iter().enumerate() {
        wanted.entry(source).or_default().push(slot);
    }
    let rank: HashMap<usize, usize> = clip
        .order
        .iter()
        .enumerate()
        .map(|(rank, &index)| (index, rank))
        .collect();
    let mut sources: Vec<usize> = wanted.keys().copied().collect();
    sources.sort_by_key(|index| rank.get(index).copied().unwrap_or(usize::MAX));
    let size = plan.size;
    let parts = h264::segment_count(sources.len(), clip.fps());
    let jobs = clip.range_jobs(&sources, parts, false)?;
    let workers = clip.workers(jobs.len(), size);
    let parts = Parts::new(target, jobs.len());
    let settings = Settings {
        width: size.0,
        height: size.1,
        qp: qp_of("high"),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset("balanced"),
        fps: plan.fps,
        hardware: false,
        codec: plan.codec,
        depth: plan.depth,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let ops = plan.ops(clip.color);
    let segments = if plan.depth > 8 {
        let layout = plan.codec.subsampling();
        clip.run_full_depth(&jobs, workers, &|index, frames: &mut Frames<'_, Image>| {
            let mut picks = Picks::new(&wanted);
            let mut next = || match picks.next(&mut || frames.next())? {
                Some((slot, image)) => Ok(Some((
                    slot,
                    ops.apply(image)?.into_wide(plan.depth, layout),
                ))),
                None => Ok(None),
            };
            encode_wide(&mut next, &settings, parts.path(index)?)
        })?
    } else {
        let shape = |picture: Picture| ops.apply(picture);
        clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
            let mut picks = Picks::new(&wanted);
            let mut next = || picks.next(&mut || frames.next());
            encode_pictures(&mut next, &settings, parts.path(index)?, &shape)
        })?
    };
    let written = write_timed(clip, &segments, size, audio, target, mov, timing)?;
    drop(parts);
    Ok(written)
}

#[cfg(test)]
mod pacing {
    use super::{pace_timescale, rational, reduce};

    #[test]
    fn frame_rates_get_whole_tick_durations() {
        assert_eq!(pace_timescale((60, 1)), Some((90_000, 1_500)));
        assert_eq!(pace_timescale((30_000, 1001)), Some((90_000, 3_003)));
        assert_eq!(pace_timescale((75, 2)), Some((90_000, 2_400)));
        assert_eq!(pace_timescale((7, 1)), Some((10_003, 1_429)));
        assert_eq!(rational(37.5), (75, 2));
        assert_eq!(reduce(100, 4), (25, 1));
    }
}
