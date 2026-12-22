use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::mp4;
use super::picture_format::{Chroma, ContentLight, HdrMetadata, MasteringDisplay, PictureFormat};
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
    with_entry_box(track, *b"colr", colr);
}

fn with_entry_box(track: &mut mp4::Track, kind: [u8; 4], payload: &[u8]) {
    let stsd = track
        .node
        .find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .unwrap();
    let size = u32::from_be_bytes(stsd.payload[8..12].try_into().unwrap()) as usize;
    let mut boxed = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    boxed.extend_from_slice(&kind);
    boxed.extend_from_slice(payload);
    let end = 8 + size;
    stsd.payload.splice(end..end, boxed.iter().copied());
    let grown = (size + boxed.len()) as u32;
    stsd.payload[8..12].copy_from_slice(&grown.to_be_bytes());
}

#[test]
fn colr_box_overrides_the_codec_colour_but_not_its_range_and_flags_hdr() {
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
    assert_eq!(fields["color_range"], "tv");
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

const BT2020_MASTERING: MasteringDisplay = MasteringDisplay {
    primaries: [[8500, 39850], [6550, 2300], [35400, 14600]],
    white_point: [15635, 16450],
    max_luminance: 10_000_000,
    min_luminance: 1,
};

const LIGHT: ContentLight = ContentLight {
    max_cll: 1000,
    max_fall: 400,
};

fn st2086_bytes() -> Vec<u8> {
    [8500u16, 39850, 6550, 2300, 35400, 14600, 15635, 16450]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .chain(10_000_000u32.to_be_bytes())
        .chain(1u32.to_be_bytes())
        .collect()
}

fn fixed_point_bytes() -> Vec<u8> {
    [46399u16, 19137, 11141, 52232, 8585, 3015, 20493, 21561]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .chain(256_000u32.to_be_bytes())
        .chain(2u32.to_be_bytes())
        .collect()
}

fn hdr_fields(format: &PictureFormat) -> Map<String, Value> {
    format
        .fields()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

fn expected_mastering_json() -> Value {
    json!({
        "primaries": {
            "red": [0.708, 0.292],
            "green": [0.17, 0.797],
            "blue": [0.131, 0.046],
        },
        "white_point": [0.3127, 0.329],
        "max_luminance": 1000.0,
        "min_luminance": 0.0001,
    })
}

#[test]
fn mdcv_and_clli_boxes_are_read_and_reported() {
    let bytes = st2086_bytes();
    assert_eq!(
        MasteringDisplay::from_st2086(&bytes),
        Some(BT2020_MASTERING)
    );
    assert_eq!(BT2020_MASTERING.st2086().to_vec(), bytes);
    assert_eq!(MasteringDisplay::from_st2086(&bytes[..23]), None);
    assert_eq!(
        ContentLight::from_payload(&[0x03, 0xe8, 0x01, 0x90]),
        Some(LIGHT)
    );
    assert_eq!(LIGHT.bytes(), [0x03, 0xe8, 0x01, 0x90]);
    let path = fixture("tiny-hevc.mp4");
    let mut movie = mp4::read(&path).unwrap();
    let track = movie
        .tracks
        .iter_mut()
        .find(|track| track.is_video())
        .unwrap();
    let plain = hdr_fields(&PictureFormat::of_track(&path, track));
    assert_eq!(plain["mastering_display"], Value::Null);
    assert_eq!(plain["max_cll"], Value::Null);
    assert_eq!(plain["max_fall"], Value::Null);
    with_entry_box(track, *b"mdcv", &bytes);
    with_entry_box(track, *b"clli", &LIGHT.bytes());
    let format = PictureFormat::of_track(&path, track);
    assert_eq!(
        format.hdr_metadata,
        HdrMetadata {
            mastering: Some(BT2020_MASTERING),
            light: Some(LIGHT),
        }
    );
    let fields = hdr_fields(&format);
    assert_eq!(fields["mastering_display"], expected_mastering_json());
    assert_eq!(fields["max_cll"], 1000);
    assert_eq!(fields["max_fall"], 400);
}

#[test]
fn quicktime_smdm_and_coll_boxes_are_read() {
    let mut smdm = vec![0, 0, 0, 0];
    smdm.extend_from_slice(&fixed_point_bytes());
    let mut coll = vec![0, 0, 0, 0];
    coll.extend_from_slice(&LIGHT.bytes());
    let children: Vec<u8> = [(*b"SmDm", smdm), (*b"CoLL", coll)]
        .into_iter()
        .flat_map(|(kind, payload)| {
            let mut boxed = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
            boxed.extend_from_slice(&kind);
            boxed.extend_from_slice(&payload);
            boxed
        })
        .collect();
    assert_eq!(
        HdrMetadata::from_sample_entry(&children),
        HdrMetadata {
            mastering: Some(BT2020_MASTERING),
            light: Some(LIGHT),
        }
    );
    assert_eq!(HdrMetadata::from_sample_entry(&[]), HdrMetadata::default());
}

#[test]
fn matroska_mastering_metadata_and_light_levels_are_read() {
    let uint = |id: u16, value: u16| {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.push(0x82);
        bytes.extend_from_slice(&value.to_be_bytes());
        bytes
    };
    let float = |id: u16, value: f64| {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.push(0x88);
        bytes.extend_from_slice(&value.to_be_bytes());
        bytes
    };
    let values = [
        0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290, 1000.0, 0.0001,
    ];
    let mastering: Vec<u8> = (0x55D1..)
        .zip(values)
        .flat_map(|(id, value)| float(id, value))
        .collect();
    let mut group = vec![0x55, 0xD0, 0x80 | mastering.len() as u8];
    group.extend_from_slice(&mastering);
    let body: Vec<u8> = [
        uint(0x55BA, 16),
        uint(0x55BC, 1000),
        uint(0x55BD, 400),
        group,
    ]
    .concat();
    let format = super::mkv::matroska_colour(&body);
    assert_eq!(format.hdr(), Some("pq"));
    assert_eq!(format.hdr_metadata.mastering, Some(BT2020_MASTERING));
    assert_eq!(format.hdr_metadata.light, Some(LIGHT));
    let partial: Vec<u8> = [uint(0x55BC, 1000), float(0x55D9, 1000.0)].concat();
    assert_eq!(
        super::mkv::matroska_colour(&partial).hdr_metadata,
        HdrMetadata::default()
    );
}

#[test]
fn hevc_sei_messages_are_read() {
    let mut rbsp = vec![0x05, 2, 0xaa, 0xbb, 137, 24];
    rbsp.extend_from_slice(&st2086_bytes());
    rbsp.extend_from_slice(&[144, 4]);
    rbsp.extend_from_slice(&LIGHT.bytes());
    rbsp.push(0x80);
    let expected = HdrMetadata {
        mastering: Some(BT2020_MASTERING),
        light: Some(LIGHT),
    };
    assert_eq!(HdrMetadata::from_hevc_sei(&rbsp), expected);
    let mut escaped = vec![39 << 1, 1];
    let mut zeros = 0;
    for &byte in &rbsp {
        if zeros >= 2 && byte <= 3 {
            escaped.push(3);
            zeros = 0;
        }
        escaped.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    assert!(escaped.len() > rbsp.len() + 2);
    let nal = super::h265_decoder::parse_nal(&escaped).unwrap();
    assert_eq!(HdrMetadata::from_hevc_sei(&nal.rbsp), expected);
    assert_eq!(
        HdrMetadata::from_hevc_sei(&[137, 30, 0, 0]),
        HdrMetadata::default()
    );
}

#[test]
fn av1_metadata_obus_are_read() {
    let obu = |payload: Vec<u8>| {
        let mut bytes = vec![(5 << 3) | 0x02, payload.len() as u8];
        bytes.extend_from_slice(&payload);
        bytes
    };
    let mut mdcv = vec![2];
    mdcv.extend_from_slice(&fixed_point_bytes());
    mdcv.push(0x80);
    let mut cll = vec![1];
    cll.extend_from_slice(&LIGHT.bytes());
    cll.push(0x80);
    let temporal_delimiter = vec![0x12, 0x00];
    let stream = [temporal_delimiter, obu(cll), obu(mdcv)].concat();
    assert_eq!(
        HdrMetadata::from_av1_obus(&stream),
        HdrMetadata {
            mastering: Some(BT2020_MASTERING),
            light: Some(LIGHT),
        }
    );
    assert_eq!(
        HdrMetadata::from_av1_obus(&[0x12, 0x00]),
        HdrMetadata::default()
    );
}
