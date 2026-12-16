use std::path::Path;

use md5::Digest as _;

use super::h265_decoder::{Decoder, Frame, PixelData, parse_annex_b};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn digest(name: &str) -> (String, usize) {
    let data = fixture(name);
    let mut decoder = Decoder::new();
    let mut sequence = 0usize;
    let mut frames: Vec<((usize, i32), Frame)> = Vec::new();
    let mut keep = |frame: Frame| {
        if frame.pic_order_cnt == 0 && !frames.is_empty() {
            sequence += 1;
        }
        frames.push(((sequence, frame.pic_order_cnt), frame));
    };
    for nal in &parse_annex_b(&data) {
        if let Some(frame) = decoder.decode_nal(nal).unwrap() {
            keep(frame);
        }
    }
    while let Some(frame) = decoder.flush() {
        keep(frame);
    }
    frames.sort_by_key(|(key, _)| *key);
    let mut hasher = md5::Md5::new();
    for (_, frame) in &frames {
        assert_eq!(frame.chroma_format_idc, 2, "{name}");
        for plane in [&frame.y, &frame.u, &frame.v] {
            match plane {
                PixelData::U8(samples) => hasher.update(samples),
                PixelData::U16(samples) => {
                    for sample in samples {
                        hasher.update(sample.to_le_bytes());
                    }
                }
            }
        }
    }
    (
        data_encoding::HEXLOWER.encode(&hasher.finalize()),
        frames.len(),
    )
}

#[test]
fn hevc_422_decodes_byte_exact_against_the_reference_decoder() {
    for (name, expected) in [
        (
            "tiny-hevc-422-8bit.h265",
            "4e966e78d7a749a02f2603672aa59276",
        ),
        (
            "tiny-hevc-422-10bit.h265",
            "a43cb17f8cc272739e5c9a8ff58c828b",
        ),
    ] {
        let (md5, frames) = digest(name);
        assert_eq!(frames, 8, "{name}");
        assert_eq!(md5, expected, "{name}");
    }
}
