use anyhow::Result;
use serde_json::json;

use super::common::{invalid, same_file, unsupported};
use super::mp4::{self, Edit, Movie, OutTrack, Track};
use super::video::{VIDEO_OUT, remux, video_target};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, file};
use crate::{aliases, examples, params};

const OUTPUTS: [&str; 2] = ["mp4", "mov"];

const DAMAGED: Param = file(
    "input",
    "The damaged MP4 or MOV recording; it is only read, never changed",
)
.pos()
.streamed();

const REFERENCE: Param = file(
    "reference",
    "A good recording made with the same app, camera and settings; its codec settings are used when the damaged file has lost them with its index",
)
.optional()
.streamed();

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-repair",
            Category::Media,
            "Repair an MP4 or MOV recording that will not open because it was cut off by a crash, a full disk or a dropped connection: copies every complete frame into a new MP4 or MOV, rebuilding a missing index from the H.264 or HEVC video and AAC sound, without re-encoding",
            params![DAMAGED, REFERENCE, VIDEO_OUT],
            video_repair,
        )
        .examples(examples![
            example("Repair a recording that was cut off", r##"{"input":"{broken_video}","output":"{out}/repaired.mp4"}"##).expect("re_encoded: false"),
        ])
        .writes()
        .aliases(aliases![
            alias("repair-mp4", "Repair an MP4 that will not open after a crash or a full disk"),
            alias("recover-video", "Recover the frames and sound of a cut-off recording"),
            alias("fix-corrupted-video", "Fix a video file that a crash or full disk left unplayable"),
            alias("rebuild-moov", "Rebuild the missing moov index of an MP4 or MOV"),
        ]),
    ]
}

fn seconds(track: &Track) -> f64 {
    track.total_duration() as f64 / f64::from(track.timescale.max(1))
}

fn kept(movie: &Movie) -> Vec<&Track> {
    movie
        .tracks
        .iter()
        .filter(|track| (track.is_video() || track.is_audio()) && !track.samples.is_empty())
        .collect()
}

fn fit_edit(track: &mut Track, movie_scale: u32) {
    let mut dts = 0i64;
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    for sample in &track.samples {
        let pts = dts + i64::from(sample.cts);
        first = first.min(pts);
        last = last.max(pts + i64::from(sample.duration));
        dts += i64::from(sample.duration);
    }
    if track.samples.is_empty() {
        return;
    }
    let media_time = track.edit.media_time.max(first).max(0);
    let span = u64::try_from(last - media_time).unwrap_or(0);
    track.edit = Edit {
        empty: track.edit.empty,
        media_time,
        duration: Some(mp4::scale(span, track.timescale, movie_scale)),
    };
}

fn video_repair(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let reference = args
        .opt_path("reference")
        .map(|path| mp4::read(&path))
        .transpose()?;
    let extension = |path: &std::path::Path| {
        path.extension()
            .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            .filter(|ext| OUTPUTS.contains(&ext.as_str()))
    };
    let ext = args
        .opt_path("output")
        .map_or_else(|| extension(&input), |path| extension(&path))
        .unwrap_or_else(|| "mp4".to_owned());
    let target = video_target(args, &input, "repaired", &ext, &OUTPUTS)?;
    if args
        .opt_path("reference")
        .is_some_and(|reference| same_file(&reference, &target) || reference == target)
    {
        return Err(invalid("`output` must not be the reference file"));
    }
    let (mut movie, method, dropped, skipped, tail, assumed) = match mp4::read_trimmed(&input) {
        Ok((movie, dropped)) => {
            if dropped == 0 {
                return Err(unsupported(
                    "the file's index and media data are complete; there is nothing to repair",
                ));
            }
            (
                movie,
                "trimmed the index to the complete frames",
                dropped,
                0,
                0,
                None,
            )
        }
        Err(error) if error.to_string().contains("no moov box") => {
            let salvage = super::salvage::rebuild(&input, reference.as_ref())?;
            (
                salvage.movie,
                "rebuilt the missing index from the media data",
                0,
                salvage.skipped_bytes,
                salvage.tail_bytes,
                salvage.assumed_rate,
            )
        }
        Err(error) => return Err(error),
    };
    for track in &mut movie.tracks {
        fit_edit(track, movie.timescale);
    }
    let tracks = kept(&movie);
    if !tracks.iter().any(|track| track.is_video()) {
        return Err(unsupported("no complete video frames could be recovered"));
    }
    let ftyp = if ext == "mov" {
        mp4::ftyp_box(*b"qt  ", &[b"qt  "])
    } else {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"])
    };
    let outs: Vec<OutTrack> = tracks
        .iter()
        .map(|track| OutTrack::from_track(track))
        .collect();
    remux(&[&input], &target, &movie, ftyp, &outs, &[])?;
    if let Err(error) = super::h264::Clip::open(&target) {
        drop(std::fs::remove_file(&target));
        return Err(unsupported(format!(
            "the recovered video does not decode ({error}); if a `reference` was given, it was probably recorded with different settings"
        )));
    }
    let video = tracks.iter().find(|track| track.is_video());
    let audio = tracks.iter().find(|track| track.is_audio());
    Ok(Output::written(
        &[target],
        json!({
            "method": method,
            "recovered_seconds": video.map(|track| (seconds(track) * 1000.0).round() / 1000.0),
            "video_frames": video.map_or(0, |track| track.samples.len()),
            "audio_frames": audio.map_or(0, |track| track.samples.len()),
            "dropped_samples": dropped,
            "skipped_bytes": skipped,
            "cut_off_bytes": tail,
            "audio_sample_rate": audio.map(|track| track.timescale),
            "sample_rate_assumed": assumed.is_some(),
            "re_encoded": false,
        }),
    ))
}
