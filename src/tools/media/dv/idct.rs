use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::sync::LazyLock;

struct Tables {
    eight: [[f32; 8]; 8],
    four: [[f32; 4]; 4],
    unweight: [[f32; 64]; 2],
}

fn scale(k: usize) -> f64 {
    if k == 0 { 0.5 * FRAC_1_SQRT_2 } else { 0.5 }
}

fn weight(k: usize) -> f64 {
    let cs = |m: f64| (m * PI / 16.0).cos();
    match k {
        0 => 1.0,
        1 => cs(4.0) / (4.0 * cs(7.0) * cs(2.0)),
        2 => cs(4.0) / (2.0 * cs(6.0)),
        3 => 1.0 / (2.0 * cs(5.0)),
        4 => 7.0 / 8.0,
        5 => cs(4.0) / cs(3.0),
        6 => cs(4.0) / cs(2.0),
        _ => cs(4.0) / cs(1.0),
    }
}

fn unweighting(interlaced: bool) -> [f32; 64] {
    std::array::from_fn(|index| {
        let (v, h) = (index / 8, index % 8);
        let vertical = if interlaced { 2 * (v % 4) } else { v };
        let weight = if v == 0 && h == 0 {
            0.25
        } else {
            weight(h) * weight(vertical) / 2.0
        };
        (1.0 / weight) as f32
    })
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables {
    eight: std::array::from_fn(|k| {
        std::array::from_fn(|n| {
            (scale(k) * (PI * k as f64 * (2 * n + 1) as f64 / 16.0).cos()) as f32
        })
    }),
    four: std::array::from_fn(|u| {
        std::array::from_fn(|z| {
            (scale(u) * (PI * u as f64 * (2 * z + 1) as f64 / 8.0).cos()) as f32
        })
    }),
    unweight: [unweighting(false), unweighting(true)],
});

pub fn unweight(weighted: f32, index: usize, interlaced: bool) -> f32 {
    weighted * TABLES.unweight[usize::from(interlaced)][index]
}

pub fn inverse(coefficients: &[f32; 64], interlaced: bool) -> [f32; 64] {
    let tables = &*TABLES;
    let mut rows = [[0f32; 8]; 8];
    for (v, row) in rows.iter_mut().enumerate() {
        let input = &coefficients[v * 8..v * 8 + 8];
        if input.iter().all(|value| *value == 0.0) {
            continue;
        }
        for (x, out) in row.iter_mut().enumerate() {
            *out = input
                .iter()
                .enumerate()
                .map(|(h, value)| value * tables.eight[h][x])
                .sum();
        }
    }
    let mut out = [0f32; 64];
    if interlaced {
        for z in 0..4 {
            for x in 0..8 {
                let (mut sum, mut difference) = (0f32, 0f32);
                for u in 0..4 {
                    sum += rows[u][x] * tables.four[u][z];
                    difference += rows[u + 4][x] * tables.four[u][z];
                }
                out[2 * z * 8 + x] = sum + difference;
                out[(2 * z + 1) * 8 + x] = sum - difference;
            }
        }
    } else {
        for y in 0..8 {
            for x in 0..8 {
                out[y * 8 + x] = (0..8).map(|v| rows[v][x] * tables.eight[v][y]).sum();
            }
        }
    }
    out
}

const TIES_DOWN: f32 = 1.0 / 1024.0;

pub fn sample(value: f32) -> u8 {
    (value + 128.0 - TIES_DOWN).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::inverse;
    use std::f64::consts::PI;

    struct Lcg(i32);

    impl Lcg {
        fn next(&mut self, low: i32, high: i32) -> i32 {
            self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let value = f64::from(self.0 & 0x7fff_fffe) / f64::from(0x7fff_ffff);
            (value * f64::from(low + high + 1)) as i32 - low
        }
    }

    fn basis(k: usize, n: usize) -> f64 {
        let scale = if k == 0 { 1.0 / 2.0_f64.sqrt() } else { 1.0 };
        scale / 2.0 * ((2 * n + 1) as f64 * k as f64 * PI / 16.0).cos()
    }

    fn forward(block: &[f64; 64]) -> [f64; 64] {
        std::array::from_fn(|index| {
            let (v, u) = (index / 8, index % 8);
            let mut sum = 0.0;
            for y in 0..8 {
                for x in 0..8 {
                    sum += block[y * 8 + x] * basis(u, x) * basis(v, y);
                }
            }
            sum
        })
    }

    fn reference(coefficients: &[i32; 64]) -> [i32; 64] {
        std::array::from_fn(|index| {
            let (y, x) = (index / 8, index % 8);
            let mut sum = 0.0;
            for v in 0..8 {
                for u in 0..8 {
                    sum += f64::from(coefficients[v * 8 + u]) * basis(u, x) * basis(v, y);
                }
            }
            (sum.round() as i32).clamp(-256, 255)
        })
    }

    fn run(low: i32, high: i32, sign: i32) {
        let mut random = Lcg(1);
        let mut peak = 0;
        let mut error = [0_i64; 64];
        let mut squared = [0_i64; 64];
        let blocks = 10_000;
        for _ in 0..blocks {
            let block: [f64; 64] =
                std::array::from_fn(|_| f64::from(random.next(low, high) * sign));
            let transformed = forward(&block);
            let coefficients: [i32; 64] =
                std::array::from_fn(|index| (transformed[index].round() as i32).clamp(-2048, 2047));
            let expected = reference(&coefficients);
            let input = coefficients.map(|value| value as f32);
            let actual =
                inverse(&input, false).map(|value| (value.round() as i32).clamp(-256, 255));
            for index in 0..64 {
                let difference = i64::from(actual[index] - expected[index]);
                peak = peak.max(difference.abs());
                error[index] += difference;
                squared[index] += difference * difference;
            }
        }
        let count = f64::from(blocks);
        assert!(
            peak <= 1,
            "peak error {peak} for range {low} {high} sign {sign}"
        );
        for index in 0..64 {
            assert!(
                (squared[index] as f64 / count) <= 0.06,
                "pixel mean square error at {index}"
            );
            assert!(
                (error[index] as f64 / count).abs() <= 0.015,
                "pixel mean error at {index}"
            );
        }
        let total = count * 64.0;
        assert!(
            squared.iter().sum::<i64>() as f64 / total <= 0.02,
            "overall mean square error"
        );
        assert!(
            (error.iter().sum::<i64>() as f64 / total).abs() <= 0.0015,
            "overall mean error"
        );
    }

    #[test]
    fn the_frame_transform_meets_the_ieee_1180_accuracy_limits() {
        for (low, high) in [(256, 255), (5, 5), (300, 300)] {
            for sign in [1, -1] {
                run(low, high, sign);
            }
        }
    }

    #[test]
    fn the_field_transform_rebuilds_each_field_pair_from_sum_and_difference() {
        let block: [f64; 64] = std::array::from_fn(|index| ((index * 37 % 101) as f64) - 50.0);
        let mut coefficients = [0f32; 64];
        for u in 0..4 {
            for h in 0..8 {
                let (mut sum, mut difference) = (0.0, 0.0);
                for z in 0..4 {
                    for x in 0..8 {
                        let kc = (PI * u as f64 * (2 * z + 1) as f64 / 8.0).cos()
                            * (PI * h as f64 * (2 * x + 1) as f64 / 16.0).cos();
                        sum += (block[2 * z * 8 + x] + block[(2 * z + 1) * 8 + x]) * kc;
                        difference += (block[2 * z * 8 + x] - block[(2 * z + 1) * 8 + x]) * kc;
                    }
                }
                let scale = |k: usize| if k == 0 { 0.5 / 2.0_f64.sqrt() } else { 0.5 };
                coefficients[u * 8 + h] = (scale(u) * scale(h) * sum) as f32;
                coefficients[(u + 4) * 8 + h] = (scale(u) * scale(h) * difference) as f32;
            }
        }
        let rebuilt = inverse(&coefficients, true);
        for (index, value) in rebuilt.iter().enumerate() {
            assert!(
                (f64::from(*value) - block[index]).abs() < 0.01,
                "sample {index}"
            );
        }
    }
}
