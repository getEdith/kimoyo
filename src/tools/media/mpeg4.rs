use super::mp4::Sample;

const VOP: u8 = 0xb6;
const GROUP: u8 = 0xb3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Intra,
    Predicted,
    Bidirectional,
    Sprite,
}

fn codes(data: &[u8]) -> impl Iterator<Item = (usize, u8)> + '_ {
    data.windows(4)
        .enumerate()
        .filter(|(_, window)| window[..3] == [0, 0, 1])
        .map(|(at, window)| (at, window[3]))
}

pub fn increment_bits(resolution: u16) -> usize {
    (u32::BITS - u32::from(resolution.saturating_sub(1)).leading_zeros()).max(1) as usize
}

pub fn vops(data: &[u8], increment: usize) -> Vec<(usize, Kind, bool)> {
    codes(data)
        .filter(|(_, code)| *code == VOP)
        .filter_map(|(at, _)| {
            let byte = *data.get(at + 4)?;
            let kind = match byte >> 6 {
                0 => Kind::Intra,
                1 => Kind::Predicted,
                2 => Kind::Bidirectional,
                _ => Kind::Sprite,
            };
            Some((at, kind, coded(&data[at + 4..], increment)))
        })
        .collect()
}

fn coded(header: &[u8], increment: usize) -> bool {
    let mut bits = header
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |bit| (byte >> bit) & 1))
        .skip(2);
    while bits.next() == Some(1) {}
    bits.nth(increment + 2).is_none_or(|flag| flag == 1)
}

pub fn first_kind(data: &[u8]) -> Option<Kind> {
    vops(data, 1).first().map(|(_, kind, _)| *kind)
}

pub fn closed_group(data: &[u8]) -> bool {
    codes(data)
        .find(|(_, code)| *code == GROUP)
        .and_then(|(at, _)| data.get(at + 6))
        .is_some_and(|byte| byte & 0x20 != 0)
}

pub fn config(first: &[u8]) -> Vec<u8> {
    codes(first)
        .find(|(_, code)| *code == VOP)
        .map_or_else(Vec::new, |(at, _)| first[..at].to_vec())
}

pub fn display_order(kinds: &[Kind]) -> Vec<usize> {
    let mut display = vec![0usize; kinds.len()];
    let mut next = 0usize;
    let mut pending: Option<usize> = None;
    for (index, kind) in kinds.iter().enumerate() {
        if *kind == Kind::Bidirectional {
            display[index] = next;
            next += 1;
        } else {
            if let Some(anchor) = pending.replace(index) {
                display[anchor] = next;
                next += 1;
            }
        }
    }
    if let Some(anchor) = pending {
        display[anchor] = next;
    }
    display
}

pub fn unpack(samples: &[Sample], heads: &[Vec<u8>], increment: usize) -> Option<Vec<Sample>> {
    let mut out = Vec::with_capacity(samples.len());
    let mut packed = false;
    let mut placeholder_due = false;
    for (sample, head) in samples.iter().zip(heads) {
        let found = vops(head, increment);
        if placeholder_due && found.len() == 1 && !found[0].2 {
            placeholder_due = false;
            continue;
        }
        placeholder_due = false;
        if let [_, (second, ..), ..] = found.as_slice() {
            let split = u32::try_from(*second).ok()?;
            out.push(Sample {
                size: split,
                ..*sample
            });
            out.push(Sample {
                offset: sample.offset + u64::from(split),
                size: sample.size - split,
                sync: false,
                ..*sample
            });
            packed = true;
            placeholder_due = true;
        } else {
            out.push(*sample);
        }
    }
    packed.then_some(out)
}
