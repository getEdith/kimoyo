use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::av1_encoder;
use super::common::{check_output_ext, invalid, same_file};
use super::decode::Source;
use super::encode::{Container, Depth, Spec, Writer};
use super::h264::{self, Clip, Frames, Parts, Picture};
use super::lossy::Codec;
use super::mkv_writer::{self, Block, Kind, Payload, TrackSpec};
use super::mp4::{self, Track};
use super::out_codec::{tone_mapped, with_warning};
use super::reencode::qp_of;
use super::soundtrack::Temp;
use crate::output;
use crate::spec::Args;

const NS: f64 = 1_000_000_000.0;
const OPUS_PRE_ROLL_NS: u64 = 80_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VideoCodec {
    H264,
    Av1,
}

pub(super) fn video_codec(args: &Args, format: &str) -> Result<&'static str> {
    let requested = args.opt_str("codec").unwrap_or("auto");
    match (format, requested) {
        ("webm", "auto" | "av1") | ("mkv", "av1") => Ok("av1"),
        ("webm", _) => Err(invalid(
            "WebM holds AV1 video; set `codec` to av1 or auto, or write a .mkv or .mp4 file for H.264",
        )),
        (_, "av1") => Err(invalid(
            "AV1 video is written to .webm or .mkv files; pick one of those as the output",
        )),
        ("mkv", "hevc" | "prores") => Err(invalid(
            "HEVC is written to .mp4 or .mov files and ProRes to .mov files; pick one of those as the output",
        )),
        _ => Ok("h264"),
    }
}

struct AudioPlan {
    spec: TrackSpec,
    blocks: Vec<Block>,
    end_ns: u64,
    note: &'static str,
}

fn first_audio(clip: &Clip) -> Option<&Track> {
    clip.movie
        .tracks
        .iter()
        .find(|track| track.is_audio() && !track.samples.is_empty())
}

fn file_blocks(track: &Track, source: usize, number: usize) -> (Vec<Block>, u64) {
    let scale = f64::from(track.timescale.max(1));
    let mut ticks = 0u64;
    let blocks = track
        .samples
        .iter()
        .map(|sample| {
            let time_ns = (ticks as f64 * NS / scale).round() as u64;
            ticks += u64::from(sample.duration);
            Block {
                track: number,
                time_ns,
                key: true,
                payload: Payload::File {
                    source,
                    offset: sample.offset,
                    size: sample.size,
                },
            }
        })
        .collect();
    (blocks, (ticks as f64 * NS / scale).round() as u64)
}

fn opus_head(dops: &[u8]) -> Option<Vec<u8>> {
    if dops.len() < 11 {
        return None;
    }
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(dops[1]);
    head.extend_from_slice(&u16::from_be_bytes([dops[2], dops[3]]).to_le_bytes());
    head.extend_from_slice(&u32::from_be_bytes([dops[4], dops[5], dops[6], dops[7]]).to_le_bytes());
    head.extend_from_slice(&i16::from_be_bytes([dops[8], dops[9]]).to_le_bytes());
    head.extend_from_slice(&dops[10..]);
    Some(head)
}

fn pre_skip_ns(head: &[u8]) -> u64 {
    head.get(10..12).map_or(0, |bytes| {
        u64::from(u16::from_le_bytes([bytes[0], bytes[1]])) * 1_000_000_000 / 48_000
    })
}

fn copied_audio(track: &Track, webm: bool, number: usize) -> Option<AudioPlan> {
    let entry = mp4::sound_entry(track)?;
    let channels = usize::from(entry.channels.max(1));
    let rate = entry.rate;
    let (codec_id, private, delay, pre_roll) = match &track.codec {
        b"Opus" => {
            let dops = entry.children.iter().find(|node| &node.kind == b"dOps")?;
            let head = opus_head(&dops.payload)?;
            let delay = pre_skip_ns(&head);
            ("A_OPUS", head, delay, OPUS_PRE_ROLL_NS)
        }
        b"mp4a" if !webm => ("A_AAC", entry.decoder_config()?, 0, 0),
        b".mp3" if !webm => ("A_MPEG/L3", Vec::new(), 0, 0),
        _ => return None,
    };
    let (blocks, end_ns) = file_blocks(track, 0, number);
    Some(AudioPlan {
        spec: TrackSpec {
            kind: Kind::Audio {
                rate: if codec_id == "A_OPUS" { 48_000 } else { rate },
                channels,
            },
            codec_id,
            private,
            default_duration_ns: None,
            codec_delay_ns: delay,
            seek_pre_roll_ns: pre_roll,
        },
        blocks,
        end_ns,
        note: "copied",
    })
}

fn ogg_packets(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut packets = Vec::new();
    let mut current = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let page = data
            .get(at..at + 27)
            .filter(|head| head.starts_with(b"OggS"))
            .ok_or_else(|| anyhow::anyhow!("internal error: the encoded Opus stream is damaged"))?;
        let count = usize::from(page[26]);
        let lacing = data.get(at + 27..at + 27 + count).ok_or_else(|| {
            anyhow::anyhow!("internal error: the encoded Opus stream is truncated")
        })?;
        let mut cursor = at + 27 + count;
        for &value in lacing {
            let end = cursor + usize::from(value);
            current.extend_from_slice(data.get(cursor..end).ok_or_else(|| {
                anyhow::anyhow!("internal error: the encoded Opus stream is truncated")
            })?);
            cursor = end;
            if value < 255 {
                packets.push(std::mem::take(&mut current));
            }
        }
        at = cursor;
    }
    Ok(packets)
}

pub(super) fn opus_samples(packet: &[u8]) -> u64 {
    let Some(&toc) = packet.first() else {
        return 0;
    };
    let config = usize::from(toc >> 3);
    let frame: u64 = match config {
        0..=11 => [480, 960, 1920, 2880][config % 4],
        12..=15 => [480, 960][config % 2],
        _ => [120, 240, 480, 960][config % 4],
    };
    let count = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => packet.get(1).map_or(0, |byte| u64::from(byte & 0x3f)),
    };
    frame * count
}

fn encoded_audio(
    clip: &Clip,
    webm: bool,
    temp: &Temp,
    source: usize,
    number: usize,
) -> Result<AudioPlan> {
    let mut decoded = Source::open(&clip.path)?;
    let codec = if webm { Codec::Opus } else { Codec::M4a };
    let spec = Spec {
        container: Container::Lossy(codec),
        depth: Depth::I16,
        kbps: None,
    };
    let channels = decoded.channels;
    let mut writer = Writer::create(&temp.0, spec, decoded.rate, channels)?;
    while let Some(block) = decoded.next_block()? {
        writer.write(block)?;
    }
    drop(writer.finish()?);
    if !webm {
        let movie = mp4::read(&temp.0)?;
        let track = movie
            .tracks
            .iter()
            .find(|track| track.is_audio())
            .context("the encoded audio has no track")?;
        let entry = mp4::sound_entry(track).context("the encoded audio has no sample entry")?;
        let (blocks, end_ns) = file_blocks(track, source, number);
        return Ok(AudioPlan {
            spec: TrackSpec {
                kind: Kind::Audio {
                    rate: entry.rate,
                    channels,
                },
                codec_id: "A_AAC",
                private: entry
                    .decoder_config()
                    .context("the encoded AAC audio has no decoder configuration")?,
                default_duration_ns: None,
                codec_delay_ns: 0,
                seek_pre_roll_ns: 0,
            },
            blocks,
            end_ns,
            note: "encoded (AAC)",
        });
    }
    let data = fs::read(&temp.0).context("failed to read the encoded Opus audio")?;
    let mut packets = ogg_packets(&data)?.into_iter();
    let head = packets
        .next()
        .filter(|head| head.starts_with(b"OpusHead"))
        .context("the encoded Opus audio has no header")?;
    let mut samples = 0u64;
    let blocks: Vec<Block> = packets
        .skip(1)
        .map(|packet| {
            let time_ns = samples * 1_000_000_000 / 48_000;
            samples += opus_samples(&packet);
            Block {
                track: number,
                time_ns,
                key: true,
                payload: Payload::Bytes(packet),
            }
        })
        .collect();
    let delay = pre_skip_ns(&head);
    Ok(AudioPlan {
        spec: TrackSpec {
            kind: Kind::Audio {
                rate: 48_000,
                channels,
            },
            codec_id: "A_OPUS",
            private: head,
            default_duration_ns: None,
            codec_delay_ns: delay,
            seek_pre_roll_ns: OPUS_PRE_ROLL_NS,
        },
        blocks,
        end_ns: (samples * 1_000_000_000 / 48_000).saturating_sub(delay),
        note: "encoded (Opus)",
    })
}

struct Encoded {
    part: PathBuf,
    samples: Vec<(u32, bool, usize)>,
    config: Vec<u8>,
}

pub(super) fn convert(args: &Args, clip: &Clip, format: &str) -> Result<(PathBuf, Value)> {
    let input = clip.path.clone();
    check_output_ext(args, &["webm", "mkv"])?;
    let webm = format == "webm";
    let codec = if video_codec(args, format)? == "av1" {
        VideoCodec::Av1
    } else {
        VideoCodec::H264
    };
    let target = output::target(args, Some(&input), "video", "converted", format);
    if same_file(&input, &target) || target == input {
        return Err(invalid("`output` must not be the input file"));
    }
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let warning = tone_mapped(
        clip,
        match codec {
            VideoCodec::H264 => "H.264",
            VideoCodec::Av1 => "AV1",
        },
    );
    let clip = &clip.encoded_at(8);
    let (width, height) = h264::encoded_size(clip.width, clip.height);
    let quality = args.str("quality")?;
    let speed = args.str("speed")?;
    let fps = clip.fps();
    let parts = h264::segment_count(clip.order.len(), fps);
    let jobs = clip.range_jobs(&clip.order, parts, true)?;
    let workers = clip.workers(jobs.len(), (width, height));
    let files = Parts::new(&target, jobs.len());
    let color = clip.color;
    let shape = move |picture: Picture| -> Result<Picture> { Ok(picture.limited(color)) };
    let h264_settings = h264::Settings {
        width,
        height,
        qp: qp_of(quality),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset(speed),
        fps,
        hardware: h264::hardware(speed, width, height),
        codec: super::out_codec::Codec::H264,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let av1_settings = av1_encoder::Settings {
        width,
        height,
        quantizer: av1_encoder::quantizer(quality),
        speed: av1_encoder::speed(speed),
        fps,
        signal: clip.signal,
        tiles: av1_encoder::tiles(width, height),
        threads: (crate::cpu::threads() / workers).max(1),
    };
    let segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        let part = files.path(index)?;
        Ok(match codec {
            VideoCodec::H264 => {
                let segment = h264::encode_segment(frames, &h264_settings, part, &shape)?;
                let config = if segment.samples.is_empty() {
                    Vec::new()
                } else {
                    h264::tagged_record(&segment.sps, &segment.pps, h264_settings.signal)?
                };
                Encoded {
                    part: segment.part,
                    samples: segment.samples,
                    config,
                }
            }
            VideoCodec::Av1 => {
                let segment = av1_encoder::encode_pictures(
                    &mut || frames.next(),
                    &av1_settings,
                    part,
                    &shape,
                )?;
                Encoded {
                    part: segment.part,
                    samples: segment.samples,
                    config: segment.config,
                }
            }
        })
    })?;
    let first = segments
        .iter()
        .find(|segment| !segment.samples.is_empty())
        .ok_or_else(|| invalid("no frames were encoded"))?;
    let config = first.config.clone();
    let audio_temp = Temp::near(&target);
    let base_source = 2;
    let base = segments
        .iter()
        .filter_map(|segment| segment.samples.first())
        .map(|sample| clip.pts[sample.2])
        .fold(f64::INFINITY, f64::min)
        .max(0.0);
    let base = if base.is_finite() { base } else { 0.0 };
    let mut blocks = Vec::new();
    let mut video_end = 0.0f64;
    let mut video_bytes = 0u64;
    for (part, segment) in segments.iter().enumerate() {
        let mut offset = 0u64;
        for &(size, key, index) in &segment.samples {
            let time = (clip.pts[index] - base).max(0.0);
            video_end = video_end.max(time + clip.sample_seconds(index));
            blocks.push(Block {
                track: 1,
                time_ns: (time * NS).round() as u64,
                key,
                payload: Payload::File {
                    source: base_source + part,
                    offset,
                    size,
                },
            });
            offset += u64::from(size);
            video_bytes += u64::from(size);
        }
    }
    let frames = blocks.len();
    let colour = av1_encoder::colour_triple(clip.signal);
    let mut specs = vec![TrackSpec {
        kind: Kind::Video {
            width,
            height,
            colour,
            hdr: clip.hdr_metadata,
        },
        codec_id: match codec {
            VideoCodec::H264 => "V_MPEG4/ISO/AVC",
            VideoCodec::Av1 => "V_AV1",
        },
        private: config,
        default_duration_ns: (fps > 0.0).then(|| (NS / fps).round() as u64),
        codec_delay_ns: 0,
        seek_pre_roll_ns: 0,
    }];
    let keep = args.str("audio")? == "keep";
    let has_audio = first_audio(clip).is_some();
    let mut audio_note = if has_audio { "removed" } else { "none" };
    let mut end_ns = (video_end * NS).round() as u64;
    if keep && has_audio {
        let plan = match first_audio(clip).and_then(|track| copied_audio(track, webm, 2)) {
            Some(plan) => plan,
            None => encoded_audio(clip, webm, &audio_temp, 1, 2)?,
        };
        audio_note = plan.note;
        end_ns = end_ns.max(plan.end_ns);
        specs.push(plan.spec);
        blocks.extend(plan.blocks);
    }
    let duration_ms = end_ns as f64 / 1_000_000.0;
    let audio_source = if audio_temp.0.exists() {
        audio_temp.0.as_path()
    } else {
        input.as_path()
    };
    let mut sources: Vec<&Path> = vec![input.as_path(), audio_source];
    sources.extend(segments.iter().map(|segment| segment.part.as_path()));
    let written = mkv_writer::write(
        &target,
        if webm { "webm" } else { "matroska" },
        &specs,
        &blocks,
        &sources,
        duration_ms,
    )
    .inspect_err(|_| drop(fs::remove_file(&target)))?;
    drop(files);
    let duration = duration_ms / 1000.0;
    let kbps = if video_end > 0.0 {
        (video_bytes as f64 * 8.0 / video_end / 1000.0).round()
    } else {
        0.0
    };
    let input_bytes = fs::metadata(&input).map_or(0, |meta| meta.len());
    Ok((
        target,
        with_warning(
            json!({
                "width": width,
                "height": height,
                "frames": frames,
                "duration": (duration * 1000.0).round() / 1000.0,
                "fps": (fps * 1000.0).round() / 1000.0,
                "video_codec": match codec {
                    VideoCodec::H264 => "H.264 High",
                    VideoCodec::Av1 => "AV1 Main",
                },
                "video_kbps": kbps,
                "container": format,
                "audio": audio_note,
                "source": format!("{}x{} {}", clip.width, clip.height, clip.profile()),
                "input_bytes": input_bytes,
                "output_bytes": written.bytes,
                "re_encoded": true,
            }),
            warning,
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opus_durations_follow_the_toc() {
        assert_eq!(opus_samples(&[0xFC]), 960);
        assert_eq!(opus_samples(&[0x78]), 960);
        assert_eq!(opus_samples(&[0xFD]), 1920);
        assert_eq!(opus_samples(&[0x0B, 0x03]), 960 * 3);
    }

    #[test]
    fn dops_becomes_an_opus_head() {
        let dops = [0, 2, 0x01, 0x38, 0, 0, 0xBB, 0x80, 0, 0, 0];
        let head = opus_head(&dops).unwrap();
        assert_eq!(&head[..8], b"OpusHead");
        assert_eq!(head[9], 2);
        assert_eq!(pre_skip_ns(&head), 312 * 1_000_000_000 / 48_000);
        assert_eq!(head.len(), 19);
    }
}
