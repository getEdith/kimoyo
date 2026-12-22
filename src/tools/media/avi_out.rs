use std::fs::{self, File};
use std::io::{BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::common::{check_output_ext, invalid, same_file};
use super::decode::Source;
use super::dsp::{Chain, Channels, Mapping, Resample, Stage};
use super::encode::{Container, Depth, Spec, Writer};
use super::h264::{self, Clip, Frames, Parts, Picture};
use super::lossy::Codec;
use super::recode::rational;
use super::reencode::qp_of;
use super::soundtrack::Temp;
use crate::output;
use crate::spec::Args;

const MP3_KBPS: u32 = 192;
const MP3_RATES: [u32; 3] = [32_000, 44_100, 48_000];
const MP3_FRAME: u32 = 1152;
const AVI_MAX_BYTES: u64 = (1 << 31) - (1 << 24);
const KEYFRAME: u32 = 0x10;

struct Chunk {
    id: [u8; 4],
    time: f64,
    key: bool,
    source: usize,
    offset: u64,
    size: u32,
}

struct Sound {
    rate: u32,
    channels: u16,
    frames: Vec<(u64, u32)>,
}

fn annex_b(sample: &[u8], parameters: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut out = Vec::with_capacity(sample.len() + 64);
    if let Some((sps, pps)) = parameters {
        for unit in [sps, pps] {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(unit);
        }
    }
    let mut at = 0;
    while at + 4 <= sample.len() {
        let length =
            u32::from_be_bytes([sample[at], sample[at + 1], sample[at + 2], sample[at + 3]])
                as usize;
        let end = (at + 4 + length).min(sample.len());
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[at + 4..end]);
        at = end;
    }
    out
}

fn mp3_frame_length(header: [u8; 4]) -> Option<usize> {
    const BITRATES: [u32; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    if header[0] != 0xff || header[1] & 0xfe != 0xfa {
        return None;
    }
    let kbps = *BITRATES.get(usize::from(header[2] >> 4))?;
    let rate = *[44_100u32, 48_000, 32_000].get(usize::from((header[2] >> 2) & 0x03))?;
    if kbps == 0 {
        return None;
    }
    let padding = u32::from((header[2] >> 1) & 1);
    Some((144_000 * kbps / rate + padding) as usize)
}

fn mp3_frames(data: &[u8]) -> Vec<(u64, u32)> {
    let mut at = 0usize;
    if data.starts_with(b"ID3") && data.len() > 10 {
        let size = data[6..10]
            .iter()
            .fold(0usize, |total, byte| total << 7 | usize::from(byte & 0x7f));
        at = 10 + size;
    }
    let mut frames = Vec::new();
    while at + 4 <= data.len() {
        let header = [data[at], data[at + 1], data[at + 2], data[at + 3]];
        let Some(length) = mp3_frame_length(header) else {
            at += 1;
            continue;
        };
        if at + length > data.len() {
            break;
        }
        let frame = &data[at..at + length];
        let tagged = |marker: &[u8]| frame.windows(4).take(64).any(|window| window == marker);
        if frames.is_empty() && (tagged(b"Xing") || tagged(b"Info")) {
            at += length;
            continue;
        }
        frames.push((at as u64, length as u32));
        at += length;
    }
    frames
}

fn encode_sound(clip: &Clip, temp: &Path) -> Result<Option<Sound>> {
    if !clip
        .movie
        .tracks
        .iter()
        .any(|track| track.is_audio() && !track.samples.is_empty())
    {
        return Ok(None);
    }
    let mut source = Source::open(&clip.path)?;
    let channels = source.channels.clamp(1, 2);
    let rate = if MP3_RATES.contains(&source.rate) {
        source.rate
    } else if source.rate > 44_100 {
        48_000
    } else {
        44_100
    };
    let mut stages: Vec<Box<dyn Stage>> = Vec::new();
    if source.channels != channels {
        stages.push(Box::new(Channels::new(
            source.channels,
            channels,
            Mapping::Fit,
        )));
    }
    if source.rate != rate {
        stages.push(Box::new(Resample::new(
            channels,
            f64::from(rate) / f64::from(source.rate),
        )?));
    }
    let mut chain = Chain::new(stages);
    let spec = Spec {
        container: Container::Lossy(Codec::Mp3),
        depth: Depth::I16,
        kbps: Some(MP3_KBPS),
    };
    let mut writer = Writer::create(temp, spec, rate, channels)?;
    while let Some(block) = source.next_block()? {
        writer.write(chain.push(block)?)?;
    }
    writer.write(chain.finish()?)?;
    drop(writer.finish()?);
    let data = fs::read(temp).context("failed to read the encoded MP3 audio")?;
    Ok(Some(Sound {
        rate,
        channels: u16::try_from(channels).unwrap_or(2),
        frames: mp3_frames(&data),
    }))
}

fn fourcc(out: &mut Vec<u8>, id: [u8; 4]) {
    out.extend_from_slice(&id);
}

fn le32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn le16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn chunk(id: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 9);
    fourcc(&mut out, id);
    le32(&mut out, body.len() as u32);
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn list(kind: [u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut body = kind.to_vec();
    for part in parts {
        body.extend_from_slice(part);
    }
    chunk(*b"LIST", &body)
}

struct Layout {
    width: u32,
    height: u32,
    rate: (u32, u32),
    frames: u32,
    largest: u32,
    seconds: f64,
}

fn stream_header(
    (kind, handler): ([u8; 4], [u8; 4]),
    (scale, rate): (u32, u32),
    length: u32,
    buffer: u32,
    frame: (u32, u32),
) -> Vec<u8> {
    let mut body = Vec::with_capacity(56);
    fourcc(&mut body, kind);
    fourcc(&mut body, handler);
    le32(&mut body, 0);
    le16(&mut body, 0);
    le16(&mut body, 0);
    le32(&mut body, 0);
    le32(&mut body, scale);
    le32(&mut body, rate);
    le32(&mut body, 0);
    le32(&mut body, length);
    le32(&mut body, buffer);
    le32(&mut body, u32::MAX);
    le32(&mut body, 0);
    le16(&mut body, 0);
    le16(&mut body, 0);
    le16(&mut body, u16::try_from(frame.0).unwrap_or(u16::MAX));
    le16(&mut body, u16::try_from(frame.1).unwrap_or(u16::MAX));
    chunk(*b"strh", &body)
}

fn header(layout: &Layout, sound: Option<&Sound>) -> Vec<u8> {
    let (scale, rate) = layout.rate;
    let mut avih = Vec::with_capacity(56);
    le32(
        &mut avih,
        (f64::from(scale) * 1e6 / f64::from(rate)).round() as u32,
    );
    le32(&mut avih, 0);
    le32(&mut avih, 0);
    le32(&mut avih, 0x10 | 0x100);
    le32(&mut avih, layout.frames);
    le32(&mut avih, 0);
    le32(&mut avih, 1 + u32::from(sound.is_some()));
    le32(&mut avih, layout.largest);
    le32(&mut avih, layout.width);
    le32(&mut avih, layout.height);
    avih.extend_from_slice(&[0; 16]);
    let mut bitmap = Vec::with_capacity(40);
    le32(&mut bitmap, 40);
    le32(&mut bitmap, layout.width);
    le32(&mut bitmap, layout.height);
    le16(&mut bitmap, 1);
    le16(&mut bitmap, 24);
    fourcc(&mut bitmap, *b"H264");
    le32(&mut bitmap, layout.width * layout.height * 3);
    bitmap.extend_from_slice(&[0; 16]);
    let mut streams = vec![list(
        *b"strl",
        &[
            stream_header(
                (*b"vids", *b"H264"),
                (scale, rate),
                layout.frames,
                layout.largest,
                (layout.width, layout.height),
            ),
            chunk(*b"strf", &bitmap),
        ],
    )];
    if let Some(sound) = sound {
        let mut format = Vec::with_capacity(30);
        le16(&mut format, 0x55);
        le16(&mut format, sound.channels);
        le32(&mut format, sound.rate);
        le32(&mut format, MP3_KBPS * 125);
        le16(&mut format, MP3_FRAME as u16);
        le16(&mut format, 0);
        le16(&mut format, 12);
        le16(&mut format, 1);
        le32(&mut format, 2);
        le16(&mut format, MP3_FRAME as u16);
        le16(&mut format, 1);
        le16(&mut format, 1393);
        let largest = sound.frames.iter().map(|frame| frame.1).max().unwrap_or(0);
        streams.push(list(
            *b"strl",
            &[
                stream_header(
                    (*b"auds", [0; 4]),
                    (MP3_FRAME, sound.rate),
                    sound.frames.len() as u32,
                    largest,
                    (0, 0),
                ),
                chunk(*b"strf", &format),
            ],
        ));
    }
    let mut parts = vec![chunk(*b"avih", &avih)];
    parts.extend(streams);
    list(*b"hdrl", &parts)
}

fn write_avi(
    target: &Path,
    layout: &Layout,
    sound: Option<&Sound>,
    chunks: &[Chunk],
    sources: &[&Path],
    parameters: (&[u8], &[u8]),
) -> Result<u64> {
    let mut files: Vec<File> = sources
        .iter()
        .map(|path| File::open(path).with_context(|| format!("failed to open {}", path.display())))
        .collect::<Result<_>>()?;
    let mut out = BufWriter::new(
        File::create(target).with_context(|| format!("failed to create {}", target.display()))?,
    );
    let head = header(layout, sound);
    out.write_all(b"RIFF\0\0\0\0AVI ")?;
    out.write_all(&head)?;
    out.write_all(b"LIST\0\0\0\0movi")?;
    let movi_start = 12 + head.len() as u64 + 8;
    let mut position = 4u64;
    let mut index = Vec::with_capacity(chunks.len() * 16);
    let mut buffer = Vec::new();
    for item in chunks {
        buffer.resize(item.size as usize, 0);
        let file = &mut files[item.source];
        file.seek(SeekFrom::Start(item.offset))?;
        file.read_exact(&mut buffer)?;
        let payload = if &item.id == b"00dc" {
            annex_b(&buffer, item.key.then_some(parameters))
        } else {
            std::mem::take(&mut buffer)
        };
        let length = payload.len() as u32;
        out.write_all(&item.id)?;
        out.write_all(&length.to_le_bytes())?;
        out.write_all(&payload)?;
        if length % 2 == 1 {
            out.write_all(&[0])?;
        }
        index.extend_from_slice(&item.id);
        index.extend_from_slice(&(if item.key { KEYFRAME } else { 0 }).to_le_bytes());
        index.extend_from_slice(&(position as u32).to_le_bytes());
        index.extend_from_slice(&length.to_le_bytes());
        position += 8 + u64::from(length) + u64::from(length % 2);
        if movi_start + position > AVI_MAX_BYTES {
            drop(out);
            drop(fs::remove_file(target));
            return Err(super::common::unsupported(
                "the AVI would pass 2 GB, which needs the OpenDML extension Kimoyo does not write; convert to MP4 or MKV instead",
            ));
        }
    }
    out.write_all(b"idx1")?;
    out.write_all(&(index.len() as u32).to_le_bytes())?;
    out.write_all(&index)?;
    out.flush()?;
    let mut file = out
        .into_inner()
        .map_err(std::io::IntoInnerError::into_error)?;
    let total = file.stream_position()?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&((total - 8) as u32).to_le_bytes())?;
    file.seek(SeekFrom::Start(12 + head.len() as u64 + 4))?;
    file.write_all(&(position as u32).to_le_bytes())?;
    Ok(total)
}

pub(super) fn convert(args: &Args, clip: &Clip) -> Result<(PathBuf, Value)> {
    let input = clip.path.clone();
    check_output_ext(args, &["avi"])?;
    if args
        .opt_str("codec")
        .is_some_and(|codec| !["auto", "h264"].contains(&codec))
    {
        return Err(invalid(
            "AVI output holds H.264 video; set `codec` to h264 or auto",
        ));
    }
    let target = output::target(args, Some(&input), "video", "converted", "avi");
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
    let (width, height) = h264::encoded_size(clip.width, clip.height);
    let speed = args.str("speed")?;
    let fps = clip.fps();
    let jobs = clip.range_jobs(&clip.order, h264::workers_cap(), true)?;
    let workers = clip.workers(jobs.len(), (width, height));
    let files = Parts::new(&target, jobs.len());
    let color = clip.color;
    let shape = move |picture: Picture| -> Result<Picture> { Ok(picture.limited(color)) };
    let settings = h264::Settings {
        width,
        height,
        qp: qp_of(args.str("quality")?),
        bitrate: 0,
        preset: h264::preset(speed),
        fps,
        hardware: h264::hardware(speed, width, height),
        codec: super::out_codec::Codec::H264,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        h264::encode_segment(frames, &settings, files.path(index)?, &shape)
    })?;
    let first = segments
        .iter()
        .find(|segment| !segment.samples.is_empty())
        .ok_or_else(|| invalid("no frames were encoded"))?;
    let parameters = (first.sps.clone(), first.pps.clone());
    let (num, den) = rational(fps.max(1.0));
    let frame_seconds = den as f64 / num as f64;
    let mut chunks = Vec::new();
    let mut largest = 0u32;
    let mut count = 0u32;
    for (part, segment) in segments.iter().enumerate() {
        let mut offset = 0u64;
        for &(size, key, _) in &segment.samples {
            chunks.push(Chunk {
                id: *b"00dc",
                time: f64::from(count) * frame_seconds,
                key,
                source: 1 + part,
                offset,
                size,
            });
            offset += u64::from(size);
            largest = largest.max(size + 64);
            count += 1;
        }
    }
    let keep = args.str("audio")? == "keep";
    let temp = Temp(target.with_extension("kimoyo-sound.mp3"));
    let sound = if keep {
        encode_sound(clip, &temp.0)?
    } else {
        None
    };
    if let Some(sound) = &sound {
        let step = f64::from(MP3_FRAME) / f64::from(sound.rate);
        for (number, &(offset, size)) in sound.frames.iter().enumerate() {
            chunks.push(Chunk {
                id: *b"01wb",
                time: number as f64 * step,
                key: true,
                source: 0,
                offset,
                size,
            });
        }
    }
    chunks.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.id.cmp(&b.id)));
    let layout = Layout {
        width: width as u32,
        height: height as u32,
        rate: (
            u32::try_from(den).unwrap_or(1),
            u32::try_from(num).unwrap_or(30),
        ),
        frames: count,
        largest,
        seconds: f64::from(count) * frame_seconds,
    };
    let mut sources: Vec<&Path> = vec![temp.0.as_path()];
    sources.extend(segments.iter().map(|segment| segment.part.as_path()));
    if sound.is_none() {
        sources[0] = input.as_path();
    }
    let bytes = write_avi(
        &target,
        &layout,
        sound.as_ref(),
        &chunks,
        &sources,
        (&parameters.0, &parameters.1),
    )
    .inspect_err(|_| drop(fs::remove_file(&target)))?;
    drop(files);
    let has_audio = clip.movie.tracks.iter().any(super::mp4::Track::is_audio);
    Ok((
        target,
        json!({
            "width": width,
            "height": height,
            "frames": count,
            "duration": (layout.seconds * 1000.0).round() / 1000.0,
            "fps": (fps * 1000.0).round() / 1000.0,
            "video_codec": "H.264 High",
            "container": "avi",
            "audio": match (&sound, has_audio) {
                (Some(_), _) => "encoded (MP3)",
                (None, true) => "removed",
                (None, false) => "none",
            },
            "source": format!("{}x{} {}", clip.width, clip.height, clip.profile()),
            "input_bytes": fs::metadata(&input).map_or(0, |meta| meta.len()),
            "output_bytes": bytes,
            "re_encoded": true,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::{annex_b, mp3_frame_length};

    #[test]
    fn length_prefixed_units_become_start_codes_with_parameters_on_keyframes() {
        let sample = [0, 0, 0, 2, 0x65, 0xaa, 0, 0, 0, 1, 0x06];
        assert_eq!(
            annex_b(&sample, Some((&[0x67, 1], &[0x68, 2]))),
            [
                0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 0, 1, 0x65, 0xaa, 0, 0, 0, 1, 0x06
            ]
        );
        assert_eq!(annex_b(&sample[..6], None), [0, 0, 0, 1, 0x65, 0xaa]);
    }

    #[test]
    fn mp3_frames_are_sized_from_their_headers() {
        assert_eq!(mp3_frame_length([0xff, 0xfb, 0xb0, 0x00]), Some(626));
        assert_eq!(mp3_frame_length([0xff, 0xfb, 0xb2, 0x00]), Some(627));
        assert_eq!(mp3_frame_length([0xff, 0xfb, 0xb4, 0x00]), Some(576));
        assert_eq!(mp3_frame_length([0x00, 0xfb, 0xb0, 0x00]), None);
    }
}

#[cfg(test)]
#[path = "avi_out_tests.rs"]
mod round_trip;
