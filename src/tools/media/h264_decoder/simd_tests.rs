use super::simd::{self, scalar};

fn pixels(seed: u32, count: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).max(1);
    (0..count)
        .map(|index| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            match index % 7 {
                0 => 0,
                1 => 255,
                _ => (state >> 24) as u8,
            }
        })
        .collect()
}

const LENGTHS: [usize; 9] = [0, 1, 7, 8, 9, 15, 16, 33, 40];
const WEIGHTS: [i32; 9] = [-128, -64, -1, 0, 1, 32, 64, 127, 128];
const OFFSETS: [i32; 5] = [-128, -3, 0, 5, 127];

#[test]
fn weighted_uni_matches_scalar() {
    for &count in &LENGTHS {
        let source = pixels(count as u32 + 11, count);
        for log2_denom in 0..8 {
            for &weight in &WEIGHTS {
                for &offset in &OFFSETS {
                    let mut fast = source.clone();
                    let mut slow = source.clone();
                    simd::weighted_uni(&mut fast, log2_denom, weight, offset);
                    scalar::weighted_uni(&mut slow, log2_denom, weight, offset);
                    assert_eq!(fast, slow, "n={count} d={log2_denom} w={weight} o={offset}");
                }
            }
        }
    }
}

#[test]
fn weighted_bi_matches_scalar() {
    for &count in &LENGTHS {
        let first = pixels(count as u32 + 3, count);
        let second = pixels(count as u32 + 97, count);
        for log2_denom in 0..8 {
            for &w0 in &WEIGHTS {
                for &w1 in &WEIGHTS {
                    for &(o0, o1) in &[(-128, 127), (0, 0), (5, -3), (127, 127)] {
                        let mut fast = vec![0u8; count];
                        let mut slow = vec![0u8; count];
                        simd::weighted_bi(&first, &second, &mut fast, log2_denom, w0, o0, w1, o1);
                        scalar::weighted_bi(&first, &second, &mut slow, log2_denom, w0, o0, w1, o1);
                        assert_eq!(
                            fast, slow,
                            "n={count} d={log2_denom} w={w0},{w1} o={o0},{o1}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn weighted_bi_implicit_matches_scalar() {
    for &count in &LENGTHS {
        let first = pixels(count as u32 + 5, count);
        let second = pixels(count as u32 + 41, count);
        for w0 in -64..=128 {
            let mut fast = vec![0u8; count];
            let mut slow = vec![0u8; count];
            simd::weighted_bi_implicit(&first, &second, &mut fast, w0, 64 - w0);
            scalar::weighted_bi_implicit(&first, &second, &mut slow, w0, 64 - w0);
            assert_eq!(fast, slow, "n={count} w0={w0}");
        }
    }
}

#[test]
fn out_of_range_weights_fall_back_to_scalar() {
    let first = pixels(1, 24);
    let second = pixels(2, 24);
    let mut fast = vec![0u8; 24];
    let mut slow = vec![0u8; 24];
    simd::weighted_bi(&first, &second, &mut fast, 20, 40_000, 0, -40_000, 0);
    scalar::weighted_bi(&first, &second, &mut slow, 20, 40_000, 0, -40_000, 0);
    assert_eq!(fast, slow);
}
