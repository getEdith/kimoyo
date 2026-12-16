use super::codecs::{Decoded, rgb_picture};

pub type Palette = Vec<[u8; 3]>;

#[derive(Clone, Default)]
pub struct Bitmap {
    pub depth: u16,
    pub palette: Option<Palette>,
}

pub fn bitmap_info(header: &[u8]) -> Bitmap {
    let read32 = |at: usize| {
        header.get(at..at + 4).map_or(0, |bytes| {
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        })
    };
    let depth = header
        .get(14..16)
        .map_or(24, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]));
    let size = (read32(0) as usize).max(40);
    let palette = (depth <= 8).then(|| {
        let used = read32(32) as usize;
        let count = if used == 0 {
            1usize << depth
        } else {
            used.min(256)
        };
        header
            .get(size..)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .take(count)
            .map(|quad| [quad[2], quad[1], quad[0]])
            .collect::<Palette>()
    });
    Bitmap {
        depth,
        palette: palette.filter(|palette| !palette.is_empty()),
    }
}

struct Frame {
    width: usize,
    height: usize,
    stride: usize,
    rows: usize,
    rgb: Vec<[u8; 3]>,
}

impl Frame {
    fn new(width: usize, height: usize) -> Self {
        let stride = width.div_ceil(4) * 4;
        let rows = height.div_ceil(4) * 4;
        Self {
            width,
            height,
            stride,
            rows,
            rgb: vec![[0; 3]; stride * rows],
        }
    }

    fn put(&mut self, x: usize, y: usize, colour: [u8; 3]) {
        if x < self.stride && y < self.rows {
            self.rgb[y * self.stride + x] = colour;
        }
    }

    fn picture(&self, index: usize) -> Decoded {
        let mut planes = [
            Vec::with_capacity(self.width * self.height),
            Vec::with_capacity(self.width * self.height),
            Vec::with_capacity(self.width * self.height),
        ];
        for row in self.rgb.chunks_exact(self.stride).take(self.height) {
            for pixel in &row[..self.width] {
                for (plane, value) in planes.iter_mut().zip(pixel) {
                    plane.push(u16::from(*value));
                }
            }
        }
        let [r, g, b] = &planes;
        vec![(rgb_picture([r, g, b], (self.width, self.height), 8), index)]
    }
}

#[derive(Clone, Copy, Default)]
struct Entry {
    luma: [u8; 4],
    chroma: Option<(i8, i8)>,
}

type Books = (Vec<Entry>, Vec<Entry>);

pub struct Cinepak {
    frame: Frame,
    palette: Option<Palette>,
    strips: Vec<Books>,
}

fn clip(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    word: u32,
    mask: u32,
}

impl Bits<'_> {
    fn byte(&mut self) -> Option<u8> {
        let value = *self.data.get(self.at)?;
        self.at += 1;
        Some(value)
    }

    fn bit(&mut self) -> Option<bool> {
        if self.mask == 0 {
            let bytes = self.data.get(self.at..self.at + 4)?;
            self.word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            self.at += 4;
            self.mask = 0x8000_0000;
        }
        let set = self.word & self.mask != 0;
        self.mask >>= 1;
        Some(set)
    }
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at + 2)
        .map(|pair| usize::from(u16::from_be_bytes([pair[0], pair[1]])))
}

impl Cinepak {
    pub fn new((width, height): (usize, usize), palette: Option<Palette>) -> Self {
        Self {
            frame: Frame::new(width, height),
            palette,
            strips: Vec::new(),
        }
    }

    fn colour(&self, entry: Entry, index: usize) -> [u8; 3] {
        let luma = entry.luma[index];
        match entry.chroma {
            None => self
                .palette
                .as_ref()
                .and_then(|palette| palette.get(usize::from(luma)).copied())
                .unwrap_or([luma; 3]),
            Some((u, v)) => {
                let (y, u, v) = (i32::from(luma), i32::from(u), i32::from(v));
                [clip(y + 2 * v), clip(y - u / 2 - v), clip(y + 2 * u)]
            }
        }
    }

    fn block(&mut self, x: usize, y: usize, entries: &[Entry]) {
        if let [entry] = entries {
            for quadrant in 0..4 {
                let colour = self.colour(*entry, quadrant);
                let (qx, qy) = ((quadrant & 1) * 2, (quadrant >> 1) * 2);
                for pixel in 0..4 {
                    self.frame
                        .put(x + qx + (pixel & 1), y + qy + (pixel >> 1), colour);
                }
            }
        } else {
            for (quadrant, entry) in entries.iter().enumerate() {
                let (qx, qy) = ((quadrant & 1) * 2, (quadrant >> 1) * 2);
                for pixel in 0..4 {
                    let colour = self.colour(*entry, pixel);
                    self.frame
                        .put(x + qx + (pixel & 1), y + qy + (pixel >> 1), colour);
                }
            }
        }
    }

    fn codebook(book: &mut [Entry], data: &[u8], id: usize) {
        let grey = id & 0x0400 != 0;
        let selective = id & 0x0100 != 0;
        let size = if grey { 4 } else { 6 };
        let parse = |raw: &[u8]| Entry {
            luma: [raw[0], raw[1], raw[2], raw[3]],
            chroma: (!grey).then(|| (raw[4] as i8, raw[5] as i8)),
        };
        let (mut at, mut index) = (0, 0);
        while index < 256 {
            if selective {
                let Some(flags) = data.get(at..at + 4) else {
                    return;
                };
                let flags = u32::from_be_bytes([flags[0], flags[1], flags[2], flags[3]]);
                at += 4;
                for bit in 0..32 {
                    if index >= 256 {
                        break;
                    }
                    if flags & (0x8000_0000 >> bit) != 0 {
                        let Some(raw) = data.get(at..at + size) else {
                            return;
                        };
                        book[index] = parse(raw);
                        at += size;
                    }
                    index += 1;
                }
            } else {
                let Some(raw) = data.get(at..at + size) else {
                    return;
                };
                book[index] = parse(raw);
                at += size;
                index += 1;
            }
        }
    }

    fn vectors(
        &mut self,
        data: &[u8],
        id: usize,
        strip: usize,
        area: (usize, usize, usize, usize),
    ) {
        let (top, bottom, left, right) = area;
        let (v4, v1) = self.strips[strip].clone();
        let mut bits = Bits {
            data,
            at: 0,
            word: 0,
            mask: 0,
        };
        for y in (top..bottom).step_by(4) {
            for x in (left..right).step_by(4) {
                let four = match id {
                    0x3200 => false,
                    0x3100 => match bits.bit() {
                        None => return,
                        Some(false) => continue,
                        Some(true) => match bits.bit() {
                            None => return,
                            Some(four) => four,
                        },
                    },
                    _ => match bits.bit() {
                        None => return,
                        Some(four) => four,
                    },
                };
                if four {
                    let mut entries = [Entry::default(); 4];
                    for entry in &mut entries {
                        let Some(index) = bits.byte() else {
                            return;
                        };
                        *entry = v4[usize::from(index)];
                    }
                    self.block(x, y, &entries);
                } else {
                    let Some(index) = bits.byte() else {
                        return;
                    };
                    self.block(x, y, &[v1[usize::from(index)]]);
                }
            }
        }
    }

    pub fn decode(&mut self, packet: &[u8]) -> bool {
        if packet.is_empty() {
            return true;
        }
        let Some(header) = packet.get(..10) else {
            return false;
        };
        let flags = header[0];
        let length =
            usize::from(header[1]) << 16 | usize::from(header[2]) << 8 | usize::from(header[3]);
        let (width, height) = (
            usize::from(u16::from_be_bytes([header[4], header[5]])),
            usize::from(u16::from_be_bytes([header[6], header[7]])),
        );
        if length > packet.len()
            && !(width > 0 && width <= self.frame.stride && height > 0 && height <= self.frame.rows)
        {
            return false;
        }
        let count = usize::from(u16::from_be_bytes([header[8], header[9]]));
        let (mut at, mut base) = (10, 0);
        for strip in 0..count {
            let (Some(size), Some(y1), Some(x1), Some(y2), Some(x2)) = (
                word(packet, at + 2),
                word(packet, at + 4),
                word(packet, at + 6),
                word(packet, at + 8),
                word(packet, at + 10),
            ) else {
                break;
            };
            while self.strips.len() <= strip {
                self.strips
                    .push((vec![Entry::default(); 256], vec![Entry::default(); 256]));
            }
            if strip > 0 && flags & 1 == 0 {
                self.strips[strip] = self.strips[strip - 1].clone();
            }
            let bottom = base + y2.saturating_sub(y1);
            let end = (at + size).min(packet.len());
            let mut chunk = at + 12;
            while chunk + 4 <= end {
                let (Some(id), Some(length)) = (word(packet, chunk), word(packet, chunk + 2))
                else {
                    break;
                };
                if length < 4 {
                    break;
                }
                let body = &packet[chunk + 4..(chunk + length).min(packet.len())];
                match id {
                    0x2000..=0x2fff => {
                        let books = &mut self.strips[strip];
                        let book = if id & 0x0200 == 0 {
                            &mut books.0
                        } else {
                            &mut books.1
                        };
                        Self::codebook(book, body, id);
                    }
                    0x3000 | 0x3100 | 0x3200 => {
                        self.vectors(body, id, strip, (base, bottom, x1, x2));
                    }
                    _ => {}
                }
                chunk += length;
            }
            base = bottom;
            at += size.max(12);
        }
        true
    }
}

pub struct MsVideo1 {
    frame: Frame,
    depth: u16,
    palette: Palette,
}

fn rgb555(value: u16) -> [u8; 3] {
    let widen = |channel: u16| ((channel << 3) | (channel >> 2)) as u8;
    [
        widen((value >> 10) & 31),
        widen((value >> 5) & 31),
        widen(value & 31),
    ]
}

impl MsVideo1 {
    pub fn new((width, height): (usize, usize), bitmap: Bitmap) -> Self {
        Self {
            frame: Frame::new(width, height),
            depth: if bitmap.depth == 8 { 8 } else { 16 },
            palette: bitmap.palette.unwrap_or_default(),
        }
    }

    fn colour(&self, value: u16) -> [u8; 3] {
        if self.depth == 8 {
            self.palette
                .get(usize::from(value))
                .copied()
                .unwrap_or([0; 3])
        } else {
            rgb555(value & 0x7fff)
        }
    }

    fn put(&mut self, (column, row): (usize, usize), (x, y): (usize, usize), colour: [u8; 3]) {
        let line = row * 4 + y;
        if line < self.frame.height {
            self.frame
                .put(column * 4 + x, self.frame.height - 1 - line, colour);
        }
    }

    fn two(&mut self, block: (usize, usize), flags: u16, first: [u16; 4], second: [u16; 4]) {
        for bit in 0..16 {
            let (x, y) = (bit & 3, bit >> 2);
            let quadrant = usize::from(x >= 2) + 2 * usize::from(y >= 2);
            let value = if flags & (1 << bit) != 0 {
                first[quadrant]
            } else {
                second[quadrant]
            };
            let colour = self.colour(value);
            self.put(block, (x, y), colour);
        }
    }

    fn fill(&mut self, block: (usize, usize), value: u16) {
        let colour = self.colour(value);
        for pixel in 0..16 {
            self.put(block, (pixel & 3, pixel >> 2), colour);
        }
    }

    fn decode(&mut self, data: &[u8]) {
        let columns = self.frame.width / 4;
        let total = columns * (self.frame.height / 4);
        let (mut at, mut block, mut skip) = (0usize, 0usize, 0usize);
        let words = |bytes: &[u8]| -> Vec<u16> {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect()
        };
        while block < total {
            if skip > 0 {
                skip -= 1;
                block += 1;
                continue;
            }
            let Some(&[a, b]) = data.get(at..at + 2) else {
                return;
            };
            at += 2;
            let position = (block % columns, block / columns);
            if (0x84..=0x87).contains(&b) {
                skip = usize::from(b - 0x84) * 256 + usize::from(a);
                continue;
            }
            let flags = u16::from_le_bytes([a, b]);
            if self.depth == 8 {
                if b < 0x80 {
                    let Some(&[first, second]) = data.get(at..at + 2) else {
                        return;
                    };
                    at += 2;
                    self.two(
                        position,
                        flags,
                        [u16::from(first); 4],
                        [u16::from(second); 4],
                    );
                } else if b >= 0x90 {
                    let Some(pairs) = data.get(at..at + 8) else {
                        return;
                    };
                    let first = [0, 2, 4, 6].map(|index| u16::from(pairs[index]));
                    let second = [1, 3, 5, 7].map(|index| u16::from(pairs[index]));
                    at += 8;
                    self.two(position, flags, first, second);
                } else {
                    self.fill(position, u16::from(a));
                }
            } else if b < 0x80 {
                let Some(head) = data.get(at..at + 2) else {
                    return;
                };
                let eight = head[1] & 0x80 != 0;
                let length = if eight { 16 } else { 4 };
                let Some(colours) = data.get(at..at + length) else {
                    return;
                };
                let colours = words(colours);
                at += length;
                if eight {
                    let first = [0, 2, 4, 6].map(|index| colours[index]);
                    let second = [1, 3, 5, 7].map(|index| colours[index]);
                    self.two(position, flags, first, second);
                } else {
                    self.two(position, flags, [colours[0]; 4], [colours[1]; 4]);
                }
            } else {
                self.fill(position, flags);
            }
            block += 1;
        }
    }
}

pub struct MsRle {
    width: usize,
    height: usize,
    depth: u16,
    palette: Palette,
    indices: Vec<u8>,
    frame: Frame,
}

impl MsRle {
    pub fn new((width, height): (usize, usize), bitmap: Bitmap) -> Self {
        Self {
            width,
            height,
            depth: if bitmap.depth == 4 { 4 } else { 8 },
            palette: bitmap.palette.unwrap_or_default(),
            indices: vec![0; width * height],
            frame: Frame::new(width, height),
        }
    }

    fn put(&mut self, x: usize, line: usize, value: u8) {
        if x < self.width && line < self.height {
            self.indices[(self.height - 1 - line) * self.width + x] = value;
        }
    }

    const fn nibble(byte: u8, index: usize) -> u8 {
        if index & 1 == 0 { byte >> 4 } else { byte & 15 }
    }

    fn decode(&mut self, data: &[u8]) {
        let stride = (self.width * usize::from(self.depth)).div_ceil(32) * 4;
        if data.len() == stride * self.height {
            for line in 0..self.height {
                let row = &data[line * stride..(line + 1) * stride];
                for x in 0..self.width {
                    let value = if self.depth == 4 {
                        Self::nibble(row[x / 2], x)
                    } else {
                        row[x]
                    };
                    self.put(x, line, value);
                }
            }
            return;
        }
        let (mut x, mut line, mut at) = (0usize, 0usize, 0usize);
        while at + 1 < data.len() {
            let (count, value) = (usize::from(data[at]), data[at + 1]);
            at += 2;
            if count > 0 {
                for index in 0..count {
                    let pixel = if self.depth == 4 {
                        Self::nibble(value, index)
                    } else {
                        value
                    };
                    self.put(x, line, pixel);
                    x += 1;
                }
                continue;
            }
            match value {
                0 => {
                    x = 0;
                    line += 1;
                }
                1 => break,
                2 => {
                    let Some(&[right, up]) = data.get(at..at + 2) else {
                        break;
                    };
                    x += usize::from(right);
                    line += usize::from(up);
                    at += 2;
                }
                run => {
                    let run = usize::from(run);
                    let bytes = if self.depth == 4 {
                        run.div_ceil(2)
                    } else {
                        run
                    };
                    for index in 0..run {
                        let pixel = if self.depth == 4 {
                            Self::nibble(data.get(at + index / 2).copied().unwrap_or(0), index)
                        } else {
                            data.get(at + index).copied().unwrap_or(0)
                        };
                        self.put(x, line, pixel);
                        x += 1;
                    }
                    at += bytes + (bytes & 1);
                }
            }
        }
    }

    fn paint(&mut self) {
        for (at, index) in self.indices.iter().enumerate() {
            let colour = self
                .palette
                .get(usize::from(*index))
                .copied()
                .unwrap_or([0; 3]);
            self.frame.put(at % self.width, at / self.width, colour);
        }
    }
}

pub enum Decoder {
    Cinepak(Cinepak),
    MsVideo1(MsVideo1),
    MsRle(MsRle),
}

pub fn is_retro(codec: [u8; 4]) -> bool {
    matches!(&codec, b"cvid" | b"cram" | b"mrle")
}

pub fn codec_name(codec: [u8; 4]) -> &'static str {
    match &codec {
        b"cvid" => "Cinepak",
        b"cram" => "Microsoft Video 1",
        _ => "Microsoft RLE",
    }
}

impl Decoder {
    pub fn new(codec: [u8; 4], size: (usize, usize), bitmap: Bitmap) -> Self {
        match &codec {
            b"cvid" => Self::Cinepak(Cinepak::new(size, bitmap.palette)),
            b"cram" => Self::MsVideo1(MsVideo1::new(size, bitmap)),
            _ => Self::MsRle(MsRle::new(size, bitmap)),
        }
    }

    pub fn decode(&mut self, sample: &[u8]) -> bool {
        match self {
            Self::Cinepak(decoder) => decoder.decode(sample),
            Self::MsVideo1(decoder) => {
                if !sample.is_empty() {
                    decoder.decode(sample);
                }
                true
            }
            Self::MsRle(decoder) => {
                if !sample.is_empty() {
                    decoder.decode(sample);
                    decoder.paint();
                }
                true
            }
        }
    }

    const fn frame(&self) -> &Frame {
        match self {
            Self::Cinepak(decoder) => &decoder.frame,
            Self::MsVideo1(decoder) => &decoder.frame,
            Self::MsRle(decoder) => &decoder.frame,
        }
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Decoded {
        self.decode(sample);
        self.frame().picture(index)
    }

    #[cfg(test)]
    pub fn rgb(&self) -> Vec<u8> {
        let frame = self.frame();
        frame
            .rgb
            .chunks_exact(frame.stride)
            .take(frame.height)
            .flat_map(|row| row[..frame.width].iter().flatten().copied())
            .collect()
    }
}
