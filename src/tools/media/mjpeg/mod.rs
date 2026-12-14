mod huffman;
mod idct;

use anyhow::{Result, anyhow, bail};
use huffman::{Bits, Table};

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const MAX_SIDE: usize = 16_384;

pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: Vec<u8>,
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub planes: Vec<Plane>,
}

struct Component {
    id: u8,
    horizontal: usize,
    vertical: usize,
    quant: usize,
    blocks_wide: usize,
    blocks_high: usize,
    plane: Plane,
    predictor: i32,
}

struct Frame {
    width: usize,
    height: usize,
    max_horizontal: usize,
    max_vertical: usize,
    components: Vec<Component>,
}

struct Decoder {
    quant: [[i32; 64]; 4],
    dc: [Option<Table>; 4],
    ac: [Option<Table>; 4],
    restart_interval: usize,
    frame: Option<Frame>,
}

fn unsupported(what: &str) -> anyhow::Error {
    anyhow!("this Motion JPEG frame uses {what}, which Kimoyo does not decode")
}

fn segment(data: &[u8], position: usize) -> Result<&[u8]> {
    let length = data
        .get(position..position + 2)
        .map(|pair| usize::from(u16::from_be_bytes([pair[0], pair[1]])))
        .ok_or_else(|| anyhow!("the JPEG data ends inside a marker segment"))?;
    if length < 2 {
        bail!("the JPEG data has a marker segment that is too short");
    }
    data.get(position + 2..position + length)
        .ok_or_else(|| anyhow!("the JPEG data ends inside a marker segment"))
}

impl Decoder {
    fn new() -> Result<Self> {
        Ok(Self {
            quant: [[0; 64]; 4],
            dc: [
                Some(Table::new(&huffman::DC_LUMA_COUNTS, &huffman::DC_VALUES)?),
                Some(Table::new(&huffman::DC_CHROMA_COUNTS, &huffman::DC_VALUES)?),
                None,
                None,
            ],
            ac: [
                Some(Table::new(
                    &huffman::AC_LUMA_COUNTS,
                    &huffman::AC_LUMA_VALUES,
                )?),
                Some(Table::new(
                    &huffman::AC_CHROMA_COUNTS,
                    &huffman::AC_CHROMA_VALUES,
                )?),
                None,
                None,
            ],
            restart_interval: 0,
            frame: None,
        })
    }

    fn define_quantization(&mut self, body: &[u8]) -> Result<()> {
        let mut rest = body;
        while let Some((&header, tail)) = rest.split_first() {
            let precision = header >> 4;
            let slot = usize::from(header & 15);
            if slot > 3 || precision > 1 {
                bail!("the JPEG data has a damaged quantization table");
            }
            let size = if precision == 0 { 64 } else { 128 };
            let values = tail
                .get(..size)
                .ok_or_else(|| anyhow!("the JPEG data has a damaged quantization table"))?;
            for (index, target) in self.quant[slot].iter_mut().enumerate() {
                *target = if precision == 0 {
                    i32::from(values[index])
                } else {
                    i32::from(u16::from_be_bytes([
                        values[index * 2],
                        values[index * 2 + 1],
                    ]))
                };
            }
            rest = &tail[size..];
        }
        Ok(())
    }

    fn define_huffman(&mut self, body: &[u8]) -> Result<()> {
        let mut rest = body;
        while let Some((&header, tail)) = rest.split_first() {
            let class = header >> 4;
            let slot = usize::from(header & 15);
            if class > 1 || slot > 3 || tail.len() < 16 {
                bail!("the JPEG data has a damaged Huffman table");
            }
            let mut counts = [0_u8; 16];
            counts.copy_from_slice(&tail[..16]);
            let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
            let values = tail
                .get(16..16 + total)
                .ok_or_else(|| anyhow!("the JPEG data has a damaged Huffman table"))?;
            let table = Table::new(&counts, values)?;
            if class == 0 {
                self.dc[slot] = Some(table);
            } else {
                self.ac[slot] = Some(table);
            }
            rest = &tail[16 + total..];
        }
        Ok(())
    }

    fn start_frame(&mut self, body: &[u8]) -> Result<()> {
        if body.len() < 6 {
            bail!("the JPEG frame header is damaged");
        }
        if body[0] != 8 {
            return Err(unsupported(&format!("{}-bit samples", body[0])));
        }
        let height = usize::from(u16::from_be_bytes([body[1], body[2]]));
        let width = usize::from(u16::from_be_bytes([body[3], body[4]]));
        let count = usize::from(body[5]);
        if height == 0 {
            return Err(unsupported("a height set by a DNL marker"));
        }
        if width == 0 || width > MAX_SIDE || height > MAX_SIDE {
            bail!("the JPEG frame is {width}x{height}, outside the supported size");
        }
        if !(1..=4).contains(&count) || body.len() < 6 + count * 3 {
            bail!("the JPEG frame header is damaged");
        }
        let mut specs = Vec::with_capacity(count);
        for index in 0..count {
            let entry = &body[6 + index * 3..9 + index * 3];
            let (horizontal, vertical) = (usize::from(entry[1] >> 4), usize::from(entry[1] & 15));
            if !(1..=4).contains(&horizontal) || !(1..=4).contains(&vertical) || entry[2] > 3 {
                bail!("the JPEG frame header is damaged");
            }
            specs.push((entry[0], horizontal, vertical, usize::from(entry[2])));
        }
        let max_horizontal = specs.iter().map(|spec| spec.1).max().unwrap_or(1);
        let max_vertical = specs.iter().map(|spec| spec.2).max().unwrap_or(1);
        let mcus_wide = width.div_ceil(8 * max_horizontal);
        let mcus_high = height.div_ceil(8 * max_vertical);
        let components = specs
            .into_iter()
            .map(|(id, horizontal, vertical, quant)| {
                let blocks_wide = mcus_wide * horizontal;
                let blocks_high = mcus_high * vertical;
                let stride = blocks_wide * 8;
                Component {
                    id,
                    horizontal,
                    vertical,
                    quant,
                    blocks_wide,
                    blocks_high,
                    plane: Plane {
                        width: (width * horizontal).div_ceil(max_horizontal),
                        height: (height * vertical).div_ceil(max_vertical),
                        stride,
                        data: vec![0; stride * blocks_high * 8],
                    },
                    predictor: 0,
                }
            })
            .collect();
        self.frame = Some(Frame {
            width,
            height,
            max_horizontal,
            max_vertical,
            components,
        });
        Ok(())
    }

    fn scan(&mut self, data: &[u8], position: usize) -> Result<usize> {
        let body = segment(data, position)?;
        let frame = self
            .frame
            .as_mut()
            .ok_or_else(|| anyhow!("the JPEG data has a scan before its frame header"))?;
        let count = usize::from(
            *body
                .first()
                .ok_or_else(|| anyhow!("the JPEG scan header is damaged"))?,
        );
        if !(1..=4).contains(&count) || body.len() < 1 + count * 2 + 3 {
            bail!("the JPEG scan header is damaged");
        }
        let mut members = Vec::with_capacity(count);
        for index in 0..count {
            let id = body[1 + index * 2];
            let tables = body[2 + index * 2];
            let component = frame
                .components
                .iter()
                .position(|component| component.id == id)
                .ok_or_else(|| {
                    anyhow!("the JPEG scan names a component the frame does not have")
                })?;
            let (dc, ac) = (usize::from(tables >> 4), usize::from(tables & 15));
            let dc = self
                .dc
                .get(dc)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("the JPEG scan uses a missing Huffman table"))?;
            let ac = self
                .ac
                .get(ac)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("the JPEG scan uses a missing Huffman table"))?;
            members.push((component, dc, ac));
        }
        for member in &members {
            frame.components[member.0].predictor = 0;
        }
        let start = position + 2 + body.len();
        let mut bits = Bits::new(data, start);
        let interleaved = members.len() > 1;
        let (mcus_wide, mcus_high) = if interleaved {
            (
                frame.width.div_ceil(8 * frame.max_horizontal),
                frame.height.div_ceil(8 * frame.max_vertical),
            )
        } else {
            let plane = &frame.components[members[0].0].plane;
            (plane.width.div_ceil(8), plane.height.div_ceil(8))
        };
        let total = mcus_wide * mcus_high;
        let mut next_restart = 0xD0_u8;
        let mut coefficients = [0_i32; 64];
        for mcu in 0..total {
            if self.restart_interval > 0 && mcu > 0 && mcu % self.restart_interval == 0 {
                bits.restart(next_restart)?;
                next_restart = 0xD0 + ((next_restart - 0xD0 + 1) & 7);
                for member in &members {
                    frame.components[member.0].predictor = 0;
                }
            }
            let (row, column) = (mcu / mcus_wide, mcu % mcus_wide);
            for &(index, dc, ac) in &members {
                let component = &mut frame.components[index];
                let quant = &self.quant[component.quant];
                let (across, down) = if interleaved {
                    (component.horizontal, component.vertical)
                } else {
                    (1, 1)
                };
                for v in 0..down {
                    for h in 0..across {
                        let block_row = row * down + v;
                        let block_column = column * across + h;
                        block(
                            &mut bits,
                            dc,
                            ac,
                            quant,
                            &mut component.predictor,
                            &mut coefficients,
                        )?;
                        if block_row < component.blocks_high && block_column < component.blocks_wide
                        {
                            let stride = component.plane.stride;
                            let offset = block_row * 8 * stride + block_column * 8;
                            idct::to_pixels(
                                &coefficients,
                                &mut component.plane.data[offset..],
                                stride,
                            );
                        }
                    }
                }
            }
        }
        Ok(bits.end())
    }
}

fn block(
    bits: &mut Bits<'_>,
    dc: &Table,
    ac: &Table,
    quant: &[i32; 64],
    predictor: &mut i32,
    coefficients: &mut [i32; 64],
) -> Result<()> {
    coefficients.fill(0);
    let size = u32::from(bits.decode(dc)?);
    if size > 11 {
        bail!("the JPEG data has a damaged DC coefficient");
    }
    *predictor += bits.receive_extend(size);
    coefficients[0] = *predictor * quant[0];
    let mut index = 1;
    while index < 64 {
        let symbol = bits.decode(ac)?;
        let (run, size) = (usize::from(symbol >> 4), u32::from(symbol & 15));
        if size == 0 {
            if run == 15 {
                index += 16;
                continue;
            }
            break;
        }
        index += run;
        if index > 63 {
            bail!("the JPEG data has a damaged block");
        }
        coefficients[ZIGZAG[index]] = bits.receive_extend(size) * quant[index];
        index += 1;
    }
    Ok(())
}

pub fn decode(data: &[u8]) -> Result<Image> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) {
        bail!("the Motion JPEG frame does not start with a JPEG image");
    }
    let mut decoder = Decoder::new()?;
    let mut position = 2;
    let mut scanned = false;
    loop {
        while data.get(position) == Some(&0xFF) && data.get(position + 1) == Some(&0xFF) {
            position += 1;
        }
        let marker = match data.get(position..position + 2) {
            Some([0xFF, marker]) => *marker,
            _ if scanned => break,
            _ => bail!("the JPEG data is damaged before its image"),
        };
        position += 2;
        match marker {
            0xD9 => break,
            0xC0 | 0xC1 => decoder.start_frame(segment(data, position)?)?,
            0xC2 => return Err(unsupported("progressive coding")),
            0xC3 => return Err(unsupported("lossless coding")),
            0xC5..=0xC7 => return Err(unsupported("hierarchical coding")),
            0xC9..=0xCB | 0xCD..=0xCF => return Err(unsupported("arithmetic coding")),
            0xC4 => decoder.define_huffman(segment(data, position)?)?,
            0xDB => decoder.define_quantization(segment(data, position)?)?,
            0xDD => {
                let body = segment(data, position)?;
                decoder.restart_interval = usize::from(u16::from_be_bytes([
                    *body.first().unwrap_or(&0),
                    *body.get(1).unwrap_or(&0),
                ]));
            }
            0xDA => {
                position = decoder.scan(data, position)?;
                scanned = true;
                continue;
            }
            _ => {}
        }
        if !matches!(marker, 0xD0..=0xD7 | 0x01) {
            position += 2 + segment(data, position)?.len();
        }
    }
    let frame = decoder
        .frame
        .ok_or_else(|| anyhow!("the Motion JPEG frame has no image"))?;
    if !scanned {
        bail!("the Motion JPEG frame has no image data");
    }
    let rest = data.get(position..).unwrap_or_default();
    let next = rest
        .iter()
        .position(|&byte| byte != 0)
        .unwrap_or(rest.len());
    if rest[next..].starts_with(&[0xFF, 0xD8]) {
        return Err(unsupported("two interlaced fields per frame"));
    }
    Ok(Image {
        width: frame.width,
        height: frame.height,
        planes: frame
            .components
            .into_iter()
            .map(|component| component.plane)
            .collect(),
    })
}
