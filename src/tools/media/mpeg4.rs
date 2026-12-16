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
    u32::from(resolution.saturating_sub(1)).bit_width().max(1) as usize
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
    vops(data, 1)
        .first()
        .map(|(_, kind, _)| *kind)
        .or_else(|| h263_kind(data))
}

fn h263_format(data: &[u8]) -> Option<u64> {
    let head = data.get(..5)?;
    if head[0] != 0 || head[1] != 0 || head[2] & 0xfc != 0x80 {
        return None;
    }
    let bits = u64::from_be_bytes([0, 0, 0, head[0], head[1], head[2], head[3], head[4]]);
    Some((bits >> 2) & 7)
}

pub fn h263_extended(data: &[u8]) -> bool {
    h263_format(data) == Some(7)
}

pub fn h263_kind(data: &[u8]) -> Option<Kind> {
    let format = h263_format(data)?;
    if format == 0 || format == 7 {
        return None;
    }
    let bits = u64::from(data[4]);
    Some(if (bits >> 1) & 1 == 0 {
        Kind::Intra
    } else {
        Kind::Predicted
    })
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
        } else if let Some(anchor) = pending.replace(index) {
            display[anchor] = next;
            next += 1;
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
    let mut owed = 0usize;
    for (sample, head) in samples.iter().zip(heads) {
        let found = vops(head, increment);
        if owed > 0 && found.len() == 1 && !found[0].2 {
            owed -= 1;
            continue;
        }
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
            owed += 1;
        } else {
            out.push(*sample);
        }
    }
    packed.then_some(out)
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bits(&mut self, count: usize) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            let byte = *self.data.get(self.at / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(value)
    }
}

struct Timing {
    resolution_bit: usize,
    resolution: u16,
}

fn layer_timing(layer: &[u8]) -> Option<Timing> {
    let mut reader = Reader { data: layer, at: 0 };
    reader.bits(1)?;
    reader.bits(8)?;
    if reader.bits(1)? == 1 {
        reader.bits(7)?;
    }
    if reader.bits(4)? == 15 {
        reader.bits(16)?;
    }
    if reader.bits(1)? == 1 {
        reader.bits(3)?;
        if reader.bits(1)? == 1 {
            reader.bits(79)?;
        }
    }
    if reader.bits(2)? != 0 {
        return None;
    }
    reader.bits(1)?;
    let resolution_bit = reader.at;
    let resolution = u16::try_from(reader.bits(16)?).ok()?;
    reader.bits(1)?;
    if reader.bits(1)? != 0 {
        return None;
    }
    Some(Timing {
        resolution_bit,
        resolution,
    })
}

fn markers_fit(vop: &[u8], increment: usize) -> bool {
    let mut reader = Reader { data: vop, at: 2 };
    loop {
        match reader.bits(1) {
            Some(1) => {}
            Some(_) => break,
            None => return false,
        }
    }
    reader.bits(1) == Some(1) && reader.bits(increment).is_some() && reader.bits(1) == Some(1)
}

fn layer_start(data: &[u8]) -> Option<usize> {
    codes(data)
        .take_while(|(_, code)| *code != VOP)
        .find(|(_, code)| (0x20..=0x2f).contains(code))
        .map(|(at, _)| at + 4)
}

pub fn with_resolution(data: &[u8], resolution: u16) -> Option<Vec<u8>> {
    let layer = layer_start(data)?;
    let timing = layer_timing(&data[layer..])?;
    let mut patched = data.to_vec();
    for bit in 0..16 {
        let position = layer * 8 + timing.resolution_bit + bit;
        let mask = 0x80 >> (position % 8);
        let byte = patched.get_mut(position / 8)?;
        if (resolution >> (15 - bit)) & 1 == 1 {
            *byte |= mask;
        } else {
            *byte &= !mask;
        }
    }
    Some(patched)
}

pub fn consistent_resolution(config: &[u8], frames: &[Vec<u8>]) -> Option<u16> {
    let layer = layer_start(config)?;
    let timing = layer_timing(&config[layer..])?;
    let headers: Vec<&[u8]> = frames
        .iter()
        .filter_map(|frame| {
            codes(frame)
                .find(|(_, code)| *code == VOP)
                .and_then(|(at, _)| frame.get(at + 4..))
        })
        .collect();
    let fits =
        |width: usize| !headers.is_empty() && headers.iter().all(|vop| markers_fit(vop, width));
    let current = increment_bits(timing.resolution);
    if headers.is_empty() || fits(current) {
        return None;
    }
    let width = (1..=16).find(|width| fits(*width))?;
    u16::try_from((1u32 << (width - 1)) + 1).ok()
}
