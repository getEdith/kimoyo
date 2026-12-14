use anyhow::{Result, bail};

const FAST_BITS: u32 = 9;

#[derive(Clone)]
pub struct Table {
    fast: Vec<u16>,
    max_code: [i32; 18],
    offset: [i32; 17],
    values: Vec<u8>,
}

impl Table {
    pub fn new(counts: &[u8; 16], values: &[u8]) -> Result<Self> {
        let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
        if total > 256 || values.len() < total {
            bail!("a Huffman table is damaged");
        }
        let mut fast = vec![0_u16; 1 << FAST_BITS];
        let mut max_code = [-1_i32; 18];
        let mut offset = [0_i32; 17];
        let mut code = 0_i32;
        let mut index = 0_usize;
        for length in 1..=16_u32 {
            let count = usize::from(counts[length as usize - 1]);
            offset[length as usize] = index as i32 - code;
            for _ in 0..count {
                if length <= FAST_BITS {
                    let shift = FAST_BITS - length;
                    let first = (code as usize) << shift;
                    let packed = ((length as u16) << 8) | u16::from(values[index]);
                    for slot in &mut fast[first..first + (1 << shift)] {
                        *slot = packed;
                    }
                }
                code += 1;
                index += 1;
            }
            if count > 0 {
                max_code[length as usize] = code - 1;
            }
            if code > (1 << length) {
                bail!("a Huffman table is damaged");
            }
            code <<= 1;
        }
        max_code[17] = i32::MAX;
        Ok(Self {
            fast,
            max_code,
            offset,
            values: values[..total].to_vec(),
        })
    }
}

pub struct Bits<'a> {
    data: &'a [u8],
    position: usize,
    buffer: u64,
    count: u32,
    marker: Option<u8>,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8], position: usize) -> Self {
        Self {
            data,
            position,
            buffer: 0,
            count: 0,
            marker: None,
        }
    }

    fn fill(&mut self) {
        while self.count <= 56 {
            let mut byte = 0;
            if self.marker.is_none() {
                match self.data.get(self.position) {
                    Some(&0xFF) => match self.data.get(self.position + 1) {
                        Some(0x00) => {
                            byte = 0xFF;
                            self.position += 2;
                        }
                        Some(&next) => self.marker = Some(next),
                        None => self.marker = Some(0xD9),
                    },
                    Some(&value) => {
                        byte = value;
                        self.position += 1;
                    }
                    None => self.marker = Some(0xD9),
                }
            }
            self.buffer |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    pub fn bits(&mut self, length: u32) -> i32 {
        if length == 0 {
            return 0;
        }
        if self.count < length {
            self.fill();
        }
        let value = (self.buffer >> (64 - length)) as i32;
        self.buffer <<= length;
        self.count -= length;
        value
    }

    pub fn receive_extend(&mut self, length: u32) -> i32 {
        if length == 0 {
            return 0;
        }
        let value = self.bits(length);
        if value < (1 << (length - 1)) {
            value - (1 << length) + 1
        } else {
            value
        }
    }

    pub fn decode(&mut self, table: &Table) -> Result<u8> {
        if self.count < 16 {
            self.fill();
        }
        let peek = (self.buffer >> (64 - FAST_BITS)) as usize;
        let packed = table.fast[peek];
        if packed != 0 {
            let length = u32::from(packed >> 8);
            self.buffer <<= length;
            self.count -= length;
            return Ok(packed as u8);
        }
        let mut code = (self.buffer >> (64 - FAST_BITS)) as i32;
        let mut length = FAST_BITS as usize;
        loop {
            length += 1;
            code = (code << 1) | ((self.buffer >> (64 - length)) & 1) as i32;
            if length > 16 {
                bail!("the JPEG data has an invalid Huffman code");
            }
            if code <= table.max_code[length] {
                break;
            }
        }
        self.buffer <<= length;
        self.count -= length as u32;
        let index = (table.offset[length] + code) as usize;
        table
            .values
            .get(index)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("the JPEG data has an invalid Huffman code"))
    }

    pub fn restart(&mut self, expected: u8) -> Result<()> {
        self.buffer = 0;
        self.count = 0;
        match self.marker.take() {
            Some(found) if found == expected => {
                self.position += 2;
                Ok(())
            }
            Some(found) => bail!(
                "the JPEG data expected restart marker RST{} but found 0x{found:02X}",
                expected - 0xD0
            ),
            None => {
                while let Some(window) = self.data.get(self.position..self.position + 2) {
                    if window[0] == 0xFF && window[1] == expected {
                        self.position += 2;
                        return Ok(());
                    }
                    if window[0] == 0xFF && window[1] != 0x00 && window[1] != 0xFF {
                        bail!(
                            "the JPEG data is missing restart marker RST{}",
                            expected - 0xD0
                        );
                    }
                    self.position += 1;
                }
                bail!(
                    "the JPEG data is missing restart marker RST{}",
                    expected - 0xD0
                )
            }
        }
    }

    pub fn end(&self) -> usize {
        self.position
    }
}

pub const DC_LUMA_COUNTS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
pub const DC_CHROMA_COUNTS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
pub const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
pub const AC_LUMA_COUNTS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D];
pub const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];
pub const AC_CHROMA_COUNTS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
pub const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
    0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
    0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
    0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
    0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

#[cfg(test)]
mod tests {
    use super::{
        AC_CHROMA_COUNTS, AC_LUMA_COUNTS, AC_LUMA_VALUES, Bits, DC_LUMA_COUNTS, DC_VALUES, Table,
    };

    #[test]
    fn the_default_tables_hold_every_value() {
        let total = |counts: &[u8; 16]| {
            counts
                .iter()
                .map(|&count| usize::from(count))
                .sum::<usize>()
        };
        assert_eq!(total(&AC_LUMA_COUNTS), 162);
        assert_eq!(total(&AC_CHROMA_COUNTS), 162);
        assert_eq!(total(&DC_LUMA_COUNTS), 12);
    }

    #[test]
    fn codes_decode_with_and_without_the_fast_table() {
        let table =
            Table::new(&DC_LUMA_COUNTS, &DC_VALUES).unwrap_or_else(|error| unreachable!("{error}"));
        let stream = [0b0001_0011, 0xFF, 0x00, 0x00];
        let mut bits = Bits::new(&stream, 0);
        let decoded: Vec<u8> = (0..4).map(|_| bits.decode(&table).unwrap_or(255)).collect();
        assert_eq!(decoded, vec![0, 1, 2, 11]);
        let table = Table::new(&AC_LUMA_COUNTS, &AC_LUMA_VALUES)
            .unwrap_or_else(|error| unreachable!("{error}"));
        let stream = [0xFF, 0x00, 0xFE];
        assert_eq!(Bits::new(&stream, 0).decode(&table).ok(), Some(0xFA));
    }
}
