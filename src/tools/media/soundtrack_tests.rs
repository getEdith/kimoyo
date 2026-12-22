use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::encode::{Container, Depth, Spec, Writer};
use super::super::h264::Clip;
use super::super::lossy::Codec;
use super::tools;
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap_or_else(|error| panic!("{name}: {error:#}"))
}

fn tone(path: &Path, freq: f64, seconds: f64, amplitude: f32) {
    let rate = 44_100u32;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let frames = (seconds * f64::from(rate)) as usize;
    for index in 0..frames {
        let value = (std::f64::consts::TAU * freq * index as f64 / f64::from(rate)).sin()
            * f64::from(amplitude);
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

fn audio_of(path: &Path) -> (f64, f64) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    let frames = samples.len() / source.channels;
    let middle = &samples[samples.len() / 4..samples.len() * 3 / 4];
    let rms = (middle
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / middle.len() as f64)
        .sqrt();
    (frames as f64 / f64::from(source.rate), rms)
}

fn video(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    super::super::h264_fixture(&path);
    path
}

#[test]
fn replacing_the_soundtrack_fits_the_video_and_keeps_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let frames = Clip::open(&clip).unwrap().order.len();
    let music = dir.path().join("music.wav");
    tone(&music, 440.0, 5.0, 0.5);
    let out = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": music, "output": dir.path().join("scored.mp4") }),
    );
    assert_eq!(out.data["mode"], "replace");
    assert_eq!(Clip::open(&out.files[0]).unwrap().order.len(), frames);
    let (seconds, rms) = audio_of(&out.files[0]);
    assert!((seconds - 2.56).abs() < 0.1, "{seconds}");
    assert!((rms - 0.5 / 2f64.sqrt()).abs() < 0.05, "{rms}");
}

#[test]
fn volume_scales_the_sound_and_mixing_adds_both() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let first = dir.path().join("a.wav");
    let second = dir.path().join("b.wav");
    tone(&first, 440.0, 3.0, 0.4);
    tone(&second, 1_000.0, 3.0, 0.4);
    let scored = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": first, "output": dir.path().join("a.mp4") }),
    );
    let (_, loud) = audio_of(&scored.files[0]);
    let quiet = ok(
        "video-volume",
        json!({ "input": scored.files[0], "volume_db": -12, "output": dir.path().join("q.mp4") }),
    );
    let (_, soft) = audio_of(&quiet.files[0]);
    assert!((soft / loud - 0.251).abs() < 0.03, "{soft} / {loud}");
    let mixed = ok(
        "video-add-audio",
        json!({ "input": scored.files[0], "audio": second, "mode": "mix", "output": dir.path().join("m.mp4") }),
    );
    assert_eq!(mixed.data["mode"], "mix");
    let (_, both) = audio_of(&mixed.files[0]);
    assert!((both - loud * 2f64.sqrt()).abs() < 0.05, "{both} vs {loud}");
}

#[test]
fn a_still_picture_and_audio_become_a_video() {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("song.wav");
    tone(&song, 330.0, 1.5, 0.3);
    let cover = dir.path().join("cover.png");
    image::RgbImage::from_pixel(301, 201, image::Rgb([200, 40, 40]))
        .save(&cover)
        .unwrap();
    let out = ok(
        "audio-to-video",
        json!({ "input": song, "image": cover, "output": dir.path().join("song.mp4") }),
    );
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (300, 200));
    assert_eq!(clip.order.len(), 3);
    assert!((clip.duration() - 1.5).abs() < 0.05, "{}", clip.duration());
    let (seconds, _) = audio_of(&out.files[0]);
    assert!((seconds - 1.5).abs() < 0.1, "{seconds}");
    let lumas: Vec<u8> = super::super::frames::decode_frames(&clip, &clip.order, &|_, frames| {
        let mut values = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            values.push(picture.y[picture.width * 100 + 150]);
        }
        Ok(values)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect();
    assert_ne!(lumas.len(), 0);
    assert!(
        lumas.iter().all(|luma| (i32::from(*luma) - 80).abs() < 8),
        "{lumas:?}"
    );
}

#[test]
fn tools_refuse_what_they_cannot_do() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let error = run("video-volume", json!({ "input": clip, "volume_db": 3 })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Unsupported);
    let error = run(
        "video-add-audio",
        json!({ "input": clip, "audio": clip, "output": clip }),
    )
    .unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
}

#[test]
fn short_music_loops_and_fades_out() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let jingle = dir.path().join("jingle.wav");
    tone(&jingle, 440.0, 0.8, 0.5);
    let once = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": jingle, "output": dir.path().join("once.mp4") }),
    );
    let (once_seconds, _) = audio_of(&once.files[0]);
    assert!((once_seconds - 2.56).abs() < 0.1, "{once_seconds}");
    let padded = samples_of(&once.files[0]);
    assert!(
        padded.window(0.9, 2.4) < 0.01,
        "{}",
        padded.window(0.9, 2.4)
    );
    let looped = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": jingle, "loop": true, "fade_out": 1.0, "output": dir.path().join("loop.mp4") }),
    );
    assert_eq!(looped.data["looped"], true);
    let mut source = Source::open(&looped.files[0]).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    let rate = f64::from(source.rate);
    assert!((samples.len() as f64 / rate - 2.56).abs() < 0.1);
    let window = |from: f64, to: f64| -> f64 {
        let slice = &samples[(from * rate) as usize..(to * rate) as usize];
        (slice
            .iter()
            .map(|value| f64::from(*value).powi(2))
            .sum::<f64>()
            / slice.len() as f64)
            .sqrt()
    };
    assert!(window(1.0, 1.4) > 0.3, "{}", window(1.0, 1.4));
    assert!(window(2.4, 2.5) < 0.1, "{}", window(2.4, 2.5));
}

#[test]
fn normalizing_reaches_the_target_loudness() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let quiet = dir.path().join("quiet.wav");
    tone(&quiet, 440.0, 2.5, 0.05);
    let scored = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": quiet, "output": dir.path().join("q.mp4") }),
    );
    let out = ok(
        "video-volume",
        json!({ "input": scored.files[0], "mode": "normalize", "output": dir.path().join("n.mp4") }),
    );
    assert_eq!(out.data["mode"], "normalize");
    assert!(
        out.data["volume_db"].as_f64().unwrap() > 10.0,
        "{}",
        out.data
    );
    let (_, rms) = audio_of(&out.files[0]);
    assert!(rms > 0.1, "{rms}");
}

#[test]
fn a_canvas_size_letterboxes_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("song.wav");
    tone(&song, 330.0, 1.0, 0.3);
    let cover = dir.path().join("cover.png");
    image::RgbImage::from_pixel(200, 200, image::Rgb([250, 250, 250]))
        .save(&cover)
        .unwrap();
    let out = ok(
        "audio-to-video",
        json!({ "input": song, "image": cover, "width": 320, "height": 180, "output": dir.path().join("wide.mp4") }),
    );
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (320, 180));
}

struct Decoded {
    samples: Vec<f32>,
    rate: f64,
    channels: usize,
}

impl Decoded {
    fn window(&self, from: f64, to: f64) -> f64 {
        let frame = |at: f64| ((at * self.rate) as usize * self.channels).min(self.samples.len());
        let slice = &self.samples[frame(from)..frame(to)];
        (slice
            .iter()
            .map(|value| f64::from(*value).powi(2))
            .sum::<f64>()
            / slice.len() as f64)
            .sqrt()
    }
}

fn samples_of(path: &Path) -> Decoded {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    Decoded {
        samples,
        rate: f64::from(source.rate),
        channels: source.channels,
    }
}

fn aac_tone(path: &Path, seconds: f64, amplitude: f32) {
    let wav = path.with_extension("wav");
    tone(&wav, 440.0, seconds, amplitude);
    let mut source = Source::open(&wav).unwrap();
    let spec = Spec {
        container: Container::Lossy(Codec::M4a),
        depth: Depth::I16,
        kbps: Some(128),
    };
    let mut writer = Writer::create(path, spec, source.rate, source.channels).unwrap();
    while let Some(block) = source.next_block().unwrap() {
        writer.write(block).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn a_looped_aac_song_plays_until_the_video_ends() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let song = dir.path().join("song.m4a");
    aac_tone(&song, 1.0, 0.5);
    let out = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": song, "loop": true, "output": dir.path().join("loop.mp4") }),
    );
    let decoded = samples_of(&out.files[0]);
    assert!(
        (decoded.samples.len() as f64 / decoded.rate / decoded.channels as f64 - 2.56).abs() < 0.1
    );
    assert!(
        decoded.window(2.0, 2.5) > 0.2,
        "{}",
        decoded.window(2.0, 2.5)
    );
}

#[test]
fn a_video_without_sound_is_reported_plainly() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let error = run("video-volume", json!({ "input": clip, "volume_db": 3 })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Unsupported);
    assert!(
        error.to_string().contains("This video has no sound."),
        "{error}"
    );
    let song = dir.path().join("song.m4a");
    aac_tone(&song, 1.0, 0.5);
    let error = run(
        "video-add-audio",
        json!({ "input": song, "audio": song, "output": dir.path().join("x.mp4") }),
    )
    .unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Unsupported);
    assert!(error.to_string().contains("needs a video"), "{error}");
}

#[test]
fn normalizing_sound_too_quiet_to_measure_keeps_its_level() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let whisper = dir.path().join("whisper.wav");
    tone(&whisper, 440.0, 2.5, 0.000_1);
    let scored = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": whisper, "output": dir.path().join("w.mp4") }),
    );
    let out = ok(
        "video-volume",
        json!({ "input": scored.files[0], "mode": "normalize", "output": dir.path().join("n.mp4") }),
    );
    assert_eq!(out.data["volume_db"].as_f64(), Some(0.0), "{}", out.data);
}

pub(crate) fn short_sound_clip(dir: &Path, seconds: f64) -> PathBuf {
    use super::super::video::{copied_ftyp, open_movie, remux};
    use super::{aac_track, next_id, picture_tracks};
    let clip = video(dir);
    let sound = dir.join("short-sound.m4a");
    aac_tone(&sound, seconds, 0.5);
    let movie = open_movie(&clip).unwrap();
    let mut tracks = picture_tracks(&movie);
    tracks.push(aac_track(&sound, 1, next_id(&movie), movie.timescale).unwrap());
    let path = dir.join("short-sound.mp4");
    remux(
        &[&clip, &sound],
        &path,
        &movie,
        copied_ftyp(&movie, &path),
        &tracks,
        &[],
    )
    .unwrap();
    path
}

#[test]
fn mixed_music_keeps_playing_after_the_video_sound_ends() {
    let dir = tempfile::tempdir().unwrap();
    let clip = short_sound_clip(dir.path(), 1.0);
    let music = dir.path().join("music.wav");
    tone(&music, 330.0, 5.0, 0.3);
    let out = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": music, "mode": "mix", "output": dir.path().join("mix.mp4") }),
    );
    assert_eq!(out.data["mode"], "mix");
    let decoded = samples_of(&out.files[0]);
    let length = decoded.samples.len() as f64 / decoded.rate / decoded.channels as f64;
    assert!((length - 2.56).abs() < 0.06, "{length}");
    assert!(
        decoded.window(2.0, 2.5) > 0.15,
        "{}",
        decoded.window(2.0, 2.5)
    );
}

fn frame_at(path: &Path, wanted: usize) -> super::super::h264::Picture {
    let clip = Clip::open(path).unwrap();
    super::super::frames::decode_frames(&clip, &clip.order, &|_, frames| {
        let mut found = None;
        let mut index = 0;
        while let Some((_, picture)) = frames.next()? {
            if index == wanted {
                found = Some(picture.clone());
            }
            index += 1;
        }
        Ok(found)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .next()
    .unwrap()
}

fn mono_tone(path: &Path, rate: u32, seconds: f64, amplitude: f64) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for index in 0..(seconds * f64::from(rate)) as usize {
        let value =
            (std::f64::consts::TAU * 440.0 * index as f64 / f64::from(rate)).sin() * amplitude;
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn a_waveform_video_covers_the_whole_soundtrack_at_studios_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let voice = dir.path().join("voice.wav");
    mono_tone(&voice, 22_050, 2.3, 0.4);
    let out = ok(
        "audio-to-video",
        json!({ "input": voice, "output": dir.path().join("wave.mp4") }),
    );
    assert_eq!(out.data["style"], json!("waveform"));
    assert_eq!(out.data["fps"], json!(25));
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (1280, 720));
    assert_eq!(clip.order.len(), 58);
    assert!((clip.duration() - 2.3).abs() < 0.08, "{}", clip.duration());
    let (seconds, _) = audio_of(&out.files[0]);
    assert!((seconds - 2.3).abs() < 0.05, "{seconds}");
    for (width, height) in [(1080, 1080), (1080, 1920)] {
        let out = ok(
            "audio-to-video",
            json!({ "input": voice, "width": width, "height": height, "output": dir.path().join(format!("{width}x{height}.mp4")) }),
        );
        let clip = Clip::open(&out.files[0]).unwrap();
        assert_eq!((clip.width, clip.height), (width, height));
        assert!(
            (clip.duration() - 2.3).abs() < 0.08,
            "{width}x{height}: {}",
            clip.duration()
        );
    }
}

#[test]
fn waveform_bars_follow_showwaves_cline_in_the_chosen_color() {
    let dir = tempfile::tempdir().unwrap();
    let quiet = dir.path().join("quiet.wav");
    mono_tone(&quiet, 48_000, 1.0, 0.125);
    let out = ok(
        "audio-to-video",
        json!({ "input": quiet, "color": "#D97757", "output": dir.path().join("bars.mp4") }),
    );
    let picture = frame_at(&out.files[0], 10);
    let (width, height) = (picture.width, picture.height);
    let luma = |x: usize, y: usize| picture.y[y * width + x];
    let background = luma(4, 4);
    assert!(
        (background as i32 - 32).abs() <= 3,
        "#111114 behind the wave: {background}"
    );
    assert_eq!(
        luma(640, 150),
        background,
        "the band is the same background"
    );
    let lit: Vec<usize> = (0..height)
        .filter(|&y| (0..width).any(|x| (luma(x, y) as i32 - background as i32).abs() > 12))
        .collect();
    let (top, bottom) = (lit[0], lit[lit.len() - 1]);
    assert!(
        (bottom - top + 1).abs_diff(45) <= 4,
        "a 0.125 tone spans about 45 of 360 rows: {top}..{bottom}"
    );
    assert!(
        top.midpoint(bottom).abs_diff(height / 2) <= 1,
        "centred: {top}..{bottom}"
    );
    let chroma_w = width.div_ceil(2);
    let (u, v) = (
        picture.u[(height / 4) * chroma_w + 320],
        picture.v[(height / 4) * chroma_w + 320],
    );
    assert!(
        v > 150 && u < 120,
        "the bars are the orange accent, not teal: u {u} v {v}"
    );
}

#[test]
fn silence_draws_no_wave_and_line_mode_draws_a_thin_line() {
    let dir = tempfile::tempdir().unwrap();
    let silent = dir.path().join("silent.wav");
    mono_tone(&silent, 44_100, 0.6, 0.0);
    let out = ok(
        "audio-to-video",
        json!({ "input": silent, "width": 640, "output": dir.path().join("silent.mp4") }),
    );
    let picture = frame_at(&out.files[0], 5);
    let background = picture.y[0];
    assert!(
        picture
            .y
            .iter()
            .all(|value| (*value as i32 - background as i32).abs() <= 2),
        "silence leaves only the background"
    );
    let tone = dir.path().join("tone.wav");
    mono_tone(&tone, 44_100, 0.6, 0.5);
    let out = ok(
        "audio-to-video",
        json!({ "input": tone, "width": 640, "wave": "line", "color": "white", "output": dir.path().join("line.mp4") }),
    );
    let picture = frame_at(&out.files[0], 5);
    let bright = picture.y.iter().filter(|value| **value > 200).count();
    assert!(
        bright > 640 && bright < 640 * 40,
        "a line, not a filled band: {bright}"
    );
}
