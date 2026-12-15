use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Invalid,
    End,
    Run { skip: u8, amplitude: i16 },
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub length: u8,
    pub symbol: Symbol,
}

const SIGNED: [(u8, u8, &str); 82] = [
    (0, 1, "00"),
    (0, 2, "010"),
    (1, 1, "0111"),
    (0, 3, "1000"),
    (0, 4, "1001"),
    (2, 1, "10100"),
    (1, 2, "10101"),
    (0, 5, "10110"),
    (0, 6, "10111"),
    (3, 1, "110000"),
    (4, 1, "110001"),
    (0, 7, "110010"),
    (0, 8, "110011"),
    (5, 1, "1101000"),
    (6, 1, "1101001"),
    (2, 2, "1101010"),
    (1, 3, "1101011"),
    (1, 4, "1101100"),
    (0, 9, "1101101"),
    (0, 10, "1101110"),
    (0, 11, "1101111"),
    (7, 1, "11100000"),
    (8, 1, "11100001"),
    (9, 1, "11100010"),
    (10, 1, "11100011"),
    (3, 2, "11100100"),
    (4, 2, "11100101"),
    (2, 3, "11100110"),
    (1, 5, "11100111"),
    (1, 6, "11101000"),
    (1, 7, "11101001"),
    (0, 12, "11101010"),
    (0, 13, "11101011"),
    (0, 14, "11101100"),
    (0, 15, "11101101"),
    (0, 16, "11101110"),
    (0, 17, "11101111"),
    (11, 1, "111100000"),
    (12, 1, "111100001"),
    (13, 1, "111100010"),
    (14, 1, "111100011"),
    (5, 2, "111100100"),
    (6, 2, "111100101"),
    (3, 3, "111100110"),
    (4, 3, "111100111"),
    (2, 4, "111101000"),
    (2, 5, "111101001"),
    (1, 8, "111101010"),
    (0, 18, "111101011"),
    (0, 19, "111101100"),
    (0, 20, "111101101"),
    (0, 21, "111101110"),
    (0, 22, "111101111"),
    (5, 3, "1111100000"),
    (3, 4, "1111100001"),
    (3, 5, "1111100010"),
    (2, 6, "1111100011"),
    (1, 9, "1111100100"),
    (1, 10, "1111100101"),
    (1, 11, "1111100110"),
    (6, 3, "11111010000"),
    (4, 4, "11111010001"),
    (3, 6, "11111010010"),
    (1, 12, "11111010011"),
    (1, 13, "11111010100"),
    (1, 14, "11111010101"),
    (7, 2, "111110110000"),
    (8, 2, "111110110001"),
    (9, 2, "111110110010"),
    (10, 2, "111110110011"),
    (7, 3, "111110110100"),
    (8, 3, "111110110101"),
    (4, 5, "111110110110"),
    (3, 7, "111110110111"),
    (2, 7, "111110111000"),
    (2, 8, "111110111001"),
    (2, 9, "111110111010"),
    (2, 10, "111110111011"),
    (2, 11, "111110111100"),
    (1, 15, "111110111101"),
    (1, 16, "111110111110"),
    (1, 17, "111110111111"),
];

const ZERO_RUNS: [(u8, &str); 6] = [
    (0, "11111001110"),
    (1, "11111001111"),
    (2, "111110101100"),
    (3, "111110101101"),
    (4, "111110101110"),
    (5, "111110101111"),
];

pub const PEEK: u32 = 16;

fn bits(code: &str) -> (u32, u32) {
    code.bytes().fold((0, 0), |(value, length), bit| {
        ((value << 1) | u32::from(bit == b'1'), length + 1)
    })
}

fn place(table: &mut [Entry], value: u32, length: u32, symbol: Symbol) {
    let spare = PEEK - length;
    let start = (value << spare) as usize;
    for slot in &mut table[start..start + (1 << spare)] {
        assert_eq!(slot.length, 0, "the DV code table is not prefix-free");
        *slot = Entry {
            length: length as u8,
            symbol,
        };
    }
}

pub fn build() -> Vec<Entry> {
    let mut table = vec![
        Entry {
            length: 0,
            symbol: Symbol::Invalid,
        };
        1 << PEEK
    ];
    let (end, end_length) = bits("0110");
    place(&mut table, end, end_length, Symbol::End);
    for (run, amplitude, code) in SIGNED.iter() {
        let (value, length) = bits(code);
        for sign in 0..2 {
            let amplitude = if sign == 0 {
                i16::from(*amplitude)
            } else {
                -i16::from(*amplitude)
            };
            place(
                &mut table,
                (value << 1) | sign,
                length + 1,
                Symbol::Run {
                    skip: *run,
                    amplitude,
                },
            );
        }
    }
    for (run, code) in ZERO_RUNS {
        let (value, length) = bits(code);
        place(
            &mut table,
            value,
            length,
            Symbol::Run {
                skip: run + 1,
                amplitude: 0,
            },
        );
    }
    for run in 6..=61u32 {
        place(
            &mut table,
            (0b111_1110 << 6) | run,
            13,
            Symbol::Run {
                skip: run as u8 + 1,
                amplitude: 0,
            },
        );
    }
    for amplitude in 23..=255u32 {
        for sign in 0..2 {
            let value = i16::try_from(amplitude).unwrap_or(i16::MAX);
            place(
                &mut table,
                (0b111_1111 << 9) | (amplitude << 1) | sign,
                16,
                Symbol::Run {
                    skip: 0,
                    amplitude: if sign == 0 { value } else { -value },
                },
            );
        }
    }
    table
}

pub static TABLE: LazyLock<Vec<Entry>> = LazyLock::new(build);

#[cfg(test)]
mod tests {
    use super::{PEEK, SIGNED, Symbol, TABLE, ZERO_RUNS, bits, build};

    fn lookup(value: u32, length: u32) -> (u8, Symbol) {
        let entry = TABLE[(value << (PEEK - length)) as usize];
        (entry.length, entry.symbol)
    }

    #[test]
    fn the_code_table_is_prefix_free_and_every_code_decodes_to_itself() {
        let table = build();
        assert_eq!(table.len(), 1 << PEEK);
        for (run, amplitude, code) in SIGNED.iter() {
            let (value, length) = bits(code);
            assert_eq!(
                lookup((value << 1) | 1, length + 1),
                (
                    (length + 1) as u8,
                    Symbol::Run {
                        skip: *run,
                        amplitude: -i16::from(*amplitude)
                    }
                ),
                "{code}"
            );
        }
        for (run, code) in ZERO_RUNS {
            let (value, length) = bits(code);
            assert_eq!(
                lookup(value, length),
                (
                    length as u8,
                    Symbol::Run {
                        skip: run + 1,
                        amplitude: 0
                    }
                )
            );
        }
        assert_eq!(lookup(0b0110, 4), (4, Symbol::End));
        assert_eq!(
            lookup(0b111_1110_111101, 13),
            (
                13,
                Symbol::Run {
                    skip: 62,
                    amplitude: 0
                }
            )
        );
        assert_eq!(
            lookup(0b111_1111_0001_0111_0, 16),
            (
                16,
                Symbol::Run {
                    skip: 0,
                    amplitude: 23
                }
            )
        );
    }

    #[test]
    fn code_lengths_match_the_length_table() {
        let lengths: [(u8, &[u8]); 15] = [
            (
                0,
                &[
                    11, 2, 3, 4, 4, 5, 5, 6, 6, 7, 7, 7, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9,
                ],
            ),
            (
                1,
                &[
                    11, 4, 5, 7, 7, 8, 8, 8, 9, 10, 10, 10, 11, 11, 11, 12, 12, 12,
                ],
            ),
            (2, &[12, 5, 7, 8, 9, 9, 10, 12, 12, 12, 12, 12]),
            (3, &[12, 6, 8, 9, 10, 10, 11, 12]),
            (4, &[12, 6, 8, 9, 11, 12]),
            (5, &[12, 7, 9, 10]),
            (6, &[13, 7, 9, 11]),
            (7, &[13, 8, 12, 12]),
            (8, &[13, 8, 12, 12]),
            (9, &[13, 8, 12]),
            (10, &[13, 8, 12]),
            (11, &[13, 9]),
            (12, &[13, 9]),
            (13, &[13, 9]),
            (14, &[13, 9]),
        ];
        for (run, row) in lengths {
            for (amplitude, expected) in row.iter().enumerate() {
                let found = if amplitude == 0 {
                    ZERO_RUNS
                        .iter()
                        .find(|entry| entry.0 == run)
                        .map_or(13, |entry| bits(entry.1).1)
                } else {
                    SIGNED
                        .iter()
                        .find(|entry| entry.0 == run && usize::from(entry.1) == amplitude)
                        .map(|entry| bits(entry.2).1)
                        .unwrap_or_default()
                };
                assert_eq!(
                    found,
                    u32::from(*expected),
                    "run {run} amplitude {amplitude}"
                );
            }
        }
    }
}
