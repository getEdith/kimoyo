use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use super::h264::{
    self, Clip, Frames, Orient, Parts, Picture, Settings, Timing, Written, encode_pictures,
    write_timed,
};
use super::mp4::OutTrack;
use super::out_codec::Codec;
use super::reencode::qp_of;

const PACE_TIMESCALE: u64 = 90_000;
const MIN_TIMESCALE: u64 = 10_000;

pub(super) struct Recode<'a> {
    pub clip: &'a Clip,
    pub picks: Vec<usize>,
    pub size: (usize, usize),
    pub turn: Orient,
    pub letterbox: bool,
    pub fps: f64,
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
    let clip = plan.clip;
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
    let workers = clip.workers(usize::MAX, size);
    let jobs = clip.range_jobs(&sources, workers * 3, false)?;
    let workers = clip.workers(jobs.len(), size);
    let parts = Parts::new(target, jobs.len());
    let settings = Settings {
        width: size.0,
        height: size.1,
        qp: qp_of("high"),
        bitrate: 0,
        preset: h264::preset("balanced"),
        fps: plan.fps,
        hardware: false,
        codec: Codec::H264,
    };
    let color = clip.color;
    let (turn, letterbox) = (plan.turn, plan.letterbox);
    let shape = move |picture: Picture| -> Result<Picture> {
        let picture = picture.oriented(turn).limited(color);
        if letterbox {
            picture.fitted(size.0, size.1)
        } else {
            picture.scaled(size.0, size.1)
        }
    };
    let segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        let mut pending: Vec<(usize, Picture)> = Vec::new();
        let mut next = || -> Result<Option<(usize, Picture)>> {
            loop {
                if let Some(frame) = pending.pop() {
                    return Ok(Some(frame));
                }
                let Some((source, picture)) = frames.next()? else {
                    return Ok(None);
                };
                if let Some((first, rest)) =
                    wanted.get(&source).and_then(|slots| slots.split_first())
                {
                    for slot in rest.iter().rev() {
                        pending.push((*slot, picture.clone()));
                    }
                    pending.push((*first, picture));
                }
            }
        };
        encode_pictures(&mut next, &settings, parts.path(index)?, &shape)
    })?;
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
