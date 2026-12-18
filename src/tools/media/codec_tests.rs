use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::decode::Source;
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = super::tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn failure(name: &str, args: Value) -> (ErrorKind, String) {
    let error = run(name, args).err().unwrap();
    (ErrorKind::of(&error), format!("{error:#}"))
}

fn sine(rate: u32, freq: f64, seconds: f64, amplitude: f32) -> Vec<f32> {
    let frames = (f64::from(rate) * seconds).round() as usize;
    (0..frames)
        .map(|index| {
            let t = index as f64 / f64::from(rate);
            (amplitude as f64 * (2.0 * std::f64::consts::PI * freq * t).sin()) as f32
        })
        .collect()
}

fn decode_all(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

fn wavpack_fixture(dir: &Path, name: &str, rate: u32, samples: &[f32]) -> PathBuf {
    let ints: Vec<i32> = samples
        .iter()
        .map(|sample| (sample * 32_767.0).round() as i32)
        .collect();
    let mut bytes = wavicle::encode_int(
        wavicle::EncodeParams {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
        },
        &ints,
    )
    .unwrap();
    bytes.extend_from_slice(b"APETAGEX\xd0\x07\x00\x00 trailing tag bytes");
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn decodes_wavpack_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let left = sine(44_100, 440.0, 1.0, 0.5);
    let right = sine(44_100, 660.0, 1.0, 0.25);
    let stereo: Vec<f32> = left
        .iter()
        .zip(&right)
        .flat_map(|(l, r)| [*l, *r])
        .collect();
    let path = wavpack_fixture(dir.path(), "tone.wv", 44_100, &stereo);
    let info = ok("audio-inspector", json!({ "input": path }));
    assert_eq!(info.data["container"], json!("WavPack"));
    assert_eq!(info.data["codec"], json!("WavPack"));
    assert_eq!(info.data["sample_rate"], json!(44_100));
    assert_eq!(info.data["channels"], json!(2));
    assert_eq!(info.data["duration"], json!(1.0));
    let (rate, channels, samples) = decode_all(&path);
    assert_eq!((rate, channels), (44_100, 2));
    let expected: Vec<i32> = stereo
        .iter()
        .map(|sample| (sample * 32_767.0).round() as i32)
        .collect();
    let decoded: Vec<i32> = samples
        .iter()
        .map(|sample| (sample * 32_768.0).round() as i32)
        .collect();
    assert_eq!(decoded, expected);
    let flac = ok(
        "audio-converter",
        json!({ "input": path, "output": dir.path().join("tone.flac") }),
    );
    assert_eq!(flac.data["frames"], json!(44_100));
}

#[test]
fn unsupported_audio_names_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let stereo: Vec<f32> = sine(8_000, 440.0, 0.5, 0.5)
        .into_iter()
        .flat_map(|sample| [sample, sample])
        .collect();
    let good = wavpack_fixture(dir.path(), "good.wv", 8_000, &stereo);
    let bytes = std::fs::read(&good).unwrap();
    let damaged = dir.path().join("damaged.wv");
    let mut broken = bytes.clone();
    for byte in broken.iter_mut().skip(80).take(200) {
        *byte ^= 0x5a;
    }
    std::fs::write(&damaged, broken).unwrap();
    let (kind, message) = failure("audio-inspector", json!({ "input": damaged }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(message.contains("WavPack"), "{message}");
    let ape = dir.path().join("song.ape");
    std::fs::write(&ape, b"MAC \x96\x0f\x00\x00 not really monkey's audio").unwrap();
    let (kind, message) = failure("audio-converter", json!({ "input": ape }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(message.contains("Monkey's Audio"), "{message}");
    let noise = dir.path().join("noise.bin");
    std::fs::write(
        &noise,
        (0..3_000u32)
            .map(|value| (value * 37 % 253) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let (kind, message) = failure("audio-inspector", json!({ "input": noise }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(!message.contains("core (codec)"), "{message}");
    assert!(!message.contains("unsupported feature"), "{message}");
}

fn path_of(output: &Output) -> PathBuf {
    output.files[0].clone()
}

fn write_wav(path: &Path, rate: u32, channels: u16, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for sample in samples {
        writer
            .write_sample((sample * 32_767.0).round() as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
}

fn level(samples: &[f32], channels: usize, rate: u32, freq: f64) -> f64 {
    let mono: Vec<f64> = samples
        .chunks_exact(channels)
        .map(|frame| f64::from(frame[0]))
        .collect();
    let omega = 2.0 * std::f64::consts::PI * freq / f64::from(rate);
    let (mut s1, mut s2) = (0.0, 0.0);
    for sample in &mono {
        let s0 = sample + 2.0 * omega.cos() * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = s1 * s1 + s2 * s2 - 2.0 * omega.cos() * s1 * s2;
    2.0 * power.sqrt() / mono.len() as f64
}

fn music(rate: u32, seconds: f64) -> Vec<f32> {
    let left = sine(rate, 440.0, seconds, 0.4);
    let right = sine(rate, 1_000.0, seconds, 0.3);
    left.iter()
        .zip(&right)
        .flat_map(|(l, r)| [*l, *r])
        .collect()
}

#[test]
fn encodes_every_lossy_format_and_decodes_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("music.wav");
    write_wav(&input, 44_100, 2, &music(44_100, 3.0));
    let wav_size = std::fs::metadata(&input).unwrap().len();
    let cases = [
        ("mp3", "MP3 192 kbps", 44_100),
        ("m4a", "M4A AAC 160 kbps", 44_100),
        ("aac", "AAC 160 kbps", 44_100),
        ("opus", "Opus 128 kbps", 48_000),
        ("ogg", "Ogg Vorbis 160 kbps", 44_100),
    ];
    for (ext, label, rate) in cases {
        let target = dir.path().join(format!("music.{ext}"));
        let output = ok(
            "audio-converter",
            json!({ "input": input, "output": target }),
        );
        assert_eq!(output.data["format"], json!(label), "{ext}");
        assert_eq!(output.data["sample_rate"], json!(rate), "{ext}");
        assert_eq!(output.data["duration"], json!(3.0), "{ext}");
        let size = std::fs::metadata(&target).unwrap().len();
        assert!(size * 4 < wav_size, "{ext}: {size} vs {wav_size}");
        let (decoded_rate, channels, samples) = decode_all(&target);
        assert_eq!((decoded_rate, channels), (rate, 2), "{ext}");
        let frames = samples.len() / 2;
        let expected = rate as usize * 3;
        if ext == "aac" {
            assert!(frames.abs_diff(expected) <= 2_048, "{ext}: {frames}");
        } else {
            assert_eq!(frames, expected, "{ext}");
        }
        let start = rate as usize / 2 * 2;
        let body = &samples[start..start + rate as usize * 2];
        let tone = level(body, 2, rate, 440.0);
        assert!((tone - 0.4).abs() < 0.04, "{ext}: 440 Hz at {tone}");
        let right: Vec<f32> = body
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|[left, right]| [*right, *left])
            .collect();
        let other = level(&right, 2, rate, 1_000.0);
        assert!((other - 0.3).abs() < 0.04, "{ext}: 1 kHz at {other}");
        assert!(level(body, 2, rate, 1_000.0) < 0.03, "{ext}: channels leak");
    }
}

#[test]
fn lossy_output_follows_format_bitrate_and_channels() {
    let dir = tempfile::tempdir().unwrap();
    let mono = dir.path().join("mono.wav");
    write_wav(&mono, 22_050, 1, &sine(22_050, 300.0, 1.0, 0.5));
    let low = ok(
        "audio-converter",
        json!({ "input": mono, "format": "mp3", "bitrate": 64 }),
    );
    assert_eq!(low.data["format"], json!("MP3 64 kbps"));
    assert!(path_of(&low).extension().is_some_and(|ext| ext == "mp3"));
    let default = ok(
        "audio-converter",
        json!({ "input": mono, "format": "opus", "output": dir.path().join("voice.ogg") }),
    );
    assert_eq!(default.data["format"], json!("Opus 64 kbps"));
    assert_eq!(decode_all(&path_of(&default)).0, 48_000);
    let aac = ok(
        "audio-converter",
        json!({ "input": mono, "format": "aac", "output": dir.path().join("voice.m4a") }),
    );
    assert_eq!(aac.data["format"], json!("M4A AAC 80 kbps"));
    let hi = dir.path().join("hi.wav");
    write_wav(&hi, 96_000, 2, &music(96_000, 0.5));
    let resampled = ok(
        "audio-converter",
        json!({ "input": hi, "output": dir.path().join("hi.mp3") }),
    );
    assert_eq!(resampled.data["sample_rate"], json!(48_000));
    assert_eq!(resampled.data["duration"], json!(0.5));
    let (rate, _, samples) = decode_all(&path_of(&resampled));
    assert_eq!(rate, 48_000);
    assert!(
        (samples.len() / 2).abs_diff(24_000) <= 2,
        "{}",
        samples.len()
    );
    let surround = dir.path().join("surround.wav");
    let six: Vec<f32> = sine(8_000, 200.0, 0.25, 0.3)
        .into_iter()
        .flat_map(|sample| [sample; 6])
        .collect();
    write_wav(&surround, 8_000, 6, &six);
    let (kind, message) = failure(
        "audio-converter",
        json!({ "input": surround, "format": "mp3" }),
    );
    assert_eq!(kind, ErrorKind::Invalid);
    assert!(
        message.contains("MP3 holds at most 2 channels"),
        "{message}"
    );
    let opus = ok(
        "audio-converter",
        json!({ "input": surround, "format": "opus" }),
    );
    assert_eq!(decode_all(&path_of(&opus)).1, 6);
    for args in [
        json!({ "input": mono, "format": "mp3", "output": dir.path().join("x.wav") }),
        json!({ "input": mono, "format": "ogg", "output": dir.path().join("x.m4a") }),
        json!({ "input": mono, "format": "mp3", "bits": "24" }),
        json!({ "input": mono, "format": "flac", "bitrate": 128 }),
        json!({ "input": mono, "output": dir.path().join("x.wma") }),
    ] {
        assert_eq!(
            failure("audio-converter", args.clone()).0,
            ErrorKind::Invalid,
            "{args}"
        );
    }
    let adts = ok(
        "audio-converter",
        json!({ "input": mono, "format": "aac", "output": dir.path().join("raw.aac") }),
    );
    assert_eq!(adts.data["format"], json!("AAC 80 kbps"));
}

#[test]
fn every_audio_writer_can_write_lossy_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_wav(&a, 44_100, 2, &music(44_100, 1.0));
    write_wav(&b, 44_100, 2, &music(44_100, 0.5));
    let trimmed = ok(
        "audio-trimmer",
        json!({ "input": a, "start": 0.25, "end": 0.75, "output": dir.path().join("clip.mp3") }),
    );
    assert_eq!(trimmed.data["duration"], json!(0.5));
    assert_eq!(decode_all(&path_of(&trimmed)).2.len(), 44_100);
    let joined = ok("audio-joiner", json!({ "input": [a, b], "format": "opus" }));
    assert_eq!(joined.data["duration"], json!(1.5));
    assert_eq!(decode_all(&path_of(&joined)).2.len(), 72_000 * 2);
    let tone = ok(
        "tone-generator",
        json!({ "frequency": 440, "duration": 1, "output": dir.path().join("tone.ogg") }),
    );
    let (rate, channels, samples) = decode_all(&path_of(&tone));
    assert_eq!(samples.len(), rate as usize * channels);
    let mixed = ok(
        "audio-mix",
        json!({ "input": [a, b], "output": dir.path().join("mix.m4a") }),
    );
    assert_eq!(mixed.data["duration"], json!(1.0));
    let parts = ok(
        "audio-split",
        json!({ "input": a, "segment": 0.5, "format": "mp3", "output": dir.path().join("parts") }),
    );
    assert_eq!(parts.files.len(), 2);
    for path in &parts.files {
        assert!(path.extension().is_some_and(|ext| ext == "mp3"));
        assert_eq!(decode_all(path).2.len(), 22_050 * 2);
    }
}

#[test]
fn writes_reads_and_clears_tags_in_every_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("song.wav");
    write_wav(&input, 44_100, 2, &music(44_100, 1.0));
    let cover = dir.path().join("cover.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]))
        .save(&cover)
        .unwrap();
    for ext in ["mp3", "m4a", "ogg", "opus", "flac", "wav", "aiff"] {
        let audio = dir.path().join(format!("song.{ext}"));
        if ext != "wav" {
            drop(ok(
                "audio-converter",
                json!({ "input": input, "output": audio }),
            ));
        }
        let tagged = dir.path().join(format!("tagged.{ext}"));
        let written = ok(
            "audio-tags",
            json!({
                "input": audio,
                "title": "Morning",
                "artist": "Kimoyo",
                "album": "Tests",
                "album_artist": "Various",
                "genre": "Ambient",
                "comment": "hello",
                "year": 2024,
                "track": 3,
                "track_total": 12,
                "cover": cover,
                "output": tagged,
            }),
        );
        assert_eq!(written.files, vec![tagged.clone()], "{ext}");
        let read = ok("audio-tags", json!({ "input": tagged }));
        for (key, value) in [
            ("title", json!("Morning")),
            ("artist", json!("Kimoyo")),
            ("album", json!("Tests")),
            ("album_artist", json!("Various")),
            ("genre", json!("Ambient")),
            ("comment", json!("hello")),
            ("year", json!(2024)),
            ("track", json!(3)),
            ("track_total", json!(12)),
        ] {
            assert_eq!(read.data[key], value, "{ext} {key}");
        }
        assert_eq!(read.data["pictures"].as_array().unwrap().len(), 1, "{ext}");
        assert_eq!(
            read.data["pictures"][0]["mime"],
            json!("image/png"),
            "{ext}"
        );
        let info = ok("audio-inspector", json!({ "input": tagged }));
        assert_eq!(info.data["tags"]["title"], json!("Morning"), "{ext}");
        let before = ok("audio-inspector", json!({ "input": audio }));
        assert_eq!(info.data["frames"], before.data["frames"], "{ext}");
        let edited = ok(
            "audio-tags",
            json!({ "input": tagged, "title": "", "remove_cover": true, "in_place": true }),
        );
        assert_eq!(edited.files, vec![tagged.clone()], "{ext}");
        let read = ok("audio-tags", json!({ "input": tagged }));
        assert_eq!(read.data["title"], Value::Null, "{ext}");
        assert_eq!(read.data["artist"], json!("Kimoyo"), "{ext}");
        assert!(
            read.data["pictures"].as_array().unwrap().is_empty(),
            "{ext}"
        );
        let cleared = ok(
            "audio-tags",
            json!({ "input": tagged, "clear": true, "output": dir.path().join(format!("clean.{ext}")) }),
        );
        let read = ok("audio-tags", json!({ "input": cleared.files[0] }));
        assert_eq!(read.data["artist"], Value::Null, "{ext}");
        assert_eq!(read.data["track"], Value::Null, "{ext}");
        let info = ok("audio-inspector", json!({ "input": cleared.files[0] }));
        assert_eq!(info.data["frames"], before.data["frames"], "{ext}");
    }
    let (kind, _) = failure("audio-tags", json!({ "input": input, "cover": input }));
    assert_eq!(kind, ErrorKind::Invalid);
    let (kind, _) = failure(
        "audio-tags",
        json!({ "input": input, "output": dir.path().join("x.wav") }),
    );
    assert_eq!(kind, ErrorKind::Invalid);
    let (kind, _) = failure(
        "audio-tags",
        json!({ "input": input, "title": "x", "output": input }),
    );
    assert_eq!(kind, ErrorKind::Invalid);
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "not audio").unwrap();
    let (kind, message) = failure("audio-tags", json!({ "input": text, "title": "x" }));
    assert_eq!(kind, ErrorKind::Unsupported, "{message}");
    assert!(!dir.path().join("notes-tagged.txt").exists());
}

fn riff_chunk(id: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn riff_list(kind: [u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut payload = kind.to_vec();
    for child in children {
        payload.extend_from_slice(child);
    }
    riff_chunk(*b"LIST", &payload)
}

fn avi(format: &[u8], chunks: &[&[u8]]) -> Vec<u8> {
    let mut vids = b"vids".to_vec();
    vids.resize(56, 0);
    let mut auds = b"auds".to_vec();
    auds.resize(56, 0);
    let hdrl = riff_list(
        *b"hdrl",
        &[
            riff_chunk(*b"avih", &[0; 56]),
            riff_list(
                *b"strl",
                &[riff_chunk(*b"strh", &vids), riff_chunk(*b"strf", &[0; 40])],
            ),
            riff_list(
                *b"strl",
                &[riff_chunk(*b"strh", &auds), riff_chunk(*b"strf", format)],
            ),
        ],
    );
    let mut movi = vec![riff_chunk(*b"00dc", &[0; 10])];
    for chunk in chunks {
        movi.push(riff_list(*b"rec ", &[riff_chunk(*b"01wb", chunk)]));
        movi.push(riff_chunk(*b"00dc", &[0; 7]));
    }
    let mut body = b"AVI ".to_vec();
    body.extend_from_slice(&hdrl);
    body.extend_from_slice(&riff_list(*b"movi", &movi));
    body.extend_from_slice(&riff_chunk(*b"idx1", &[0; 16]));
    riff_chunk(*b"RIFF", &body)
}

fn wave_format(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let align = channels * bits.max(8) / 8;
    let mut format = tag.to_le_bytes().to_vec();
    format.extend_from_slice(&channels.to_le_bytes());
    format.extend_from_slice(&rate.to_le_bytes());
    format.extend_from_slice(&(rate * u32::from(align)).to_le_bytes());
    format.extend_from_slice(&align.to_le_bytes());
    format.extend_from_slice(&bits.to_le_bytes());
    format.extend_from_slice(&0u16.to_le_bytes());
    format
}

fn ebml(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.push(0x01);
    out.extend_from_slice(&(payload.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(payload);
    out
}

pub(super) fn webm_opus(rate: u32, seconds: f64, trimmed: bool) -> (Vec<u8>, usize) {
    let samples = sine(rate, 440.0, seconds, 0.5);
    let mut encoder =
        opus_pure::OpusEncoder::new(48_000, 1, opus_pure::Application::Audio).unwrap();
    encoder.bitrate_bps = 64_000;
    let pre_skip = opus_pure::OpusHead::for_encoder(&encoder, rate).pre_skip;
    let mut head = b"OpusHead".to_vec();
    head.extend_from_slice(&[1, 1]);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&rate.to_le_bytes());
    head.extend_from_slice(&[0, 0, 0]);
    let audio = [ebml(&[0x9F], &[1]), ebml(&[0xB5], &48_000f64.to_be_bytes())].concat();
    let entry = [
        ebml(&[0xD7], &[1]),
        ebml(&[0x73, 0xC5], &[1]),
        ebml(&[0x83], &[2]),
        ebml(&[0x86], b"A_OPUS"),
        ebml(&[0x63, 0xA2], &head),
        ebml(&[0xE1], &audio),
    ]
    .concat();
    let tracks = ebml(&[0x16, 0x54, 0xAE, 0x6B], &ebml(&[0xAE], &entry));
    let info = ebml(
        &[0x15, 0x49, 0xA9, 0x66],
        &[
            ebml(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()),
            ebml(&[0x4D, 0x80], b"test"),
            ebml(&[0x57, 0x41], b"test"),
        ]
        .concat(),
    );
    let mut cluster = ebml(&[0xE7], &[0]);
    let mut padded = samples.clone();
    let total = samples.len() + usize::from(pre_skip);
    padded.resize(total.div_ceil(960) * 960, 0.0);
    let mut packet = vec![0u8; 4_000];
    let frames = padded.as_chunks::<960>().0;
    let padding_ns = (padded.len() - total) as u64 * 1_000_000_000 / 48_000;
    for (index, frame) in frames.iter().enumerate() {
        let length = encoder.encode(frame, 960, &mut packet).unwrap();
        let mut block = vec![0x81];
        block.extend_from_slice(&((index * 20) as i16).to_be_bytes());
        if trimmed && index + 1 == frames.len() {
            block.push(0x00);
            block.extend_from_slice(&packet[..length]);
            let group = [
                ebml(&[0xA1], &block),
                ebml(&[0x75, 0xA2], &padding_ns.to_be_bytes()),
            ]
            .concat();
            cluster.extend_from_slice(&ebml(&[0xA0], &group));
        } else {
            block.push(0x80);
            block.extend_from_slice(&packet[..length]);
            cluster.extend_from_slice(&ebml(&[0xA3], &block));
        }
    }
    let cluster = ebml(&[0x1F, 0x43, 0xB6, 0x75], &cluster);
    let header = ebml(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &[
            ebml(&[0x42, 0x82], b"webm"),
            ebml(&[0x42, 0x87], &[4]),
            ebml(&[0x42, 0x85], &[2]),
        ]
        .concat(),
    );
    let segment = ebml(&[0x18, 0x53, 0x80, 0x67], &[info, tracks, cluster].concat());
    ([header, segment].concat(), padded.len())
}

#[test]
fn extracts_audio_from_avi_and_webm() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    let tone = sine(44_100, 440.0, 1.0, 0.5);
    write_wav(&wav, 44_100, 1, &tone);
    let mp3 = path_of(&ok(
        "audio-converter",
        json!({ "input": wav, "output": dir.path().join("tone.mp3") }),
    ));
    let mp3_bytes = std::fs::read(&mp3).unwrap();
    let pieces: Vec<&[u8]> = mp3_bytes.chunks(1_000).collect();
    let mp3_avi = dir.path().join("mp3.avi");
    std::fs::write(&mp3_avi, avi(&wave_format(0x55, 1, 44_100, 0), &pieces)).unwrap();
    let info = ok("audio-inspector", json!({ "input": mp3_avi }));
    assert_eq!(info.data["container"], json!("AVI"));
    assert_eq!(info.data["codec"], json!("MP3"));
    assert_eq!(info.data["frames"], json!(44_100));
    let copied = ok(
        "extract-audio",
        json!({ "input": mp3_avi, "format": "mp3", "output": dir.path().join("copy.mp3") }),
    );
    assert_eq!(copied.data["re_encoded"], json!(false));
    assert_eq!(std::fs::read(path_of(&copied)).unwrap(), mp3_bytes);
    let decoded = ok("extract-audio", json!({ "input": mp3_avi }));
    assert_eq!(decoded.data["frames"], json!(44_100));
    let pcm: Vec<u8> = tone
        .iter()
        .flat_map(|sample| ((sample * 32_767.0).round() as i16).to_le_bytes())
        .collect();
    let pcm_pieces: Vec<&[u8]> = pcm.chunks(4_410).collect();
    let pcm_avi = dir.path().join("pcm.avi");
    std::fs::write(&pcm_avi, avi(&wave_format(1, 1, 44_100, 16), &pcm_pieces)).unwrap();
    let (_, _, samples) = decode_all(&pcm_avi);
    let expected: Vec<i32> = tone
        .iter()
        .map(|sample| (sample * 32_767.0).round() as i32)
        .collect();
    let got: Vec<i32> = samples
        .iter()
        .map(|sample| (sample * 32_768.0).round() as i32)
        .collect();
    assert_eq!(got, expected);
    let ac3_avi = dir.path().join("ac3.avi");
    std::fs::write(
        &ac3_avi,
        avi(&wave_format(0x2000, 2, 48_000, 0), &[&[0; 64]]),
    )
    .unwrap();
    let (kind, message) = failure("extract-audio", json!({ "input": ac3_avi }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(
        message.contains("AVI with AC-3 audio is not supported"),
        "{message}"
    );

    let (webm_bytes, coded) = webm_opus(48_000, 1.0, false);
    let webm = dir.path().join("clip.webm");
    std::fs::write(&webm, webm_bytes).unwrap();
    let info = ok("audio-inspector", json!({ "input": webm }));
    assert_eq!(info.data["container"], json!("WebM"));
    assert_eq!(info.data["codec"], json!("Opus"));
    assert_eq!(info.data["sample_rate"], json!(48_000));
    let frames = info.data["frames"].as_u64().unwrap() as usize;
    assert!(frames >= 48_000 && frames <= coded, "{frames}");
    let (_, _, samples) = decode_all(&webm);
    let tone = level(&samples[4_800..43_200], 1, 48_000, 440.0);
    assert!((tone - 0.5).abs() < 0.05, "{tone}");
    let copied = ok(
        "extract-audio",
        json!({ "input": webm, "output": dir.path().join("clip.opus") }),
    );
    assert_eq!(copied.data["re_encoded"], json!(false));
    let (rate, channels, copy) = decode_all(&path_of(&copied));
    assert_eq!((rate, channels), (48_000, 1));
    assert_eq!(copy.len(), frames);
    let mp3 = ok(
        "extract-audio",
        json!({ "input": webm, "format": "mp3", "fade_in": 0.1 }),
    );
    assert_eq!(mp3.data["re_encoded"], json!(true));
    assert_eq!(mp3.data["format"], json!("MP3 96 kbps"));
    let converted = ok(
        "audio-converter",
        json!({ "input": webm, "format": "flac" }),
    );
    assert_eq!(converted.data["frames"], json!(frames));
}
