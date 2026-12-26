use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn invalid_message(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid, "{error:#}");
    format!("{error:#}")
}

fn clip_in(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    super::h264_fixture(&path);
    path
}

#[test]
fn prores_is_written_to_mov_only() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let target = dir.path().join("out.mp4");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "prores", "output": target }),
    );
    assert!(
        message.contains("ProRes") && message.contains(".mov"),
        "{message}"
    );
    assert!(!target.exists());
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "format": "mkv" }),
    );
    assert!(message.contains("HEVC"), "{message}");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "prores_profile": "422" }),
    );
    assert!(message.contains("prores_profile"), "{message}");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "format": "gif" }),
    );
    assert!(message.contains("hevc"), "{message}");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn hevc_and_prores_are_refused_off_macos() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for (tool, codec, name, file) in [
        ("video-converter", "hevc", "HEVC", "hevc.mp4"),
        ("video-converter", "prores", "ProRes 422 HQ", "prores.mov"),
        ("video-compress", "hevc", "HEVC", "small.mp4"),
    ] {
        let target = dir.path().join(file);
        let message = invalid_message(
            tool,
            json!({ "input": input, "codec": codec, "output": target }),
        );
        assert!(message.contains(name), "{message}");
        assert!(message.contains("macOS"), "{message}");
        assert!(message.contains(std::env::consts::OS), "{message}");
        assert!(!target.exists(), "{file}");
    }
}

#[cfg(target_os = "macos")]
fn decoded_frames(path: &Path) -> Vec<super::h264::Picture> {
    use super::h264::{Clip, Frames};
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(target_os = "macos")]
fn luma_psnr(a: &super::h264::Picture, b: &super::h264::Picture) -> f64 {
    let mse =
        a.y.iter()
            .zip(&b.y)
            .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
            .sum::<f64>()
            / a.y.len() as f64;
    10.0 * (255.0 * 255.0 / mse.max(1e-9)).log10()
}

fn inspect(path: &Path) -> Value {
    run("video-inspector", json!({ "input": path }))
        .unwrap()
        .data
}

#[cfg(target_os = "macos")]
fn sample_entry(path: &Path) -> [u8; 4] {
    super::mp4::read(path)
        .unwrap()
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap()
        .codec
}

#[cfg(target_os = "macos")]
#[test]
fn hevc_encodes_through_videotoolbox_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let source = decoded_frames(&input);
    let mp4 = dir.path().join("hevc.mp4");
    let mov = dir.path().join("hevc.mov");
    let converted = run(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "output": mp4 }),
    )
    .unwrap()
    .data;
    let compressed = run(
        "video-compress",
        json!({ "input": input, "codec": "hevc", "output": mov }),
    )
    .unwrap()
    .data;
    for (path, data) in [(&mp4, &converted), (&mov, &compressed)] {
        assert_eq!(data["video_codec"], "HEVC Main", "{data}");
        assert_eq!(data["video_encoder"], "videotoolbox", "{data}");
        assert_eq!(data["frames"], 64, "{data}");
        assert_eq!(sample_entry(path), *b"hvc1");
        let clip = super::h264::Clip::open(path).unwrap();
        assert_eq!((clip.width, clip.height), (192, 108));
        assert_eq!(clip.profile(), "HEVC Main");
        assert_eq!(clip.order.len(), 64);
        let frames = decoded_frames(path);
        assert_eq!(frames.len(), 64);
        for (position, (picture, expected)) in frames.iter().zip(&source).enumerate() {
            let quality = luma_psnr(picture, expected);
            assert!(quality > 30.0, "frame {position}: {quality:.1} dB");
        }
        let report = inspect(path);
        let video = &report["tracks"][0];
        assert_eq!(video["type"], "video", "{report}");
        assert_eq!(video["codec"], "hvc1", "{report}");
        assert!(
            video["codec_name"].as_str().unwrap().contains("HEVC"),
            "{report}"
        );
        assert_eq!(video["width"], 192, "{report}");
        assert_eq!(video["height"], 108, "{report}");
        assert_eq!(video["bit_depth"], 8, "{report}");
        assert_eq!(video["pixel_format"], "yuv420p", "{report}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn prores_never_queues_more_than_three_frames() {
    use super::out_codec::{Codec, ProRes};
    use super::wide_picture::{Subsampling, WidePicture};

    let dir = tempfile::tempdir().unwrap();
    let (width, height) = (1920, 1080);
    let settings = super::h264::Settings {
        width,
        height,
        qp: 26,
        bitrate: 0,
        frames: None,
        pacing: super::h264::Pacing::default(),
        preset: super::h264::preset("balanced"),
        fps: 60.0,
        hardware: false,
        codec: Codec::ProRes(ProRes::Standard),
        depth: 10,
        signal: super::h264::Signal {
            primaries: 1,
            transfer: 1,
            matrix: 1,
            full_range: false,
        },
        hdr_metadata: super::picture_format::HdrMetadata::default(),
    };
    let mut frames = (0..24).map(|index: u16| WidePicture {
        width,
        height,
        depth: 10,
        subsampling: Subsampling::Yuv422,
        y: (0..width * height)
            .map(|at| 64 + ((at as u16).wrapping_mul(31) ^ index) % 800)
            .collect(),
        u: vec![512; width / 2 * height],
        v: vec![512; width / 2 * height],
    });
    let mut index = 0;
    let mut segment = None;
    let queued = super::videotoolbox::most_in_flight(|| {
        let mut next = || {
            index += 1;
            Ok(frames.next().map(|picture| (index - 1, picture)))
        };
        segment = Some(
            super::videotoolbox::encode_wide(&mut next, &settings, &dir.path().join("part"))
                .unwrap(),
        );
    });
    assert!(queued <= 3, "{queued} frames waited in the encoder");
    let order: Vec<usize> = segment
        .unwrap()
        .samples
        .iter()
        .map(|sample| sample.2)
        .collect();
    assert_eq!(order, (0..24).collect::<Vec<_>>());
}

#[cfg(target_os = "macos")]
#[test]
fn prores_encodes_into_mov_through_videotoolbox_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let source = decoded_frames(&input);
    for (profile, fourcc, name, file) in [
        (None, *b"apch", "ProRes 422 HQ", "hq"),
        (Some("422"), *b"apcn", "ProRes 422", "standard"),
        (Some("4444"), *b"ap4h", "ProRes 4444", "full"),
    ] {
        let mut args =
            json!({ "input": input, "codec": "prores", "output": dir.path().join(file).join("") });
        if let Some(profile) = profile {
            args["prores_profile"] = json!(profile);
        }
        let output = run("video-converter", args).unwrap();
        let path = &output.files[0];
        assert_eq!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("mov"),
            "{name}"
        );
        assert_eq!(output.data["video_codec"], name);
        assert_eq!(output.data["container"], "mov");
        assert_eq!(output.data["frames"], 64);
        assert_eq!(sample_entry(path), fourcc, "{name}");
        let clip = super::h264::Clip::open(path).unwrap();
        assert_eq!((clip.width, clip.height), (192, 108), "{name}");
        assert_eq!(clip.profile(), name);
        let frames = decoded_frames(path);
        assert_eq!(frames.len(), 64, "{name}");
        for (position, (picture, expected)) in frames.iter().zip(&source).enumerate() {
            let quality = luma_psnr(picture, expected);
            assert!(quality > 35.0, "{name} frame {position}: {quality:.1} dB");
        }
        let report = inspect(path);
        let video = &report["tracks"][0];
        assert_eq!(
            video["codec"],
            std::str::from_utf8(&fourcc).unwrap(),
            "{report}"
        );
        assert!(
            video["codec_name"].as_str().unwrap().contains("ProRes"),
            "{report}"
        );
        assert_eq!(video["color_primaries"], "smpte170m", "{report}");
        assert_eq!(video["color_matrix"], "smpte170m", "{report}");
        assert_eq!(video["width"], 192, "{report}");
        assert_eq!(video["height"], 108, "{report}");
    }
}

#[test]
fn ten_bit_output_needs_hevc_or_prores() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for (tool, args, name) in [
        (
            "video-converter",
            json!({ "input": input, "codec": "h264", "bit_depth": 10 }),
            "H.264",
        ),
        (
            "video-compress",
            json!({ "input": input, "bit_depth": "10" }),
            "H.264",
        ),
        (
            "video-converter",
            json!({ "input": input, "format": "webm", "bit_depth": 10 }),
            "webm",
        ),
        (
            "video-converter",
            json!({ "input": input, "format": "gif", "bit_depth": 10 }),
            "gif",
        ),
    ] {
        let message = invalid_message(tool, args);
        assert!(
            message.contains("bit_depth") && message.contains(name),
            "{message}"
        );
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ten_bit_hevc_and_prores_are_refused_off_macos() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for (codec, name, file) in [
        ("hevc", "HEVC", "hevc.mp4"),
        ("prores", "ProRes", "prores.mov"),
    ] {
        let target = dir.path().join(file);
        let message = invalid_message(
            "video-converter",
            json!({ "input": input, "codec": codec, "bit_depth": 10, "output": target }),
        );
        assert!(message.contains(name), "{message}");
        assert!(message.contains("macOS"), "{message}");
        assert!(!target.exists(), "{file}");
    }
}

#[cfg(target_os = "macos")]
fn essence(path: &Path) -> (Vec<u8>, Vec<u8>) {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let movie = super::mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let mut file = std::fs::File::open(path).unwrap();
    let mut samples = Vec::new();
    for sample in &track.samples {
        let mut bytes = vec![0u8; sample.size as usize];
        file.seek(SeekFrom::Start(sample.offset)).unwrap();
        file.read_exact(&mut bytes).unwrap();
        samples.extend_from_slice(&bytes);
    }
    (super::video::stsd_of(track).unwrap().to_vec(), samples)
}

#[cfg(target_os = "macos")]
#[test]
fn eight_bit_hevc_output_is_byte_identical_to_the_8_bit_path() {
    use super::h264::{self, Clip, Frames, Parts, Picture, Settings};
    use super::out_codec::Codec;
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let converted = dir.path().join("converted.mp4");
    let data = run(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "output": converted }),
    )
    .unwrap()
    .data;
    assert_eq!(data["bit_depth"], 8, "{data}");
    assert_eq!(data["video_codec"], "HEVC Main", "{data}");
    let clip = Clip::open(&input).unwrap();
    let size = ((clip.width & !1).max(2), (clip.height & !1).max(2));
    let (jobs, workers) = clip.segments(0, size).unwrap();
    let reference = dir.path().join("reference.mp4");
    let parts = Parts::new(&reference, jobs.len());
    let settings = Settings {
        width: size.0,
        height: size.1,
        qp: super::reencode::qp_of("high"),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset("balanced"),
        fps: clip.fps(),
        hardware: false,
        codec: Codec::Hevc,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: super::picture_format::HdrMetadata::default(),
    };
    let color = clip.color;
    let shape = |picture: Picture| picture.limited(color).scaled(size.0, size.1);
    let segments = clip
        .run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
            super::videotoolbox::encode_pictures(
                &mut || frames.next(),
                &settings,
                parts.path(index)?,
                &shape,
            )
        })
        .unwrap();
    h264::write_movie(&clip, &segments, size, Vec::new(), &reference, false).unwrap();
    let (stsd, samples) = essence(&converted);
    let (expected_stsd, expected_samples) = essence(&reference);
    assert_eq!(stsd, expected_stsd);
    assert!(
        samples == expected_samples,
        "the 8-bit HEVC samples changed"
    );
    let mut whole = std::fs::read(&converted).unwrap();
    let mut expected = std::fs::read(&reference).unwrap();
    assert_eq!(whole.len(), expected.len());
    for kind in [*b"tkhd", *b"mdhd"] {
        for bytes in [&mut whole, &mut expected] {
            let at = bytes.windows(4).position(|window| window == kind).unwrap();
            bytes[at + 8..at + 16].fill(0);
        }
    }
    assert!(whole == expected, "the 8-bit HEVC file changed");
}

fn hdr_planes(
    (width, height): (usize, usize),
    frame: usize,
) -> super::wide_picture_tests::Planes10 {
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let plane = |w: usize, h: usize, value: &dyn Fn(f64, f64) -> f64| -> Vec<u16> {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x as f64, y as f64)))
            .map(|(x, y)| value(x, y).round() as u16)
            .collect()
    };
    let t = frame as f64;
    [
        plane(width, height, &|x, y| {
            64.0 + 876.0 * (0.5 + 0.4 * (x / 23.0 + t * 0.3).sin() * (y / 17.0).cos())
        }),
        plane(chroma_width, chroma_height, &|x, y| {
            512.0 + 160.0 * (x / 13.0 + y / 19.0 + t * 0.2).sin()
        }),
        plane(chroma_width, chroma_height, &|x, y| {
            512.0 + 160.0 * (x / 17.0 - y / 11.0).cos()
        }),
    ]
}

fn hdr_source(
    dir: &Path,
    name: &str,
    transfer: rav1e::color::TransferCharacteristics,
    hdr: super::picture_format::HdrMetadata,
) -> PathBuf {
    use rav1e::color::{ColorDescription, ColorPrimaries, MatrixCoefficients};
    let stream = ColorDescription {
        color_primaries: ColorPrimaries::BT2020,
        transfer_characteristics: transfer,
        matrix_coefficients: MatrixCoefficients::BT2020NCL,
    };
    tagged_source(dir, name, Some(stream), Some((9, transfer as u8, 9)), hdr)
}

fn tagged_source(
    dir: &Path,
    name: &str,
    stream: Option<rav1e::color::ColorDescription>,
    colour: Option<(u8, u8, u8)>,
    hdr: super::picture_format::HdrMetadata,
) -> PathBuf {
    use super::mkv_writer::{Block, Kind, Payload, TrackSpec, write};
    use rav1e::color::PixelRange;
    let size = (192, 108);
    let frames: Vec<_> = (0..12).map(|frame| hdr_planes(size, frame)).collect();
    let (packets, config) =
        super::wide_picture_tests::av1_10bit_stream(size, (stream, PixelRange::Limited), &frames);
    let path = dir.join(format!("{name}.mkv"));
    let spec = TrackSpec {
        kind: Kind::Video {
            width: size.0,
            height: size.1,
            colour,
            hdr,
        },
        codec_id: "V_AV1",
        private: config,
        default_duration_ns: Some(40_000_000),
        codec_delay_ns: 0,
        seek_pre_roll_ns: 0,
    };
    let blocks: Vec<Block> = packets
        .into_iter()
        .enumerate()
        .map(|(index, data)| Block {
            track: 1,
            time_ns: index as u64 * 40_000_000,
            key: index == 0,
            payload: Payload::Bytes(data),
        })
        .collect();
    write(&path, "matroska", &[spec], &blocks, &[], 480.0).unwrap();
    path
}

fn wide_frames(path: &Path) -> Vec<super::wide_picture::WidePicture> {
    use super::h264::{Clip, Frames};
    use super::wide_picture::Image;
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run_full_depth(&jobs, 1, &|_, frames: &mut Frames<'_, Image>| {
        let mut out = Vec::new();
        while let Some((_, image)) = frames.next()? {
            let Image::Wide(wide) = image else {
                panic!("{} decoded at 8 bits", path.display());
            };
            out.push(wide);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(target_os = "macos")]
fn psnr_10bit(
    output: &[super::wide_picture::WidePicture],
    source: &[super::wide_picture::WidePicture],
) -> [f64; 3] {
    use super::wide_picture::Subsampling;
    assert_eq!(output.len(), source.len());
    let mut errors = [0.0f64; 3];
    let mut counts = [0usize; 3];
    for (picture, expected) in output.iter().zip(source) {
        assert_eq!(picture.depth, 10);
        assert_eq!(
            (picture.width, picture.height),
            (expected.width, expected.height)
        );
        let picture = picture.clone().resampled(Subsampling::Yuv420);
        let planes = [
            (&picture.y, &expected.y),
            (&picture.u, &expected.u),
            (&picture.v, &expected.v),
        ];
        for (slot, (got, want)) in planes.into_iter().enumerate() {
            assert_eq!(got.len(), want.len());
            errors[slot] += got
                .iter()
                .zip(want)
                .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
                .sum::<f64>();
            counts[slot] += got.len();
        }
    }
    [0, 1, 2].map(|slot| {
        let mse = errors[slot] / counts[slot] as f64;
        10.0 * (1023.0 * 1023.0 / mse.max(1e-9)).log10()
    })
}

#[cfg(target_os = "macos")]
fn hvcc(path: &Path) -> Vec<u8> {
    let movie = super::mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let entry = super::h264::sample_entry(track).unwrap();
    super::h264::child_box(&entry[78..], *b"hvcC")
        .unwrap()
        .to_vec()
}

#[cfg(target_os = "macos")]
#[test]
fn hlg_and_pq_sources_stay_10_bit_hdr_through_hevc_and_prores() {
    use super::picture_format::PictureFormat;
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    for (name, transfer, code, transfer_name) in [
        ("hlg", TransferCharacteristics::HLG, 18u8, "arib-std-b67"),
        ("pq", TransferCharacteristics::SMPTE2084, 16u8, "smpte2084"),
    ] {
        let input = hdr_source(
            dir.path(),
            name,
            transfer,
            super::picture_format::HdrMetadata::default(),
        );
        let source = wide_frames(&input);
        assert_eq!(source.len(), 12, "{name}");
        let hevc = dir.path().join(format!("{name}.mp4"));
        let data = run(
            "video-converter",
            json!({ "input": input, "codec": "hevc", "output": hevc }),
        )
        .unwrap()
        .data;
        assert_eq!(data["bit_depth"], 10, "{data}");
        assert_eq!(data["video_codec"], "HEVC Main 10", "{data}");
        assert!(data.get("warnings").is_none(), "{data}");
        let report = inspect(&hevc);
        let video = &report["tracks"][0];
        for (key, value) in [
            ("codec", "hvc1"),
            ("pixel_format", "yuv420p10le"),
            ("color_primaries", "bt2020"),
            ("color_transfer", transfer_name),
            ("color_matrix", "bt2020nc"),
            ("color_range", "tv"),
            ("hdr", name),
        ] {
            assert_eq!(video[key], value, "{name} {key}: {report}");
        }
        assert_eq!(video["bit_depth"], 10, "{report}");
        let coded = PictureFormat::from_hvcc(&hvcc(&hevc));
        assert_eq!(
            (
                coded.bit_depth,
                coded.primaries,
                coded.transfer,
                coded.matrix,
                coded.full_range
            ),
            (Some(10), Some(9), Some(code), Some(9), Some(false)),
            "{name}: the HEVC VUI"
        );
        assert_eq!(
            super::h264::Clip::open(&hevc).unwrap().profile(),
            "HEVC Main 10"
        );
        let [y, u, v] = psnr_10bit(&wide_frames(&hevc), &source);
        eprintln!("{name} HEVC Main 10 PSNR: Y {y:.1} dB, Cb {u:.1} dB, Cr {v:.1} dB");
        assert!(y > 40.0 && u > 40.0 && v > 40.0, "{name}: {y} {u} {v}");
        let prores = dir.path().join(format!("{name}.mov"));
        let data = run(
            "video-converter",
            json!({ "input": input, "codec": "prores", "output": prores }),
        )
        .unwrap()
        .data;
        assert_eq!(data["bit_depth"], 10, "{data}");
        let report = inspect(&prores);
        let video = &report["tracks"][0];
        for (key, value) in [
            ("codec", "apch"),
            ("pixel_format", "yuv422p10le"),
            ("color_primaries", "bt2020"),
            ("color_transfer", transfer_name),
            ("color_matrix", "bt2020nc"),
            ("color_range", "tv"),
            ("hdr", name),
        ] {
            assert_eq!(video[key], value, "{name} ProRes {key}: {report}");
        }
        let [y, u, v] = psnr_10bit(&wide_frames(&prores), &source);
        eprintln!("{name} ProRes 422 HQ PSNR: Y {y:.1} dB, Cb {u:.1} dB, Cr {v:.1} dB");
        assert!(y > 45.0 && u > 40.0 && v > 40.0, "{name}: {y} {u} {v}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn hdr_sources_narrow_to_8_bits_only_when_asked_or_for_h264() {
    let dir = tempfile::tempdir().unwrap();
    let input = hdr_source(
        dir.path(),
        "hlg",
        rav1e::color::TransferCharacteristics::HLG,
        super::picture_format::HdrMetadata::default(),
    );
    let forced = dir.path().join("forced.mp4");
    let data = run(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "bit_depth": 8, "output": forced }),
    )
    .unwrap()
    .data;
    assert_eq!(data["bit_depth"], 8, "{data}");
    assert_eq!(data["video_codec"], "HEVC Main", "{data}");
    assert_tone_mapped(&forced, &data, "forced", "HLG");
    let h264 = dir.path().join("h264.mp4");
    let data = run(
        "video-converter",
        json!({ "input": input, "codec": "h264", "speed": "fast", "output": h264 }),
    )
    .unwrap()
    .data;
    assert_eq!(data["bit_depth"], 8, "{data}");
    let warning = data["warnings"][0].as_str().unwrap();
    assert!(
        warning.contains("HLG") && warning.contains("8 bits"),
        "{warning}"
    );
}

fn mastered() -> super::picture_format::HdrMetadata {
    use super::picture_format::{ContentLight, HdrMetadata, MasteringDisplay};
    HdrMetadata {
        mastering: Some(MasteringDisplay {
            primaries: [[13250, 34500], [7500, 3000], [34000, 16000]],
            white_point: [15635, 16450],
            max_luminance: 40_000_000,
            min_luminance: 50,
        }),
        light: Some(ContentLight {
            max_cll: 1100,
            max_fall: 180,
        }),
    }
}

fn entry_box(path: &Path, kind: [u8; 4]) -> Option<Vec<u8>> {
    let movie = super::mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let entry = super::h264::sample_entry(track).unwrap();
    super::h264::child_box(&entry[78..], kind).map(<[u8]>::to_vec)
}

#[cfg(target_os = "macos")]
#[test]
fn pq_static_hdr_metadata_reaches_hevc_and_prores_output() {
    use super::picture_format::{HdrMetadata, PictureFormat};
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    let hdr = mastered();
    let expected = mastered_json();
    let input = hdr_source(
        dir.path(),
        "mastered",
        TransferCharacteristics::SMPTE2084,
        hdr,
    );
    let plain = hdr_source(
        dir.path(),
        "plain",
        TransferCharacteristics::SMPTE2084,
        HdrMetadata::default(),
    );
    let source = &inspect(&input)["tracks"][0];
    assert_eq!(source["mastering_display"], expected, "{source}");
    assert_eq!(source["max_cll"], 1100, "{source}");
    assert_eq!(source["max_fall"], 180, "{source}");
    for (codec, file) in [("hevc", "hevc.mp4"), ("prores", "prores.mov")] {
        let output = dir.path().join(file);
        let data = run(
            "video-converter",
            json!({ "input": input, "codec": codec, "output": output }),
        )
        .unwrap()
        .data;
        assert_eq!(data["bit_depth"], 10, "{data}");
        let report = inspect(&output);
        let video = &report["tracks"][0];
        assert_eq!(video["hdr"], "pq", "{codec}: {report}");
        assert_eq!(video["mastering_display"], expected, "{codec}: {report}");
        assert_eq!(video["max_cll"], 1100, "{codec}: {report}");
        assert_eq!(video["max_fall"], 180, "{codec}: {report}");
        let mastering = hdr.mastering.unwrap();
        let light = hdr.light.unwrap();
        assert_eq!(
            entry_box(&output, *b"mdcv"),
            Some(mastering.st2086().to_vec()),
            "{codec}"
        );
        assert_eq!(
            entry_box(&output, *b"clli"),
            Some(light.bytes().to_vec()),
            "{codec}"
        );
        let movie = super::mp4::read(&output).unwrap();
        let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
        assert_eq!(PictureFormat::of_track(&output, track).hdr_metadata, hdr);
        let bare = dir.path().join(format!("plain-{file}"));
        run(
            "video-converter",
            json!({ "input": plain, "codec": codec, "output": bare }),
        )
        .unwrap();
        let video = &inspect(&bare)["tracks"][0];
        assert_eq!(video["hdr"], "pq", "{codec}: {video}");
        for key in ["mastering_display", "max_cll", "max_fall"] {
            assert_eq!(video[key], Value::Null, "{codec} {key}: {video}");
        }
        assert_eq!(entry_box(&bare, *b"mdcv"), None, "{codec}");
        assert_eq!(entry_box(&bare, *b"clli"), None, "{codec}");
    }
}

fn entry_kinds(path: &Path) -> Vec<[u8; 4]> {
    let movie = super::mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let entry = super::h264::sample_entry(track).unwrap();
    let mut rest = &entry[78..];
    let mut kinds = Vec::new();
    while rest.len() >= 8 {
        let size = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        kinds.push(rest[4..8].try_into().unwrap());
        rest = &rest[size.clamp(8, rest.len())..];
    }
    kinds
}

fn mastered_json() -> Value {
    json!({
        "primaries": {
            "red": [0.68, 0.32],
            "green": [0.265, 0.69],
            "blue": [0.15, 0.06],
        },
        "white_point": [0.3127, 0.329],
        "max_luminance": 4000.0,
        "min_luminance": 0.005,
    })
}

fn assert_mastered_boxes(path: &Path) {
    let hdr = mastered();
    let video = &inspect(path)["tracks"][0];
    assert_eq!(video["mastering_display"], mastered_json(), "{video}");
    assert_eq!(video["max_cll"], 1100, "{video}");
    assert_eq!(video["max_fall"], 180, "{video}");
    assert_eq!(
        entry_box(path, *b"mdcv"),
        Some(hdr.mastering.unwrap().st2086().to_vec())
    );
    assert_eq!(
        entry_box(path, *b"clli"),
        Some(hdr.light.unwrap().bytes().to_vec())
    );
    let kinds = entry_kinds(path);
    for kind in [*b"mdcv", *b"clli"] {
        assert_eq!(
            kinds.iter().filter(|found| **found == kind).count(),
            1,
            "{kinds:?}"
        );
    }
}

#[test]
fn stream_copies_keep_static_hdr_metadata() {
    use super::picture_format::HdrMetadata;
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    let input = hdr_source(
        dir.path(),
        "mastered",
        TransferCharacteristics::SMPTE2084,
        mastered(),
    );
    let remuxed = dir.path().join("remuxed.mp4");
    let data = run("video-remux", json!({ "input": input, "output": remuxed }))
        .unwrap()
        .data;
    assert_eq!(data["re_encoded"], false, "{data}");
    assert_mastered_boxes(&remuxed);
    let again = dir.path().join("again.mov");
    run("video-remux", json!({ "input": remuxed, "output": again })).unwrap();
    assert_mastered_boxes(&again);
    for (source, name) in [(&input, "trim-mkv.mp4"), (&remuxed, "trim-mp4.mp4")] {
        let cut = dir.path().join(name);
        run(
            "video-trim",
            json!({ "input": source, "start": 0.2, "end": 0.4, "start_mode": "keyframe", "output": cut }),
        )
        .unwrap();
        assert_mastered_boxes(&cut);
    }
    let plain = hdr_source(
        dir.path(),
        "plain",
        TransferCharacteristics::SMPTE2084,
        HdrMetadata::default(),
    );
    let bare = dir.path().join("bare.mp4");
    run("video-remux", json!({ "input": plain, "output": bare })).unwrap();
    let video = &inspect(&bare)["tracks"][0];
    assert_eq!(video["hdr"], "pq", "{video}");
    for key in ["mastering_display", "max_cll", "max_fall"] {
        assert_eq!(video[key], Value::Null, "{key}: {video}");
    }
    let kinds = entry_kinds(&bare);
    assert!(
        !kinds.contains(b"mdcv") && !kinds.contains(b"clli"),
        "{kinds:?}"
    );
}

fn assert_tone_mapped(path: &Path, data: &Value, name: &str, kind: &str) {
    let warning = data["warnings"][0].as_str().unwrap_or_default();
    assert!(
        warning.contains(kind) && warning.contains("tone-mapped to SDR"),
        "{name}: {data}"
    );
    let video = &inspect(path)["tracks"][0];
    assert_eq!(video["pixel_format"], "yuv420p", "{name}: {video}");
    for key in ["color_primaries", "color_transfer", "color_matrix"] {
        assert_eq!(video[key], "bt709", "{name}: {key}: {video}");
    }
    for key in ["hdr", "mastering_display", "max_cll", "max_fall"] {
        assert_eq!(video[key], Value::Null, "{name}: {key}: {video}");
    }
}

fn pictures(path: &Path) -> Vec<super::h264::Picture> {
    let clip = super::h264::Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture.limited(clip.color));
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn plane_drift(one: &super::h264::Picture, other: &super::h264::Picture) -> [f64; 3] {
    [(&one.y, &other.y), (&one.u, &other.u), (&one.v, &other.v)].map(|(a, b)| {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b)
            .map(|(a, b)| f64::from(a.abs_diff(*b)))
            .sum::<f64>()
            / a.len() as f64
    })
}

const EIGHT_BIT_EXPORTS: [(&str, &str, &str); 13] = [
    (
        "video-converter",
        "mp4",
        r#"{ "codec": "h264", "quality": "high" }"#,
    ),
    (
        "video-converter",
        "mkv",
        r#"{ "codec": "h264", "quality": "high" }"#,
    ),
    ("video-converter", "webm", r#"{ "quality": "high" }"#),
    (
        "video-trim",
        "mp4",
        r#"{ "upright": true, "codec": "h264" }"#,
    ),
    (
        "video-concat",
        "mp4",
        r#"{ "mode": "reencode", "codec": "h264" }"#,
    ),
    ("video-fps", "mp4", r#"{ "fps": 25, "quality": "high" }"#),
    ("video-reverse", "mp4", r#"{ "quality": "high" }"#),
    (
        "video-adjust",
        "mp4",
        r#"{ "saturation": 1.2, "codec": "h264" }"#,
    ),
    ("video-resize", "mp4", r#"{ "scale": 50, "codec": "h264" }"#),
    (
        "video-rotate",
        "mp4",
        r#"{ "rotate": "90", "mode": "pixels", "codec": "h264" }"#,
    ),
    ("video-stabilize", "mp4", r#"{ "quality": "high" }"#),
    (
        "video-watermark",
        "mp4",
        r#"{ "text": "Kimoyo", "codec": "h264" }"#,
    ),
    ("video-denoise", "mp4", r#"{ "codec": "h264" }"#),
];

#[test]
fn eight_bit_exports_of_hdr_sources_are_tone_mapped_sdr() {
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    for (name, transfer, kind) in [
        ("pq", TransferCharacteristics::SMPTE2084, "PQ"),
        ("hlg", TransferCharacteristics::HLG, "HLG"),
    ] {
        let input = hdr_source(dir.path(), name, transfer, mastered());
        let source = super::h264::Clip::open(&input).unwrap();
        let sdr = super::tonemap::Sdr::new(&source);
        let untouched = pictures(&input);
        for (tool, ext, args) in EIGHT_BIT_EXPORTS {
            let label = format!("{name} {tool} {ext}");
            let output = dir.path().join(format!("{name}-{tool}.{ext}"));
            let mut args: Value = serde_json::from_str(args).unwrap();
            args["input"] = if tool == "video-concat" {
                json!([input, input])
            } else {
                json!(input)
            };
            args["output"] = json!(output);
            let data = run(tool, args).unwrap().data;
            assert_tone_mapped(&output, &data, &label, kind);
            let made = pictures(&output);
            if ![
                "video-converter",
                "video-trim",
                "video-concat",
                "video-fps",
                "video-reverse",
            ]
            .contains(&tool)
            {
                continue;
            }
            let shown = if tool == "video-reverse" {
                made.len() - 1 - 5
            } else {
                5
            };
            let expected = sdr.map(untouched[5].clone());
            let drift = plane_drift(&made[shown], &expected);
            assert!(drift.iter().all(|drift| *drift < 4.0), "{label}: {drift:?}");
            let moved = plane_drift(&expected, &untouched[5]);
            assert!(
                moved[0] > 2.0 * drift[0].max(4.0),
                "{label}: the reference is too close to the source ({moved:?}, {drift:?})"
            );
        }
        let copy = dir.path().join(format!("{name}-copy.mp4"));
        let data = run("video-remux", json!({ "input": input, "output": copy }))
            .unwrap()
            .data;
        assert_eq!(data["re_encoded"], false, "{data}");
        assert_eq!(inspect(&copy)["tracks"][0]["hdr"], name, "{data}");
        assert_mastered_boxes(&copy);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn drawing_and_grading_tools_keep_hdr_and_put_white_at_sdr_white() {
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    let mark = dir.path().join("mark.png");
    image::RgbaImage::from_pixel(60, 60, image::Rgba([255; 4]))
        .save(&mark)
        .unwrap();
    let captions = dir.path().join("captions.srt");
    std::fs::write(&captions, "1\n00:00:00,000 --> 00:00:01,000\nKimoyo\n").unwrap();
    for (name, transfer, tag, white) in [
        (
            "pq",
            TransferCharacteristics::SMPTE2084,
            "smpte2084",
            573u16,
        ),
        ("hlg", TransferCharacteristics::HLG, "arib-std-b67", 721),
    ] {
        let input = hdr_source(dir.path(), name, transfer, mastered());
        for (tool, mut args) in [
            (
                "video-watermark",
                json!({ "image": mark, "size": 30, "position": "top-left", "opacity": 1.0 }),
            ),
            (
                "video-adjust",
                json!({ "brightness": 0.05, "contrast": 1.1, "saturation": 1.2 }),
            ),
            ("video-denoise", json!({})),
            ("video-subtitles", json!({ "subtitles": captions })),
        ] {
            let output = dir.path().join(format!("{name}-{tool}.mp4"));
            args["input"] = json!(input);
            args["output"] = json!(output);
            args["quality"] = json!("best");
            let data = run(tool, args).unwrap().data;
            assert_eq!(data["video_codec"], "HEVC Main 10", "{name} {tool}: {data}");
            assert!(data.get("warnings").is_none(), "{name} {tool}: {data}");
            let video = &inspect(&output)["tracks"][0];
            assert_eq!(video["pixel_format"], "yuv420p10le", "{tool}: {video}");
            assert_eq!(video["color_transfer"], tag, "{tool}: {video}");
            assert_eq!(video["color_primaries"], "bt2020", "{tool}: {video}");
            assert_mastered_boxes(&output);
            if tool == "video-watermark" {
                let frame = &wide_frames(&output)[5];
                for (x, y) in [(12, 12), (30, 30), (48, 40)] {
                    let luma = frame.y[y * frame.width + x];
                    assert!(
                        luma.abs_diff(white) <= 8,
                        "{name}: white at {x},{y} is {luma}, not {white}"
                    );
                }
            }
        }
    }
}

#[test]
fn sources_without_hdr_tags_are_never_tone_mapped() {
    use rav1e::color::{
        ColorDescription, ColorPrimaries, MatrixCoefficients, TransferCharacteristics,
    };
    let dir = tempfile::tempdir().unwrap();
    let wide = ColorDescription {
        color_primaries: ColorPrimaries::BT2020,
        transfer_characteristics: TransferCharacteristics::BT2020_10Bit,
        matrix_coefficients: MatrixCoefficients::BT2020NCL,
    };
    for (name, stream, colour) in [
        ("untagged", None, None),
        ("bt2020", Some(wide), Some((9, 14, 9))),
    ] {
        let input = tagged_source(
            dir.path(),
            name,
            stream,
            colour,
            super::picture_format::HdrMetadata::default(),
        );
        let output = dir.path().join(format!("{name}.mp4"));
        let data = run(
            "video-converter",
            json!({ "input": input, "codec": "h264", "quality": "high", "output": output }),
        )
        .unwrap()
        .data;
        assert!(!data.to_string().contains("tone-mapped"), "{name}: {data}");
        let (before, after) = (
            &inspect(&input)["tracks"][0],
            &inspect(&output)["tracks"][0],
        );
        for key in ["color_primaries", "color_transfer", "color_matrix"] {
            let expected = match (name, key) {
                ("untagged", "color_transfer") => json!("bt709"),
                ("untagged", _) => json!("smpte170m"),
                _ => before[key].clone(),
            };
            assert_eq!(after[key], expected, "{name}: {key}");
        }
        let drift = plane_drift(&pictures(&output)[5], &pictures(&input)[5]);
        assert!(drift.iter().all(|drift| *drift < 4.0), "{name}: {drift:?}");
    }
}

#[cfg(target_os = "macos")]
fn assert_studio_hdr(path: &Path, data: &Value, name: &str, transfer: &str, mastered: bool) {
    assert_eq!(data["video_codec"], "HEVC Main 10", "{name}: {data}");
    assert_eq!(data["bit_depth"], 10, "{name}: {data}");
    assert!(data.get("warnings").is_none(), "{name}: {data}");
    assert_eq!(sample_entry(path), *b"hvc1", "{name}");
    assert_eq!(
        super::h264::Clip::open(path).unwrap().profile(),
        "HEVC Main 10",
        "{name}"
    );
    let report = inspect(path);
    assert_eq!(report["rotation"], 0, "{name}: {report}");
    let video = &report["tracks"][0];
    for (key, value) in [
        ("codec", "hvc1"),
        ("pixel_format", "yuv420p10le"),
        ("color_primaries", "bt2020"),
        ("color_transfer", transfer),
        ("color_matrix", "bt2020nc"),
        ("color_range", "tv"),
    ] {
        assert_eq!(video[key], value, "{name} {key}: {report}");
    }
    assert_eq!(video["bit_depth"], 10, "{name}: {report}");
    assert_eq!(video["width"], 108, "{name}: {report}");
    assert_eq!(video["height"], 192, "{name}: {report}");
    if mastered {
        assert_eq!(video["hdr"], "pq", "{name}: {report}");
        assert_mastered_boxes(path);
    } else {
        assert_eq!(video["hdr"], "hlg", "{name}: {report}");
    }
}

#[cfg(target_os = "macos")]
fn assert_full_depth(path: &Path, expected: &[super::wide_picture::WidePicture], name: &str) {
    let frames = wide_frames(path);
    assert_eq!(frames.len(), expected.len(), "{name}");
    let [y, u, v] = psnr_10bit(&frames, expected);
    eprintln!("{name} PSNR: Y {y:.1} dB, Cb {u:.1} dB, Cr {v:.1} dB");
    assert!(y > 40.0 && u > 40.0 && v > 40.0, "{name}: {y} {u} {v}");
}

#[cfg(target_os = "macos")]
#[test]
fn studio_reencodes_keep_hdr_as_10_bit_hevc() {
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    for (name, transfer, transfer_name, hdr) in [
        (
            "hlg",
            TransferCharacteristics::HLG,
            "arib-std-b67",
            super::picture_format::HdrMetadata::default(),
        ),
        (
            "pq",
            TransferCharacteristics::SMPTE2084,
            "smpte2084",
            mastered(),
        ),
    ] {
        let mastered = hdr.mastering.is_some();
        let input = hdr_source(dir.path(), name, transfer, hdr);
        let turned = dir.path().join(format!("{name}-turned.mp4"));
        run(
            "video-rotate",
            json!({ "input": input, "rotate": "90", "output": turned }),
        )
        .unwrap();
        assert_eq!(inspect(&turned)["rotation"], 90, "{name}");
        let expected = wide_frames(&turned);
        assert_eq!(expected.len(), 12, "{name}");
        assert_eq!((expected[0].width, expected[0].height), (108, 192));

        let trimmed = dir.path().join(format!("{name}-trimmed.mp4"));
        let data = run(
            "video-trim",
            json!({ "input": turned, "start": 0.18, "end": 0.38, "upright": true, "output": trimmed }),
        )
        .unwrap()
        .data;
        assert_eq!(data["frames"], 6, "{name}: {data}");
        assert_studio_hdr(
            &trimmed,
            &data,
            &format!("{name} trim"),
            transfer_name,
            mastered,
        );
        assert_full_depth(&trimmed, &expected[4..10], &format!("{name} trim"));

        let rotated = dir.path().join(format!("{name}-rotated.mp4"));
        let data = run(
            "video-rotate",
            json!({ "input": input, "rotate": "90", "mode": "pixels", "output": rotated }),
        )
        .unwrap()
        .data;
        assert_eq!(data["frames"], 12, "{name}: {data}");
        assert_studio_hdr(
            &rotated,
            &data,
            &format!("{name} rotate"),
            transfer_name,
            mastered,
        );
        assert_full_depth(&rotated, &expected, &format!("{name} rotate"));

        let sped = dir.path().join(format!("{name}-speed.mp4"));
        let data = run(
            "video-speed",
            json!({ "input": turned, "speed": 2, "upright": true, "output": sped }),
        )
        .unwrap()
        .data;
        assert_eq!(data["frames"], 12, "{name}: {data}");
        assert_eq!(data["fps"], 50.0, "{name}: {data}");
        assert_studio_hdr(
            &sped,
            &data,
            &format!("{name} speed"),
            transfer_name,
            mastered,
        );
        assert_full_depth(&sped, &expected, &format!("{name} speed"));

        for (tool, settings) in [
            (
                "video-crop",
                json!({ "x": 0, "y": 0, "width": 108, "height": 192 }),
            ),
            (
                "video-resize",
                json!({ "width": 108, "height": 192, "fit": "stretch" }),
            ),
        ] {
            let target = dir.path().join(format!("{name}-{tool}.mp4"));
            let mut args = settings;
            args["input"] = json!(turned);
            args["output"] = json!(target);
            let data = run(tool, args).unwrap().data;
            assert_eq!(data["frames"], 12, "{name} {tool}: {data}");
            assert_studio_hdr(
                &target,
                &data,
                &format!("{name} {tool}"),
                transfer_name,
                mastered,
            );
            assert_full_depth(&target, &expected, &format!("{name} {tool}"));
        }

        let joined = dir.path().join(format!("{name}-joined.mp4"));
        let data = run(
            "video-concat",
            json!({ "input": [turned, turned], "mode": "reencode", "output": joined }),
        )
        .unwrap()
        .data;
        assert_studio_hdr(
            &joined,
            &data,
            &format!("{name} concat"),
            transfer_name,
            mastered,
        );
        let twice: Vec<_> = expected.iter().chain(&expected).cloned().collect();
        assert_full_depth(&joined, &twice, &format!("{name} concat"));
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn studio_reencodes_narrow_hdr_to_h264_off_macos_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = hdr_source(
        dir.path(),
        "hlg",
        rav1e::color::TransferCharacteristics::HLG,
        super::picture_format::HdrMetadata::default(),
    );
    for (tool, args) in [
        ("video-trim", json!({ "upright": true })),
        ("video-rotate", json!({ "rotate": "90", "mode": "pixels" })),
        ("video-speed", json!({ "speed": 2, "upright": true })),
        ("video-concat", json!({ "mode": "reencode" })),
        ("video-crop", json!({ "aspect": "1:1" })),
        ("video-resize", json!({ "scale": 50 })),
    ] {
        let mut args = args;
        args["input"] = if tool == "video-concat" {
            json!([input, input])
        } else {
            json!(input)
        };
        args["output"] = json!(dir.path().join(format!("{tool}.mp4")));
        let data = run(tool, args).unwrap().data;
        assert_eq!(data["video_codec"], "H.264 High", "{tool}: {data}");
        assert_eq!(data["bit_depth"], 8, "{tool}: {data}");
        let warning = data["warnings"][0].as_str().unwrap();
        assert!(
            warning.contains("HLG") && warning.contains("8 bits") && warning.contains("macOS"),
            "{tool}: {warning}"
        );
    }
    let target = dir.path().join("hevc.mp4");
    let message = invalid_message(
        "video-trim",
        json!({ "input": input, "upright": true, "codec": "hevc", "output": target }),
    );
    assert!(
        message.contains("HEVC") && message.contains("macOS"),
        "{message}"
    );
    assert!(!target.exists());
}

#[test]
fn studio_codec_options_need_a_reencode_and_a_fitting_container() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for (tool, args, hint) in [
        ("video-trim", json!({ "codec": "hevc" }), "upright"),
        ("video-trim", json!({ "bit_depth": 10 }), "upright"),
        ("video-rotate", json!({ "codec": "h264" }), "pixels"),
        (
            "video-speed",
            json!({ "speed": 2, "prores_profile": "422" }),
            "max_fps",
        ),
        ("video-concat", json!({ "codec": "prores" }), "reencode"),
    ] {
        let mut args = args;
        args["input"] = if tool == "video-concat" {
            json!([input, input])
        } else {
            json!(input)
        };
        let message = invalid_message(tool, args);
        assert!(
            message.contains("re-encoded") && message.contains(hint),
            "{tool}: {message}"
        );
    }
    let message = invalid_message(
        "video-trim",
        json!({ "input": input, "upright": true, "codec": "prores", "output": dir.path().join("cut.mp4") }),
    );
    assert!(
        message.contains("ProRes") && message.contains(".mov"),
        "{message}"
    );
    let message = invalid_message(
        "video-rotate",
        json!({ "input": input, "mode": "pixels", "codec": "h264", "bit_depth": 10 }),
    );
    assert!(message.contains("bit_depth"), "{message}");
    let message = invalid_message(
        "video-trim",
        json!({ "input": input, "upright": true, "codec": "hevc", "prores_profile": "422" }),
    );
    assert!(message.contains("prores_profile"), "{message}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

fn zero_times(bytes: &mut [u8]) {
    for kind in [*b"tkhd", *b"mdhd"] {
        let spots: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == kind)
            .map(|(at, _)| at)
            .collect();
        for at in spots {
            bytes[at + 8..at + 16].fill(0);
        }
    }
}

fn h264_recode_reference(
    clip: &super::h264::Clip,
    picks: &[usize],
    turn: super::h264::Orient,
    target: &Path,
    timing: &super::h264::Timing<'_>,
) {
    use super::h264::{self, Frames, Parts, Picture, Settings};
    use super::out_codec::Codec;
    use super::wide_ops::{Op, Ops, Picks};
    use std::collections::HashMap;
    let size = super::recode::even_size(turn.size(clip.width, clip.height));
    let mut wanted: HashMap<usize, Vec<usize>> = HashMap::new();
    for (slot, &source) in picks.iter().enumerate() {
        wanted.entry(source).or_default().push(slot);
    }
    let rank: HashMap<usize, usize> = clip
        .order
        .iter()
        .enumerate()
        .map(|(rank, &index)| (index, rank))
        .collect();
    let mut sources: Vec<usize> = wanted.keys().copied().collect();
    sources.sort_by_key(|index| rank[index]);
    let parts = h264::segment_count(sources.len(), clip.fps());
    let jobs = clip.range_jobs(&sources, parts, false).unwrap();
    let workers = clip.workers(jobs.len(), size);
    let parts = Parts::new(target, jobs.len());
    let settings = Settings {
        width: size.0,
        height: size.1,
        qp: super::reencode::qp_of("high"),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset("balanced"),
        fps: clip.fps(),
        hardware: false,
        codec: Codec::H264,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let ops = Ops::new()
        .then(Op::Orient(turn))
        .then(Op::Limit(clip.color))
        .then(Op::Scale(size.0, size.1));
    let shape = move |picture: Picture| ops.apply(picture);
    let segments = clip
        .run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
            let mut picks = Picks::new(&wanted);
            let mut next = || picks.next(&mut || frames.next());
            h264::encode_pictures(&mut next, &settings, parts.path(index)?, &shape)
        })
        .unwrap();
    h264::write_timed(clip, &segments, size, Vec::new(), target, false, timing).unwrap();
}

#[test]
fn eight_bit_studio_reencodes_are_byte_identical_to_the_h264_path() {
    use super::h264::{Clip, Orient, Timing};
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let clip = Clip::open(&input).unwrap();
    let trimmed = dir.path().join("trimmed.mp4");
    let data = run(
        "video-trim",
        json!({ "input": input, "start": 0.4, "end": 1.4, "upright": true, "output": trimmed }),
    )
    .unwrap()
    .data;
    assert_eq!(data["video_codec"], "H.264 High", "{data}");
    assert_eq!(data["bit_depth"], 8, "{data}");
    assert!(data.get("warnings").is_none(), "{data}");
    let (start, finish) = (0.4, 1.4f64.min(clip.end));
    let picks = super::recode::display_order(&clip, start, finish);
    let trim_reference = dir.path().join("trim-reference.mp4");
    h264_recode_reference(
        &clip,
        &picks,
        Orient::IDENTITY,
        &trim_reference,
        &Timing {
            timescale: None,
            at: &|slot| {
                let index = picks[slot];
                let at = clip.pts[index];
                let length = clip.sample_seconds(index).min(finish - at);
                ((at - start).max(0.0), length.max(1e-3))
            },
        },
    );
    let rotated = dir.path().join("rotated.mp4");
    let data = run(
        "video-rotate",
        json!({ "input": input, "rotate": "90", "mode": "pixels", "output": rotated }),
    )
    .unwrap()
    .data;
    assert_eq!(data["video_codec"], "H.264 High", "{data}");
    let quarter = Orient::from_matrix(&[0, 65_536, 0, -65_536, 0, 0, 0, 0, 0x4000_0000]);
    let rotate_reference = dir.path().join("rotate-reference.mp4");
    let order = clip.order.clone();
    h264_recode_reference(
        &clip,
        &order,
        quarter,
        &rotate_reference,
        &Timing {
            timescale: None,
            at: &|slot| (clip.pts[order[slot]], clip.sample_seconds(order[slot])),
        },
    );
    for (output, reference) in [(&trimmed, &trim_reference), (&rotated, &rotate_reference)] {
        let mut whole = std::fs::read(output).unwrap();
        let mut expected = std::fs::read(reference).unwrap();
        assert_eq!(whole.len(), expected.len(), "{}", output.display());
        zero_times(&mut whole);
        zero_times(&mut expected);
        assert!(whole == expected, "{} changed", output.display());
    }
}

fn colr_count(path: &Path) -> usize {
    entry_kinds(path)
        .iter()
        .filter(|kind| **kind == *b"colr")
        .count()
}

#[test]
fn matroska_colour_tags_reach_stream_copies_without_stream_vui() {
    use super::picture_format::HdrMetadata;
    let dir = tempfile::tempdir().unwrap();
    for (name, transfer, transfer_name) in [("pq", 16u8, "smpte2084"), ("hlg", 18, "arib-std-b67")]
    {
        let input = tagged_source(
            dir.path(),
            name,
            None,
            Some((9, transfer, 9)),
            HdrMetadata::default(),
        );
        let remuxed = dir.path().join(format!("{name}.mp4"));
        let data = run("video-remux", json!({ "input": input, "output": remuxed }))
            .unwrap()
            .data;
        assert!(data.get("warnings").is_none(), "{data}");
        let video = &inspect(&remuxed)["tracks"][0];
        assert_eq!(video["color_primaries"], "bt2020", "{video}");
        assert_eq!(video["color_transfer"], transfer_name, "{video}");
        assert_eq!(video["color_matrix"], "bt2020nc", "{video}");
        assert_eq!(video["color_range"], "tv", "{video}");
        assert_eq!(video["hdr"], name, "{video}");
        let expected = [b'n', b'c', b'l', b'x', 0, 9, 0, transfer, 0, 9, 0].to_vec();
        assert_eq!(
            entry_box(&remuxed, *b"colr"),
            Some(expected.clone()),
            "{name}"
        );
        assert_eq!(colr_count(&remuxed), 1, "{name}");
        let cut = dir.path().join(format!("{name}-cut.mp4"));
        run(
            "video-trim",
            json!({ "input": input, "start": 0.2, "end": 0.4, "start_mode": "keyframe", "output": cut }),
        )
        .unwrap();
        assert_eq!(entry_box(&cut, *b"colr"), Some(expected), "{name}");
        assert_eq!(colr_count(&cut), 1, "{name}");
    }
}

#[test]
fn stream_vui_wins_over_a_disagreeing_matroska_colour() {
    use super::picture_format::HdrMetadata;
    use rav1e::color::{
        ColorDescription, ColorPrimaries, MatrixCoefficients, TransferCharacteristics,
    };
    let dir = tempfile::tempdir().unwrap();
    let stream = ColorDescription {
        color_primaries: ColorPrimaries::BT709,
        transfer_characteristics: TransferCharacteristics::BT709,
        matrix_coefficients: MatrixCoefficients::BT709,
    };
    let input = tagged_source(
        dir.path(),
        "clash",
        Some(stream),
        Some((9, 16, 9)),
        HdrMetadata::default(),
    );
    let remuxed = dir.path().join("clash.mp4");
    let data = run("video-remux", json!({ "input": input, "output": remuxed }))
        .unwrap()
        .data;
    let warning = data["warnings"][0].as_str().unwrap_or_default();
    assert!(
        warning.contains("primaries bt709, transfer bt709, matrix bt709, range tv")
            && warning.contains("primaries bt2020, transfer smpte2084, matrix bt2020nc, range tv"),
        "{data}"
    );
    let video = &inspect(&remuxed)["tracks"][0];
    assert_eq!(video["color_primaries"], "bt709", "{video}");
    assert_eq!(video["color_transfer"], "bt709", "{video}");
    assert_eq!(video["color_matrix"], "bt709", "{video}");
    assert_eq!(video["hdr"], Value::Null, "{video}");
    assert_eq!(colr_count(&remuxed), 0);
}

#[test]
fn matroska_without_colour_adds_no_colr() {
    use super::picture_format::HdrMetadata;
    let dir = tempfile::tempdir().unwrap();
    let input = tagged_source(dir.path(), "bare", None, None, HdrMetadata::default());
    let remuxed = dir.path().join("bare.mp4");
    let data = run("video-remux", json!({ "input": input, "output": remuxed }))
        .unwrap()
        .data;
    assert!(data.get("warnings").is_none(), "{data}");
    assert_eq!(colr_count(&remuxed), 0);
    let video = &inspect(&remuxed)["tracks"][0];
    assert_eq!(video["color_primaries"], Value::Null, "{video}");
    assert_eq!(video["hdr"], Value::Null, "{video}");
}

#[test]
fn matroska_blocks_keep_decode_order_and_start_at_the_earliest_frame() {
    use super::mkv_writer::{Block, Kind, Payload, TrackSpec, write};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reordered.mkv");
    let specs = [
        TrackSpec {
            kind: Kind::Video {
                width: 16,
                height: 16,
                colour: None,
                hdr: super::picture_format::HdrMetadata::default(),
            },
            codec_id: "V_MPEG4/ISO/AVC",
            private: vec![1, 100, 0, 10, 255, 224, 0],
            default_duration_ns: Some(40_000_000),
            codec_delay_ns: 0,
            seek_pre_roll_ns: 0,
        },
        TrackSpec {
            kind: Kind::Audio {
                rate: 48_000,
                channels: 1,
            },
            codec_id: "A_MPEG/L3",
            private: Vec::new(),
            default_duration_ns: None,
            codec_delay_ns: 0,
            seek_pre_roll_ns: 0,
        },
    ];
    let block = |track: usize, ms: u64, key: bool| Block {
        track,
        time_ns: ms * 1_000_000,
        key,
        payload: Payload::Bytes(vec![track as u8, ms as u8]),
    };
    let video = [0, 120, 40, 80, 160, 280, 200, 240];
    let mut blocks: Vec<Block> = video
        .iter()
        .map(|ms| block(1, *ms, *ms == 0 || *ms == 160))
        .collect();
    blocks.extend((0..12).map(|index| block(2, index * 24, true)));
    write(&path, "matroska", &specs, &blocks, &[], 320.0).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut cluster = 0i64;
    let mut stored = [Vec::new(), Vec::new()];
    let mut clusters = Vec::new();
    let mut at = bytes
        .windows(4)
        .position(|id| id == [0x1F, 0x43, 0xB6, 0x75])
        .unwrap();
    let size = |at: usize| -> (usize, usize) {
        let length = bytes[at].leading_zeros() as usize + 1;
        let value = bytes[at + 1..at + length]
            .iter()
            .fold(usize::from(bytes[at]) & (0xFF >> length), |sum, byte| {
                (sum << 8) | usize::from(*byte)
            });
        (length, value)
    };
    loop {
        if bytes[at..].starts_with(&[0x1F, 0x43, 0xB6, 0x75]) {
            at += 4 + size(at + 4).0;
            continue;
        }
        if !matches!(bytes[at], 0xE7 | 0xA3) {
            break;
        }
        let (length, value) = size(at + 1);
        let body = &bytes[at + 1 + length..][..value];
        match bytes[at] {
            0xE7 => {
                cluster = body
                    .iter()
                    .fold(0, |sum, byte| (sum << 8) | i64::from(*byte));
                clusters.push(cluster);
            }
            0xA3 => {
                let time = cluster + i64::from(i16::from_be_bytes([body[1], body[2]]));
                assert_eq!(body[4..], [body[0] & 0x7F, time as u8]);
                stored[usize::from(body[0] & 0x7F) - 1].push(time as u64);
            }
            _ => break,
        }
        at += 1 + length + value;
    }
    assert_eq!(stored[0], video);
    assert_eq!(
        stored[1],
        (0..12).map(|index| index * 24).collect::<Vec<_>>()
    );
    assert_eq!(clusters, [0, 160]);
}

fn soft_miss(made: &image::RgbImage, expected: &image::RgbImage) -> f64 {
    assert_eq!(made.dimensions(), expected.dimensions());
    let (width, height) = made.dimensions();
    let mut total = 0.0;
    for y in 0..height {
        for x in 0..width {
            let mut error = [0i32; 3];
            let mut count = 0;
            for row in y.saturating_sub(2)..(y + 3).min(height) {
                for column in x.saturating_sub(2)..(x + 3).min(width) {
                    let pair = made.get_pixel(column, row).0;
                    let pair = pair.iter().zip(expected.get_pixel(column, row).0);
                    for (sum, (a, b)) in error.iter_mut().zip(pair) {
                        *sum += i32::from(*a) - i32::from(b);
                    }
                    count += 1;
                }
            }
            total += error
                .map(|sum| f64::from(sum.abs()) / f64::from(count))
                .iter()
                .sum::<f64>();
        }
    }
    total / f64::from(width * height * 3)
}

#[test]
fn hdr_frames_and_gifs_are_tone_mapped_to_sdr() {
    use super::frames::{Animation, write_gif};
    use rav1e::color::TransferCharacteristics;
    const LIMIT: f64 = 3.2;
    let dir = tempfile::tempdir().unwrap();
    let mut misses = Vec::new();
    for (name, transfer) in [
        ("sdr", TransferCharacteristics::BT709),
        ("pq", TransferCharacteristics::SMPTE2084),
        ("hlg", TransferCharacteristics::HLG),
    ] {
        let tagged = hdr_source(
            dir.path(),
            name,
            transfer,
            super::picture_format::HdrMetadata::default(),
        );
        let still = dir.path().join(format!("{name}.png"));
        run(
            "video-frames",
            json!({ "input": tagged, "at": ["0.2"], "format": "png", "output": still }),
        )
        .unwrap();
        let made = image::open(&still).unwrap().to_rgb8();
        let clip = super::h264::Clip::open(&tagged).unwrap();
        let picture = wide_frames(&tagged)[5].to_8bit();
        let (width, height) = (picture.width, picture.height);
        let expected = super::tonemap::Stills::new(&clip)
            .rgb(picture.clone(), width, height)
            .unwrap();
        let worst = made
            .as_raw()
            .iter()
            .zip(expected.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 3, "{name}: {worst}");
        let gif = dir.path().join(format!("{name}.gif"));
        let data = run(
            "video-to-gif",
            json!({ "input": tagged, "start": 0.2, "duration": 0.04, "fps": 25, "output": gif }),
        )
        .unwrap()
        .data;
        assert_eq!(data["frames"], 1, "{name}: {data}");
        let first = image::open(&gif).unwrap().to_rgb8();
        let unmapped = dir.path().join(format!("{name}-unmapped.gif"));
        let animation = Animation {
            width,
            height,
            frames: vec![(picture.rgb(clip.color, width, height).unwrap(), 0.04)],
        };
        write_gif(&animation, &unmapped, 256, true, 1.0, 0).unwrap();
        let unmapped = image::open(&unmapped).unwrap().to_rgb8();
        misses.push((
            name,
            soft_miss(&first, &expected),
            soft_miss(&unmapped, &expected),
        ));
    }
    println!("GIF misses (name, written, without tone mapping): {misses:?}");
    let sdr = misses[0].1;
    let failed: Vec<_> = misses
        .iter()
        .filter(|(_, miss, _)| *miss > LIMIT || *miss > sdr * 1.1)
        .collect();
    assert!(failed.is_empty(), "too far from the source: {failed:?}");
    for (name, _, unmapped) in &misses[1..] {
        assert!(
            *unmapped > LIMIT && *unmapped > sdr * 1.1,
            "{name}: a GIF without tone mapping passes ({unmapped})"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn only_pq_and_hlg_sources_reencode_as_hevc_by_default() {
    use rav1e::color::TransferCharacteristics;
    let dir = tempfile::tempdir().unwrap();
    for (source, transfer, codec, depth) in [
        ("pq", TransferCharacteristics::SMPTE2084, "HEVC Main 10", 10),
        ("hlg", TransferCharacteristics::HLG, "HEVC Main 10", 10),
        ("sdr", TransferCharacteristics::BT709, "H.264 High", 8),
    ] {
        let input = hdr_source(
            dir.path(),
            source,
            transfer,
            super::picture_format::HdrMetadata::default(),
        );
        let original = inspect(&input)["tracks"][0].clone();
        assert_eq!(original["bit_depth"], 10, "{source}: {original}");
        for (tool, extra) in [
            ("video-crop", json!({ "aspect": "1:1" })),
            ("video-resize", json!({ "scale": 50 })),
            ("video-fade", json!({ "fade_in": 0.1, "fade_out": 0.1 })),
            ("video-converter", json!({ "format": "mp4" })),
        ] {
            let output = dir.path().join(format!("{source}-{tool}.mp4"));
            let mut args = extra;
            args["input"] = json!(input);
            args["output"] = json!(output);
            let data = run(tool, args).unwrap().data;
            assert_eq!(data["video_codec"], codec, "{source} {tool}: {data}");
            let made = &inspect(&output)["tracks"][0];
            assert_eq!(made["bit_depth"], depth, "{source} {tool}: {made}");
            for tag in ["color_primaries", "color_transfer", "color_matrix"] {
                assert_eq!(made[tag], original[tag], "{source} {tool} {tag}: {made}");
            }
        }
    }
}

#[test]
fn hdr_becomes_sdr_in_avi_files() {
    let dir = tempfile::tempdir().unwrap();
    for (name, transfer) in [
        ("pq", rav1e::color::TransferCharacteristics::SMPTE2084),
        ("hlg", rav1e::color::TransferCharacteristics::HLG),
    ] {
        let input = hdr_source(
            dir.path(),
            name,
            transfer,
            super::picture_format::HdrMetadata::default(),
        );
        let [avi, mp4] = ["avi", "mp4"].map(|format| {
            let output = dir.path().join(format!("{name}.{format}"));
            let data = run(
                "video-converter",
                json!({ "input": input, "codec": "h264", "quality": "high", "output": output }),
            )
            .unwrap()
            .data;
            assert!(data.to_string().contains("tone-mapped"), "{name}: {data}");
            output
        });
        let drift = plane_drift(&pictures(&avi)[5], &pictures(&mp4)[5]);
        assert!(drift.iter().all(|drift| *drift < 4.0), "{name}: {drift:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_chosen_codec_wins_over_hdr_and_other_tools_stay_h264() {
    let dir = tempfile::tempdir().unwrap();
    let input = hdr_source(
        dir.path(),
        "hlg",
        rav1e::color::TransferCharacteristics::HLG,
        super::picture_format::HdrMetadata::default(),
    );
    for (tool, mut args) in [
        ("video-crop", json!({ "aspect": "1:1", "codec": "h264" })),
        ("video-resize", json!({ "scale": 50, "codec": "h264" })),
        (
            "video-fade",
            json!({ "fade_in": 0.1, "fade_out": 0.1, "codec": "h264" }),
        ),
        ("video-converter", json!({ "codec": "h264" })),
        (
            "video-adjust",
            json!({ "saturation": 1.2, "codec": "h264" }),
        ),
        ("video-stabilize", json!({})),
    ] {
        args["input"] = json!(input);
        let output = dir.path().join(format!("{tool}.mp4"));
        args["output"] = json!(output);
        let data = run(tool, args).unwrap().data;
        assert!(data.to_string().contains("tone-mapped"), "{tool}: {data}");
        let made = &inspect(&output)["tracks"][0];
        assert_eq!(made["codec"], "avc1", "{tool}: {made}");
        assert_eq!(made["bit_depth"], 8, "{tool}: {made}");
        assert_eq!(made["color_transfer"], "bt709", "{tool}: {made}");
    }
}

#[test]
fn copies_named_mov_are_quicktime_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-h264-aac.mp4");
    let sound = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-aac.m4a");
    let subtitles = dir.path().join("words.srt");
    std::fs::write(&subtitles, "1\n00:00:00,000 --> 00:00:00,200\nhello\n").unwrap();
    for (tool, extra) in [
        ("mute-video", json!({})),
        ("video-trim", json!({ "start": 0, "end": 0.3 })),
        ("video-loop", json!({ "count": 2 })),
        ("video-rotate", json!({ "rotate": "90" })),
        ("video-speed", json!({ "speed": 2, "audio": "drop" })),
        ("video-volume", json!({ "volume_db": -6 })),
        ("video-add-audio", json!({ "audio": sound })),
        (
            "video-subtitles",
            json!({ "subtitles": subtitles, "mode": "track" }),
        ),
        ("video-concat", json!({ "input": [input, input] })),
        ("video-reverse", json!({})),
        ("video-reverse", json!({ "audio": "drop" })),
    ] {
        for (ext, brand) in [("mov", b"qt  "), ("mp4", b"isom")] {
            let output = dir.path().join(format!("{tool}.{ext}"));
            let mut args = json!({ "input": input, "output": output, "overwrite": true });
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            run(tool, args).unwrap_or_else(|error| panic!("{tool} {ext}: {error:#}"));
            let bytes = std::fs::read(&output).unwrap();
            assert_eq!(
                &bytes[4..12],
                [&b"ftyp"[..], &brand[..]].concat(),
                "{tool} {ext}"
            );
            assert!(!pictures(&output).is_empty(), "{tool} {ext}");
        }
    }
}

#[test]
fn reversed_videos_are_written_to_mp4_and_mov_names_only() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for name in ["out.mkv", "out.webm", "out.avi", "out"] {
        let target = dir.path().join(name);
        let message = invalid_message("video-reverse", json!({ "input": input, "output": target }));
        assert!(
            message.contains("must end in .mp4 or .mov or .m4v"),
            "{message}"
        );
        assert!(!target.exists());
    }
}
