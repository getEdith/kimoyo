use super::h264_decoder::nal::parse_nal_bytes;
use super::h264_decoder::sps::{Sps, parse_sps};
use super::picture_format::PictureFormat;

const SPS_KIND: u8 = 7;
const UNSPECIFIED: u8 = 2;
const UNSPECIFIED_FORMAT: u32 = 5;
const VISUAL_ENTRY: usize = 78;

struct Bits {
    values: Vec<bool>,
}

impl Bits {
    fn of(bytes: &[u8]) -> Self {
        Self {
            values: bytes
                .iter()
                .flat_map(|byte| (0..8).rev().map(move |shift| byte >> shift & 1 == 1))
                .collect(),
        }
    }

    fn put(&mut self, value: u32, count: u32) {
        self.values
            .extend((0..count).rev().map(|shift| value >> shift & 1 == 1));
    }

    fn bytes(mut self) -> Vec<u8> {
        self.values.push(true);
        self.values
            .chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (at, bit)| byte | u8::from(*bit) << (7 - at))
            })
            .collect()
    }
}

fn escaped(header: u8, rbsp: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    let mut zeros = 0;
    for &byte in rbsp {
        if zeros == 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

fn with_colour(rbsp: &[u8], sps: &Sps, tags: &PictureFormat) -> Option<Vec<u8>> {
    let stored = [
        sps.colour_primaries,
        sps.transfer_characteristics,
        sps.matrix_coefficients,
    ];
    let mut codes = stored;
    for (code, tag) in codes
        .iter_mut()
        .zip([tags.primaries, tags.transfer, tags.matrix])
    {
        if *code == UNSPECIFIED {
            *code = tag.unwrap_or(UNSPECIFIED);
        }
    }
    let full = if sps.video_signal_type_present_flag {
        sps.video_full_range_flag
    } else {
        tags.full_range.unwrap_or(false)
    };
    if codes == stored && full == sps.video_full_range_flag {
        return None;
    }
    let bits = Bits::of(rbsp).values;
    let end = bits.iter().rposition(|bit| *bit)?;
    let mut out = Bits {
        values: bits.get(..sps.vui_flag_bit)?.to_vec(),
    };
    out.put(1, 1);
    let mut format = UNSPECIFIED_FORMAT;
    if let Some((start, _)) = sps.video_signal_bits {
        out.values
            .extend_from_slice(bits.get(sps.vui_flag_bit + 1..start)?);
        if sps.video_signal_type_present_flag {
            format = bits
                .get(start + 1..start + 4)?
                .iter()
                .fold(0, |value, bit| value << 1 | u32::from(*bit));
        }
    } else {
        out.put(0, 2);
    }
    out.put(1, 1);
    out.put(format, 3);
    out.put(u32::from(full), 1);
    let described = codes != [UNSPECIFIED; 3];
    out.put(u32::from(described), 1);
    if described {
        for code in codes {
            out.put(u32::from(code), 8);
        }
    }
    if let Some((_, after)) = sps.video_signal_bits {
        out.values.extend_from_slice(bits.get(after..end)?);
    } else {
        out.put(0, 6);
    }
    Some(out.bytes())
}

fn tagged_sps(nal: &[u8], tags: &PictureFormat) -> Option<Vec<u8>> {
    let header = *nal.first()?;
    if header & 0x1f != SPS_KIND {
        return None;
    }
    let unit = parse_nal_bytes(nal)?;
    let sps = parse_sps(&unit.rbsp).ok()?;
    Some(escaped(header, &with_colour(&unit.rbsp, &sps, tags)?))
}

pub fn tagged_avcc(record: &[u8], tags: &PictureFormat) -> Option<Vec<u8>> {
    let count = usize::from(*record.get(5)? & 0x1f);
    let mut out = record.get(..6)?.to_vec();
    let mut at = 6;
    let mut changed = false;
    for _ in 0..count {
        let size = usize::from(u16::from_be_bytes(*record.get(at..)?.first_chunk()?));
        let nal = record.get(at + 2..at + 2 + size)?;
        let tagged = tagged_sps(nal, tags);
        changed |= tagged.is_some();
        let nal = tagged.as_deref().unwrap_or(nal);
        out.extend_from_slice(&u16::try_from(nal.len()).ok()?.to_be_bytes());
        out.extend_from_slice(nal);
        at += 2 + size;
    }
    out.extend_from_slice(record.get(at..)?);
    changed.then_some(out)
}

fn boxes(mut data: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let mut list = Vec::new();
    while data.len() >= 8 {
        let size = u32::from_be_bytes(*data.first_chunk()?) as usize;
        let kind = *data.get(4..)?.first_chunk()?;
        list.push((kind, data.get(8..size)?));
        data = &data[size..];
    }
    data.is_empty().then_some(list)
}

fn put_box(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
}

fn tagged_entry(body: &[u8]) -> Option<Vec<u8>> {
    let children = boxes(body.get(VISUAL_ENTRY..)?)?;
    let find = |kind: &[u8; 4]| children.iter().find(|child| &child.0 == kind);
    let tags = PictureFormat::from_colr(find(b"colr")?.1);
    let record = tagged_avcc(find(b"avcC")?.1, &tags)?;
    let mut out = body.get(..VISUAL_ENTRY)?.to_vec();
    for (kind, content) in &children {
        let content = if kind == b"avcC" { &record } else { *content };
        put_box(&mut out, *kind, content);
    }
    Some(out)
}

pub fn tagged_stsd(payload: &[u8]) -> Option<Vec<u8>> {
    let mut out = payload.get(..8)?.to_vec();
    let mut changed = false;
    for (kind, body) in boxes(payload.get(8..)?)? {
        let tagged = matches!(&kind, b"avc1" | b"avc3")
            .then(|| tagged_entry(body))
            .flatten();
        changed |= tagged.is_some();
        put_box(&mut out, kind, tagged.as_deref().unwrap_or(body));
    }
    changed.then_some(out)
}
