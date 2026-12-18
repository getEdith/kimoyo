use std::path::{Path, PathBuf};

use rav1e::color::{
    ChromaSampling, ColorDescription, ColorPrimaries, MatrixCoefficients, PixelRange,
    TransferCharacteristics,
};
use rav1e::config::SpeedSettings;
use rav1e::prelude::{Config, Context, EncoderConfig, EncoderStatus};

use super::codecs::Av1;
use super::h264::{Clip, Frames, Picture, Signal};
use super::picture_format::PictureFormat;
use super::wide_picture::{Depth, Image, Subsampling, WidePicture};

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

fn av1_10bit(width: usize, height: usize, count: usize) -> Vec<Vec<u8>> {
    let config = EncoderConfig {
        width,
        height,
        bit_depth: 10,
        chroma_sampling: ChromaSampling::Cs420,
        pixel_range: PixelRange::Full,
        color_description: Some(ColorDescription {
            color_primaries: ColorPrimaries::BT2020,
            transfer_characteristics: TransferCharacteristics::SMPTE2084,
            matrix_coefficients: MatrixCoefficients::BT2020NCL,
        }),
        quantizer: 20,
        speed_settings: SpeedSettings::from_preset(10),
        ..EncoderConfig::default()
    };
    let mut encoder: Context<u16> = Config::new()
        .with_encoder_config(config)
        .with_threads(1)
        .new_context()
        .unwrap();
    let ramp = |width: usize, height: usize, offset: usize| -> Vec<u8> {
        (0..width * height)
            .flat_map(|at| {
                let value = ((at * 1021 / (width * height)) + offset * 37) % 1024;
                (value as u16).to_le_bytes()
            })
            .collect()
    };
    for index in 0..count {
        let mut frame = encoder.new_frame();
        let (chroma_width, chroma_height) = (width / 2, height / 2);
        frame.planes[0].copy_from_raw_u8(&ramp(width, height, index), width * 2, 2);
        frame.planes[1].copy_from_raw_u8(
            &ramp(chroma_width, chroma_height, index + 3),
            chroma_width * 2,
            2,
        );
        frame.planes[2].copy_from_raw_u8(
            &ramp(chroma_width, chroma_height, index + 7),
            chroma_width * 2,
            2,
        );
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
    packets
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
