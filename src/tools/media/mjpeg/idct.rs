const SHIFT: u32 = 40;
const HALF: i64 = 1 << (SHIFT - 1);

const BASIS: [[i64; 8]; 4] = [
    [
        370_728, 514_214, 484_379, 435_930, 370_728, 291_279, 200_636, 102_284,
    ],
    [
        370_728, 435_930, 200_636, -102_284, -370_728, -514_214, -484_379, -291_279,
    ],
    [
        370_728, 291_279, -200_636, -514_214, -370_728, 102_284, 484_379, 435_930,
    ],
    [
        370_728, 102_284, -484_379, -291_279, 370_728, 435_930, -200_636, -514_214,
    ],
];

fn line(input: [i64; 8]) -> [i64; 8] {
    let mut out = [0; 8];
    for (n, basis) in BASIS.iter().enumerate() {
        let even =
            input[0] * basis[0] + input[2] * basis[2] + input[4] * basis[4] + input[6] * basis[6];
        let odd =
            input[1] * basis[1] + input[3] * basis[3] + input[5] * basis[5] + input[7] * basis[7];
        out[n] = even + odd;
        out[7 - n] = even - odd;
    }
    out
}

pub fn inverse(coefficients: &[i32; 64]) -> [i32; 64] {
    let mut out = [0; 64];
    if coefficients[1..].iter().all(|&value| value == 0) {
        let dc = i64::from(coefficients[0]);
        let value = (dc * BASIS[0][0] * BASIS[0][0] + HALF) >> SHIFT;
        out.fill(value as i32);
        return out;
    }
    let mut rows = [[0_i64; 8]; 8];
    for (row, target) in rows.iter_mut().enumerate() {
        let start = row * 8;
        let input = &coefficients[start..start + 8];
        if input.iter().all(|&value| value == 0) {
            continue;
        }
        *target = line(std::array::from_fn(|index| i64::from(input[index])));
    }
    for column in 0..8 {
        let values = line(std::array::from_fn(|row| rows[row][column]));
        for (row, value) in values.into_iter().enumerate() {
            out[row * 8 + column] = ((value + HALF) >> SHIFT) as i32;
        }
    }
    out
}

pub fn to_pixels(coefficients: &[i32; 64], target: &mut [u8], stride: usize) {
    let samples = inverse(coefficients);
    for (row, chunk) in samples.as_chunks::<8>().0.iter().enumerate() {
        let start = row * stride;
        for (pixel, value) in target[start..start + 8].iter_mut().zip(chunk) {
            *pixel = (value + 128).clamp(0, 255) as u8;
        }
    }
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
            let actual = inverse(&coefficients).map(|value| value.clamp(-256, 255));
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
    fn meets_the_ieee_1180_accuracy_limits() {
        for (low, high) in [(256, 255), (5, 5), (300, 300)] {
            for sign in [1, -1] {
                run(low, high, sign);
            }
        }
        assert_eq!(inverse(&[0; 64]), [0; 64]);
    }

    #[test]
    fn a_dc_only_block_is_the_exactly_rounded_mean() {
        for dc in -2048_i32..=2047 {
            let mut coefficients = [0; 64];
            coefficients[0] = dc;
            let expected = dc.signum() * ((dc.abs() + 4) >> 3);
            assert_eq!(inverse(&coefficients), [expected; 64], "dc {dc}");
        }
    }
}
