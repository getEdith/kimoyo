use super::super::h264::Picture;
use super::{Denoiser, Plane, Strength, Tables, lowpass, table};

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

fn noisy_plane(width: usize, height: usize, base: f64, amount: f64, seed: u64) -> Vec<u8> {
    let mut noise = Noise(seed);
    (0..width * height)
        .map(|_| (base + noise.next() * amount).round().clamp(0.0, 255.0) as u8)
        .collect()
}

fn deviation(pixels: &[u8], center: f64) -> f64 {
    let sum: f64 = pixels
        .iter()
        .map(|&p| (f64::from(p) - center).powi(2))
        .sum();
    (sum / pixels.len() as f64).sqrt()
}

#[test]
fn zero_strength_leaves_pixels_alone() {
    let zero = table(0.0);
    for current in [0, 1000, 32_000, 65_280] {
        for previous in [0, 5000, 65_280] {
            assert_eq!(lowpass(previous, current, &zero), current);
        }
    }
}

#[test]
fn a_difference_equal_to_the_strength_keeps_a_quarter_of_it() {
    let strength = 8.0;
    let lut = table(strength);
    let current = 100 << 8;
    let previous = current + (8 << 8);
    let moved = f64::from(lowpass(previous, current, &lut) - current) / 256.0;
    assert!((moved - 2.0).abs() < 0.1, "moved {moved} of 8");
    let far = lowpass(current + (120 << 8), current, &lut) - current;
    assert!(
        far.abs() < 256,
        "a strong edge moved {}",
        f64::from(far) / 256.0
    );
}

#[test]
fn spatial_then_temporal_smoothing_cut_flat_noise() {
    let (width, height) = (96, 64);
    let tables = Tables::new(Strength::derive(4.0, None, None, None));
    let mut plane = Plane::default();
    let mut noisy = noisy_plane(width, height, 128.0, 3.0, 7);
    let before = deviation(&noisy, 128.0);
    plane.filter(
        &mut noisy,
        (width, height),
        &tables.luma_spatial,
        &tables.luma_temporal,
    );
    let spatial = deviation(&noisy, 128.0);
    assert!(spatial < before * 0.6, "spatial {before} -> {spatial}");
    let mut last = spatial;
    for seed in 8..14 {
        let mut frame = noisy_plane(width, height, 128.0, 3.0, seed);
        plane.filter(
            &mut frame,
            (width, height),
            &tables.luma_spatial,
            &tables.luma_temporal,
        );
        last = deviation(&frame, 128.0);
    }
    assert!(last < spatial * 0.8, "temporal {spatial} -> {last}");
}

#[test]
fn a_hard_edge_stays_sharp() {
    let (width, height) = (32, 8);
    let tables = Tables::new(Strength::derive(4.0, None, None, None));
    let mut pixels: Vec<u8> = (0..width * height)
        .map(|index| if index % width < width / 2 { 40 } else { 200 })
        .collect();
    let original = pixels.clone();
    Plane::default().filter(
        &mut pixels,
        (width, height),
        &tables.luma_spatial,
        &tables.luma_temporal,
    );
    for (got, want) in pixels.iter().zip(&original) {
        assert!(got.abs_diff(*want) <= 2, "{got} vs {want}");
    }
}

#[test]
fn a_whole_picture_keeps_its_size_and_cleans_the_color_too() {
    let (width, height) = (40, 30);
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let picture = Picture {
        width,
        height,
        y: noisy_plane(width, height, 120.0, 3.0, 1),
        u: noisy_plane(chroma_width, chroma_height, 128.0, 3.0, 2),
        v: noisy_plane(chroma_width, chroma_height, 128.0, 3.0, 3),
    };
    let before = deviation(&picture.u, 128.0);
    let mut denoiser = Denoiser::new(Tables::new(Strength::derive(4.0, None, None, None)));
    let out = denoiser.apply(picture);
    assert_eq!((out.width, out.height), (width, height));
    assert_eq!(out.y.len(), width * height);
    assert_eq!(out.u.len(), chroma_width * chroma_height);
    let after = deviation(&out.u, 128.0);
    assert!(after < before * 0.7, "color {before} -> {after}");
}

#[test]
fn defaults_follow_the_luma_spatial_strength() {
    let derived = Strength::derive(4.0, None, None, None);
    assert_eq!(
        (
            derived.chroma_spatial,
            derived.luma_temporal,
            derived.chroma_temporal
        ),
        (3.0, 6.0, 4.5)
    );
}
