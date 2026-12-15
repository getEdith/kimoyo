use std::io::{self, Read};

const CHUNK: usize = 1 << 16;
const WRAP: i64 = 1 << 33;
const HALF_WRAP: i64 = 1 << 32;
const BACKWARD_LIMIT: i64 = 90_000;
const FORWARD_LIMIT: i64 = 10 * 90_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub offset: u64,
    pub size: u32,
    pub header: u32,
    pub key: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MpegAudio {
    pub layer: u8,
    pub mpeg1: bool,
    pub rate: u32,
    pub channels: u16,
    pub length: usize,
    pub samples: u32,
}

const MPEG_RATES: [u32; 3] = [44_100, 48_000, 32_000];
const BITRATES_V1: [[u32; 15]; 3] = [
    [
        0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
    ],
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ],
    [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ],
];
const BITRATES_V2: [[u32; 15]; 2] = [
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
    ],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

pub fn mpeg_audio(data: &[u8]) -> Option<MpegAudio> {
    let header = data.get(..4)?;
    if header[0] != 0xff || header[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (header[1] >> 3) & 3;
    let layer = match (header[1] >> 1) & 3 {
        3 => 1,
        2 => 2,
        1 => 3,
        _ => return None,
    };
    let bitrate_index = usize::from(header[2] >> 4);
    let rate_index = usize::from((header[2] >> 2) & 3);
    if version == 1 || bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    let mpeg1 = version == 3;
    let divisor = match version {
        3 => 1,
        2 => 2,
        _ => 4,
    };
    let rate = MPEG_RATES[rate_index] / divisor;
    let kbps = if mpeg1 {
        BITRATES_V1[usize::from(layer - 1)][bitrate_index]
    } else {
        BITRATES_V2[usize::from(layer != 1)][bitrate_index]
    };
    let padding = usize::from((header[2] >> 1) & 1);
    let bits = kbps as usize * 1000;
    let (length, samples) = match (layer, mpeg1) {
        (1, _) => ((12 * bits / rate as usize + padding) * 4, 384),
        (2, _) | (3, true) => (144 * bits / rate as usize + padding, 1152),
        _ => (72 * bits / rate as usize + padding, 576),
    };
    let channels = if header[3] >> 6 == 3 { 1 } else { 2 };
    (length >= 4).then_some(MpegAudio {
        layer,
        mpeg1,
        rate,
        channels,
        length,
        samples,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adts {
    pub header: usize,
    pub length: usize,
    pub profile: u8,
    pub rate_index: u8,
    pub channels: u8,
}

const AAC_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

impl Adts {
    pub fn rate(self) -> u32 {
        AAC_RATES[usize::from(self.rate_index)]
    }

    pub fn audio_specific_config(self) -> [u8; 2] {
        let object = self.profile + 1;
        [
            (object << 3) | (self.rate_index >> 1),
            ((self.rate_index & 1) << 7) | (self.channels << 3),
        ]
    }
}

pub fn adts(data: &[u8]) -> Option<Adts> {
    let header = data.get(..7)?;
    if header[0] != 0xff || header[1] & 0xf6 != 0xf0 {
        return None;
    }
    let rate_index = (header[2] >> 2) & 0x0f;
    if usize::from(rate_index) >= AAC_RATES.len() {
        return None;
    }
    let length = (usize::from(header[3] & 3) << 11)
        | (usize::from(header[4]) << 3)
        | usize::from(header[5] >> 5);
    let size = if header[1] & 1 == 0 { 9 } else { 7 };
    (length > size && header[6] & 3 == 0).then_some(Adts {
        header: size,
        length,
        profile: header[2] >> 6,
        rate_index,
        channels: ((header[2] & 1) << 2) | (header[3] >> 6),
    })
}

pub fn split<R: Read>(
    reader: &mut R,
    mut frame: impl FnMut(&[u8]) -> Option<(usize, usize)>,
    head: usize,
) -> io::Result<Vec<Frame>> {
    let mut buffer: Vec<u8> = Vec::with_capacity(CHUNK * 2);
    let mut base = 0u64;
    let mut at = 0usize;
    let mut out = Vec::new();
    let mut done = false;
    loop {
        if buffer.len() - at < CHUNK && !done {
            buffer.drain(..at);
            base += at as u64;
            at = 0;
            let old = buffer.len();
            buffer.resize(old + CHUNK, 0);
            let got = read_up_to(reader, &mut buffer[old..])?;
            buffer.truncate(old + got);
            done = got == 0;
        }
        if buffer.len() - at < head {
            break;
        }
        match frame(&buffer[at..]) {
            Some((length, header)) if buffer.len() - at >= length => {
                out.push(Frame {
                    offset: base + at as u64,
                    size: length as u32,
                    header: header as u32,
                    key: true,
                });
                at += length;
            }
            Some(_) if done => break,
            Some(_) => {
                if buffer.len() - at >= CHUNK {
                    at += 1;
                }
            }
            None => at += 1,
        }
    }
    Ok(out)
}

fn read_up_to<R: Read>(reader: &mut R, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(filled)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub offset: u64,
    pub picture_at: u64,
    pub size: u32,
    pub intra: bool,
}

const SEQUENCE: u8 = 0xb3;
const GROUP: u8 = 0xb8;
const PICTURE: u8 = 0x00;
const EXTENSION: u8 = 0xb5;
const SEQUENCE_END: u8 = 0xb7;

pub fn mpeg_video_units<R: Read>(reader: &mut R) -> io::Result<Vec<Picture>> {
    let mut buffer: Vec<u8> = Vec::with_capacity(CHUNK * 2);
    let mut base = 0u64;
    let mut scanned = 0usize;
    let mut done = false;
    let mut out: Vec<Picture> = Vec::new();
    let mut start: Option<u64> = None;
    let mut picture: Option<(u64, bool)> = None;
    let mut in_slices = false;
    let mut first_field: Option<bool> = None;
    let mut awaiting_structure = false;
    let mut close = |end: u64,
                     start: &mut Option<u64>,
                     picture: &mut Option<(u64, bool)>,
                     out: &mut Vec<Picture>| {
        if let (Some(begin), Some((at, intra))) = (*start, *picture) {
            out.push(Picture {
                offset: begin,
                picture_at: at,
                size: (end - begin) as u32,
                intra,
            });
        }
        *start = None;
        *picture = None;
    };
    loop {
        if !done && buffer.len() - scanned < 16 {
            let keep = scanned.saturating_sub(3).min(buffer.len());
            buffer.drain(..keep);
            base += keep as u64;
            scanned -= keep;
            let old = buffer.len();
            buffer.resize(old + CHUNK, 0);
            let got = read_up_to(reader, &mut buffer[old..])?;
            buffer.truncate(old + got);
            done = got == 0;
            continue;
        }
        if scanned + 4 > buffer.len() {
            break;
        }
        if buffer[scanned..scanned + 3] != [0, 0, 1] {
            scanned += 1;
            continue;
        }
        let code = buffer[scanned + 3];
        let position = base + scanned as u64;
        match code {
            SEQUENCE | GROUP | PICTURE if in_slices || (code != PICTURE && picture.is_some()) => {
                let pairs = code == PICTURE && first_field == Some(true);
                if !pairs {
                    close(position, &mut start, &mut picture, &mut out);
                    in_slices = false;
                    first_field = None;
                }
            }
            _ => {}
        }
        match code {
            SEQUENCE | GROUP => {
                start.get_or_insert(position);
            }
            PICTURE => {
                start.get_or_insert(position);
                if picture.is_none() {
                    let coding = buffer.get(scanned + 5).map_or(0, |byte| (byte >> 3) & 7);
                    picture = Some((position, coding == 1));
                }
                in_slices = false;
                awaiting_structure = true;
            }
            EXTENSION if awaiting_structure => {
                if let Some(&byte) = buffer.get(scanned + 4) {
                    if byte >> 4 == 8 {
                        let structure = buffer.get(scanned + 6).map_or(3, |value| value & 3);
                        first_field = match (structure, first_field) {
                            (3, _) => None,
                            (_, Some(true)) => Some(false),
                            _ => Some(true),
                        };
                        awaiting_structure = false;
                    }
                }
            }
            0x01..=0xaf => {
                in_slices = true;
                awaiting_structure = false;
            }
            SEQUENCE_END => {
                close(position + 4, &mut start, &mut picture, &mut out);
                in_slices = false;
                first_field = None;
            }
            _ => {}
        }
        scanned += 4;
    }
    let end = base + buffer.len() as u64;
    close(end, &mut start, &mut picture, &mut out);
    Ok(out)
}

pub fn unwrap(times: &[Option<u64>]) -> Vec<Option<i64>> {
    let mut offset = 0i64;
    let mut previous: Option<i64> = None;
    let mut step = 3003i64;
    let mut out = Vec::with_capacity(times.len());
    for raw in times {
        let Some(raw) = raw.map(|value| value as i64) else {
            out.push(None);
            continue;
        };
        let mut value = raw + offset;
        if let Some(last) = previous {
            if value - last < -HALF_WRAP {
                offset += WRAP;
                value += WRAP;
            } else if value - last > HALF_WRAP {
                offset -= WRAP;
                value -= WRAP;
            }
            let delta = value - last;
            if delta < -BACKWARD_LIMIT || delta > FORWARD_LIMIT {
                let shift = last + step - value;
                offset += shift;
                value += shift;
            } else if delta > 0 {
                step = delta;
            }
        }
        previous = Some(value);
        out.push(Some(value));
    }
    out
}

pub fn assign(units: &[(u64, Option<u64>)], starts: &[u64]) -> Vec<Option<u64>> {
    let mut out = vec![None; starts.len()];
    let mut next = 0usize;
    for (index, &(vpos, pts)) in units.iter().enumerate() {
        let Some(pts) = pts else {
            continue;
        };
        let end = units.get(index + 1).map_or(u64::MAX, |unit| unit.0);
        while next < starts.len() && starts[next] < vpos {
            next += 1;
        }
        if next < starts.len() && starts[next] < end && out[next].is_none() {
            out[next] = Some(pts);
        }
    }
    out
}
