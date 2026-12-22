use anyhow::Result;

use super::common::unsupported;
use super::frames::decode_frames;
use super::h264::{Clip, Frames, Picture};

const SAMPLES: usize = 12;
const LIMIT: u32 = 24;
const MARGIN: usize = 2;

type Bounds = (usize, usize, usize, usize);

fn black_level(clip: &Clip) -> u32 {
    if clip.color.full() { LIMIT } else { 16 + LIMIT }
}

fn content(picture: &Picture, level: u32) -> Option<Bounds> {
    let (width, height) = (picture.width, picture.height);
    let row_lit = |row: usize| {
        let line = &picture.y[row * width..(row + 1) * width];
        line.iter().map(|&value| u32::from(value)).sum::<u32>() > level * width as u32
    };
    let column_lit = |column: usize| {
        (0..height)
            .map(|row| u32::from(picture.y[row * width + column]))
            .sum::<u32>()
            > level * height as u32
    };
    let top = (0..height).find(|&row| row_lit(row))?;
    let bottom = (0..height).rev().find(|&row| row_lit(row))?;
    let left = (0..width).find(|&column| column_lit(column))?;
    let right = (0..width).rev().find(|&column| column_lit(column))?;
    Some((left, top, right + 1, bottom + 1))
}

fn union(a: Option<Bounds>, b: Option<Bounds>) -> Option<Bounds> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
        (one, None) | (None, one) => one,
    }
}

pub(super) fn detect(clip: &Clip) -> Result<(usize, usize, usize, usize)> {
    let duration = clip.duration();
    let origin = clip.first_pts();
    let mut wanted: Vec<usize> = (0..SAMPLES)
        .map(|step| clip.frame_at(origin + duration * (step as f64 + 0.5) / SAMPLES as f64))
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let level = black_level(clip);
    let found = decode_frames(clip, &wanted, &|_, frames: &mut Frames<'_>| {
        let mut bounds = None;
        while let Some((_, picture)) = frames.next()? {
            bounds = union(bounds, content(&picture, level));
        }
        Ok(bounds)
    })?
    .into_iter()
    .fold(None, union);
    let Some((left, top, right, bottom)) = found else {
        return Err(unsupported(
            "every sampled frame is black, so there is no picture to keep",
        ));
    };
    let (full_w, full_h) = (clip.width, clip.height);
    let x = (left + 1) & !1;
    let y = (top + 1) & !1;
    let width = (right.saturating_sub(x) & !1).max(2);
    let height = (bottom.saturating_sub(y) & !1).max(2);
    if full_w.saturating_sub(width) <= MARGIN && full_h.saturating_sub(height) <= MARGIN {
        return Err(unsupported("no black bars were found in this video"));
    }
    Ok((x, y, width, height))
}

#[cfg(test)]
mod tests {
    use super::{content, union};
    use crate::tools::media::h264::Picture;

    fn boxed(width: usize, height: usize, inner: (usize, usize, usize, usize)) -> Picture {
        let (x, y, w, h) = inner;
        let luma = (0..height)
            .flat_map(|row| {
                (0..width).map(move |column| {
                    if (x..x + w).contains(&column) && (y..y + h).contains(&row) {
                        120
                    } else {
                        16
                    }
                })
            })
            .collect();
        let chroma = width.div_ceil(2) * height.div_ceil(2);
        Picture {
            width,
            height,
            y: luma,
            u: vec![128; chroma],
            v: vec![128; chroma],
        }
    }

    #[test]
    fn content_is_bounded_by_the_lit_rows_and_columns() {
        let picture = boxed(64, 48, (8, 6, 40, 30));
        assert_eq!(content(&picture, 40), Some((8, 6, 48, 36)));
        assert_eq!(content(&boxed(16, 16, (0, 0, 0, 0)), 40), None);
    }

    #[test]
    fn bounds_grow_to_cover_every_sample() {
        assert_eq!(
            union(Some((8, 6, 48, 36)), Some((4, 10, 40, 40))),
            Some((4, 6, 48, 40))
        );
        assert_eq!(union(None, Some((1, 2, 3, 4))), Some((1, 2, 3, 4)));
    }
}
