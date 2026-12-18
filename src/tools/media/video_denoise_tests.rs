use super::super::h264::Picture;
use super::super::h264::{Clip, Frames};
use super::{
    Denoiser, FRACTION, ONE, PRIME_FRAMES, Plane, Strength, Tables, lowpass, prime, table,
};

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
    for current in [0, 1000, 8_000, 255 << FRACTION] {
        for previous in [0, 5000, 255 << FRACTION] {
            assert_eq!(lowpass(previous, current, &zero), current);
        }
    }
}

#[test]
fn a_difference_equal_to_the_strength_keeps_a_quarter_of_it() {
    let strength = 8.0;
    let lut = table(strength);
    let current = 100 << FRACTION;
    let previous = current + (8 << FRACTION);
    let moved = f64::from(lowpass(previous, current, &lut) - current) / f64::from(ONE);
    assert!((moved - 2.0).abs() < 0.1, "moved {moved} of 8");
    let far = lowpass(current + (120 << FRACTION), current, &lut) - current;
    assert!(
        far.abs() < ONE,
        "a strong edge moved {}",
        f64::from(far) / f64::from(ONE)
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
        (&tables.luma_spatial, &tables.luma_temporal),
        0,
    );
    let spatial = deviation(&noisy, 128.0);
    assert!(spatial < before * 0.6, "spatial {before} -> {spatial}");
    let mut last = spatial;
    for seed in 8..14 {
        let mut frame = noisy_plane(width, height, 128.0, 3.0, seed);
        plane.filter(
            &mut frame,
            (width, height),
            (&tables.luma_spatial, &tables.luma_temporal),
            0,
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
        (&tables.luma_spatial, &tables.luma_temporal),
        0,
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

fn grainy(mut picture: Picture) -> Picture {
    let seed = picture
        .y
        .iter()
        .enumerate()
        .fold(1u64, |hash, (index, &value)| {
            hash.wrapping_mul(31)
                .wrapping_add(u64::from(value) ^ index as u64)
        });
    let mut noise = Noise(seed | 1);
    for value in picture
        .y
        .iter_mut()
        .chain(picture.u.iter_mut())
        .chain(picture.v.iter_mut())
    {
        *value = (f64::from(*value) + noise.next() * 8.0)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    picture
}

fn denoise_in_ranges(path: &std::path::Path, parts: usize, lead: usize) -> Vec<(usize, Picture)> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip
        .range_jobs_with_lead(&clip.order, parts, false, lead)
        .unwrap();
    assert_eq!(jobs.len(), parts);
    let tables = Tables::new(Strength::derive(8.0, Some(6.0), Some(12.0), Some(9.0)));
    let parts = clip
        .run(&jobs, 2, &|index, frames: &mut Frames<'_>| {
            let mut denoiser = Denoiser::new(tables.clone());
            prime(&mut denoiser, jobs[index].lead, frames, &|picture| {
                Ok(grainy(picture))
            })?;
            let mut out = Vec::new();
            while let Some((sample, picture)) = frames.next()? {
                out.push((sample, denoiser.apply(grainy(picture))));
            }
            Ok(out)
        })
        .unwrap();
    parts.into_iter().flatten().collect()
}

fn worst_difference(a: &[(usize, Picture)], b: &[(usize, Picture)]) -> (u8, f64) {
    let (mut worst, mut boundary) = (0u8, 0.0f64);
    for (position, ((sample_a, left), (sample_b, right))) in a.iter().zip(b).enumerate() {
        assert_eq!(sample_a, sample_b);
        let pixels = left.y.iter().chain(&left.u).chain(&left.v);
        let others = right.y.iter().chain(&right.u).chain(&right.v);
        let (mut sum, mut count) = (0u64, 0u64);
        for (x, y) in pixels.zip(others) {
            worst = worst.max(x.abs_diff(*y));
            sum += u64::from(x.abs_diff(*y));
            count += 1;
        }
        if position % 16 == 0 {
            boundary = boundary.max(sum as f64 / count as f64);
        }
    }
    (worst, boundary)
}

#[test]
fn primed_ranges_match_a_single_range_at_every_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    super::super::h264_fixture(&path);
    let whole = denoise_in_ranges(&path, 1, PRIME_FRAMES);
    let primed = denoise_in_ranges(&path, 4, PRIME_FRAMES);
    let cold = denoise_in_ranges(&path, 4, 0);
    assert_eq!(whole.len(), 64);
    assert_eq!(primed.len(), 64);
    let (primed_worst, primed_boundary) = worst_difference(&whole, &primed);
    let (cold_worst, cold_boundary) = worst_difference(&whole, &cold);
    assert!(primed_worst <= 1, "primed ranges differ by {primed_worst}");
    assert!(cold_worst > 1 && cold_boundary > primed_boundary * 10.0);
}

#[test]
fn lead_frames_come_before_each_cut() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    super::super::h264_fixture(&path);
    let clip = Clip::open(&path).unwrap();
    let jobs = clip
        .range_jobs_with_lead(&clip.order, 4, false, PRIME_FRAMES)
        .unwrap();
    let leads: Vec<usize> = jobs.iter().map(|job| job.lead).collect();
    assert_eq!(leads, [0, PRIME_FRAMES, PRIME_FRAMES, PRIME_FRAMES]);
    for (part, job) in jobs.iter().enumerate().skip(1) {
        assert_eq!(job.emit.len(), 16 + PRIME_FRAMES);
        assert_eq!(job.emit[PRIME_FRAMES], clip.order[part * 16]);
    }
}
