use image::{Rgb, RgbImage};

use super::super::gif_writer::{quantised, to_srgb};
use super::super::timeline::ColorSpace;
use super::{Gif, picks, scaled_size, write_gif};

#[test]
fn gif_frames_follow_studio_times() {
    assert_eq!(
        picks(30, (30, 1), 15),
        (0..15).map(|i| i * 2).collect::<Vec<_>>()
    );
    assert_eq!(
        picks(30, (30, 1), 10),
        (0..10).map(|i| i * 3).collect::<Vec<_>>()
    );
    assert_eq!(picks(31, (30, 1), 10).len(), 11);
    assert_eq!(
        picks(10, (30, 1), 60),
        vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9]
    );
    assert_eq!(picks(1, (30_000, 1_001), 15), vec![0]);
    assert_eq!(picks(48, (24_000, 1_001), 10).len(), 21);
}

#[test]
fn gif_size_shrinks_only_wider_canvases() {
    assert_eq!(scaled_size((640, 360), 0), (640, 360));
    assert_eq!(scaled_size((640, 360), 320), (320, 180));
    assert_eq!(scaled_size((640, 360), 800), (640, 360));
    assert_eq!(scaled_size((1280, 720), 500), (500, 281));
}

#[test]
fn rec709_code_values_become_srgb_like_image_io() {
    let image = RgbImage::from_pixel(1, 1, Rgb([17, 128, 255]));
    assert_eq!(to_srgb(&image, ColorSpace::Rec709), vec![15, 139, 255]);
    let grey = RgbImage::from_pixel(1, 1, Rgb([90, 90, 90]));
    let converted = to_srgb(&grey, ColorSpace::DisplayP3);
    assert!(
        converted.iter().all(|value| value.abs_diff(90) <= 1),
        "{converted:?}"
    );
}

#[test]
fn a_small_patch_of_a_rare_colour_keeps_its_colour() {
    let yellow = Rgb([254, 255, 0]);
    let image = RgbImage::from_fn(640, 360, |x, y| {
        if (100..111).contains(&x) && (300..310).contains(&y) {
            yellow
        } else {
            Rgb([(x * 255 / 639) as u8, (y * 255 / 359) as u8, 255])
        }
    });
    let (palette, indices) = quantised(image.as_raw());
    let index = usize::from(indices[305 * 640 + 105]);
    let shown = &palette[index * 3..index * 3 + 3];
    assert!(
        shown.iter().zip(yellow.0).all(|(a, b)| a.abs_diff(b) <= 8),
        "{shown:?}"
    );
}

#[test]
fn pictures_with_few_colours_stay_exact() {
    let flat = RgbImage::from_pixel(64, 48, Rgb([37, 99, 235]));
    let few = RgbImage::from_fn(64, 48, |x, y| {
        let step = ((x / 4 + y / 3 * 16) % 256) as u8;
        Rgb([step, 255 - step, step.wrapping_mul(7)])
    });
    for (image, colours) in [(flat, 1), (few, 256)] {
        let (palette, indices) = quantised(image.as_raw());
        assert_eq!(palette.len(), colours * 3);
        let shown: Vec<u8> = indices
            .iter()
            .flat_map(|&index| palette.as_chunks::<3>().0[usize::from(index)])
            .collect();
        assert_eq!(&shown, image.as_raw());
    }
}

#[test]
fn a_failed_gif_leaves_nothing_behind_and_keeps_the_old_file() {
    let folder = tempfile::tempdir().unwrap();
    let old = folder.path().join("old.gif");
    std::fs::write(&old, "keep me").unwrap();
    let gif = Gif {
        fps: 10,
        size: (8, 8),
        looping: true,
        color: ColorSpace::Rec709,
    };
    let frame = RgbImage::from_pixel(8, 8, Rgb([37, 99, 235]));
    for path in [&old, &folder.path().join("new.gif")] {
        let failed = write_gif(path, &gif, 2, |writer| {
            writer.add(&frame)?;
            anyhow::bail!("the second frame is broken")
        });
        assert!(failed.is_err());
    }
    assert_eq!(std::fs::read(&old).unwrap(), b"keep me");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    write_gif(&old, &gif, 1, |writer| writer.add(&frame)).unwrap();
    assert_eq!(image::open(&old).unwrap().to_rgb8().dimensions(), (8, 8));
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
