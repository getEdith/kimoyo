use std::io::Cursor;

use anyhow::{Result, anyhow, bail};

use super::codecs::{Decoded, Plane, Samples, picture, rgb_picture};

pub const ANIMATION_DEPTHS: [u16; 3] = [16, 24, 32];

pub fn animation_refusal(depth: u16) -> String {
    let form = match depth {
        1 => "1-bit black and white".to_owned(),
        33..=40 => format!("{}-bit grayscale", depth - 32),
        2..=8 => format!("{depth}-bit paletted"),
        _ => format!("{depth}-bit"),
    };
    format!(
        "the video is {form} Apple Animation; Kimoyo decodes its 16-bit (thousands of colours), 24-bit and 32-bit (millions of colours, with or without alpha) forms"
    )
}

pub struct Animation {
    width: usize,
    height: usize,
    bytes: usize,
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

impl Animation {
    pub fn new(depth: u16, (width, height): (usize, usize)) -> Result<Self> {
        if !ANIMATION_DEPTHS.contains(&depth) {
            bail!(animation_refusal(depth));
        }
        let bytes = usize::from(depth / 8);
        Ok(Self {
            width,
            height,
            bytes,
            pixels: vec![0; width * height * bytes],
        })
    }

    #[cfg(test)]
    pub fn raw(&self) -> &[u8] {
        &self.pixels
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
        let row_bytes = self.width * self.bytes;
        for line in start..start + lines {
            let skip = reader.byte()?;
            if skip == 0 {
                break;
            }
            let mut x = usize::from(skip) - 1;
            loop {
                let code = reader.byte()? as i8;
                match code {
                    -1 => break,
                    0 => x += usize::from(reader.byte()?).saturating_sub(1),
                    code if code > 0 => {
                        let count = code as usize;
                        let run = reader.take(count * self.bytes)?;
                        if x + count > self.width {
                            return Err(
                                "an Apple Animation run passes the end of its line".to_owned()
                            );
                        }
                        let at = line * row_bytes + x * self.bytes;
                        self.pixels[at..at + run.len()].copy_from_slice(run);
                        x += count;
                    }
                    code => {
                        let count = usize::from(code.unsigned_abs());
                        let pixel = reader.take(self.bytes)?.to_vec();
                        if x + count > self.width {
                            return Err(
                                "an Apple Animation run passes the end of its line".to_owned()
                            );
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
        for pixel in self.pixels.chunks_exact(self.bytes) {
            let (r, g, b) = match self.bytes {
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
