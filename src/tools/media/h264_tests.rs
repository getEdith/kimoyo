use std::path::{Path, PathBuf};

use super::h264_encoder::{Encoder, EncoderConfig, Preset};
use rusty_h264_common::YuvPlanes;
use serde_json::{Map, Value, json};

use super::frames::{clock, parse_time};
use super::h264::{Clip, Frames, Picture, annexb_nals, avcc_record, video_trak};
use super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use crate::output::Output;
use crate::spec::validate;

pub(super) const WIDTH: usize = 192;
pub(super) const HEIGHT: usize = 108;
pub(super) const FRAMES: usize = 64;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

pub(super) fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn invalid_message(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert!(crate::spec::ErrorKind::of(&error).is_clean(), "{error:#}");
    format!("{error:#}")
}

fn pattern(time: usize) -> Picture {
    let (cw, ch) = (WIDTH / 2, HEIGHT / 2);
    let box_x = 8 + time * 2;
    let y = (0..HEIGHT)
        .flat_map(|row| {
            (0..WIDTH).map(move |column| {
                if (box_x..box_x + 24).contains(&column) && (30..60).contains(&row) {
                    235
                } else {
                    (16 + (column + time * 3) % 200) as u8
                }
            })
        })
        .collect();
    let u = (0..ch)
        .flat_map(|row| (0..cw).map(move |_| (64 + row * 2) as u8))
        .collect();
    let v = (0..ch)
        .flat_map(|_| (0..cw).map(move |column| (200 - column) as u8))
        .collect();
    Picture {
        width: WIDTH,
        height: HEIGHT,
        y,
        u,
        v,
    }
}

pub(super) fn mvhd(timescale: u32) -> Node {
    let mut payload = vec![0; 12];
    payload.extend_from_slice(&timescale.to_be_bytes());
    payload.extend_from_slice(&[0; 4]);
    payload.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    payload.extend_from_slice(&0x0100u16.to_be_bytes());
    payload.extend_from_slice(&[0; 10]);
    payload.extend_from_slice(&mp4::matrix_bytes(&[
        0x0001_0000,
        0,
        0,
        0,
        0x0001_0000,
        0,
        0,
        0,
        0x4000_0000,
    ]));
    payload.extend_from_slice(&[0; 24]);
    payload.extend_from_slice(&2u32.to_be_bytes());
    Node::leaf(*b"mvhd", payload)
}

fn encoded() -> (Vec<u8>, Vec<Sample>, Vec<u8>) {
    encoded_scene(pattern, 22)
}

fn encoded_scene(scene: fn(usize) -> Picture, qp: u8) -> (Vec<u8>, Vec<Sample>, Vec<u8>) {
    let mut config = EncoderConfig::new(WIDTH, HEIGHT);
    config.gop_size = 16;
    config.min_keyint = 16;
    config.scenecut = 0;
    config.qp = qp;
    config.mbtree = false;
    config.bframes = 0;
    config.preset = Preset::Fast;
    config.framerate = 25.0;
    let mut encoder = Encoder::new(config).unwrap();
    let mut data = Vec::new();
    let mut samples = Vec::new();
    let (mut sps, mut pps) = (Vec::new(), Vec::new());
    for time in 0..FRAMES {
        let picture = scene(time);
        let planes = YuvPlanes::new(
            WIDTH,
            HEIGHT,
            &picture.y,
            &picture.u,
            &picture.v,
            WIDTH,
            WIDTH / 2,
        )
        .unwrap();
        let unit = encoder.encode_planes(&planes).unwrap();
        let mut size = 0u32;
        let mut sync = false;
        for nal in annexb_nals(&unit) {
            match nal[0] & 0x1f {
                7 if sps.is_empty() => sps = nal.to_vec(),
                8 if pps.is_empty() => pps = nal.to_vec(),
                kind @ (1 | 5) => {
                    sync |= kind == 5;
                    data.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                    data.extend_from_slice(nal);
                    size += 4 + nal.len() as u32;
                }
                _ => {}
            }
        }
        samples.push(Sample {
            offset: GENERATED,
            size,
            duration: 512,
            cts: 0,
            sync,
        });
    }
    (data, samples, avcc_record(&sps, &pps).unwrap())
}

fn write(
    path: &Path,
    avcc: Vec<u8>,
    data: &[u8],
    samples: Vec<Sample>,
    extra: Option<(OutTrack, Vec<u8>)>,
    colr: Option<Vec<u8>>,
    mov: bool,
) {
    let mut tracks = vec![OutTrack {
        node: video_trak(
            1,
            12_800,
            WIDTH,
            HEIGHT,
            (super::out_codec::Codec::H264, avcc),
            (colr, super::picture_format::HdrMetadata::default()),
            mov,
        ),
        samples,
        timescale: 12_800,
        pcm_frame: None,
        edits: vec![(2_560, 0)],
        ctts_signed: false,
    }];
    let mut generated: Vec<&[u8]> = vec![data];
    let audio_bytes;
    if let Some((track, bytes)) = extra {
        tracks.push(track);
        audio_bytes = bytes;
        generated.push(&audio_bytes);
    }
    let layout = Layout {
        ftyp: if mov {
            mp4::ftyp_box(*b"qt  ", &[b"qt  "])
        } else {
            mp4::ftyp_box(*b"isom", &[b"isom", b"avc1", b"mp41"])
        },
        moov: Node::parent(*b"moov", vec![mvhd(1_000)]),
        timescale: 1_000,
        duration: None,
    };
    mp4::write(&[Path::new("unused")], path, &layout, &tracks, &generated).unwrap();
}

pub(super) fn movie(path: &Path, scene: fn(usize) -> Picture, qp: u8) {
    let (data, samples, avcc) = encoded_scene(scene, qp);
    write(path, avcc, &data, samples, None, None, false);
}

pub(crate) fn fixture(path: &Path) {
    let (data, samples, avcc) = encoded();
    write(path, avcc, &data, samples, None, None, false);
}

#[cfg(unix)]
pub(super) fn bt709_fixture(path: &Path) {
    let (data, samples, avcc) = encoded();
    let colr = super::h264::bt709_colr();
    write(path, avcc, &data, samples, None, colr, false);
}

fn with_pcm(dir: &Path) -> (PathBuf, Vec<u8>) {
    let path = dir.join("talk.mov");
    let (data, samples, avcc) = encoded();
    let frames = 8_000 * 256 / 100;
    let audio: Vec<u8> = (0..frames)
        .flat_map(|index: u32| ((index as i16).wrapping_mul(37)).to_le_bytes())
        .collect();
    let chunks = audio
        .chunks(8_000)
        .map(|chunk| Sample {
            offset: GENERATED,
            size: chunk.len() as u32,
            duration: chunk.len() as u32 / 2,
            cts: 0,
            sync: true,
        })
        .collect();
    let track = OutTrack {
        node: super::video::pcm_trak(2, 8_000, 1, u64::from(frames), 1_000),
        samples: chunks,
        timescale: 8_000,
        pcm_frame: Some(2),
        edits: vec![(2_560, 0)],
        ctts_signed: false,
    };
    write(
        &path,
        avcc,
        &data,
        samples,
        Some((track, audio.clone())),
        None,
        true,
    );
    (path, audio)
}

pub(super) fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    if mse == 0.0 {
        99.0
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    }
}

pub(super) fn decode_all(path: &Path) -> Vec<(usize, Picture)> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 3, false).unwrap();
    let parts = clip
        .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
            let mut out = Vec::new();
            while let Some(item) = frames.next()? {
                out.push(item);
            }
            Ok(out)
        })
        .unwrap();
    parts.into_iter().flatten().collect()
}

fn fixture_in(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    fixture(&path);
    path
}

#[test]
fn lossless_444_streams_decode_to_the_exact_source_pictures() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let clip = Clip::open(&fixtures.join("tiny-h264-444.mp4")).unwrap();
    assert_eq!(clip.profile(), "H.264 High 4:4:4 Predictive");
    let lossless = decode_all(&fixtures.join("tiny-h264-444.mp4"));
    let source = decode_all(&fixtures.join("tiny-h264.mp4"));
    assert_eq!(lossless.len(), 4);
    for ((index, picture), (_, expected)) in lossless.iter().zip(&source) {
        assert_eq!(picture.y, expected.y, "frame {index} luma");
        assert_eq!(picture.u, expected.u, "frame {index} cb");
        assert_eq!(picture.v, expected.v, "frame {index} cr");
    }
}

#[test]
fn fixture_round_trips_through_the_decoder() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture_in(dir.path());
    let clip = Clip::open(&path).unwrap();
    assert_eq!((clip.width, clip.height), (WIDTH, HEIGHT));
    assert_eq!(clip.order.len(), FRAMES);
    assert_eq!(clip.profile(), "H.264 High");
    assert!((clip.fps() - 25.0).abs() < 0.01);
    let jobs = clip.range_jobs(&clip.order, 4, false).unwrap();
    assert_eq!(jobs.len(), 4);
    assert!(
        jobs.iter()
            .all(|job| job.first % 16 == 0 && job.emit.len() == 16)
    );
    let frames = decode_all(&path);
    assert_eq!(frames.len(), FRAMES);
    for (position, (index, picture)) in frames.iter().enumerate() {
        assert_eq!(*index, position);
        let source = pattern(position);
        let quality = psnr(&picture.y, &source.y);
        assert!(quality > 35.0, "frame {position}: {quality:.1} dB");
    }
}

#[test]
fn sparse_jobs_seek_to_keyframes() {
    let dir = tempfile::tempdir().unwrap();
    let clip = Clip::open(&fixture_in(dir.path())).unwrap();
    let jobs = clip.sparse_jobs(&[3, 40, 41, 60]).unwrap();
    let shape: Vec<(usize, usize, usize)> = jobs
        .iter()
        .map(|job| (job.first, job.last, job.emit.len()))
        .collect();
    assert_eq!(shape, vec![(0, 3, 1), (32, 41, 2), (48, 60, 1)]);
}

#[test]
fn reencoding_tools_write_decodable_mp4() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let cases = [
        ("video-crop", json!({ "aspect": "9:16" }), (60, 108)),
        (
            "video-crop",
            json!({ "x": 10, "y": 5, "width": 51, "height": 41 }),
            (50, 40),
        ),
        ("video-resize", json!({ "width": 100 }), (100, 56)),
        (
            "video-resize",
            json!({ "width": 64, "height": 64, "fit": "cover" }),
            (64, 64),
        ),
        (
            "video-resize",
            json!({ "height": 64, "speed": "quality" }),
            (114, 64),
        ),
        (
            "video-compress",
            json!({ "max_resolution": "360" }),
            (192, 108),
        ),
        ("video-compress", json!({ "bitrate": 150 }), (192, 108)),
        (
            "video-resize",
            json!({ "aspect": "1:1", "fit": "pad" }),
            (192, 192),
        ),
        (
            "video-resize",
            json!({ "width": 100, "height": 100, "fit": "pad" }),
            (100, 100),
        ),
        (
            "video-resize",
            json!({ "aspect": "1:1", "fit": "cover" }),
            (108, 108),
        ),
        (
            "video-fade",
            json!({ "fade_in": 0.5, "fade_out": 0.5 }),
            (192, 108),
        ),
        ("video-converter", json!({ "format": "mov" }), (192, 108)),
    ];
    for (position, (tool, extra, size)) in cases.into_iter().enumerate() {
        let mut args = extra.as_object().cloned().unwrap();
        args.insert("input".to_owned(), json!(input));
        let ext = if tool == "video-converter" {
            "mov"
        } else {
            "mp4"
        };
        let target = dir.path().join(format!("out-{position}.{ext}"));
        args.insert("output".to_owned(), json!(target));
        let output = ok(tool, Value::Object(args));
        assert_eq!(output.data["width"], json!(size.0), "{tool}");
        assert_eq!(output.data["height"], json!(size.1), "{tool}");
        let clip = Clip::open(&target).unwrap();
        assert_eq!((clip.width, clip.height), size, "{tool}");
        assert_eq!(clip.order.len(), FRAMES, "{tool}");
        assert!(
            (clip.duration() - 2.56).abs() < 0.01,
            "{tool}: {}",
            clip.duration()
        );
        let decoded = decode_all(&target);
        assert_eq!(decoded.len(), FRAMES, "{tool}");
    }
}

#[test]
fn resized_frames_keep_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let target = dir.path().join("same.mp4");
    ok(
        "video-converter",
        json!({ "input": input, "quality": "best", "output": target }),
    );
    for (position, (_, picture)) in decode_all(&target).iter().enumerate() {
        let quality = psnr(&picture.y, &pattern(position).y);
        assert!(quality > 32.0, "frame {position}: {quality:.1} dB");
    }
}

#[test]
fn padded_frames_keep_the_picture_between_black_bars() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let target = dir.path().join("square.mp4");
    ok(
        "video-resize",
        json!({ "input": input, "aspect": "1:1", "fit": "pad", "quality": "best", "output": target }),
    );
    for (position, (_, picture)) in decode_all(&target).iter().enumerate() {
        let bar = &picture.y[..192 * 40];
        assert!(
            bar.iter().all(|value| value.abs_diff(16) <= 2),
            "frame {position}"
        );
        let middle = &picture.y[192 * 42..192 * 150];
        let original = &pattern(position).y[..192 * 108];
        let quality = psnr(middle, original);
        assert!(quality > 30.0, "frame {position}: {quality:.1} dB");
    }
}

#[test]
fn blurred_backdrops_fill_the_bars_with_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let blurred = dir.path().join("social.mp4");
    let covered = dir.path().join("cover.mp4");
    let output = ok(
        "video-resize",
        json!({ "input": input, "aspect": "9:16", "fit": "blur", "width": 108, "output": blurred }),
    );
    assert_eq!(
        (output.data["width"].clone(), output.data["height"].clone()),
        (json!(108), json!(192))
    );
    ok(
        "video-resize",
        json!({ "input": input, "aspect": "9:16", "fit": "cover", "width": 108, "output": covered }),
    );
    let edge = |picture: &Picture| {
        picture.y[..108 * 60]
            .chunks(108)
            .flat_map(|row| row.windows(2).map(|pair| pair[0].abs_diff(pair[1])))
            .max()
            .unwrap_or(0)
    };
    let sharp = decode_all(&covered);
    let mut softened = false;
    for (position, (_, picture)) in decode_all(&blurred).iter().enumerate() {
        let bar = &picture.y[..108 * 60];
        let mean = bar.iter().map(|value| f64::from(*value)).sum::<f64>() / bar.len() as f64;
        assert!(mean > 40.0, "frame {position}: {mean:.1}");
        let (soft, crisp) = (edge(picture), edge(&sharp[position].1));
        assert!(soft <= crisp + 1, "frame {position}: {soft} vs {crisp}");
        softened |= soft * 2 < crisp;
    }
    assert!(softened);
}

#[test]
fn faded_videos_start_and_end_dark_with_the_sound() {
    let dir = tempfile::tempdir().unwrap();
    let (input, _) = with_pcm(dir.path());
    let target = dir.path().join("faded.mov");
    let output = ok(
        "video-fade",
        json!({ "input": input, "fade_in": 0.6, "fade_out": 0.6, "quality": "best", "output": target }),
    );
    assert_eq!(output.data["audio"], json!("faded"));
    let decoded = decode_all(&target);
    assert_eq!(decoded.len(), FRAMES);
    let mean = |picture: &Picture| {
        picture.y.iter().map(|value| f64::from(*value)).sum::<f64>() / picture.y.len() as f64
    };
    assert!(mean(&decoded[0].1) < 20.0, "{}", mean(&decoded[0].1));
    assert!(
        mean(&decoded[FRAMES - 1].1) < 30.0,
        "{}",
        mean(&decoded[FRAMES - 1].1)
    );
    let middle = FRAMES / 2;
    let quality = psnr(&decoded[middle].1.y, &pattern(middle).y);
    assert!(quality > 30.0, "{quality:.1} dB");
    let clip = Clip::open(&target).unwrap();
    let sound = clip
        .movie
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .expect("the faded video keeps its sound");
    assert_eq!(&sound.codec, b"mp4a");
    let seconds = sound
        .samples
        .iter()
        .map(|sample| f64::from(sample.duration))
        .sum::<f64>()
        / f64::from(sound.timescale);
    let priming = 1_024.0 / f64::from(sound.timescale);
    assert!((seconds - priming - 2.56).abs() < 0.05, "{seconds}");
}

#[test]
fn color_grades_follow_the_standard_formulas() {
    use super::grade::Grade;
    let lift = Grade::new(0.05, 1.1, 1.2, 1.0).unwrap();
    let (luma, chroma) = (lift.luma.unwrap(), lift.chroma.unwrap());
    assert_eq!((luma[0], luma[128], luma[255]), (0, 141, 255));
    assert_eq!((chroma[0], chroma[128], chroma[200]), (0, 128, 214));
    let darker = Grade::new(-0.2, 1.0, 1.0, 1.0).unwrap();
    assert_eq!(darker.luma.unwrap()[128], 77);
    assert!(darker.chroma.is_none());
    let gamma = Grade::new(0.0, 1.0, 1.0, 0.5).unwrap().luma.unwrap();
    assert_eq!((gamma[64], gamma[128], gamma[255]), (16, 64, 255));
    let gray = Grade::new(0.0, 1.0, 0.0, 1.0).unwrap();
    assert!(gray.luma.is_none());
    assert!(gray.chroma.unwrap().iter().all(|value| *value == 128));
    assert!(Grade::new(0.0, 1.0, 1.0, 1.0).is_none());
}

#[test]
fn captions_parse_srt_and_webvtt() {
    use super::captions::{Cue, parse};
    let srt = parse(
        "\u{feff}1\r\n00:00:00,500 --> 00:00:01,500\r\n<i>Hello</i> &amp; bye\r\n\r\n2\r\n00:00:02,000 --> 00:00:02,800\r\nSecond\r\nline\r\n",
    );
    assert_eq!(
        srt,
        vec![
            Cue {
                start: 0.5,
                end: 1.5,
                text: "Hello & bye".to_owned()
            },
            Cue {
                start: 2.0,
                end: 2.8,
                text: "Second\nline".to_owned()
            },
        ]
    );
    let vtt = parse(
        "WEBVTT\n\nintro\n00:00.200 --> 00:00.800 align:start\n{\\an8}Hi\n\n01:00:00.000 --> 01:00:01.000\nLate\n",
    );
    assert_eq!(vtt.len(), 2);
    assert_eq!(
        (vtt[0].start, vtt[0].end, vtt[0].text.as_str()),
        (0.2, 0.8, "Hi")
    );
    assert!((vtt[1].start - 3_600.0).abs() < 1e-9);
    assert_eq!(parse("nothing here"), Vec::<Cue>::new());
}

#[test]
fn burned_captions_show_only_during_their_cues() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let srt = dir.path().join("c.srt");
    std::fs::write(&srt, "1\n00:00:00,400 --> 00:00:01,000\nHELLO\n").unwrap();
    let target = dir.path().join("burned.mp4");
    let output = ok(
        "video-subtitles",
        json!({ "input": input, "subtitles": srt, "size": 14, "box": true, "quality": "best", "output": target }),
    );
    assert_eq!(output.data["cues"], json!(1));
    let plain = dir.path().join("plain.mp4");
    ok(
        "video-converter",
        json!({ "input": input, "quality": "best", "output": plain }),
    );
    let baseline = decode_all(&plain);
    let decoded = decode_all(&target);
    assert_eq!(decoded.len(), FRAMES);
    let bright = |picture: &Picture, original: &Picture| {
        picture.y[192 * 60..]
            .iter()
            .zip(&original.y[192 * 60..])
            .filter(|(now, before)| now.abs_diff(**before) > 40)
            .count()
    };
    let fps = FRAMES as f64 / 2.56;
    for (position, (_, picture)) in decoded.iter().enumerate() {
        let time = position as f64 / fps;
        let changed = bright(picture, &baseline[position].1);
        if (0.45..0.95).contains(&time) {
            assert!(changed > 200, "frame {position}: {changed}");
        } else if !(0.35..1.05).contains(&time) {
            assert!(changed < 20, "frame {position}: {changed}");
        }
    }
}

#[test]
fn caption_tracks_carry_the_cue_text() {
    let dir = tempfile::tempdir().unwrap();
    let (input, _) = with_pcm(dir.path());
    let srt = dir.path().join("c.srt");
    std::fs::write(
        &srt,
        "1\n00:00:00,500 --> 00:00:01,500\nCaf\u{e9} \u{201c}quoted\u{201d}\n",
    )
    .unwrap();
    let target = dir.path().join("subtitled.mov");
    ok(
        "video-subtitles",
        json!({ "input": input, "subtitles": srt, "mode": "track", "output": target }),
    );
    let movie = super::video::open_movie(&target).unwrap();
    let text = movie
        .tracks
        .iter()
        .find(|track| &track.codec == b"tx3g")
        .expect("a mov_text track");
    assert_eq!(text.samples.len(), 3);
    assert_eq!(text.samples[1].duration, 1_000);
    let bytes = std::fs::read(&target).unwrap();
    let needle = "Caf\u{e9} \u{201c}quoted\u{201d}".as_bytes();
    assert!(bytes.windows(needle.len()).any(|window| window == needle));
    assert_eq!(
        movie.tracks.iter().filter(|track| track.is_audio()).count(),
        1
    );
    assert_eq!(decode_all(&target).len(), FRAMES);
}

#[test]
fn rotated_videos_come_out_upright() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let rotated = dir.path().join("rotated.mp4");
    ok(
        "video-rotate",
        json!({ "input": input, "rotate": "90", "output": rotated }),
    );
    let clip = Clip::open(&rotated).unwrap();
    assert_eq!((clip.width, clip.height), (HEIGHT, WIDTH));
    let still = dir.path().join("still.png");
    ok(
        "video-frames",
        json!({ "input": rotated, "at": ["0"], "output": still }),
    );
    let image = image::open(&still).unwrap().to_luma8();
    assert_eq!(image.dimensions(), (HEIGHT as u32, WIDTH as u32));
    let source = pattern(0);
    let bright = |x: usize, y: usize| source.y[y * WIDTH + x];
    let (x, y) = (20, 40);
    assert_eq!(bright(x, y), 235);
    let turned = image.get_pixel((HEIGHT - 1 - y) as u32, x as u32)[0];
    assert!(turned > 220, "box pixel is {turned}");
    let upright = dir.path().join("upright.mp4");
    ok(
        "video-converter",
        json!({ "input": rotated, "output": upright }),
    );
    let clip = Clip::open(&upright).unwrap();
    assert_eq!((clip.width, clip.height), (HEIGHT, WIDTH));
}

#[test]
fn audio_is_copied_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let (input, audio) = with_pcm(dir.path());
    let output = ok(
        "video-converter",
        json!({ "input": input, "output": dir.path().join("out/") }),
    );
    assert_eq!(output.data["container"], json!("mov"));
    assert_eq!(output.data["audio"], json!("copied"));
    let path = output.files[0].clone();
    let movie = mp4::read(&path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let copied: Vec<u8> = track
        .samples
        .iter()
        .flat_map(|sample| {
            bytes[sample.offset as usize..(sample.offset + u64::from(sample.size)) as usize]
                .to_vec()
        })
        .collect();
    assert_eq!(copied, audio);
    let reencoded = ok(
        "video-converter",
        json!({ "input": input, "format": "mp4", "output": dir.path().join("x.mp4") }),
    );
    assert_eq!(reencoded.data["audio"], json!("re-encoded"));
    let written = mp4::read(&reencoded.files[0]).unwrap();
    let sound = written
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .unwrap();
    assert_eq!(&sound.codec, b"mp4a");
    let silent = ok(
        "video-converter",
        json!({ "input": input, "format": "mp4", "audio": "drop", "output": dir.path().join("silent.mp4") }),
    );
    assert_eq!(silent.data["audio"], json!("removed"));
}

#[test]
fn unsupported_streams_are_refused_up_front() {
    let dir = tempfile::tempdir().unwrap();
    let fake = crate::tools::media::video::tests::fixture(dir.path());
    let message = invalid_message(
        "video-frames",
        json!({ "input": fake, "output": dir.path().join("f") }),
    );
    assert!(message.contains("avcC"), "{message}");
    let (data, samples, mut avcc) = encoded();
    avcc[1] = 118;
    let sps_at = 8;
    avcc[sps_at + 1] = 118;
    let odd = dir.path().join("mvc.mp4");
    write(&odd, avcc, &data, samples, None, None, false);
    let message = invalid_message(
        "video-thumbnails",
        json!({ "input": odd, "output": dir.path().join("t.jpg") }),
    );
    assert!(message.contains("Multiview High"), "{message}");
    let text = dir.path().join("notes.mp4");
    std::fs::write(&text, b"plain text").unwrap();
    invalid_message("video-compress", json!({ "input": text }));
}

#[test]
fn frame_tools_respect_limits_and_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let message = invalid_message(
        "video-frames",
        json!({ "input": input, "every": 0.04, "max_frames": 10, "output": dir.path().join("many") }),
    );
    assert!(message.contains("max_frames"), "{message}");
    invalid_message(
        "video-frames",
        json!({ "input": input, "at": ["9"], "output": dir.path().join("late") }),
    );
    invalid_message(
        "video-frames",
        json!({ "input": input, "at": ["x"], "output": dir.path().join("bad") }),
    );
    invalid_message(
        "video-frames",
        json!({ "input": input, "every": 1, "every_frame": 2, "output": dir.path().join("both") }),
    );
    invalid_message("video-to-gif", json!({ "input": input, "start": 5 }));
    invalid_message(
        "video-crop",
        json!({ "input": input, "width": 400, "height": 20 }),
    );
    invalid_message("video-crop", json!({ "input": input }));
    let all = ok(
        "video-frames",
        json!({ "input": input, "every_frame": 1, "format": "jpg", "output": dir.path().join("all") }),
    );
    assert_eq!(all.files.len(), FRAMES);
    let first = image::open(&all.files[0]).unwrap();
    assert_eq!(
        (first.width(), first.height()),
        (WIDTH as u32, HEIGHT as u32)
    );
}

#[test]
fn gif_and_webp_animations_decode() {
    use image::AnimationDecoder as _;
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let gif = dir.path().join("clip.gif");
    let output = ok(
        "video-to-gif",
        json!({ "input": input, "fps": 10, "width": 96, "output": gif }),
    );
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
        std::fs::File::open(&gif).unwrap(),
    ))
    .unwrap();
    let frames = decoder.into_frames().collect_frames().unwrap();
    assert_eq!(
        frames.len(),
        output.data["frames"].as_u64().unwrap() as usize
    );
    assert_eq!(frames.len(), 26);
    let total: u32 = frames
        .iter()
        .map(|frame| {
            let (numer, denom) = frame.delay().numer_denom_ms();
            numer / denom
        })
        .sum();
    assert!((2550..=2570).contains(&total), "{total} ms");
    assert_eq!(frames[0].buffer().dimensions(), (96, 54));
    let webp = dir.path().join("clip.webp");
    ok(
        "video-converter",
        json!({ "input": input, "format": "webp", "width": 64, "fps": 4, "output": webp }),
    );
    let decoder = image::codecs::webp::WebPDecoder::new(std::io::BufReader::new(
        std::fs::File::open(&webp).unwrap(),
    ))
    .unwrap();
    let frames = decoder.into_frames().collect_frames().unwrap();
    assert_eq!(frames.len(), 11);
    assert_eq!(frames[0].buffer().dimensions(), (64, 36));
}

#[test]
fn thumbnails_fill_the_grid() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let sheet = dir.path().join("sheet.png");
    let output = ok(
        "video-thumbnails",
        json!({ "input": input, "columns": 3, "rows": 2, "tile_width": 64, "gap": 2, "output": sheet }),
    );
    assert_eq!(output.data["tiles"], json!(6));
    let image = image::open(&sheet).unwrap();
    assert_eq!(
        (image.width(), image.height()),
        (3 * 64 + 4 * 2, 2 * 36 + 3 * 2)
    );
}

#[test]
fn times_parse_and_print() {
    assert_eq!(parse_time("1.5"), Some(1.5));
    assert_eq!(parse_time("1:05"), Some(65.0));
    assert_eq!(parse_time("1:02:03.5"), Some(3_723.5));
    assert_eq!(parse_time("1:75"), None);
    assert_eq!(parse_time("-1"), None);
    assert_eq!(parse_time("a:b"), None);
    assert_eq!(clock(5.25), "0:05.3");
    assert_eq!(clock(65.0), "1:05");
    assert_eq!(clock(3_723.0), "1:02:03");
}

fn red_corner(picture: &Picture) -> bool {
    let chroma = picture.width.div_ceil(2);
    let rows = picture.height.div_ceil(2);
    let mean = |x0: usize, y0: usize| {
        let mut sum = 0u32;
        for y in y0..y0 + 3 {
            for x in x0..x0 + 3 {
                sum += u32::from(picture.v[y * chroma + x]);
            }
        }
        sum / 9
    };
    mean(1, 1) > 180 && mean(chroma - 4, rows - 4) < 150
}

fn assert_close_to_reference(name: &str, luma: &[u8], reference: &[u8]) {
    assert_eq!(luma.len(), reference.len(), "{name}");
    let largest = luma
        .iter()
        .zip(reference)
        .map(|(decoded, expected)| decoded.abs_diff(*expected))
        .max()
        .unwrap_or(0);
    let squared: f64 = luma
        .iter()
        .zip(reference)
        .map(|(decoded, expected)| f64::from(decoded.abs_diff(*expected)).powi(2))
        .sum::<f64>()
        / luma.len() as f64;
    let psnr = 10.0 * (255.0 * 255.0 / squared.max(1e-9)).log10();
    assert!(
        largest <= 3 && psnr >= 45.0,
        "{name}: max {largest}, {psnr:.1} dB"
    );
}

#[test]
fn mpeg1_and_mpeg2_decode_in_display_order_from_every_container() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let cases = [
        ("tiny-mpeg2.mkv", "tiny-mpeg2-luma.raw", "MPEG-2 Video"),
        ("tiny-mpeg2.mov", "tiny-mpeg2-luma.raw", "MPEG-2 Video"),
        ("tiny-mpeg2.mp4", "tiny-mpeg2-luma.raw", "MPEG-2 Video"),
        ("tiny-mpeg2.avi", "tiny-mpeg2-luma.raw", "MPEG-2 Video"),
        ("tiny-mpeg1.avi", "tiny-mpeg1-luma.raw", "MPEG-1 Video"),
    ];
    for (name, reference, profile) in cases {
        let path = fixtures.join(name);
        let reference = std::fs::read(fixtures.join(reference)).unwrap();
        let clip = Clip::open(&path).unwrap();
        assert!(
            clip.profile().starts_with(profile),
            "{name}: {}",
            clip.profile()
        );
        assert_eq!((clip.width, clip.height), (96, 64), "{name}");
        let frames = decode_all(&path);
        assert_eq!(frames.len(), 18, "{name}");
        for (position, (_, picture)) in frames.iter().enumerate() {
            let expected = &reference[position * 96 * 64..(position + 1) * 96 * 64];
            assert_close_to_reference(&format!("{name} frame {position}"), &picture.y, expected);
        }
        for (position, &index) in clip.order.iter().enumerate() {
            let jobs = clip.sparse_jobs(&[index]).unwrap();
            let parts = clip
                .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                    let mut out = Vec::new();
                    while let Some(item) = frames.next()? {
                        out.push(item);
                    }
                    Ok(out)
                })
                .unwrap();
            let alone: Vec<_> = parts.into_iter().flatten().collect();
            assert_eq!(alone.len(), 1, "{name} frame {position} alone");
            let expected = &reference[position * 96 * 64..(position + 1) * 96 * 64];
            assert_close_to_reference(
                &format!("{name} frame {position} alone"),
                &alone[0].1.y,
                expected,
            );
        }
    }
}

#[test]
fn vp8_decodes_exactly_like_the_reference_from_webm_mkv_and_avi() {
    use sha2::{Digest, Sha256};
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in ["tiny-vp8.webm", "tiny-vp8.mkv", "tiny-vp8.avi"] {
        let path = fixtures.join(name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), "VP8", "{name}");
        assert_eq!((clip.width, clip.height), (65, 49), "{name}");
        let frames = decode_all(&path);
        assert_eq!(frames.len(), 24, "{name}");
        let mut hash = Sha256::new();
        for (_, picture) in &frames {
            hash.update(&picture.y);
            hash.update(&picture.u);
            hash.update(&picture.v);
        }
        let expected: [u8; 32] = [
            0xc9, 0x75, 0x0d, 0x0c, 0x54, 0x31, 0xb4, 0x7e, 0x94, 0x85, 0x2a, 0x37, 0x3f, 0xfb,
            0xa9, 0x59, 0x02, 0x48, 0xab, 0xd5, 0x27, 0xc5, 0xa1, 0x0a, 0xa1, 0x1c, 0xf9, 0xda,
            0x5d, 0xab, 0xf8, 0xc3,
        ];
        assert_eq!(hash.finalize().as_slice(), expected, "{name}");
    }
}

#[test]
fn motion_jpeg_decodes_the_same_from_avi_mov_and_mkv() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let expected = std::fs::read(fixtures.join("tiny-mjpeg-luma.raw")).unwrap();
    let mut first = None;
    for name in ["tiny-mjpeg.avi", "tiny-mjpeg.mov", "tiny-mjpeg.mkv"] {
        let path = fixtures.join(name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), "Motion JPEG", "{name}");
        assert_eq!((clip.width, clip.height), (65, 49), "{name}");
        let frames = decode_all(&path);
        assert_eq!(frames.len(), 3, "{name}");
        assert_eq!(frames[0].1.y.len(), expected.len(), "{name}");
        assert!(
            frames[0]
                .1
                .y
                .iter()
                .zip(&expected)
                .all(|(decoded, reference)| decoded.abs_diff(*reference) <= 1),
            "{name} luma is more than 1 away from the reference"
        );
        let pictures: Vec<_> = frames
            .iter()
            .map(|(_, picture)| (picture.y.clone(), picture.u.clone(), picture.v.clone()))
            .collect();
        match &first {
            Some(first) => assert_eq!(first, &pictures, "{name}"),
            None => first = Some(pictures),
        }
    }
}

#[test]
fn odd_sized_sources_reencode_to_even_upright_pictures() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let dir = tempfile::tempdir().unwrap();
    let captions = dir.path().join("captions.srt");
    std::fs::write(&captions, "1\n00:00:00,100 --> 00:00:00,700\nHi\n").unwrap();
    let cases = [
        ("video-compress", json!({}), 20, 0.8),
        ("video-resize", json!({ "width": 61 }), 20, 0.8),
        (
            "video-fade",
            json!({ "fade_in": 0, "fade_out": 0.2 }),
            20,
            0.8,
        ),
        ("video-adjust", json!({ "contrast": 1.1 }), 20, 0.8),
        ("video-subtitles", json!({ "subtitles": captions }), 20, 0.8),
        ("video-watermark", json!({ "text": "hi" }), 20, 0.8),
        ("video-stabilize", json!({}), 20, 0.8),
        ("video-denoise", json!({}), 20, 0.8),
        ("video-reverse", json!({}), 20, 0.8),
        ("video-fps", json!({ "fps": 10 }), 8, 0.8),
    ];
    for source in ["odd-h264-444.mp4", "odd-prores-422.mov"] {
        let input = fixtures.join(source);
        let clip = Clip::open(&input).unwrap();
        assert_eq!((clip.width, clip.height), (97, 55), "{source}");
        for (position, (tool, extra, frames, seconds)) in cases.iter().enumerate() {
            let mut args = extra.as_object().cloned().unwrap();
            args.insert("input".to_owned(), json!(input));
            let target = dir.path().join(format!("{position}-{source}.mp4"));
            args.insert("output".to_owned(), json!(target));
            let output = ok(tool, Value::Object(args));
            let clip = Clip::open(&target).unwrap();
            let (width, height) = (clip.width, clip.height);
            assert!(
                width % 2 == 0 && height % 2 == 0,
                "{source} {tool}: {width}x{height}"
            );
            if let Some(reported) = output.data["width"].as_u64() {
                assert_eq!(reported, width as u64, "{source} {tool}");
                assert_eq!(output.data["height"], json!(height), "{source} {tool}");
            }
            assert_eq!(clip.order.len(), *frames, "{source} {tool}");
            assert!(
                (clip.duration() - seconds).abs() < 0.05,
                "{source} {tool}: {}",
                clip.duration()
            );
            let decoded = decode_all(&target);
            assert!(red_corner(&decoded[0].1), "{source} {tool}");
        }
    }
}

#[test]
fn in_band_h264_with_size_changes_reencodes_to_the_dominant_size() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("video-compress", json!({})),
        ("video-resize", json!({ "width": 64 })),
        ("video-reverse", json!({})),
        ("video-fps", json!({ "fps": 10 })),
    ];
    let sources = [
        ("chrome-h264.webm", (128, 72), 40, 1.6, 20),
        ("annexb-h264.avi", (96, 72), 20, 0.8, 0),
    ];
    for (source, size, frames, seconds, sample) in sources {
        let input = fixtures.join(source);
        let clip = Clip::open(&input).unwrap();
        assert_eq!((clip.width, clip.height), size, "{source}");
        assert_eq!(clip.order.len(), frames, "{source}");
        assert!((clip.duration() - seconds).abs() < 0.05, "{source}");
        let decoded = decode_all(&input);
        assert_eq!(decoded.len(), frames, "{source}");
        assert!(
            decoded
                .iter()
                .all(|(_, picture)| (picture.width, picture.height) == size),
            "{source}"
        );
        assert!(red_corner(&decoded[sample].1), "{source}");
        for (position, (tool, extra)) in cases.iter().enumerate() {
            let mut args = extra.as_object().cloned().unwrap();
            args.insert("input".to_owned(), json!(input));
            let target = dir.path().join(format!("{position}-{source}.mp4"));
            args.insert("output".to_owned(), json!(target));
            ok(tool, Value::Object(args));
            let clip = Clip::open(&target).unwrap();
            assert!(
                (clip.duration() - seconds).abs() < 0.08,
                "{source} {tool}: {}",
                clip.duration()
            );
            if *tool != "video-resize" {
                assert_eq!((clip.width, clip.height), size, "{source} {tool}");
            }
        }
    }
    let first = &decode_all(&fixtures.join("chrome-h264.webm"))[0].1;
    let luma = |x: usize, y: usize| first.y[y * first.width + x];
    assert!(luma(4, 36) < 24, "the narrower first frame is pillarboxed");
    assert!(red_corner_at(first, 16), "and keeps its aspect ratio");
}

fn red_corner_at(picture: &Picture, x: usize) -> bool {
    let chroma = picture.width.div_ceil(2);
    let column = x / 2 + 2;
    picture.v[2 * chroma + column] > 180
}

#[test]
fn memory_budget_scales_with_installed_memory_and_shrinks_to_free_memory() {
    let floor = 1600 << 20;
    assert_eq!(super::h264::memory_budget(None, 0), floor);
    assert_eq!(super::h264::memory_budget(Some(u64::MAX), 0), floor);
    assert_eq!(super::h264::memory_budget(Some(1 << 30), 0), 768 << 20);
    assert_eq!(super::h264::memory_budget(None, 4 << 30), floor);
    assert_eq!(super::h264::memory_budget(None, 24 << 30), 6 << 30);
    assert_eq!(super::h264::memory_budget(Some(4 << 30), 24 << 30), 3 << 30);
    assert_eq!(
        super::h264::memory_budget(Some(u64::MAX), 64 << 30),
        16 << 30
    );
}

#[test]
fn retire_never_drops_the_last_worker() {
    let active = std::sync::atomic::AtomicUsize::new(3);
    assert!(super::h264::retire(&active));
    assert!(super::h264::retire(&active));
    assert!(!super::h264::retire(&active));
    assert_eq!(active.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn workers_retire_under_low_memory_and_the_last_one_finishes_every_job() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture_in(dir.path());
    let clip = Clip::open(&path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 4, false).unwrap();
    assert_eq!(jobs.len(), 4);
    let threads = std::sync::Mutex::new(std::collections::HashSet::new());
    let low = || Some(100 << 20);
    let parts = clip
        .run_with(
            &jobs,
            4,
            &|_, frames: &mut Frames<'_>| {
                threads.lock().unwrap().insert(std::thread::current().id());
                let mut out = Vec::new();
                while let Some((index, _)) = frames.next()? {
                    out.push(index);
                }
                Ok(out)
            },
            &low,
        )
        .unwrap();
    assert_eq!(threads.lock().unwrap().len(), 1);
    let decoded: Vec<usize> = parts.into_iter().flatten().collect();
    assert_eq!(decoded, (0..FRAMES).collect::<Vec<_>>());
}

#[test]
fn hardware_speed_encodes_every_frame_with_or_without_a_media_engine() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mp4");
    fixture(&input);
    let target = dir.path().join("out.mp4");
    let output = ok(
        "video-compress",
        json!({ "input": input, "speed": "hardware", "output": target }),
    );
    let encoder = output.data["video_encoder"].as_str().unwrap();
    assert!(["hardware", "software"].contains(&encoder), "{encoder}");
    assert_eq!(
        encoder == "hardware",
        cfg!(target_os = "macos") && super::h264::hardware("hardware", WIDTH, HEIGHT)
    );
    let decoded = decode_all(&target);
    assert_eq!(decoded.len(), FRAMES);
    let software = ok(
        "video-compress",
        json!({ "input": input, "output": dir.path().join("software.mp4") }),
    );
    assert_eq!(software.data["video_encoder"], json!("software"));
}

#[test]
fn frames_and_sheets_write_raw_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let png = ok(
        "video-frames",
        json!({ "input": input, "at": ["1"], "output": dir.path().join("frame.png") }),
    );
    let reference = image::open(&png.files[0]).unwrap().to_rgb8();
    for (name, format) in [
        ("frame.qoi", "qoi"),
        ("frame.ppm", "pnm"),
        ("frame.pam", "pnm"),
        ("frame.ff", "farbfeld"),
    ] {
        let target = dir.path().join(name);
        let output = ok(
            "video-frames",
            json!({ "input": input, "at": ["1"], "output": target }),
        );
        assert_eq!(output.data["format"], json!(format), "{name}");
        assert_eq!(output.files, vec![target.clone()]);
        let bytes = std::fs::read(&target).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (WIDTH as u32, HEIGHT as u32));
        assert!(decoded == reference, "{name} pixels differ from the PNG");
    }
    let qoi = std::fs::read(dir.path().join("frame.qoi")).unwrap();
    assert!(qoi.starts_with(b"qoif"));
    assert!(
        std::fs::read(dir.path().join("frame.ppm"))
            .unwrap()
            .starts_with(b"P6")
    );
    let folder = ok(
        "video-frames",
        json!({ "input": input, "every_frame": 32, "format": "qoi", "output": dir.path().join("raw") }),
    );
    assert_eq!(folder.files.len(), 2);
    assert!(
        folder
            .files
            .iter()
            .all(|path| path.extension().unwrap() == "qoi")
    );
    let message = invalid_message(
        "video-frames",
        json!({ "input": input, "at": ["1"], "output": dir.path().join("frame.tga") }),
    );
    assert!(message.contains(".qoi"), "{message}");
    let sheet_png = ok(
        "video-thumbnails",
        json!({ "input": input, "columns": 2, "rows": 1, "tile_width": 64, "output": dir.path().join("sheet.png") }),
    );
    let sheet_pnm = ok(
        "video-thumbnails",
        json!({ "input": input, "columns": 2, "rows": 1, "tile_width": 64, "output": dir.path().join("sheet.ppm") }),
    );
    assert_eq!(sheet_pnm.data["format"], json!("pnm"));
    let expected = image::open(&sheet_png.files[0]).unwrap().to_rgb8();
    let actual = image::open(&sheet_pnm.files[0]).unwrap().to_rgb8();
    assert!(
        actual == expected,
        "the PNM sheet differs from the PNG sheet"
    );
    let sheet_qoi = ok(
        "video-thumbnails",
        json!({ "input": input, "columns": 2, "rows": 1, "tile_width": 64, "format": "qoi", "output": dir.path().join("sheets/") }),
    );
    assert_eq!(sheet_qoi.files[0].extension().unwrap(), "qoi");
}

#[test]
fn segment_counts_follow_the_length_of_the_clip() {
    let seconds = |length: usize| super::h264::segment_count(length * 25, 25.0);
    assert_eq!(
        [0, 1, 4, 20, 32, 100, 160, 300, 640, 7_200].map(seconds),
        [1, 1, 2, 10, 16, 16, 16, 30, 64, 64]
    );
}

#[test]
fn compress_aims_for_a_target_file_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture_in(dir.path());
    let target = dir.path().join("sized.mp4");
    let output = ok(
        "video-compress",
        json!({ "input": input, "target_size": 0.03, "output": target }),
    );
    assert_eq!(output.data["frames"], json!(FRAMES));
    let bytes = std::fs::metadata(&target).unwrap().len();
    assert!(bytes <= 33_000, "{bytes} bytes for a 30 kB target");
    assert!(bytes >= 12_000, "{bytes} bytes for a 30 kB target");
    let tiny = invalid_message(
        "video-compress",
        json!({ "input": input, "target_size": 0.01, "output": dir.path().join("tiny.mp4") }),
    );
    assert!(tiny.contains("too small"), "{tiny}");
    let both = invalid_message(
        "video-compress",
        json!({ "input": input, "target_size": 0.03, "bitrate": 200, "output": dir.path().join("both.mp4") }),
    );
    assert!(both.contains("not both"), "{both}");
}
