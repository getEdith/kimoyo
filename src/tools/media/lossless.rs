use std::io::Cursor;

use anyhow::{Result, anyhow, bail};

use super::codecs::{Decoded, Plane, Samples, picture, rgb_picture};

pub const ANIMATION_DEPTHS: [u16; 11] = [1, 2, 4, 8, 16, 24, 32, 33, 34, 36, 40];

const MAC_FOUR_BIT: [[u8; 3]; 16] = [
    [0xff, 0xff, 0xff],
    [0xfc, 0xf3, 0x05],
    [0xff, 0x64, 0x02],
    [0xdd, 0x08, 0x06],
    [0xf2, 0x08, 0x84],
    [0x46, 0x00, 0xa5],
    [0x00, 0x00, 0xd4],
    [0x02, 0xab, 0xea],
    [0x1f, 0xb7, 0x14],
    [0x00, 0x64, 0x11],
    [0x56, 0x2c, 0x05],
    [0x90, 0x71, 0x3a],
    [0xc0, 0xc0, 0xc0],
    [0x80, 0x80, 0x80],
    [0x40, 0x40, 0x40],
    [0x00, 0x00, 0x00],
];

const MAC_TWO_BIT: [[u8; 3]; 4] = [
    [0xff, 0xff, 0xff],
    [0xac, 0xac, 0xac],
    [0x55, 0x55, 0x55],
    [0x00, 0x00, 0x00],
];

pub fn animation_refusal(depth: u16) -> String {
    format!(
        "the video is {depth}-bit Apple Animation, a depth QuickTime does not define; Kimoyo decodes 1, 2, 4 and 8-bit colour, 2, 4 and 8-bit grayscale, 16, 24 and 32-bit"
    )
}

fn mac_eight_bit() -> Vec<[u8; 3]> {
    let levels = [0xff, 0xcc, 0x99, 0x66, 0x33, 0x00];
    let mut table = Vec::with_capacity(256);
    for red in levels {
        for green in levels {
            for blue in levels {
                table.push([red, green, blue]);
            }
        }
    }
    table.pop();
    let ramp = [0xee, 0xdd, 0xbb, 0xaa, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11];
    for channel in 0..3 {
        for value in ramp {
            let mut colour = [0; 3];
            colour[channel] = value;
            table.push(colour);
        }
    }
    for value in ramp {
        table.push([value; 3]);
    }
    table.push([0; 3]);
    table
}

fn gray_ramp(bits: u16) -> Vec<[u8; 3]> {
    let last = (1usize << bits) - 1;
    (0..=last)
        .map(|index| [(255 - index * 255 / last) as u8; 3])
        .collect()
}

pub fn animation_palette(entry: &[u8]) -> Vec<[u8; 3]> {
    let depth = entry
        .get(74..76)
        .map_or(24, |pair| u16::from_be_bytes([pair[0], pair[1]]));
    let bits = if depth > 32 { depth - 32 } else { depth };
    if bits > 8 {
        return Vec::new();
    }
    let embedded = entry
        .get(76..78)
        .filter(|id| id == &[0, 0])
        .and_then(|_| entry.get(84..86))
        .map(|size| usize::from(u16::from_be_bytes([size[0], size[1]])) + 1)
        .and_then(|count| entry.get(86..86 + count * 8))
        .map(|colours| {
            colours
                .as_chunks::<8>()
                .0
                .iter()
                .map(|colour| [colour[2], colour[4], colour[6]])
                .collect::<Vec<_>>()
        });
    let mut palette = match embedded {
        Some(table) => table,
        None if depth > 32 || bits == 1 => gray_ramp(bits),
        None => match bits {
            2 => MAC_TWO_BIT.to_vec(),
            4 => MAC_FOUR_BIT.to_vec(),
            _ => mac_eight_bit(),
        },
    };
    palette.resize(1 << bits, [0; 3]);
    palette
}

pub struct Animation {
    width: usize,
    height: usize,
    bytes: usize,
    bits: usize,
    stride: usize,
    palette: Vec<[u8; 3]>,
    pixels: Vec<u8>,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        let value = *self
            .data
            .get(self.at)
            .ok_or_else(|| "the Apple Animation frame ends early".to_owned())?;
        self.at += 1;
        Ok(value)
    }

    fn take(&mut self, count: usize) -> Result<&[u8], String> {
        let slice = self
            .data
            .get(self.at..self.at + count)
            .ok_or_else(|| "the Apple Animation frame ends early".to_owned())?;
        self.at += count;
        Ok(slice)
    }

    fn word(&mut self) -> Result<usize, String> {
        let pair = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([pair[0], pair[1]])))
    }
}

const PAST_LINE: &str = "an Apple Animation run passes the end of its line";

impl Animation {
    pub fn new(depth: u16, (width, height): (usize, usize), palette: Vec<[u8; 3]>) -> Result<Self> {
        if !ANIMATION_DEPTHS.contains(&depth) {
            bail!(animation_refusal(depth));
        }
        let bits = usize::from(if depth > 32 { depth - 32 } else { depth });
        let (bytes, stride) = if bits <= 8 {
            let per_unit = Self::unit_pixels(bits);
            (1, width.div_ceil(per_unit) * per_unit)
        } else {
            (bits / 8, width)
        };
        if bits <= 8 && palette.len() < 1 << bits {
            bail!("the Apple Animation colour table is missing");
        }
        Ok(Self {
            width,
            height,
            bytes,
            bits,
            stride,
            palette,
            pixels: vec![0; stride * height * bytes],
        })
    }

    const fn unit_pixels(bits: usize) -> usize {
        match bits {
            1 | 2 => 16,
            4 => 8,
            _ => 4,
        }
    }

    #[cfg(test)]
    pub fn raw(&self) -> &[u8] {
        &self.pixels
    }

    fn put_units(
        &mut self,
        line: usize,
        x: usize,
        units: &[u8],
        unit_bytes: usize,
    ) -> Result<usize, String> {
        let per_unit = Self::unit_pixels(self.bits);
        let count = units.len() / unit_bytes * per_unit;
        if x + count > self.stride {
            return Err(PAST_LINE.to_owned());
        }
        let mask = (1u32 << self.bits) - 1;
        let row = line * self.stride;
        for (unit_index, unit) in units.chunks_exact(unit_bytes).enumerate() {
            let value = unit
                .iter()
                .fold(0u32, |acc, byte| (acc << 8) | u32::from(*byte));
            for pixel in 0..per_unit {
                let shift = self.bits * (per_unit - 1 - pixel);
                self.pixels[row + x + unit_index * per_unit + pixel] =
                    ((value >> shift) & mask) as u8;
            }
        }
        Ok(count)
    }

    fn unit_run(
        &mut self,
        reader: &mut Reader<'_>,
        line: usize,
        x: usize,
        code: i8,
    ) -> Result<usize, String> {
        let unit_bytes = if self.bits == 1 { 2 } else { 4 };
        if code > 0 {
            let units = reader.take(code as usize * unit_bytes)?.to_vec();
            self.put_units(line, x, &units, unit_bytes)
        } else {
            let unit = reader.take(unit_bytes)?.to_vec();
            let mut written = 0;
            for _ in 0..code.unsigned_abs() {
                written += self.put_units(line, x + written, &unit, unit_bytes)?;
            }
            Ok(written)
        }
    }

    fn decode_one_bit(
        &mut self,
        reader: &mut Reader<'_>,
        start: usize,
        lines: usize,
    ) -> Result<(), String> {
        let per_unit = Self::unit_pixels(1);
        let mut line: Option<usize> = None;
        let mut x = 0;
        while reader.at < reader.data.len() {
            let prefix = reader.byte()?;
            if prefix & 0x80 != 0 {
                let next = line.map_or(start, |line| line + 1);
                if next >= start + lines {
                    break;
                }
                line = Some(next);
                x = 0;
            }
            x += usize::from(prefix & 0x7f) * per_unit;
            let code = reader.byte()? as i8;
            if code == 0 {
                break;
            }
            let Some(current) = line else {
                return Err("an Apple Animation frame writes before its first line".to_owned());
            };
            x += self.unit_run(reader, current, x, code)?;
        }
        Ok(())
    }

    pub fn decode(&mut self, sample: &[u8]) -> Result<(), String> {
        if sample.len() < 8 {
            return Ok(());
        }
        let mut reader = Reader {
            data: sample,
            at: 4,
        };
        let header = reader.word()?;
        let (start, lines) = if header & 8 == 0 {
            (0, self.height)
        } else {
            let start = reader.word()?;
            reader.word()?;
            let lines = reader.word()?;
            reader.word()?;
            (start, lines)
        };
        if start + lines > self.height {
            return Ok(());
        }
        if self.bits == 1 {
            return self.decode_one_bit(&mut reader, start, lines);
        }
        let indexed = self.bits <= 8;
        let skip_scale = if indexed {
            Self::unit_pixels(self.bits)
        } else {
            1
        };
        let row_bytes = self.stride * self.bytes;
        for line in start..start + lines {
            let skip = reader.byte()?;
            if skip == 0 {
                break;
            }
            let mut x = (usize::from(skip) - 1) * skip_scale;
            loop {
                let code = reader.byte()? as i8;
                match code {
                    -1 => break,
                    0 => x += usize::from(reader.byte()?).saturating_sub(1) * skip_scale,
                    code if indexed => x += self.unit_run(&mut reader, line, x, code)?,
                    code if code > 0 => {
                        let count = code as usize;
                        let run = reader.take(count * self.bytes)?;
                        if x + count > self.width {
                            return Err(PAST_LINE.to_owned());
                        }
                        let at = line * row_bytes + x * self.bytes;
                        self.pixels[at..at + run.len()].copy_from_slice(run);
                        x += count;
                    }
                    code => {
                        let count = usize::from(code.unsigned_abs());
                        let pixel = reader.take(self.bytes)?.to_vec();
                        if x + count > self.width {
                            return Err(PAST_LINE.to_owned());
                        }
                        for step in 0..count {
                            let at = line * row_bytes + (x + step) * self.bytes;
                            self.pixels[at..at + self.bytes].copy_from_slice(&pixel);
                        }
                        x += count;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn rgb(&self) -> [Vec<u16>; 3] {
        let mut planes = [
            Vec::with_capacity(self.width * self.height),
            Vec::with_capacity(self.width * self.height),
            Vec::with_capacity(self.width * self.height),
        ];
        let widen = |value: u16| (value << 3) | (value >> 2);
        for row in self.pixels.chunks_exact(self.stride * self.bytes) {
            for pixel in row[..self.width * self.bytes].chunks_exact(self.bytes) {
                let (r, g, b) = match self.bytes {
                    1 => {
                        let [r, g, b] = self.palette[usize::from(pixel[0])];
                        (u16::from(r), u16::from(g), u16::from(b))
                    }
                    2 => {
                        let value = u16::from_be_bytes([pixel[0], pixel[1]]);
                        (
                            widen((value >> 10) & 31),
                            widen((value >> 5) & 31),
                            widen(value & 31),
                        )
                    }
                    3 => (
                        u16::from(pixel[0]),
                        u16::from(pixel[1]),
                        u16::from(pixel[2]),
                    ),
                    _ => (
                        u16::from(pixel[1]),
                        u16::from(pixel[2]),
                        u16::from(pixel[3]),
                    ),
                };
                planes[0].push(r);
                planes[1].push(g);
                planes[2].push(b);
            }
        }
        planes
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Decoded, String> {
        self.decode(sample)?;
        let [r, g, b] = self.rgb();
        Ok(vec![(
            rgb_picture([&r, &g, &b], (self.width, self.height), 8),
            index,
        )])
    }
}

pub struct PngFrame {
    pub width: usize,
    pub height: usize,
    pub depth: u32,
    pub rgb: [Vec<u16>; 3],
}

pub fn png_frame(sample: &[u8]) -> Result<PngFrame, String> {
    let mut decoder = png::Decoder::new(Cursor::new(sample));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "the PNG frame is too large".to_owned())?;
    let mut buffer = vec![0u8; size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    let (width, height) = (info.width as usize, info.height as usize);
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let channels = info.color_type.samples();
    let mut rgb = [
        Vec::with_capacity(width * height),
        Vec::with_capacity(width * height),
        Vec::with_capacity(width * height),
    ];
    for row in buffer.chunks(info.line_size).take(height) {
        let values: Vec<u16> = if wide {
            row.as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect()
        } else {
            row.iter().map(|value| u16::from(*value)).collect()
        };
        for pixel in values.chunks_exact(channels).take(width) {
            let (r, g, b) = if channels >= 3 {
                (pixel[0], pixel[1], pixel[2])
            } else {
                (pixel[0], pixel[0], pixel[0])
            };
            rgb[0].push(r);
            rgb[1].push(g);
            rgb[2].push(b);
        }
    }
    if rgb[0].len() != width * height {
        return Err("the PNG frame is shorter than its size".to_owned());
    }
    Ok(PngFrame {
        width,
        height,
        depth: if wide { 16 } else { 8 },
        rgb,
    })
}

pub fn png(sample: &[u8], index: usize) -> Result<Decoded, String> {
    let frame = png_frame(sample)?;
    let [r, g, b] = &frame.rgb;
    Ok(vec![(
        rgb_picture([r, g, b], (frame.width, frame.height), frame.depth),
        index,
    )])
}

fn ut_plane(data: &oxideav_utvideo::DecodedPlane) -> Plane<'_> {
    Plane {
        samples: Samples::Bytes(&data.samples),
        width: data.width as usize,
        height: data.height as usize,
        stride: data.width as usize,
    }
}

pub fn is_ut_video(codec: [u8; 4]) -> bool {
    matches!(&codec, b"ULY0" | b"ULY2" | b"ULY4" | b"ULRG" | b"ULRA")
}

pub fn is_other_ut_video(codec: [u8; 4]) -> bool {
    matches!(
        &codec,
        b"ULH0"
            | b"ULH2"
            | b"ULH4"
            | b"UQY0"
            | b"UQY2"
            | b"UQRG"
            | b"UQRA"
            | b"UMY2"
            | b"UMY4"
            | b"UMH2"
            | b"UMH4"
            | b"UMRG"
            | b"UMRA"
    )
}

pub struct UtVideo {
    config: oxideav_utvideo::StreamConfig,
}

pub fn ut_video_layout(codec: [u8; 4]) -> &'static str {
    match &codec {
        b"ULY0" => "4:2:0",
        b"ULY2" => "4:2:2",
        b"ULY4" => "4:4:4",
        b"ULRA" => "RGB with alpha",
        _ => "RGB",
    }
}

impl UtVideo {
    pub fn new(codec: [u8; 4], config: &[u8], (width, height): (usize, usize)) -> Result<Self> {
        let fourcc = oxideav_utvideo::Fourcc::from_bytes(codec)
            .map_err(|error| anyhow!("the Ut Video stream is not supported: {error}"))?;
        let extradata = oxideav_utvideo::Extradata::parse(config)
            .map_err(|error| anyhow!("the Ut Video stream header is damaged: {error}"))?;
        let config = oxideav_utvideo::StreamConfig::new(
            fourcc,
            u32::try_from(width)?,
            u32::try_from(height)?,
            extradata,
        )
        .map_err(|error| anyhow!("the Ut Video stream header is damaged: {error}"))?;
        Ok(Self { config })
    }

    pub fn planes(&self, sample: &[u8]) -> Result<oxideav_utvideo::DecodedFrame, String> {
        oxideav_utvideo::decode_frame(&self.config, sample).map_err(|error| error.to_string())
    }

    pub fn feed(&self, sample: &[u8], index: usize) -> Result<Decoded, String> {
        use oxideav_utvideo::PlaneLabel;
        let frame = self.planes(sample)?;
        let find = |label: PlaneLabel| frame.planes.iter().find(|plane| plane.label == label);
        let (width, height) = (frame.width as usize, frame.height as usize);
        let built = if let (Some(y), Some(u), Some(v)) = (
            find(PlaneLabel::Y),
            find(PlaneLabel::U),
            find(PlaneLabel::V),
        ) {
            let plane = ut_plane;
            picture(width, height, 8, &plane(y), Some((&plane(u), &plane(v))))
        } else if let (Some(r), Some(g), Some(b)) = (
            find(PlaneLabel::R),
            find(PlaneLabel::G),
            find(PlaneLabel::B),
        ) {
            let wide = |data: &oxideav_utvideo::DecodedPlane| {
                data.samples
                    .iter()
                    .map(|v| u16::from(*v))
                    .collect::<Vec<u16>>()
            };
            let (r, g, b) = (wide(r), wide(g), wide(b));
            rgb_picture([&r, &g, &b], (width, height), 8)
        } else {
            return Err("the Ut Video frame has no colour planes".to_owned());
        };
        Ok(vec![(built, index)])
    }
}
