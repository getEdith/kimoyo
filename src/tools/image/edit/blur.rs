fn boxes(sigma: f32) -> [usize; 3] {
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut lower = ideal.floor() as i64;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let wanted = (12.0 * sigma * sigma - 3.0 * (lower * lower) as f32 - 12.0 * lower as f32 - 9.0)
        / (-4.0 * lower as f32 - 4.0);
    let count = wanted.round().clamp(0.0, 3.0) as usize;
    let mut sizes = [0usize; 3];
    for (index, size) in sizes.iter_mut().enumerate() {
        *size = if index < count { lower } else { upper } as usize;
    }
    sizes
}

fn box_pass(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    height: usize,
    radius: usize,
    horizontal: bool,
) {
    let (lines, length) = if horizontal {
        (height, width)
    } else {
        (width, height)
    };
    let index = |line: usize, position: usize| {
        if horizontal {
            line * width + position
        } else {
            position * width + line
        }
    };
    let span = (radius * 2 + 1) as f32;
    for line in 0..lines {
        let first = source[index(line, 0)];
        let last = source[index(line, length - 1)];
        let at = |position: i64| -> f32 {
            if position < 0 {
                first
            } else if position >= length as i64 {
                last
            } else {
                source[index(line, position as usize)]
            }
        };
        let r = radius as i64;
        let mut sum: f32 = (-r..=r).map(at).sum();
        for position in 0..length {
            target[index(line, position)] = sum / span;
            sum += at(position as i64 + r + 1) - at(position as i64 - r);
        }
    }
}

const EXACT_LIMIT: f32 = 12.0;

fn kernel(sigma: f32) -> Vec<f32> {
    let reach = (sigma * 3.0).ceil() as i64;
    let weights: Vec<f32> = (-reach..=reach)
        .map(|offset| (-((offset * offset) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / total).collect()
}

fn kernel_pass(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    horizontal: bool,
) {
    let (lines, length) = if horizontal {
        (height, width)
    } else {
        (width, height)
    };
    let reach = (kernel.len() / 2) as i64;
    let last = length as i64 - 1;
    for line in 0..lines {
        let at = |position: i64| {
            let position = position.clamp(0, last) as usize;
            if horizontal {
                source[line * width + position]
            } else {
                source[position * width + line]
            }
        };
        for position in 0..length {
            let mut sum = 0.0;
            for (tap, weight) in kernel.iter().enumerate() {
                sum += at(position as i64 + tap as i64 - reach) * weight;
            }
            if horizontal {
                target[line * width + position] = sum;
            } else {
                target[position * width + line] = sum;
            }
        }
    }
}

pub fn gaussian(plane: &mut [f32], width: usize, height: usize, sigma: f32) {
    if sigma < 0.3 || width == 0 || height == 0 || plane.len() < width * height {
        return;
    }
    let mut scratch = vec![0.0; width * height];
    if sigma <= EXACT_LIMIT {
        let kernel = kernel(sigma);
        kernel_pass(plane, &mut scratch, width, height, &kernel, true);
        kernel_pass(&scratch, plane, width, height, &kernel, false);
        return;
    }
    for size in boxes(sigma) {
        let radius = (size - 1) / 2;
        box_pass(plane, &mut scratch, width, height, radius, true);
        box_pass(&scratch, plane, width, height, radius, false);
    }
}

pub fn gaussian_padded(
    plane: &[f32],
    width: usize,
    height: usize,
    sigma: f32,
    pad: usize,
) -> (Vec<f32>, usize, usize) {
    let out_width = width + pad * 2;
    let out_height = height + pad * 2;
    let mut out = vec![0.0; out_width * out_height];
    for y in 0..height {
        let row = &plane[y * width..(y + 1) * width];
        out[(y + pad) * out_width + pad..(y + pad) * out_width + pad + width].copy_from_slice(row);
    }
    gaussian(&mut out, out_width, out_height, sigma);
    (out, out_width, out_height)
}
