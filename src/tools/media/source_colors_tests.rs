use super::h264::{Picture, Signal, assumed_colors};
use super::linear::Output;
use super::source_colors::SourceColors;

fn labels(primaries: u8, matrix: u8) -> Signal {
    Signal {
        primaries,
        transfer: primaries,
        matrix,
        full_range: false,
    }
}

#[test]
fn unlabeled_videos_are_bt601_only_up_to_704_by_576() {
    for size in [(320, 240), (640, 480), (704, 480), (704, 576)] {
        assert_eq!(assumed_colors(size), (6, 6), "{size:?}");
    }
    for size in [
        (720, 480),
        (720, 576),
        (704, 578),
        (854, 480),
        (480, 640),
        (1280, 720),
    ] {
        assert_eq!(assumed_colors(size), (1, 1), "{size:?}");
    }
}

#[test]
fn bt709_and_wide_gamut_videos_are_left_alone() {
    for codes in [(1, 1), (2, 1), (9, 9), (12, 1), (1, 2)] {
        let colors = SourceColors::unless_bt709(labels(codes.0, codes.1), (640, 360));
        assert_eq!(colors, None, "{codes:?}");
    }
    assert_eq!(SourceColors::unless_bt709(labels(2, 2), (854, 480)), None);
}

#[test]
fn hdr_videos_without_a_matrix_are_not_taken_for_bt601() {
    for transfer in [16, 18] {
        let hdr = Signal {
            transfer,
            ..labels(2, 2)
        };
        assert_eq!(SourceColors::unless_bt709(hdr, (640, 360)), None);
        let labeled = Signal {
            transfer,
            ..labels(9, 9)
        };
        assert_eq!(SourceColors::unless_bt709(labeled, (640, 360)), None);
    }
}

#[test]
fn a_full_range_source_has_the_colors_of_its_limited_range_twin() {
    let limited = SourceColors::unless_bt709(labels(6, 6), (640, 360)).unwrap();
    let full = Signal {
        full_range: true,
        ..labels(6, 6)
    };
    let full = SourceColors::unless_bt709(full, (640, 360)).unwrap();
    let scale = |value: f32, middle: f32, span: f32| (value - middle) * 255.0 / span;
    for [luma, blue, red] in [
        [81.0, 90.0, 240.0],
        [145.0, 54.0, 34.0],
        [180.0, 120.0, 140.0],
    ] {
        let ours = full.rgb([
            scale(luma, 16.0, 219.0),
            128.0 + scale(blue, 128.0, 224.0),
            128.0 + scale(red, 128.0, 224.0),
        ]);
        for (ours, twin) in ours.into_iter().zip(limited.rgb([luma, blue, red])) {
            assert!((ours - twin).abs() < 1e-3, "{ours} against {twin}");
        }
    }
}

#[test]
fn neutral_grays_and_odd_sizes_survive_the_conversion() {
    let colors = SourceColors::unless_bt709(labels(5, 6), (641, 361)).unwrap();
    let (width, height) = (641_usize, 361_usize);
    let chroma = width.div_ceil(2) * height.div_ceil(2);
    let picture = Picture {
        width,
        height,
        y: (0..width * height)
            .map(|at| 16 + (at % 220) as u8)
            .collect(),
        u: vec![128; chroma],
        v: vec![128; chroma],
    };
    let out = colors.picture_in(Output::Rec709, 2, &picture);
    assert_eq!((out.width, out.height), (width, height));
    for (ours, source) in out.y.iter().zip(&picture.y) {
        assert!(ours.abs_diff(*source) <= 1, "{ours} against {source}");
    }
    assert!(
        out.u
            .iter()
            .chain(&out.v)
            .all(|value| value.abs_diff(128) <= 1)
    );
}
