use super::*;

fn flat(width: usize, height: usize, y: u8, u: u8, v: u8) -> Picture {
    let chroma = width.div_ceil(2) * height.div_ceil(2);
    Picture {
        width,
        height,
        y: vec![y; width * height],
        u: vec![u; chroma],
        v: vec![v; chroma],
    }
}

#[test]
fn transfer_curves_invert_each_other() {
    for step in 0..=1000 {
        let value = step as f32 / 1000.0;
        assert!((linear_to_video_gamma(video_gamma_to_linear(value)) - value).abs() < 1e-5);
        assert!((linear_to_srgb(srgb_to_linear(value)) - value).abs() < 1e-5);
    }
}

#[test]
fn an_opaque_picture_round_trips_through_the_canvas() {
    let mut picture = flat(8, 6, 120, 120, 136);
    for (index, sample) in picture.y.iter_mut().enumerate() {
        *sample = 40 + (index * 7 % 160) as u8;
    }
    let canvas = LinearCanvas::from_picture(&picture, Output::Rec709);
    let back = canvas.to_picture();
    let worst = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
    assert!(worst(&picture.y, &back.y) <= 1);
    assert!(worst(&picture.u, &back.u) <= 1);
    assert!(worst(&picture.v, &back.v) <= 1);
}

#[test]
fn half_covered_white_over_black_blends_in_linear_light() {
    let mut canvas = LinearCanvas::filled(1, 1, Output::Rec709, [0.0; 3]);
    canvas.over(0, 0, [0.5, 0.5, 0.5, 0.5]);
    let pixel = canvas.to_rgb8().unwrap().get_pixel(0, 0).0;
    let expected = (linear_to_video_gamma(0.5) * 255.0).round() as u8;
    assert_eq!(pixel, [expected; 3]);
    assert!(
        expected > 170,
        "linear light keeps a half blend bright, got {expected}"
    );
}

#[test]
fn srgb_overlay_colours_take_the_output_curve() {
    let mut canvas = LinearCanvas::filled(1, 1, Output::Rec709, [1.0; 3]);
    let dark = 20.0 / 255.0;
    let texture =
        Texture::from_rgba8_premultiplied(1, 1, &[20, 20, 20, 255], Encoding::Srgb).unwrap();
    canvas.draw(&texture, Affine::IDENTITY, 1.0);
    let pixel = canvas.to_rgb8().unwrap().get_pixel(0, 0).0[0];
    let expected = (linear_to_video_gamma(srgb_to_linear(dark)) * 255.0).round() as u8;
    assert_eq!(pixel, expected);
    assert_eq!(expected, 20);
}

#[test]
fn an_identity_placement_copies_texels_exactly() {
    let bytes: Vec<u8> = (0..4 * 3 * 4)
        .map(|index| {
            if index % 4 == 3 {
                255
            } else {
                (index * 11 % 250) as u8
            }
        })
        .collect();
    let texture = Texture::from_rgba8_premultiplied(4, 3, &bytes, Encoding::Output).unwrap();
    let mut canvas = LinearCanvas::filled(4, 3, Output::Rec709, [0.0; 3]);
    canvas.draw(&texture, Affine::placing(0.0, 0.0, 4.0, 3.0, (4, 3)), 1.0);
    let image = canvas.to_rgb8().unwrap();
    for (index, pixel) in image.pixels().enumerate() {
        assert_eq!(&pixel.0[..], &bytes[index * 4..index * 4 + 3]);
    }
}

#[test]
fn affine_inverse_undoes_the_mapping() {
    let map = Affine::placing(10.5, -3.0, 40.0, 20.0, (80, 60));
    let back = map.inverse().unwrap();
    let (u, v) = map.apply(17.25, 4.5);
    let (x, y) = back.apply(u, v);
    assert!((x - 17.25).abs() < 1e-4 && (y - 4.5).abs() < 1e-4);
}

#[test]
fn masked_draws_weigh_each_pixel_by_its_coverage() {
    let texture = Texture::from_rgba8_premultiplied(2, 1, &[255; 8], Encoding::Output).unwrap();
    let mut canvas = LinearCanvas::filled(2, 1, Output::Rec709, [0.0; 3]);
    canvas.draw_masked(&texture, Affine::IDENTITY, 1.0, |x, _| {
        if x < 1.0 { 1.0 } else { 0.25 }
    });
    assert!((canvas.pixel(0, 0)[0] - 1.0).abs() < 1e-6);
    assert!((canvas.pixel(1, 0)[0] - 0.25).abs() < 1e-6);
}

#[test]
fn fills_tint_through_a_coverage_buffer_at_an_offset() {
    let mut canvas = LinearCanvas::filled(4, 4, Output::Rec709, [0.0; 3]);
    canvas.fill(&[1.0, 0.5, 0.0, 1.0], (2, 2), (1, 2), [0.4, 0.2, 0.0, 0.5]);
    assert!((canvas.pixel(1, 2)[0] - 0.4).abs() < 1e-6);
    assert!((canvas.pixel(2, 2)[0] - 0.2).abs() < 1e-6);
    assert_eq!(canvas.pixel(1, 3)[0], 0.0);
    assert!((canvas.pixel(2, 3)[1] - 0.2).abs() < 1e-6);
    assert_eq!(canvas.pixel(0, 0)[0], 0.0);
}

#[test]
fn gaussian_blur_keeps_the_mass_of_an_interior_mask() {
    let (width, height) = (41, 41);
    let mut mask = vec![0.0; width * height];
    for y in 15..26 {
        for x in 15..26 {
            mask[y * width + x] = 1.0;
        }
    }
    let blurred = gaussian_alpha(&mask, (width, height), 2.5);
    let before: f32 = mask.iter().sum();
    let after: f32 = blurred.iter().sum();
    assert!((before - after).abs() < 0.01 * before);
    assert!(blurred[20 * width + 20] > 0.9 && blurred[20 * width + 13] > 0.0);
}

#[test]
fn parallel_rows_match_a_serial_pass() {
    let (width, height) = (37, 301);
    let mut canvas = LinearCanvas::filled(width, height, Output::Rec709, [0.2; 3]);
    canvas.rows(3..299, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            pixel[0] = (y * 1000 + x) as f32;
        }
    });
    for y in 0..height {
        for x in 0..width {
            let expected = if (3..299).contains(&y) {
                (y * 1000 + x) as f32
            } else {
                video_gamma_to_linear(0.2)
            };
            assert_eq!(canvas.pixel(x, y)[0], expected, "({x}, {y})");
        }
    }
}

#[test]
fn curve_tables_round_to_the_same_code_values_as_the_exact_curves() {
    for output in [Output::Rec709, Output::DisplayP3] {
        let curves = output.curves();
        let steps = 1 << 20;
        for step in 0..=steps {
            let value = step as f32 / steps as f32;
            assert_eq!(
                curves.codes.at(value),
                code_value(output.encode(value)),
                "{output:?} codes at {value}"
            );
            assert!(
                (curves.encode.at(value) - output.encode(value)).abs() < 2e-5,
                "{output:?} encode at {value}"
            );
            assert!(
                (curves.to_linear.at(value) - output.to_linear(value)).abs() < 2e-6,
                "{output:?} to_linear at {value}"
            );
        }
    }
}

#[test]
fn painting_a_picture_matches_converting_it_whole() {
    let mut picture = flat(10, 6, 120, 110, 150);
    for (index, sample) in picture.y.iter_mut().enumerate() {
        *sample = 30 + (index * 13 % 190) as u8;
    }
    let whole = LinearCanvas::from_picture(&picture, Output::Rec709);
    let mut painted = LinearCanvas::filled(10, 6, Output::Rec709, [0.0; 3]);
    painted.paint_picture(&picture, (0, 0), 1.0);
    assert_eq!(whole.to_rgb8().unwrap(), painted.to_rgb8().unwrap());
}

#[test]
fn a_thread_budget_bounds_the_canvas_threads() {
    let canvas = with_thread_budget(1, || LinearCanvas::filled(4, 4, Output::Rec709, [0.0; 3]));
    assert_eq!(canvas.threads, 1);
}

#[test]
fn the_video_curve_is_linear_near_black_and_below_zero() {
    let toe = video_toe();
    assert!((toe - 0.0559).abs() < 1e-3);
    assert!((video_gamma_to_linear(toe / 2.0) - toe / 32.0).abs() < 1e-7);
    assert!((video_gamma_to_linear(toe) - toe.powf(VIDEO_GAMMA)).abs() < 1e-6);
    assert!((video_gamma_to_linear(-0.25) + 0.25 / 16.0).abs() < 1e-7);
    assert!((linear_to_video_gamma(0.001) - 0.016).abs() < 1e-6);
    assert_eq!(linear_to_video_gamma(-0.1), 0.0);
    let curves = Output::Rec709.curves();
    assert!((curves.to_linear.at(-0.25) - video_gamma_to_linear(-0.25)).abs() < 1e-7);
    assert!((curves.to_linear.at(1.1) - video_gamma_to_linear(1.1)).abs() < 1e-6);
}

#[test]
fn painting_through_the_identity_matches_converting_the_picture() {
    let mut picture = flat(10, 6, 120, 110, 150);
    for (index, sample) in picture.y.iter_mut().enumerate() {
        *sample = 30 + (index * 13 % 190) as u8;
    }
    for (index, sample) in picture.u.iter_mut().enumerate() {
        *sample = 60 + (index * 29 % 140) as u8;
    }
    let whole = LinearCanvas::from_picture(&picture, Output::Rec709);
    let mut painted = LinearCanvas::blank(10, 6, Output::Rec709);
    painted.paint_picture_through(&picture, Affine::IDENTITY, 1.0);
    for y in 0..6 {
        for x in 0..10 {
            for (ours, theirs) in painted.pixel(x, y).iter().zip(whole.pixel(x, y)) {
                assert!((ours - theirs).abs() < 1e-5, "({x},{y})");
            }
        }
    }
}

#[test]
fn sampling_between_texels_rounds_the_weights_to_a_grid_of_256_steps() {
    let mut picture = flat(4, 2, 16, 128, 128);
    picture.y[1] = 235;
    picture.y[5] = 235;
    let weight = |u: f32| (ycbcr_through(&picture, u + 0.5, 0.5)[1] * 256.0).round() / 256.0;
    assert_eq!(weight(1.0 / 12.0), 21.0 / 256.0);
    assert_eq!(weight(1.0 - 1.0 / 12.0), 235.0 / 256.0);
    assert_eq!(weight(5.0 / 12.0), 107.0 / 256.0);
}

#[test]
fn sampling_between_texels_rounds_the_value_to_sixteenths_of_a_code() {
    let mut picture = flat(4, 2, 100, 128, 128);
    picture.y[1] = 101;
    picture.y[5] = 101;
    let luma = |u: f32| ycbcr_through(&picture, u + 0.5, 0.5)[1] * 219.0 + 16.0;
    for (weight, value) in [(119.0, 100.4375), (137.0, 100.5625), (250.0, 101.0)] {
        assert!((luma(weight / 256.0) - value).abs() < 1e-3, "{weight}");
    }
}

#[test]
fn painting_through_fades_the_picture_edge_over_one_texel() {
    let picture = flat(4, 4, 235, 128, 128);
    let mut canvas = LinearCanvas::blank(8, 4, Output::Rec709);
    canvas.paint_picture_through(&picture, Affine::IDENTITY, 1.0);
    assert_eq!(canvas.pixel(3, 2)[3], 1.0);
    assert_eq!(canvas.pixel(6, 2), [0.0; 4]);
    let shifted = Affine {
        tx: -0.25,
        ..Affine::IDENTITY
    };
    let mut canvas = LinearCanvas::blank(8, 4, Output::Rec709);
    canvas.paint_picture_through(&picture, shifted, 1.0);
    assert!((canvas.pixel(0, 2)[3] - 0.75).abs() < 1e-6);
    assert!((canvas.pixel(4, 2)[3] - 0.25).abs() < 1e-6);
    assert_eq!(canvas.pixel(5, 2), [0.0; 4]);
}

#[test]
fn painting_a_canvas_through_the_identity_blends_it_unchanged() {
    let mut above = LinearCanvas::blank(6, 4, Output::Rec709);
    above.rows(1..3, |_, row| {
        for pixel in &mut row[2..5] {
            *pixel = [0.2, 0.1, 0.05, 0.5];
        }
    });
    let under = LinearCanvas::filled(6, 4, Output::Rec709, [0.3, 0.4, 0.5]);
    let mut through = under.clone();
    through.paint_canvas_through(&above, Affine::IDENTITY);
    for y in 0..4 {
        for x in 0..6 {
            let (over, base) = (above.pixel(x, y), under.pixel(x, y));
            let want: [f32; 4] = std::array::from_fn(|c| over[c] + base[c] * (1.0 - over[3]));
            let got = through.pixel(x, y);
            assert!(
                want.iter().zip(got).all(|(a, b)| (a - b).abs() < 1e-6),
                "{x},{y}: {want:?} {got:?}"
            );
        }
    }
}

#[test]
fn kimoyo_threads_caps_the_threads_that_draw() {
    if std::env::var_os("KIMOYO_DRAWING_PROBE").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("KIMOYO_DRAWING_PROBE", "1")
            .env("KIMOYO_THREADS", "2")
            .args([
                "--exact",
                "tools::media::linear::tests::kimoyo_threads_caps_the_threads_that_draw",
                "--test-threads=1",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    assert_eq!(crate::cpu::threads(), 2);
    let mut canvas = LinearCanvas::filled(640, 360, Output::Rec709, [0.5; 3]);
    canvas.rows(0..360, |row, pixels| {
        for pixel in pixels {
            pixel[0] = row as f32 / 360.0;
        }
    });
    canvas.to_rgb8().unwrap();
    canvas.to_picture();
    let peak = drawing_peak();
    assert!((1..=2).contains(&peak), "{peak} threads drew at once");
}

#[test]
fn a_drawn_region_holds_every_pixel_a_picture_reaches() {
    let canvas = LinearCanvas::blank(96, 64, Output::Rec709);
    let picture = Picture {
        width: 80,
        height: 40,
        y: vec![120; 80 * 40],
        u: vec![128; 40 * 20],
        v: vec![128; 40 * 20],
    };
    let keep = |rgb: [f32; 3]| rgb;
    for level in 0..3 {
        let reduced = (level > 0).then(|| canvas.reduce(&picture, level));
        for (scale, angle, x, y) in [
            (0.9, 0.0, 10.3, 5.6),
            (0.4, 0.0, -4.5, 50.2),
            (0.3, 0.6, 40.0, 20.0),
            (0.2, -1.1, 90.0, 60.0),
            (0.2, 0.0, 200.0, 10.0),
        ] {
            let (sin, cos) = f32::sin_cos(angle);
            let to_canvas = Affine {
                a: cos * scale,
                b: sin * scale,
                c: -sin * scale,
                d: cos * scale,
                tx: x,
                ty: y,
            };
            let to_source = to_canvas.inverse().unwrap();
            let mapped = canvas
                .mapped(&picture, to_source, (0.0, 0.0, 80.0, 40.0), 1.0, &keep)
                .with_reduced(reduced.as_ref());
            let edge = (1u32 << level) as f32;
            let region = Region::drawn(to_canvas, (80.0, 40.0), edge, (96, 64));
            for (row, column) in (0..64).flat_map(|row| (0..96).map(move |column| (row, column))) {
                let inside = region.is_some_and(|region| {
                    (region.x..region.x + region.width).contains(&column)
                        && (region.y..region.y + region.height).contains(&row)
                });
                assert!(
                    inside || mapped.at(column, row).is_none(),
                    "{column}, {row} at level {level} and scale {scale}"
                );
            }
        }
    }
}

#[test]
fn halving_a_picture_reads_the_same_samples_as_the_filter() {
    for (width, height) in [(16usize, 12usize), (15, 11)] {
        let chroma = width.div_ceil(2) * height.div_ceil(2);
        let picture = Picture {
            width,
            height,
            y: (0..width * height)
                .map(|at| (at * 37 % 251) as u8)
                .collect(),
            u: (0..chroma).map(|at| (at * 53 % 249) as u8).collect(),
            v: (0..chroma).map(|at| (at * 71 % 247) as u8).collect(),
        };
        for (row, column) in (0..height.div_ceil(2))
            .flat_map(|row| (0..width.div_ceil(2)).map(move |column| (row, column)))
        {
            let (u, v) = (2.0 * column as f32 + 1.0, 2.0 * row as f32 + 1.0);
            let wanted = super::ycbcr_through(&picture, u, v);
            assert_eq!(super::ycbcr_halved(&picture, column, row), wanted);
        }
    }
}

#[test]
fn an_upright_shrink_paints_the_same_pixels_as_the_general_path() {
    let picture = Picture {
        width: 80,
        height: 46,
        y: (0..80 * 46).map(|at| (at * 37 % 251) as u8).collect(),
        u: (0..40 * 23).map(|at| (at * 53 % 249) as u8).collect(),
        v: (0..40 * 23).map(|at| (at * 71 % 247) as u8).collect(),
    };
    for (level, scale, x, y) in [
        (1, 0.4, 7.3, 5.1),
        (1, 0.31, -6.2, 40.9),
        (2, 0.2, 80.4, 3.3),
    ] {
        let upright = Affine::placing(x, y, 80.0 * scale, 46.0 * scale, (80, 46));
        let general = Affine {
            b: f32::MIN_POSITIVE,
            ..upright
        };
        let [quick, slow] = [upright, general].map(|to_picture| {
            let mut canvas = LinearCanvas::filled(96, 64, Output::Rec709, [0.3; 3]);
            let reduced = canvas.reduce(&picture, level);
            canvas.paint_reduced_through(&reduced, to_picture, 0.9);
            canvas
        });
        assert!(quick.pixels == slow.pixels, "{level} at {x}, {y}");
    }
}
