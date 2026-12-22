use image::{DynamicImage, ImageBuffer, LumaA, Rgba};

const COLOR_PROFILE: u64 = 1039;

pub struct Header {
    pub large: bool,
    pub channels: usize,
    pub width: usize,
    pub height: usize,
    pub depth: usize,
    pub mode: u16,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| "the file is truncated".to_owned())?;
        let slice = &self.data[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn uint(&mut self, bytes: usize) -> Result<u64, String> {
        Ok(self
            .take(bytes)?
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte)))
    }

    fn skip_block(&mut self, bytes: usize) -> Result<(), String> {
        let length = usize::try_from(self.uint(bytes)?).map_err(|_| "a block is too long")?;
        self.take(length).map(|_| ())
    }
}

pub fn header(data: &[u8]) -> Result<Header, String> {
    let mut reader = Reader { data, at: 0 };
    if reader.take(4)? != b"8BPS" {
        return Err("the file is not a Photoshop document".to_owned());
    }
    let large = match reader.uint(2)? {
        1 => false,
        2 => true,
        other => return Err(format!("Photoshop format version {other} is not supported")),
    };
    reader.take(6)?;
    let channels = reader.uint(2)? as usize;
    let height = reader.uint(4)? as usize;
    let width = reader.uint(4)? as usize;
    let depth = reader.uint(2)? as usize;
    let mode = reader.uint(2)? as u16;
    if channels == 0 || width == 0 || height == 0 {
        return Err("the document has no pixels".to_owned());
    }
    if !matches!(depth, 1 | 8 | 16 | 32) {
        return Err(format!("{depth}-bit channels are not supported"));
    }
    Ok(Header {
        large,
        channels,
        width,
        height,
        depth,
        mode,
    })
}

pub fn profile(data: &[u8]) -> Option<Vec<u8>> {
    if header(data).ok()?.depth == 32 {
        return None;
    }
    let mut reader = Reader { data, at: 26 };
    reader.skip_block(4).ok()?;
    let length = reader.uint(4).ok()? as usize;
    let mut resources = Reader {
        data: reader.take(length).ok()?,
        at: 0,
    };
    while resources.take(4).ok()? == b"8BIM" {
        let id = resources.uint(2).ok()?;
        let name = resources.uint(1).ok()? as usize;
        resources.take(name + (name + 1) % 2).ok()?;
        let size = resources.uint(4).ok()? as usize;
        let value = resources.take(size).ok()?;
        if id == COLOR_PROFILE {
            return Some(value.to_vec());
        }
        resources.take(size % 2).ok()?;
    }
    None
}

fn unpack(source: &[u8], wanted: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(wanted);
    let mut at = 0;
    while out.len() < wanted && at < source.len() {
        let control = source[at] as i8;
        at += 1;
        if control >= 0 {
            let count = control as usize + 1;
            let run = source
                .get(at..at + count)
                .ok_or("the compressed pixels are truncated")?;
            out.extend_from_slice(run);
            at += count;
        } else if control != -128 {
            let value = *source
                .get(at)
                .ok_or("the compressed pixels are truncated")?;
            at += 1;
            out.extend(std::iter::repeat_n(
                value,
                (1 - isize::from(control)) as usize,
            ));
        }
    }
    if out.len() < wanted {
        return Err("the compressed pixels are truncated".to_owned());
    }
    out.truncate(wanted);
    Ok(out)
}

type Planes = (Vec<Vec<f32>>, Option<Vec<u8>>);

fn planes(data: &[u8], header: &Header) -> Result<Planes, String> {
    let mut reader = Reader { data, at: 26 };
    let mut palette = None;
    let color_length = reader.uint(4)? as usize;
    let color_data = reader.take(color_length)?;
    if header.mode == 2 && color_data.len() >= 768 {
        palette = Some(color_data[..768].to_vec());
    }
    reader.skip_block(4)?;
    reader.skip_block(if header.large { 8 } else { 4 })?;
    let compression = reader.uint(2)?;
    let row_bytes = (header.width * header.depth).div_ceil(8);
    let plane_bytes = row_bytes * header.height;
    let used = header.channels.min(5);
    let mut raw_planes: Vec<Vec<u8>> = Vec::with_capacity(used);
    match compression {
        0 => {
            for _ in 0..used {
                raw_planes.push(reader.take(plane_bytes)?.to_vec());
            }
        }
        1 => {
            let count_size = if header.large { 4 } else { 2 };
            let mut lengths = Vec::with_capacity(header.channels * header.height);
            for _ in 0..header.channels * header.height {
                lengths.push(reader.uint(count_size)? as usize);
            }
            for channel in 0..used {
                let mut plane = Vec::with_capacity(plane_bytes);
                for row in 0..header.height {
                    let packed = reader.take(lengths[channel * header.height + row])?;
                    plane.extend(unpack(packed, row_bytes)?);
                }
                raw_planes.push(plane);
            }
        }
        2 | 3 => return Err("ZIP-compressed composite images are not supported".to_owned()),
        other => return Err(format!("compression method {other} is not supported")),
    }
    let pixels = header.width * header.height;
    let mut out = Vec::with_capacity(raw_planes.len());
    for plane in raw_planes {
        let values: Vec<f32> = match header.depth {
            1 => (0..pixels)
                .map(|index| {
                    let (row, column) = (index / header.width, index % header.width);
                    let byte = plane[row * row_bytes + column / 8];
                    if byte & (0x80 >> (column % 8)) == 0 {
                        1.0
                    } else {
                        0.0
                    }
                })
                .collect(),
            8 => plane
                .iter()
                .map(|value| f32::from(*value) / 255.0)
                .collect(),
            16 => plane
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| f32::from(u16::from_be_bytes([pair[0], pair[1]])) / 65535.0)
                .collect(),
            _ => plane
                .as_chunks::<4>()
                .0
                .iter()
                .map(|quad| {
                    let linear = f32::from_be_bytes([quad[0], quad[1], quad[2], quad[3]]);
                    linear.clamp(0.0, 1.0).powf(1.0 / 2.2)
                })
                .collect(),
        };
        out.push(values);
    }
    Ok((out, palette))
}

pub fn decode(data: &[u8]) -> Result<DynamicImage, String> {
    let header = header(data)?;
    let (planes, palette) = planes(data, &header)?;
    let at = |plane: usize, index: usize| -> f32 {
        planes
            .get(plane)
            .and_then(|values| values.get(index))
            .copied()
            .unwrap_or(1.0)
    };
    let pixels = header.width * header.height;
    let (color_channels, gray) = match header.mode {
        0 | 1 | 7 | 8 => (1, true),
        2 => (1, false),
        3 => (3, false),
        4 => (4, false),
        9 => return Err("Lab colour documents are not supported".to_owned()),
        other => return Err(format!("colour mode {other} is not supported")),
    };
    let alpha = header.mode != 0 && planes.len() > color_channels && header.mode != 7;
    let deep = header.depth > 8;
    let mut rgba = Vec::with_capacity(pixels * 4);
    for index in 0..pixels {
        let mut rgb = match header.mode {
            2 => {
                let entry = (at(0, index) * 255.0).round() as usize;
                let table = palette.as_deref().unwrap_or_default();
                let pick = |offset: usize| {
                    table
                        .get(offset + entry)
                        .map_or(0.0, |value| f32::from(*value) / 255.0)
                };
                [pick(0), pick(256), pick(512)]
            }
            4 => {
                let black = at(3, index);
                [
                    at(0, index) * black,
                    at(1, index) * black,
                    at(2, index) * black,
                ]
            }
            _ if gray => [at(0, index); 3],
            _ => [at(0, index), at(1, index), at(2, index)],
        };
        let opacity = if alpha {
            at(color_channels, index)
        } else {
            1.0
        };
        if alpha && opacity > 0.0 && opacity < 1.0 {
            for value in &mut rgb {
                *value = ((*value - (1.0 - opacity)) / opacity).clamp(0.0, 1.0);
            }
        }
        rgba.extend_from_slice(&rgb);
        rgba.push(opacity);
    }
    let (width, height) = (header.width as u32, header.height as u32);
    let missing = || "the pixels do not match the document size".to_owned();
    let image = if deep {
        let samples: Vec<u16> = rgba
            .iter()
            .map(|value| (value.clamp(0.0, 1.0) * 65535.0).round() as u16)
            .collect();
        DynamicImage::ImageRgba16(
            ImageBuffer::<Rgba<u16>, _>::from_raw(width, height, samples).ok_or_else(missing)?,
        )
    } else {
        let samples: Vec<u8> = rgba
            .iter()
            .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        DynamicImage::ImageRgba8(
            ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, samples).ok_or_else(missing)?,
        )
    };
    Ok(match (gray, alpha, deep) {
        (true, false, false) => DynamicImage::ImageLuma8(image.to_luma8()),
        (true, true, false) => DynamicImage::ImageLumaA8(image.to_luma_alpha8()),
        (true, false, true) => DynamicImage::ImageLuma16(image.to_luma16()),
        (true, true, true) => {
            let pixels: ImageBuffer<LumaA<u16>, Vec<u16>> = image.to_luma_alpha16();
            DynamicImage::ImageLumaA16(pixels)
        }
        (false, false, false) => DynamicImage::ImageRgb8(image.to_rgb8()),
        (false, false, true) => DynamicImage::ImageRgb16(image.to_rgb16()),
        (false, true, _) => image,
    })
}
