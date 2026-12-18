use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::mp4;
use super::picture_format::{Chroma, PictureFormat};
use super::video::rational_frame_rate;
use crate::output::Output;
use crate::spec::validate;

fn ok(name: &str, args: Value) -> Output {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map).unwrap()).unwrap()
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn inspect(path: &Path) -> Value {
    ok(
        "video-inspector",
        json!({ "input": path.display().to_string() }),
    )
    .data
}

fn stereo_wav(path: &Path, seconds: f64) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let frames = (48_000.0 * seconds) as usize;
    for index in 0..frames {
        let value = ((index as f64 * 0.05).sin() * 1_000_000.0) as i32;
        writer.write_sample(value).unwrap();
        writer.write_sample(-value).unwrap();
    }
    writer.finalize().unwrap();
}

fn close(value: &Value, expected: f64, tolerance: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|actual| (actual - expected).abs() <= tolerance)
}

#[test]
fn video_inspector_reads_audio_only_files_from_their_headers() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("stereo.wav");
    stereo_wav(&wav, 1.5);
    let data = inspect(&wav);
    assert_eq!(data["container"], "WAV");
    assert!(close(&data["duration"], 1.5, 0.001), "{data}");
    assert!(data["bitrate_kbps"].as_f64().unwrap() > 2000.0, "{data}");
    assert_eq!(data["created"], Value::Null);
    let track = &data["tracks"][0];
    assert_eq!(data["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(track["type"], "audio");
    assert_eq!(track["codec"], "pcm_s24le");
    assert_eq!(data["audio_codec"], track["codec_name"]);
    assert_eq!(track["channels"], 2);
    assert_eq!(track["sample_rate"], 48_000);
    assert_eq!(track["bit_depth"], 24);
    assert!(close(&track["duration"], 1.5, 0.001), "{track}");
    for (name, codec, rate, channels, bit_depth, seconds) in [
        ("tiny-tta.tta", "tta", 44_100, 1, json!(16), 0.5),
        ("tiny-ape.ape", "ape", 44_100, 1, json!(16), 1.0),
        ("tiny-aac.m4a", "aac", 48_000, 1, Value::Null, 0.0),
        ("tiny-dts.dts", "", 48_000, 1, Value::Null, 0.0),
    ] {
        let data = inspect(&fixture(name));
        let track = &data["tracks"][0];
        assert_eq!(track["type"], "audio", "{name}: {data}");
        if !codec.is_empty() {
            assert_eq!(track["codec"], codec, "{name}");
        }
        assert_eq!(track["sample_rate"], rate, "{name}");
        assert_eq!(track["channels"], channels, "{name}");
        assert_eq!(track["bit_depth"], bit_depth, "{name}");
        assert!(data["audio_codec"].is_string(), "{name}");
        let duration = data["duration"].as_f64().unwrap();
        if seconds > 0.0 {
            assert!((duration - seconds).abs() < 0.02, "{name}: {duration}");
        } else {
            assert!(duration > 0.05, "{name}: {duration}");
        }
    }
}

#[test]
fn video_inspector_reports_pixel_format_and_colour() {
    for (name, pixel_format, depth, chroma, range, matrix) in [
        (
            "tiny-hevc.mp4",
            "yuv420p",
            8,
            "4:2:0",
            json!("tv"),
            Value::Null,
        ),
        (
            "tiny-hevc-422.mov",
            "yuv422p10le",
            10,
            "4:2:2",
            json!("tv"),
            Value::Null,
        ),
        (
            "tiny-hevc-ref.mkv",
            "gbrp",
            8,
            "4:4:4",
            json!("pc"),
            json!("gbr"),
        ),
        (
            "tiny-hevc.ts",
            "gbrp",
            8,
            "4:4:4",
            json!("pc"),
            json!("gbr"),
        ),
        (
            "odd-h264-444.mp4",
            "yuv444p",
            8,
            "4:4:4",
            Value::Null,
            Value::Null,
        ),
        (
            "tiny-h264.m2ts",
            "yuv444p",
            8,
            "4:4:4",
            Value::Null,
            Value::Null,
        ),
        (
            "tiny-av1.mp4",
            "yuv420p",
            8,
            "4:2:0",
            json!("tv"),
            Value::Null,
        ),
        (
            "tiny-vp9.webm",
            "yuv420p",
            8,
            "4:2:0",
            json!("tv"),
            Value::Null,
        ),
        (
            "tiny-prores.mov",
            "yuv422p10le",
            10,
            "4:2:2",
            Value::Null,
            Value::Null,
        ),
        (
            "tiny-mpeg2.ts",
            "yuv420p",
            8,
            "4:2:0",
            json!("tv"),
            Value::Null,
        ),
    ] {
        let data = inspect(&fixture(name));
        let video = &data["tracks"][0];
        assert_eq!(video["type"], "video", "{name}");
        assert_eq!(video["pixel_format"], pixel_format, "{name}: {video}");
        assert_eq!(video["bit_depth"], depth, "{name}");
        assert_eq!(video["chroma_subsampling"], chroma, "{name}");
        assert_eq!(video["color_range"], range, "{name}");
        assert_eq!(video["color_matrix"], matrix, "{name}");
        assert_eq!(video["color_primaries"], Value::Null, "{name}");
        assert_eq!(video["color_transfer"], Value::Null, "{name}");
        assert_eq!(video["hdr"], Value::Null, "{name}");
    }
}

fn with_colr(track: &mut mp4::Track, colr: &[u8]) {
    let stsd = track
        .node
        .find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .unwrap();
    let size = u32::from_be_bytes(stsd.payload[8..12].try_into().unwrap()) as usize;
    let mut boxed = ((colr.len() + 8) as u32).to_be_bytes().to_vec();
    boxed.extend_from_slice(b"colr");
    boxed.extend_from_slice(colr);
    let end = 8 + size;
    stsd.payload.splice(end..end, boxed.iter().copied());
    let grown = (size + boxed.len()) as u32;
    stsd.payload[8..12].copy_from_slice(&grown.to_be_bytes());
}

#[test]
fn colr_box_overrides_the_codec_colour_and_flags_hdr() {
    let path = fixture("tiny-hevc.mp4");
    let mut movie = mp4::read(&path).unwrap();
    let track = movie
        .tracks
        .iter_mut()
        .find(|track| track.is_video())
        .unwrap();
    with_colr(track, &[b'n', b'c', b'l', b'x', 0, 9, 0, 16, 0, 9, 0x80]);
    let format = PictureFormat::of_track(&path, track);
    assert_eq!(format.pixel_format().as_deref(), Some("yuv420p"));
    let fields: Map<String, Value> = format
        .fields()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    assert_eq!(fields["color_primaries"], "bt2020");
    assert_eq!(fields["color_transfer"], "smpte2084");
    assert_eq!(fields["color_matrix"], "bt2020nc");
    assert_eq!(fields["color_range"], "pc");
    assert_eq!(fields["hdr"], "pq");
    let quicktime = PictureFormat::from_colr(&[b'n', b'c', b'l', b'c', 0, 1, 0, 1, 0, 1]);
    assert_eq!(quicktime.primaries, Some(1));
    assert_eq!(quicktime.full_range, None);
    let unspecified = PictureFormat::from_colr(&[b'n', b'c', b'l', b'x', 0, 2, 0, 2, 0, 2, 0]);
    assert_eq!(unspecified.primaries, None);
    assert_eq!(unspecified.full_range, Some(false));
}

#[test]
fn matroska_colour_element_is_read() {
    let element = |id: u16, value: u8| {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0x81, value]);
        bytes
    };
    let body: Vec<u8> = [
        element(0x55B1, 9),
        element(0x55B2, 10),
        element(0x55B3, 1),
        element(0x55B4, 1),
        element(0x55B9, 1),
        element(0x55BA, 18),
        element(0x55BB, 9),
    ]
    .concat();
    let format = super::mkv::matroska_colour(&body);
    assert_eq!(format.bit_depth, Some(10));
    assert_eq!(format.chroma, Some(Chroma::Yuv420));
    assert_eq!(format.full_range, Some(false));
    assert_eq!(format.pixel_format().as_deref(), Some("yuv420p10le"));
    assert_eq!(format.hdr(), Some("hlg"));
    let fields: Map<String, Value> = format
        .fields()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    assert_eq!(fields["color_primaries"], "bt2020");
    assert_eq!(fields["color_transfer"], "arib-std-b67");
    assert_eq!(fields["color_matrix"], "bt2020nc");
    assert_eq!(fields["color_range"], "tv");
}

#[test]
fn frame_rates_are_reported_as_fractions() {
    assert_eq!(
        rational_frame_rate(30_000, &[1001; 12]),
        Some((30_000, 1001))
    );
    assert_eq!(
        rational_frame_rate(90_000, &[3003; 12]),
        Some((30_000, 1001))
    );
    assert_eq!(rational_frame_rate(600, &[24; 12]), Some((25, 1)));
    let milliseconds: Vec<u32> = (1..=300u32)
        .map(|index| (index * 1001).div_ceil(30) - ((index - 1) * 1001).div_ceil(30))
        .collect();
    assert_eq!(
        rational_frame_rate(1000, &milliseconds),
        Some((30_000, 1001))
    );
    assert_eq!(rational_frame_rate(1000, &[]), None);
    for (name, rate) in [
        ("odd-h264-444.mp4", (25, 1)),
        ("tiny-hevc-ref.mkv", (25, 1)),
        ("tiny-h264.mp4", (10, 1)),
    ] {
        let data = inspect(&fixture(name));
        let video = &data["tracks"][0];
        assert_eq!(
            (
                video["frame_rate_num"].clone(),
                video["frame_rate_den"].clone()
            ),
            (json!(rate.0), json!(rate.1)),
            "{name}: {video}"
        );
    }
}

#[test]
fn audio_inspector_probe_skips_the_measurement() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("stereo.wav");
    stereo_wav(&wav, 1.5);
    for path in [wav, fixture("tiny-tta.tta"), fixture("tiny-aac.m4a")] {
        let input = path.display().to_string();
        let measured = ok("audio-inspector", json!({ "input": input })).data;
        let probed = ok(
            "audio-inspector",
            json!({ "input": input, "measure": false }),
        )
        .data;
        for key in [
            "container",
            "codec",
            "sample_rate",
            "channels",
            "bits_per_sample",
        ] {
            assert_eq!(probed[key], measured[key], "{input}: {key}");
        }
        assert!(
            close(
                &probed["duration"],
                measured["duration"].as_f64().unwrap(),
                0.03
            ),
            "{input}: {probed} vs {measured}"
        );
        for key in [
            "peak_dbfs",
            "rms_dbfs",
            "loudness_lufs",
            "true_peak_dbtp",
            "channel_peaks_dbfs",
        ] {
            assert!(probed.get(key).is_none(), "{input}: {key}");
            assert!(measured.get(key).is_some(), "{input}: {key}");
        }
    }
}

#[test]
fn audio_probes_report_the_playable_frames() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("stereo.wav");
    stereo_wav(&wav, 1.5);
    let mut cases = Vec::new();
    for (format, name) in [
        ("opus", "stereo.opus"),
        ("ogg", "stereo.ogg"),
        ("aac", "stereo.m4a"),
    ] {
        let target = dir.path().join(name);
        ok(
            "audio-converter",
            json!({
                "input": wav.display().to_string(),
                "format": format,
                "rate": 48_000,
                "output": target.display().to_string(),
            }),
        );
        cases.push((target, 72_000));
    }
    let webm = dir.path().join("tone.webm");
    std::fs::write(&webm, super::codec_tests::webm_opus(48_000, 1.25, true).0).unwrap();
    cases.push((webm, 60_000));
    for (path, frames) in cases {
        let input = path.display().to_string();
        let probed = ok(
            "audio-inspector",
            json!({ "input": input, "measure": false }),
        )
        .data;
        let measured = ok("audio-inspector", json!({ "input": input })).data;
        let seconds = json!(f64::from(frames) / 48_000.0);
        assert_eq!(probed["frames"], json!(frames), "{input}: {probed}");
        assert_eq!(measured["frames"], json!(frames), "{input}: {measured}");
        assert_eq!(probed["duration"], seconds, "{input}: {probed}");
        let inspected = inspect(&path);
        assert_eq!(inspected["duration"], seconds, "{input}: {inspected}");
        assert_eq!(inspected["tracks"][0]["duration"], seconds, "{input}");
    }
}
