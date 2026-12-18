use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rav1e::color::{
    ChromaSampling, ColorDescription, ColorPrimaries, MatrixCoefficients, PixelRange,
    TransferCharacteristics,
};
use rav1e::config::SpeedSettings;
use rav1e::prelude::{Config, Context, EncoderConfig, EncoderStatus};

use super::codecs::Av1;
use super::grade::Grade;
use super::h264::{Clip, Color, Frames, Orient, Picture, Signal};
use super::overlay::Overlay;
use super::picture_format::PictureFormat;
use super::stabilize::Motion;
use super::video_denoise::{Denoiser, Strength, Tables};
use super::wide_ops::{Op, Ops, Picks, Planar};
use super::wide_picture::{Delivered, Depth, Image, Subsampling, WidePicture};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn both_depths(path: &Path) -> (Vec<Picture>, Vec<Image>) {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    let eight = clip
        .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
            let mut out = Vec::new();
            while let Some((_, picture)) = frames.next()? {
                out.push(picture);
            }
            Ok(out)
        })
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    let full = clip
        .run_full_depth(&jobs, 1, &|_, frames: &mut Frames<'_, Image>| {
            let mut out = Vec::new();
            while let Some((_, image)) = frames.next()? {
                out.push(image);
            }
            Ok(out)
        })
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    (eight, full)
}

fn matches_the_8bit_path(wide: &WidePicture, eight: &Picture, name: &str) {
    let shift = u32::from(wide.depth - 8);
    let limit = (1u16 << wide.depth) - 1;
    let (chroma_width, chroma_height) = wide.chroma();
    assert_eq!(wide.y.len(), wide.width * wide.height, "{name}");
    assert_eq!(wide.u.len(), chroma_width * chroma_height, "{name}");
    assert_eq!(wide.v.len(), chroma_width * chroma_height, "{name}");
    assert_eq!(
        (wide.width, wide.height),
        (eight.width, eight.height),
        "{name}"
    );
    for plane in [&wide.y, &wide.u, &wide.v] {
        assert!(plane.iter().all(|sample| *sample <= limit), "{name}");
    }
    assert!(
        wide.y.iter().any(|sample| sample & ((1 << shift) - 1) != 0),
        "{name}: the low bits were lost"
    );
    for (sample, narrow) in wide.y.iter().zip(&eight.y) {
        let rounded = ((u32::from(*sample) + (1 << (shift - 1))) >> shift).min(255);
        assert_eq!(rounded, u32::from(*narrow), "{name}");
    }
    let (eight_width, eight_height) = eight.chroma();
    for (wide_plane, eight_plane) in [(&wide.u, &eight.u), (&wide.v, &eight.v)] {
        for row in 0..eight_height {
            let rows = row * chroma_height / eight_height..(row + 1) * chroma_height / eight_height;
            for column in 0..eight_width {
                let columns =
                    column * chroma_width / eight_width..(column + 1) * chroma_width / eight_width;
                let count = (rows.len() * columns.len()).max(1) as f64;
                let total: f64 = rows
                    .clone()
                    .flat_map(|y| columns.clone().map(move |x| (x, y)))
                    .map(|(x, y)| f64::from(wide_plane[y * chroma_width + x]))
                    .sum();
                let expected = total / count / f64::from(1u32 << shift);
                let actual = f64::from(eight_plane[row * eight_width + column]);
                assert!(
                    (expected - actual).abs() <= 1.0,
                    "{name}: {expected} {actual}"
                );
            }
        }
    }
    let view = wide.to_8bit();
    assert!(
        view.y == eight.y && view.u == eight.u && view.v == eight.v,
        "{name}"
    );
}

#[test]
fn ten_bit_hevc_and_prores_decode_at_full_depth_and_agree_with_the_8bit_path() {
    for (name, layout) in [
        ("tiny-hevc-422.mov", Subsampling::Yuv422),
        ("tiny-prores.mov", Subsampling::Yuv422),
    ] {
        let (eight, full) = both_depths(&fixture(name));
        assert!(!eight.is_empty(), "{name}");
        assert_eq!(eight.len(), full.len(), "{name}");
        for (picture, image) in eight.iter().zip(&full) {
            let Image::Wide(wide) = image else {
                panic!("{name} came back as 8-bit");
            };
            assert_eq!(wide.depth, 10, "{name}");
            assert_eq!(wide.subsampling, layout, "{name}");
            matches_the_8bit_path(wide, picture, name);
        }
    }
}

#[test]
fn eight_bit_sources_stay_8_bit_when_full_depth_is_asked_for() {
    let (eight, full) = both_depths(&fixture("tiny-hevc.mp4"));
    assert!(!eight.is_empty());
    assert_eq!(eight.len(), full.len());
    for (picture, image) in eight.iter().zip(&full) {
        let Image::Eight(same) = image else {
            panic!("an 8-bit picture was widened");
        };
        assert!(same.y == picture.y && same.u == picture.u && same.v == picture.v);
    }
}

pub(super) type Planes10 = [Vec<u16>; 3];

pub(super) fn av1_10bit_stream(
    (width, height): (usize, usize),
    (colour, pixel_range): (Option<ColorDescription>, PixelRange),
    frames: &[Planes10],
) -> (Vec<Vec<u8>>, Vec<u8>) {
    let config = EncoderConfig {
        width,
        height,
        bit_depth: 10,
        chroma_sampling: ChromaSampling::Cs420,
        pixel_range,
        color_description: colour,
        quantizer: 20,
        low_latency: true,
        speed_settings: SpeedSettings::from_preset(10),
        ..EncoderConfig::default()
    };
    let mut encoder: Context<u16> = Config::new()
        .with_encoder_config(config)
        .with_threads(1)
        .new_context()
        .unwrap();
    let raw =
        |plane: &[u16]| -> Vec<u8> { plane.iter().flat_map(|value| value.to_le_bytes()).collect() };
    for [y, u, v] in frames {
        let mut frame = encoder.new_frame();
        frame.planes[0].copy_from_raw_u8(&raw(y), width * 2, 2);
        frame.planes[1].copy_from_raw_u8(&raw(u), width, 2);
        frame.planes[2].copy_from_raw_u8(&raw(v), width, 2);
        encoder.send_frame(frame).unwrap();
    }
    encoder.flush();
    let mut packets = Vec::new();
    loop {
        match encoder.receive_packet() {
            Ok(packet) => packets.push(packet.data),
            Err(EncoderStatus::Encoded) => {}
            Err(EncoderStatus::LimitReached) => break,
            Err(error) => panic!("{error}"),
        }
    }
    (packets, encoder.container_sequence_header())
}

fn av1_10bit(width: usize, height: usize, count: usize) -> Vec<Vec<u8>> {
    let ramp = |width: usize, height: usize, offset: usize| -> Vec<u16> {
        (0..width * height)
            .map(|at| (((at * 1021 / (width * height)) + offset * 37) % 1024) as u16)
            .collect()
    };
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let frames: Vec<Planes10> = (0..count)
        .map(|index| {
            [
                ramp(width, height, index),
                ramp(chroma_width, chroma_height, index + 3),
                ramp(chroma_width, chroma_height, index + 7),
            ]
        })
        .collect();
    let colour = ColorDescription {
        color_primaries: ColorPrimaries::BT2020,
        transfer_characteristics: TransferCharacteristics::SMPTE2084,
        matrix_coefficients: MatrixCoefficients::BT2020NCL,
    };
    av1_10bit_stream((width, height), (Some(colour), PixelRange::Full), &frames).0
}

type Sequence = Option<(u8, u8, u8, bool, u8)>;

fn av1_images(packets: &[Vec<u8>], depth: Depth) -> (Vec<Image>, Sequence) {
    let mut decoder = Av1::new(depth).unwrap();
    let mut images = Vec::new();
    for (index, packet) in packets.iter().enumerate() {
        images.extend(decoder.feed(packet, index).unwrap());
    }
    images.extend(decoder.flush().unwrap());
    images.sort_by_key(|(_, index)| *index);
    let sequence = decoder.sequence();
    (
        images.into_iter().map(|(image, _)| image).collect(),
        sequence,
    )
}

#[test]
fn a_generated_10_bit_av1_stream_decodes_at_full_depth_with_its_colour() {
    let packets = av1_10bit(64, 48, 3);
    let (full, sequence) = av1_images(&packets, Depth::Full);
    let (eight, _) = av1_images(&packets, Depth::Eight);
    assert_eq!(sequence, Some((9, 16, 9, true, 0)));
    assert_eq!(full.len(), 3);
    assert_eq!(eight.len(), 3);
    for (image, picture) in full.iter().zip(eight) {
        let Image::Wide(wide) = image else {
            panic!("the 10-bit AV1 picture came back as 8-bit");
        };
        let Image::Eight(picture) = picture else {
            panic!("the default AV1 path widened a picture");
        };
        assert_eq!((wide.depth, wide.subsampling), (10, Subsampling::Yuv420));
        assert_eq!((wide.width, wide.height), (64, 48));
        matches_the_8bit_path(wide, &picture, "AV1");
    }
}

#[test]
fn hevc_clips_carry_the_colour_signal_their_stream_states() {
    let signal = |name: &str| {
        let signal = Clip::open(&fixture(name)).unwrap().signal;
        (
            signal.primaries,
            signal.transfer,
            signal.matrix,
            signal.full_range,
        )
    };
    assert_eq!(signal("tiny-hevc.ts"), (2, 2, 0, true));
    assert_eq!(signal("tiny-hevc-ref.mkv"), (2, 2, 0, true));
    assert_eq!(signal("tiny-hevc.mp4"), (2, 2, 2, false));
    let tagged = Signal::from_format(PictureFormat::from_colr(&[
        b'n', b'c', b'l', b'x', 0, 9, 0, 16, 0, 9, 0x80,
    ]));
    assert_eq!(
        (
            tagged.primaries,
            tagged.transfer,
            tagged.matrix,
            tagged.full_range
        ),
        (9, 16, 9, true)
    );
}

fn gap(wide: &Image, eight: &Image, luma_only: bool) -> u8 {
    let (Image::Wide(wide), Image::Eight(eight)) = (wide, eight) else {
        panic!("the depths changed");
    };
    let narrowed = wide.to_8bit();
    assert_eq!(
        (narrowed.width, narrowed.height),
        (eight.width, eight.height)
    );
    assert_eq!(narrowed.u.len(), eight.u.len());
    let chroma = if luma_only { 0 } else { eight.u.len() };
    narrowed
        .y
        .iter()
        .chain(&narrowed.u[..chroma])
        .chain(&narrowed.v[..chroma])
        .zip(
            eight
                .y
                .iter()
                .chain(&eight.u[..chroma])
                .chain(&eight.v[..chroma]),
        )
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

fn synthetic((width, height): (usize, usize), depth: u8, subsampling: Subsampling) -> WidePicture {
    let scale = 1u16 << (depth - 10);
    let (chroma_width, chroma_height) = subsampling.chroma(width, height);
    let plane = |w: usize, h: usize, value: &dyn Fn(usize, usize) -> usize| -> Vec<u16> {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| value(x, y) as u16 * scale + (x + y) as u16 % scale)
            .collect()
    };
    WidePicture::new(
        (width, height),
        depth,
        subsampling,
        [
            plane(width, height, &|x, y| 64 + x * 9 + y * 3 + (x * y) % 4),
            plane(chroma_width, chroma_height, &|x, y| {
                300 + x * 11 * width / chroma_width / 2 + y * 2 + x % 3
            }),
            plane(chroma_width, chroma_height, &|x, y| {
                700 - x * 7 * width / chroma_width / 2 - y * 5 * height / chroma_height / 2
            }),
        ],
    )
    .unwrap()
}

fn mark() -> image::RgbaImage {
    image::RgbaImage::from_fn(12, 10, |x, y| {
        image::Rgba([
            (x * 20) as u8,
            200 - (y * 15) as u8,
            90,
            if x < 2 { 0 } else { (60 + x * 15) as u8 },
        ])
    })
}

fn quarter() -> Orient {
    Orient::from_matrix(&[0, 1, 0, -1, 0, 0, 0, 0, 1])
}

fn sources() -> Vec<(&'static str, WidePicture, bool)> {
    let (av1, _) = av1_images(&av1_10bit(64, 48, 1), Depth::Full);
    let Some(Image::Wide(av1)) = av1.into_iter().next() else {
        panic!("the AV1 picture is not wide");
    };
    let (_, hevc) = both_depths(&fixture("tiny-hevc-422.mov"));
    let Some(Image::Wide(hevc)) = hevc.into_iter().next() else {
        panic!("the HEVC picture is not wide");
    };
    let full = synthetic((40, 30), 10, Subsampling::Yuv444);
    vec![
        ("av1 4:2:0", av1, false),
        (
            "hevc 4:2:2 as 4:2:0",
            hevc.clone().resampled(Subsampling::Yuv420),
            false,
        ),
        ("hevc 4:2:2 luma", hevc, true),
        (
            "10-bit 4:2:0",
            synthetic((66, 50), 10, Subsampling::Yuv420),
            false,
        ),
        (
            "12-bit 4:2:0",
            synthetic((47, 33), 12, Subsampling::Yuv420),
            false,
        ),
        (
            "10-bit 4:4:4 as 4:2:0",
            full.clone().resampled(Subsampling::Yuv420),
            false,
        ),
        ("10-bit 4:4:4 luma", full, true),
    ]
}

type Step = Box<dyn Fn(Image) -> Image>;

fn steps() -> Vec<(&'static str, u8, Step)> {
    let full = Color::new(1, true, 48);
    let grade = Arc::new(Grade::new(0.04, 1.1, 1.3, 1.0).unwrap());
    let overlay = Arc::new(Overlay::new(&mark(), 6, 4, 0.8));
    let flip = Orient::from_matrix(&[-1, 0, 0, 0, 1, 0, 0, 0, 1]);
    let half = Orient::from_matrix(&[-1, 0, 0, 0, -1, 0, 0, 0, 1]);
    let chain = Ops::new()
        .then(Op::Crop(2, 2, 36, 26))
        .then(Op::Limit(full))
        .then(Op::Grade(grade.clone()))
        .then(Op::Backdrop {
            inner: (24, 18),
            area: (4, 0, 20, 26),
            size: (30, 40),
        })
        .then(Op::Overlay(overlay.clone()));
    vec![
        (
            "crop",
            0,
            Box::new(|image: Image| image.crop(10, 6, 20, 14)),
        ),
        (
            "odd crop",
            0,
            Box::new(|image: Image| image.crop(9, 5, 15, 11)),
        ),
        ("pad", 0, Box::new(|image: Image| image.padded(80, 64))),
        (
            "flip",
            0,
            Box::new(move |image: Image| image.oriented(flip)),
        ),
        (
            "half turn",
            0,
            Box::new(move |image: Image| image.oriented(half)),
        ),
        (
            "quarter turn",
            0,
            Box::new(|image: Image| image.oriented(quarter())),
        ),
        (
            "shrink",
            1,
            Box::new(|image: Image| image.scaled(26, 20).unwrap()),
        ),
        (
            "enlarge",
            1,
            Box::new(|image: Image| image.scaled(90, 70).unwrap()),
        ),
        (
            "fit",
            1,
            Box::new(|image: Image| image.fitted(60, 60).unwrap()),
        ),
        (
            "limit",
            1,
            Box::new(move |image: Image| image.limited(full)),
        ),
        ("fade", 1, Box::new(|image: Image| image.faded(0.37))),
        (
            "grade",
            1,
            Box::new(move |image: Image| image.graded(&grade)),
        ),
        (
            "brighten",
            1,
            Box::new(|image: Image| image.brightened(-20.4)),
        ),
        ("blur", 1, Box::new(|image: Image| image.blurred(3, 2))),
        (
            "overlay",
            1,
            Box::new(move |image: Image| image.overlaid(&overlay)),
        ),
        (
            "warp",
            1,
            Box::new(|image: Image| {
                image.warped(Motion {
                    dx: 1.3,
                    dy: -0.7,
                    angle: 0.02,
                })
            }),
        ),
        (
            "denoise",
            1,
            Box::new(|image: Image| {
                let tables = Tables::new(Strength::derive(4.0, None, None, None));
                let mut denoiser = Denoiser::new(tables);
                let first = image.clone().brightened(6.0).denoised(&mut denoiser);
                drop(first);
                image.denoised(&mut denoiser)
            }),
        ),
        (
            "chain",
            2,
            Box::new(move |image: Image| chain.apply(image).unwrap()),
        ),
    ]
}

#[test]
fn every_operation_at_full_depth_narrows_to_the_8bit_result() {
    let mut failures = Vec::new();
    for (source, wide, luma_only) in sources() {
        let eight = wide.to_8bit();
        for (name, limit, step) in steps() {
            let found = gap(
                &step(Image::Wide(wide.clone())),
                &step(Image::Eight(eight.clone())),
                luma_only,
            );
            if found > limit {
                failures.push(format!("{source} {name}: {found} > {limit}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

fn at(picture: &WidePicture, plane: usize, (x, y): (usize, usize)) -> u16 {
    let width = if plane == 0 {
        picture.width
    } else {
        picture.chroma().0
    };
    [&picture.y, &picture.u, &picture.v][plane][y * width + x]
}

#[test]
fn ten_bit_samples_keep_their_low_bits_through_crop_pad_and_orient() {
    let source = synthetic((30, 20), 10, Subsampling::Yuv420);
    assert!(source.y.iter().any(|value| value % 4 != 0));
    let cropped = source.crop(6, 4, 13, 9);
    assert_eq!((cropped.width, cropped.height), (13, 9));
    for y in 0..9 {
        for x in 0..13 {
            assert_eq!(at(&cropped, 0, (x, y)), at(&source, 0, (x + 6, y + 4)));
        }
    }
    for y in 0..5 {
        for x in 0..7 {
            assert_eq!(at(&cropped, 1, (x, y)), at(&source, 1, (x + 3, y + 2)));
            assert_eq!(at(&cropped, 2, (x, y)), at(&source, 2, (x + 3, y + 2)));
        }
    }
    let padded = source.clone().padded(40, 26);
    assert_eq!((padded.y[0], padded.u[0], padded.v[0]), (64, 512, 512));
    for y in 0..20 {
        for x in 0..30 {
            assert_eq!(at(&padded, 0, (x + 4, y + 2)), at(&source, 0, (x, y)));
        }
    }
    let turned = source.clone().oriented(quarter());
    assert_eq!((turned.width, turned.height), (20, 30));
    for y in 0..20 {
        for x in 0..30 {
            assert_eq!(at(&turned, 0, (19 - y, x)), at(&source, 0, (x, y)));
        }
    }
    for y in 0..10 {
        for x in 0..15 {
            assert_eq!(at(&turned, 1, (9 - y, x)), at(&source, 1, (x, y)));
        }
    }
    let back = Orient::from_matrix(&[0, -1, 0, 1, 0, 0, 0, 0, 1]);
    let round = turned.oriented(back);
    assert!(round.y == source.y && round.u == source.u && round.v == source.v);
}

#[test]
fn scaling_flat_and_gradient_10_bit_pictures_keeps_their_levels() {
    let flat = WidePicture::new(
        (40, 30),
        10,
        Subsampling::Yuv420,
        [vec![517; 1200], vec![301; 300], vec![723; 300]],
    )
    .unwrap();
    for (width, height) in [(20, 16), (64, 48), (41, 29)] {
        let scaled = flat.clone().scaled(width, height).unwrap();
        assert!(scaled.y.iter().all(|value| *value == 517));
        assert!(scaled.u.iter().all(|value| *value == 301));
        assert!(scaled.v.iter().all(|value| *value == 723));
    }
    let width = 64;
    let ramp: Vec<u16> = (0..width * 8)
        .map(|at| 100 + (at % width) as u16 * 13)
        .collect();
    let gradient = WidePicture::new(
        (width, 8),
        10,
        Subsampling::Yuv420,
        [ramp, vec![512; 128], vec![512; 128]],
    )
    .unwrap();
    for target in [32, 48, 100] {
        let scaled = gradient.clone().scaled(target, 8).unwrap();
        let step = width as f64 / target as f64;
        let mut fine = false;
        for (x, value) in scaled.y.iter().enumerate().take(target - 3).skip(3) {
            let centre = (x as f64 + 0.5) * step - 0.5;
            let expected = 100.0 + 13.0 * centre;
            let found = f64::from(*value);
            assert!(
                (found - expected).abs() <= 1.0,
                "{target} {x}: {found} {expected}"
            );
            fine |= value % 4 != 0;
        }
        assert!(fine, "{target}: only 8-bit levels are left");
    }
}

#[test]
fn quarter_turns_of_4_2_2_move_the_chroma_with_the_picture() {
    let (width, height) = (6, 4);
    let chroma = |x: usize, y: usize| (100 + x * 40 + y * 7) as u16;
    let source = WidePicture::new(
        (width, height),
        10,
        Subsampling::Yuv422,
        [
            (0..24).map(|at| 64 + at as u16 * 5).collect(),
            (0..12).map(|at| chroma(at % 3, at / 3)).collect(),
            (0..12).map(|at| 900 - chroma(at % 3, at / 3)).collect(),
        ],
    )
    .unwrap();
    let turned = source.clone().oriented(quarter());
    assert_eq!(turned.subsampling, Subsampling::Yuv422);
    assert_eq!((turned.width, turned.height), (4, 6));
    assert_eq!(turned.chroma(), (2, 6));
    for row in 0..6 {
        for column in 0..2 {
            let (left, right) = (2 * column, 2 * column + 1);
            let a = chroma(row / 2, height - 1 - left);
            let b = chroma(row / 2, height - 1 - right);
            let expected = (a + b).div_ceil(2);
            assert_eq!(at(&turned, 1, (column, row)), expected, "{column} {row}");
            assert_eq!(
                at(&turned, 2, (column, row)),
                (900 - a + 900 - b).div_ceil(2),
                "{column} {row}"
            );
        }
    }
    let paired = WidePicture::new(
        (width, height),
        10,
        Subsampling::Yuv422,
        [
            source.y.clone(),
            (0..12).map(|at| chroma(at % 3, at / 6)).collect(),
            (0..12).map(|at| chroma(at / 6, at % 3)).collect(),
        ],
    )
    .unwrap();
    let back = Orient::from_matrix(&[0, -1, 0, 1, 0, 0, 0, 0, 1]);
    let round = paired.clone().oriented(quarter()).oriented(back);
    assert_eq!(round.subsampling, Subsampling::Yuv422);
    assert!(round.y == paired.y && round.u == paired.u && round.v == paired.v);
    let full_turn = Image::Wide(paired.clone()).turn(quarter()).turn(quarter());
    let Image::Wide(full_turn) = full_turn else {
        panic!("the picture was narrowed");
    };
    assert_eq!((full_turn.width, full_turn.height), (6, 4));
}

#[test]
fn chroma_converts_to_4_2_0_by_averaging_the_samples_it_covers() {
    let (width, height) = (5, 3);
    let value = |x: usize, y: usize| (200 + x * 31 + y * 17 + (x * y) % 3) as u16;
    let plane = |columns: usize, rows: usize| -> Vec<u16> {
        (0..rows)
            .flat_map(|y| (0..columns).map(move |x| value(x, y)))
            .collect()
    };
    let luma: Vec<u16> = (0..15).map(|at| 64 + at as u16).collect();
    let make = |subsampling: Subsampling| {
        let (columns, rows) = subsampling.chroma(width, height);
        WidePicture::new(
            (width, height),
            10,
            subsampling,
            [luma.clone(), plane(columns, rows), plane(columns, rows)],
        )
        .unwrap()
    };
    let from_422 = make(Subsampling::Yuv422).resampled(Subsampling::Yuv420);
    let from_444 = make(Subsampling::Yuv444).resampled(Subsampling::Yuv420);
    assert_eq!(from_422.chroma(), (3, 2));
    assert_eq!(from_444.chroma(), (3, 2));
    assert_eq!(from_422.y, luma);
    for row in 0..2 {
        let rows: Vec<usize> = (2 * row..(2 * row + 2).min(height)).collect();
        for column in 0..3 {
            let pair: Vec<u16> = rows.iter().map(|y| value(column, *y)).collect();
            let expected = (pair.iter().sum::<u16>() + pair.len() as u16 / 2) / pair.len() as u16;
            assert_eq!(at(&from_422, 1, (column, row)), expected);
            assert_eq!(at(&from_422, 2, (column, row)), expected);
            let block: Vec<u16> = rows
                .iter()
                .flat_map(|y| (2 * column..(2 * column + 2).min(width)).map(move |x| value(x, *y)))
                .collect();
            let count = block.len() as u16;
            let expected = (block.iter().sum::<u16>() + count / 2) / count;
            assert_eq!(at(&from_444, 1, (column, row)), expected);
        }
    }
    let native = make(Subsampling::Yuv420);
    let round = native
        .clone()
        .resampled(Subsampling::Yuv444)
        .resampled(Subsampling::Yuv420);
    assert!(round.u == native.u && round.v == native.v);
    let narrowed = synthetic((10, 8), 10, Subsampling::Yuv422);
    let direct = narrowed.to_8bit();
    let converted = narrowed.resampled(Subsampling::Yuv420).to_8bit();
    for (a, b) in direct.u.iter().zip(&converted.u) {
        assert!(a.abs_diff(*b) <= 1);
    }
}

#[test]
fn full_depth_pictures_that_change_size_mid_stream_are_fitted_like_8_bit_ones() {
    let wide = synthetic((48, 36), 10, Subsampling::Yuv420);
    let eight = wide.to_8bit();
    let fitted = Image::fit(Image::Wide(wide), (64, 36)).unwrap();
    let reference = Picture::fit(Image::Eight(eight), (64, 36)).unwrap();
    let Image::Wide(fitted) = fitted else {
        panic!("the picture was narrowed");
    };
    assert_eq!((fitted.width, fitted.height, fitted.depth), (64, 36, 10));
    assert_eq!(fitted.y[0], 64);
    assert!(gap(&Image::Wide(fitted), &Image::Eight(reference), false) <= 1);
}

#[test]
fn frame_rate_changes_drop_and_repeat_wide_pictures_without_narrowing() {
    let frames: Vec<(usize, Image)> = (0..4)
        .map(|index| {
            let picture = synthetic((8, 6), 10, Subsampling::Yuv420).brightened(index as f64);
            (index, Image::Wide(picture))
        })
        .collect();
    let wanted = HashMap::from([(0, vec![0, 1]), (2, vec![2]), (3, vec![3, 4, 5])]);
    let mut source = frames.clone().into_iter();
    let mut picks = Picks::new(&wanted);
    let mut out = Vec::new();
    while let Some((slot, image)) = picks.next(&mut || Ok(source.next())).unwrap() {
        out.push((slot, image));
    }
    let slots: Vec<usize> = out.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(slots, vec![0, 1, 2, 3, 4, 5]);
    for ((_, image), from) in out.iter().zip([0, 0, 2, 3, 3, 3]) {
        let (Image::Wide(picked), Image::Wide(original)) = (image, &frames[from].1) else {
            panic!("a picture was narrowed");
        };
        assert_eq!(picked.y, original.y);
    }
}

#[test]
fn an_opaque_overlay_covers_exactly_its_area_in_every_chroma_layout() {
    let solid = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 40, 90, 255]));
    let overlay = Overlay::new(&solid, 2, 2, 1.0);
    let mut reference = synthetic((8, 6), 10, Subsampling::Yuv420).to_8bit();
    overlay.apply(&mut reference);
    let (luma, cb, cr) = (
        reference.y[2 * 8 + 2],
        reference.u[4 + 1],
        reference.v[4 + 1],
    );
    for layout in [
        Subsampling::Yuv420,
        Subsampling::Yuv422,
        Subsampling::Yuv444,
    ] {
        let source = synthetic((8, 6), 10, layout);
        let covered = source.clone().overlaid(&overlay);
        let (step_x, step_y) = layout.factors();
        let (chroma_width, chroma_height) = source.chroma();
        for y in 0..6 {
            for x in 0..8 {
                let inside = (2..6).contains(&x) && (2..6).contains(&y);
                let expected = if inside {
                    u16::from(luma) * 4
                } else {
                    at(&source, 0, (x, y))
                };
                assert_eq!(at(&covered, 0, (x, y)), expected, "{layout:?} {x} {y}");
            }
        }
        for y in 0..chroma_height {
            for x in 0..chroma_width {
                let inside = (2..6).contains(&(x * step_x)) && (2..6).contains(&(y * step_y));
                for (plane, value) in [(1, cb), (2, cr)] {
                    let expected = if inside {
                        u16::from(value) * 4
                    } else {
                        at(&source, plane, (x, y))
                    };
                    assert_eq!(at(&covered, plane, (x, y)), expected, "{layout:?} {x} {y}");
                }
            }
        }
    }
}
