use std::fs::File;
use std::io::{BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::json;

use super::common::{invalid, unsupported};
use super::h264::{annexb_nals, mp4_audio};
use super::h264_decoder::nal::{parse_annex_b, parse_sps_info};
use super::media_reader::MediaReader;
use super::mp4::{self, Movie, OutTrack, Sample, Track};
use super::picture_format::PictureFormat;
use super::soundtrack::Temp;
use super::synth::{self, Entry, Spec};
use super::video::{VIDEO, VIDEO_OUT, open_movie, remux, video_target, with_source_warnings};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::Args;
use crate::{aliases, examples, params};

pub(super) const OUTPUTS: [&str; 2] = ["mp4", "mov"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-remux",
            Category::Media,
            "Rewrap a video into MP4 or MOV without re-encoding: H.264 or HEVC from MPEG-TS (.ts, .m2ts, .mts), MKV, WebM or another MP4/MOV, with its audio copied",
            params![VIDEO, VIDEO_OUT],
            video_remux,
        )
        .examples(examples![
            example("Rewrap a MOV into MP4", r##"{"input":"{video}","output":"{out}/rewrapped.mp4"}"##).expect("re_encoded: false"),
        ])
        .writes()
        .aliases(aliases![
            alias("ts-to-mp4", "Turn a .ts or .m2ts recording into MP4 without re-encoding"),
            alias("m2ts-to-mp4", "Turn an AVCHD .m2ts or .mts clip into MP4 without re-encoding"),
            alias("mkv-to-mp4", "Rewrap an MKV into MP4 without re-encoding"),
            alias("change-video-container", "Rewrap a video into MP4 or MOV, keeping its streams"),
        ]),
    ]
}

fn copy_through(
    path: &Path,
    track: &Track,
    spool: &mut BufWriter<File>,
    at: &mut u64,
) -> Result<Vec<Sample>> {
    let mut reader = MediaReader::for_track(path, track)?;
    let mut bytes = Vec::new();
    let mut samples = Vec::with_capacity(track.samples.len());
    for sample in &track.samples {
        bytes.resize(sample.size as usize, 0);
        reader.seek(SeekFrom::Start(sample.offset))?;
        reader
            .read_exact(&mut bytes)
            .context("the stream ends before one of its frames")?;
        spool.write_all(&bytes)?;
        samples.push(Sample {
            offset: *at,
            ..*sample
        });
        *at += u64::from(sample.size);
    }
    Ok(samples)
}

struct Parameters {
    record: Vec<u8>,
    sets: Vec<Vec<u8>>,
}

fn h264_kind(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |byte| byte & 0x1f)
}

fn hevc_kind(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |byte| (byte >> 1) & 0x3f)
}

pub(super) fn avcc(sps: &[u8], pps: &[u8]) -> Option<Vec<u8>> {
    let framed = [&[0, 0, 0, 1][..], sps].concat();
    let units = parse_annex_b(&framed);
    let info = parse_sps_info(units.first()?).ok()?;
    let mut out = vec![1, *sps.get(1)?, *sps.get(2)?, *sps.get(3)?, 0xff, 0xe1];
    out.extend_from_slice(&u16::try_from(sps.len()).ok()?.to_be_bytes());
    out.extend_from_slice(sps);
    out.push(1);
    out.extend_from_slice(&u16::try_from(pps.len()).ok()?.to_be_bytes());
    out.extend_from_slice(pps);
    if matches!(sps[1], 100 | 110 | 122 | 144) {
        out.extend_from_slice(&[
            0xfc | (info.chroma_format as u8 & 3),
            0xf8 | (info.bit_depth_luma.saturating_sub(8) as u8 & 7),
            0xf8 | (info.bit_depth_chroma.saturating_sub(8) as u8 & 7),
            0,
        ]);
    }
    Some(out)
}

fn parameters(path: &Path, track: &Track, hevc: bool) -> Result<Parameters> {
    let mut reader = MediaReader::for_track(path, track)?;
    let mut bytes = Vec::new();
    let mut vps: Option<Vec<u8>> = None;
    let mut sps: Option<Vec<u8>> = None;
    let mut pps: Option<Vec<u8>> = None;
    for sample in &track.samples {
        bytes.resize(sample.size as usize, 0);
        reader.seek(SeekFrom::Start(sample.offset))?;
        reader.read_exact(&mut bytes)?;
        for nal in annexb_nals(&bytes) {
            match (hevc, if hevc { hevc_kind(nal) } else { h264_kind(nal) }) {
                (true, 32) => drop(vps.get_or_insert_with(|| nal.to_vec())),
                (true, 33) | (false, 7) => drop(sps.get_or_insert_with(|| nal.to_vec())),
                (true, 34) | (false, 8) => drop(pps.get_or_insert_with(|| nal.to_vec())),
                _ => {}
            }
        }
        if sps.is_some() && pps.is_some() && (vps.is_some() || !hevc) {
            break;
        }
    }
    let damaged = || {
        unsupported(format!(
            "the {} stream has no parameter sets, so it cannot be copied; re-encode it with video-converter",
            if hevc { "HEVC" } else { "H.264" }
        ))
    };
    let (Some(sps), Some(pps)) = (sps, pps) else {
        return Err(damaged());
    };
    let record = if hevc {
        let vps = vps.ok_or_else(damaged)?;
        let record = super::codecs::hvcc_record(&vps, &sps, &pps).ok_or_else(damaged)?;
        return Ok(Parameters {
            record,
            sets: vec![vps, sps, pps],
        });
    } else {
        avcc(&sps, &pps).ok_or_else(damaged)?
    };
    Ok(Parameters {
        record,
        sets: vec![sps, pps],
    })
}

fn length_prefixed(
    path: &Path,
    track: &Track,
    hevc: bool,
    sets: &[Vec<u8>],
    spool: &mut BufWriter<File>,
    at: &mut u64,
) -> Result<Vec<Sample>> {
    let mut reader = MediaReader::for_track(path, track)?;
    let mut bytes = Vec::new();
    let mut samples = Vec::with_capacity(track.samples.len());
    for sample in &track.samples {
        bytes.resize(sample.size as usize, 0);
        reader.seek(SeekFrom::Start(sample.offset))?;
        reader
            .read_exact(&mut bytes)
            .context("the stream ends before one of its frames")?;
        let mut size = 0u32;
        for nal in annexb_nals(&bytes) {
            let kind = if hevc { hevc_kind(nal) } else { h264_kind(nal) };
            let delimiter = if hevc { kind == 35 } else { kind == 9 };
            if delimiter || sets.iter().any(|set| set.as_slice() == nal) {
                continue;
            }
            let length = u32::try_from(nal.len()).context("a video frame is too large")?;
            spool.write_all(&length.to_be_bytes())?;
            spool.write_all(nal)?;
            size += 4 + length;
        }
        if size == 0 {
            continue;
        }
        samples.push(Sample {
            offset: *at,
            size,
            ..*sample
        });
        *at += u64::from(size);
    }
    Ok(samples)
}

fn rewrapped_video(
    path: &Path,
    track: &Track,
    spool: &mut BufWriter<File>,
    at: &mut u64,
) -> Result<Track> {
    let hevc = match &track.codec {
        b"avc1" => false,
        b"hvc1" => true,
        _ => {
            return Err(unsupported(format!(
                "the {} track cannot be copied into MP4 or MOV; re-encode it with video-converter",
                mp4::codec_name(track.codec)
            )));
        }
    };
    let parameters = parameters(path, track, hevc)?;
    let samples = length_prefixed(path, track, hevc, &parameters.sets, spool, at)?;
    let config = if hevc {
        (*b"hvcC", parameters.record)
    } else {
        (*b"avcC", parameters.record)
    };
    let mut rewrapped = synth::track(Spec {
        id: track.id,
        timescale: track.timescale,
        entry: Entry::Video {
            codec: track.codec,
            width: track.width.round() as u16,
            height: track.height.round() as u16,
            config: Some(config),
        },
        samples,
        edit: track.edit,
        language: track.language.clone(),
        source_codec: track.source_codec.clone().unwrap_or_default(),
        copyable: true,
        pcm_frame: None,
    });
    rewrapped.ctts_signed = track.ctts_signed;
    synth::add_entry_boxes(
        &mut rewrapped,
        &PictureFormat::of_track(path, track)
            .hdr_metadata
            .mp4_boxes(),
    );
    Ok(rewrapped)
}

fn rewrapped(
    input: &Path,
    movie: &Movie,
    mov: bool,
    spool: &Temp,
) -> Result<(Vec<Track>, Vec<String>)> {
    let mut writer = BufWriter::new(
        File::create(&spool.0)
            .with_context(|| format!("failed to create {}", spool.0.display()))?,
    );
    let mut at = 0u64;
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    for track in &movie.tracks {
        if track.is_video() {
            kept.push(rewrapped_video(input, track, &mut writer, &mut at)?);
        } else if track.is_audio() {
            if !mov && !mp4_audio(track) {
                dropped.push(track.source_codec.clone().unwrap_or_default());
                continue;
            }
            let mut copied = track.clone();
            copied.samples = copy_through(input, track, &mut writer, &mut at)?;
            copied.scattered = None;
            copied.copyable = true;
            kept.push(copied);
        }
    }
    writer.flush()?;
    if !dropped.is_empty() && !kept.iter().any(Track::is_audio) {
        return Err(invalid(format!(
            "the audio is {}, which an MP4 file cannot hold; write a .mov file, or re-encode it with video-converter",
            dropped.join(", ")
        )));
    }
    Ok((kept, dropped))
}

fn video_remux(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let movie = open_movie(&input)?;
    if !movie.tracks.iter().any(Track::is_video) {
        return Err(unsupported("the file has no video track"));
    }
    let ext = args
        .opt_path("output")
        .and_then(|path| {
            path.extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        })
        .filter(|ext| OUTPUTS.contains(&ext.as_str()))
        .unwrap_or_else(|| "mp4".to_owned());
    let target = video_target(args, &input, "remuxed", &ext, &OUTPUTS)?;
    let (outs, dropped) = copy_into(&input, &movie, &target, ext == "mov", &|_| {})?;
    Ok(Output::written(
        &[target],
        with_source_warnings(
            json!({
                "tracks": outs.len(),
                "source": movie.container.unwrap_or("MP4"),
                "re_encoded": false,
                "audio_dropped": dropped,
            }),
            std::slice::from_ref(&movie),
        ),
    ))
}

pub(super) fn copy_into(
    input: &Path,
    movie: &Movie,
    target: &Path,
    mov: bool,
    adjust: &dyn Fn(&mut OutTrack),
) -> Result<(Vec<OutTrack>, Vec<String>)> {
    let ftyp = if mov {
        mp4::ftyp_box(*b"qt  ", &[b"qt  "])
    } else {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"])
    };
    if movie.tracks.iter().any(|track| track.scattered.is_some()) {
        let spool = Temp::near(target);
        let (kept, dropped) = rewrapped(input, movie, mov, &spool)?;
        let outs: Vec<OutTrack> = kept
            .iter()
            .map(|track| {
                let mut out = OutTrack::from_track(track);
                for sample in &mut out.samples {
                    sample.offset = mp4::from_source(1, sample.offset);
                }
                adjust(&mut out);
                out
            })
            .collect();
        let mut copyable = movie.clone();
        for track in &mut copyable.tracks {
            track.copyable = true;
        }
        remux(&[input, &spool.0], target, &copyable, ftyp, &outs, &[])?;
        return Ok((outs, dropped));
    }
    let outs: Vec<OutTrack> = movie
        .tracks
        .iter()
        .filter(|track| track.is_video() || track.is_audio())
        .map(|track| {
            let mut out = OutTrack::from_track(track);
            adjust(&mut out);
            out
        })
        .collect();
    remux(&[input], target, movie, ftyp, &outs, &[])?;
    Ok((outs, Vec::new()))
}
