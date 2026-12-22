use image::{Rgba, RgbaImage};

use super::super::grade::Grade;
use super::super::overlay::Overlay;
use super::super::wide_picture::{Subsampling, WidePicture};
use super::{Light, srgb_level};

const CURVES: [(u8, &str, u16); 2] = [(16, "pq", 573), (18, "hlg", 721)];

fn flat(luma: u16, chroma: (u16, u16), subsampling: Subsampling) -> WidePicture {
    let (width, height) = subsampling.chroma(16, 16);
    WidePicture::new(
        (16, 16),
        10,
        subsampling,
        [
            vec![luma; 256],
            vec![chroma.0; width * height],
            vec![chroma.1; width * height],
        ],
    )
    .unwrap()
}

fn neutral_code(light: &Light, level: f64) -> u16 {
    let code = f64::from(light.codes([level as f32; 3])[0]);
    (64.0 + 876.0 * code).round() as u16
}

#[test]
fn unchanged_colours_survive_the_trip_through_light() {
    for (transfer, name, _) in CURVES {
        let light = Light::of(transfer).unwrap();
        for subsampling in [
            Subsampling::Yuv420,
            Subsampling::Yuv422,
            Subsampling::Yuv444,
        ] {
            for luma in (64..=940).step_by(73) {
                for chroma in [(512, 512), (530, 490), (495, 540)] {
                    let source = flat(luma, chroma, subsampling);
                    let mut made = source.clone();
                    light.edit(&mut made, (0, 0, 16, 16), |_, _, levels| Some(levels));
                    if chroma == (512, 512) || (200..800).contains(&luma) {
                        assert!(
                            made.y[0].abs_diff(luma) <= 1
                                && made.u[0].abs_diff(chroma.0) <= 1
                                && made.v[0].abs_diff(chroma.1) <= 1,
                            "{name} {subsampling:?} {luma} {chroma:?}: {} {} {}",
                            made.y[0],
                            made.u[0],
                            made.v[0]
                        );
                    }
                    let mut untouched = source.clone();
                    light.edit(&mut untouched, (0, 0, 16, 16), |_, _, _| None);
                    assert_eq!(untouched.y, source.y);
                    assert_eq!(untouched.u, source.u);
                }
            }
        }
    }
    assert!(Light::of(1).is_none() && Light::of(14).is_none());
}

#[test]
fn a_white_mark_sits_at_sdr_white_and_blends_like_sdr() {
    let white = RgbaImage::from_pixel(8, 8, Rgba([255, 255, 255, 255]));
    for (transfer, name, expected) in CURVES {
        let light = std::sync::Arc::new(Light::of(transfer).unwrap());
        for (opacity, wanted) in [(1.0, expected), (0.7, neutral_code(&light, 0.7))] {
            let mark = Overlay::new(&white, 4, 4, opacity).in_light(&light);
            let mut picture = flat(64, (512, 512), Subsampling::Yuv420);
            mark.apply_wide(&mut picture);
            let at = 6 * 16 + 6;
            assert!(
                picture.y[at].abs_diff(wanted) <= 1,
                "{name} {opacity}: {} against {wanted}",
                picture.y[at]
            );
            assert!(picture.u[3 * 8 + 3].abs_diff(512) <= 1, "{name}");
            assert_eq!(picture.y[0], 64, "{name}: outside the mark");
        }
    }
}

#[test]
fn a_grade_moves_hdr_grays_as_far_as_the_same_sdr_grays() {
    for (brightness, contrast, saturation, gamma) in [
        (0.05, 1.1, 1.2, 1.0),
        (-0.1, 0.8, 1.0, 1.0),
        (0.0, 1.0, 1.0, 1.4),
    ] {
        let grade = Grade::new(brightness, contrast, saturation, gamma).unwrap();
        for (transfer, name, _) in CURVES {
            let light = std::sync::Arc::new(Light::of(transfer).unwrap());
            for level in [40u8, 90, 126, 180, 215] {
                let shown = (f64::from(level) - 16.0) / 219.0;
                let mut picture =
                    flat(neutral_code(&light, shown), (512, 512), Subsampling::Yuv420);
                grade.in_light(&light).apply_wide(&mut picture);
                let table = grade.luma.as_ref().unwrap();
                let wanted = [-0.5, 0.5].map(|slack| {
                    let level = f64::from(table[usize::from(level)]) + slack;
                    neutral_code(&light, ((level - 16.0) / 219.0).max(0.0))
                });
                assert!(
                    (wanted[0].saturating_sub(2)..=wanted[1] + 2).contains(&picture.y[0]),
                    "{name} {level}: {} against {wanted:?}",
                    picture.y[0]
                );
                assert!(picture.u[0].abs_diff(512) <= 1, "{name}");
            }
        }
    }
    assert!(srgb_level(1.0) > 0.999);
}
