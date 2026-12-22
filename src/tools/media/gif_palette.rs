use std::collections::BTreeSet;

use color_quant::NeuQuant;

const CELL_BITS: usize = 5;
const SEEN_BITS: u32 = 15;
const UNSEEN: u32 = u32::MAX;

struct Entry {
    colour: [i32; 3],
    index: u8,
}

pub(super) struct Nearest {
    by_green: Vec<Entry>,
    from_green: [usize; 256],
    seen: Vec<(u32, u8)>,
    last: usize,
}

impl Nearest {
    pub(super) fn new(palette: &[[u8; 3]]) -> Self {
        let mut by_green: Vec<Entry> = (0u8..=255)
            .zip(palette)
            .map(|(index, colour)| Entry {
                colour: colour.map(i32::from),
                index,
            })
            .collect();
        by_green.sort_by_key(|entry| entry.colour[1]);
        let from_green = std::array::from_fn(|green| {
            by_green.partition_point(|entry| entry.colour[1] < green as i32)
        });
        Self {
            by_green,
            from_green,
            seen: vec![(UNSEEN, 0); 1 << SEEN_BITS],
            last: 0,
        }
    }

    pub(super) fn index_of(&mut self, pixel: [u8; 3]) -> u8 {
        let [r, g, b] = pixel;
        let key = u32::from_be_bytes([0, r, g, b]);
        let slot = (key.wrapping_mul(0x9E37_79B1) >> (32 - SEEN_BITS)) as usize;
        if self.seen[slot].0 != key {
            self.seen[slot] = (key, self.search(pixel).1);
        }
        self.seen[slot].1
    }

    fn search(&mut self, pixel: [u8; 3]) -> (i32, u8) {
        let wanted = pixel.map(i32::from);
        let start = self.from_green[usize::from(pixel[1])];
        let mut best = (i32::MAX, 0u8);
        let mut found = self.last;
        let mut closer = |place: usize| {
            let entry = &self.by_green[place];
            let [r, g, b] =
                std::array::from_fn(|channel| (entry.colour[channel] - wanted[channel]).pow(2));
            if g > best.0 {
                return false;
            }
            let here = (r + g + b, entry.index);
            if here < best {
                best = here;
                found = place;
            }
            true
        };
        closer(self.last);
        let _ = (start..self.by_green.len()).all(&mut closer);
        let _ = (0..start).rev().all(&mut closer);
        self.last = found;
        best
    }
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(b)).pow(2))
        .sum()
}

pub(super) fn palette_of(pixels: &[[u8; 3]], colours: usize) -> Vec<[u8; 3]> {
    let mut exact = BTreeSet::new();
    let mut last = None;
    if pixels.iter().all(|&pixel| {
        if last.replace(pixel) != Some(pixel) {
            exact.insert(pixel);
        }
        exact.len() <= colours
    }) {
        return exact.into_iter().collect();
    }
    let rgba: Vec<[u8; 4]> = pixels.iter().map(|&[r, g, b]| [r, g, b, 255]).collect();
    let trained = NeuQuant::new(10, colours - colours / 16, rgba.as_flattened()).color_map_rgb();
    let mut palette: Vec<[u8; 3]> = trained.as_chunks::<3>().0.to_vec();
    let mut cells = vec![([0u64; 3], 0u64); 1 << (3 * CELL_BITS)];
    for pixel in pixels {
        let cell = pixel.iter().fold(0, |cell, value| {
            (cell << CELL_BITS) | usize::from(value >> (8 - CELL_BITS))
        });
        let (sums, count) = &mut cells[cell];
        for (sum, value) in sums.iter_mut().zip(pixel) {
            *sum += u64::from(*value);
        }
        *count += 1;
    }
    let mut nearest = Nearest::new(&palette);
    let mut groups: Vec<([u8; 3], u64, u64)> = cells
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(sums, count)| {
            let mean = sums.map(|sum| (sum / count) as u8);
            (mean, count, nearest.search(mean).0 as u64)
        })
        .collect();
    while palette.len() < colours {
        let Some(&(worst, _, _)) = groups
            .iter()
            .filter(|(_, _, error)| *error > 0)
            .max_by_key(|(_, count, error)| count * error)
        else {
            break;
        };
        palette.push(worst);
        for (mean, _, error) in &mut groups {
            *error = distance(*mean, worst).min(*error);
        }
    }
    palette
}

#[cfg(test)]
mod tests {
    use super::{Nearest, distance, palette_of};

    fn scattered(count: u32) -> Vec<[u8; 3]> {
        (0..count)
            .map(|step| {
                let [r, g, b, _] = step.wrapping_mul(0x9E37_79B1).to_be_bytes();
                [r, g, b & 0x3F]
            })
            .collect()
    }

    #[test]
    fn nearest_colours_match_a_full_search_with_ties_to_the_first() {
        let mut palette = scattered(200);
        palette.extend([[10, 20, 30], [10, 20, 30], [12, 20, 30], [10, 22, 30]]);
        let mut nearest = Nearest::new(&palette);
        let mut pixels = scattered(20_000);
        pixels.extend([[10, 20, 30], [11, 20, 30], [11, 21, 30], [10, 21, 30]]);
        for pixel in pixels {
            let full = (0..palette.len())
                .min_by_key(|&index| distance(pixel, palette[index]))
                .unwrap();
            assert_eq!(usize::from(nearest.index_of(pixel)), full, "{pixel:?}");
        }
    }

    #[test]
    fn pictures_with_few_colours_keep_them_exactly() {
        let colours = scattered(40);
        let pixels = colours.repeat(3);
        let mut expected = colours;
        expected.sort_unstable();
        assert_eq!(palette_of(&pixels, 255), expected);
        assert_eq!(palette_of(&scattered(5_000), 255).len(), 255);
    }
}
