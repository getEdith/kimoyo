use Field::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Lspv,
    Plag,
    Pfrac,
    Pgain,
    Cbindex,
    Cbgain,
    Cbsign,
    Lsp,
    Cbseed,
    Reserved,
}

pub type Run = (Field, u8, u8, u8);

pub const FULL: &[Run] = &[
    (Lspv, 2, 2, 0), (Lspv, 1, 6, 0), (Lspv, 0, 5, 0), (Lspv, 4, 5, 0), (Lspv, 3, 5, 0),
    (Lspv, 2, 6, 3), (Cbsign, 0, 0, 0), (Cbgain, 0, 3, 0), (Pfrac, 0, 0, 0), (Plag, 0, 6, 0),
    (Pgain, 0, 2, 0),
    (Cbindex, 1, 3, 0), (Cbsign, 1, 0, 0), (Cbgain, 1, 3, 0), (Cbindex, 0, 6, 0), (Cbgain, 3, 0, 0),
    (Cbindex, 2, 6, 0),
    (Cbsign, 2, 0, 0), (Cbgain, 2, 3, 0), (Cbindex, 1, 6, 4), (Plag, 1, 2, 0), (Pgain, 1, 2, 0),
    (Cbindex, 3, 6, 0), (Cbsign, 3, 0, 0), (Cbgain, 3, 2, 1),
    (Cbindex, 4, 5, 0), (Cbsign, 4, 0, 0), (Cbgain, 4, 3, 0), (Pfrac, 1, 0, 0), (Plag, 1, 6, 3),
    (Cbgain, 6, 2, 0), (Cbindex, 5, 6, 5),
    (Cbindex, 5, 4, 0), (Cbsign, 5, 0, 0), (Cbgain, 5, 3, 0), (Cbindex, 4, 6, 6), (Cbindex, 7, 2, 0),
    (Cbsign, 7, 0, 0), (Cbgain, 7, 2, 0), (Cbindex, 6, 6, 4),
    (Cbindex, 6, 3, 0), (Cbsign, 6, 0, 0), (Cbgain, 6, 3, 3), (Cbgain, 8, 0, 0), (Pfrac, 2, 0, 0),
    (Plag, 2, 6, 0), (Pgain, 2, 2, 0), (Cbindex, 7, 6, 4),
    (Cbindex, 7, 3, 3), (Cbsign, 9, 0, 0), (Cbgain, 9, 3, 0), (Cbindex, 8, 6, 0), (Cbsign, 8, 0, 0),
    (Cbgain, 8, 3, 1), (Cbindex, 10, 3, 0),
    (Cbsign, 10, 0, 0), (Cbgain, 10, 3, 0), (Cbindex, 9, 6, 0), (Pgain, 3, 1, 0), (Cbindex, 11, 6, 0),
    (Cbsign, 11, 0, 0),
    (Cbgain, 11, 2, 0), (Cbindex, 10, 6, 4), (Cbindex, 12, 1, 0), (Cbsign, 12, 0, 0),
    (Cbgain, 12, 3, 0), (Pfrac, 3, 0, 0), (Plag, 3, 6, 0), (Pgain, 3, 2, 2),
    (Cbindex, 13, 5, 0), (Cbsign, 13, 0, 0), (Cbgain, 13, 3, 0), (Cbindex, 12, 6, 2),
    (Cbgain, 15, 2, 0), (Cbindex, 14, 6, 4),
    (Cbindex, 14, 3, 0), (Cbsign, 14, 0, 0), (Cbgain, 14, 3, 0), (Cbindex, 13, 6, 6),
    (Reserved, 0, 1, 0), (Cbindex, 15, 6, 0), (Cbsign, 15, 0, 0),
];

pub const HALF: &[Run] = &[
    (Lspv, 2, 2, 0), (Lspv, 1, 6, 0), (Lspv, 0, 5, 0), (Lspv, 4, 5, 0), (Lspv, 3, 5, 0),
    (Lspv, 2, 6, 3),
    (Cbsign, 0, 0, 0), (Cbgain, 0, 3, 0), (Pfrac, 0, 0, 0), (Plag, 0, 6, 0), (Pgain, 0, 2, 0),
    (Plag, 1, 5, 0), (Pgain, 1, 2, 0), (Cbindex, 0, 6, 0),
    (Pgain, 2, 1, 0), (Cbindex, 1, 6, 0), (Cbsign, 1, 0, 0), (Cbgain, 1, 3, 0), (Pfrac, 1, 0, 0),
    (Plag, 1, 6, 6), (Cbindex, 2, 1, 0), (Cbsign, 2, 0, 0), (Cbgain, 2, 3, 0), (Pfrac, 2, 0, 0),
    (Plag, 2, 6, 0), (Pgain, 2, 2, 2),
    (Pfrac, 3, 0, 0), (Plag, 3, 6, 0), (Pgain, 3, 2, 0), (Cbindex, 2, 6, 2), (Cbindex, 3, 6, 0),
    (Cbsign, 3, 0, 0), (Cbgain, 3, 3, 0),
];

pub const QUARTER: &[Run] = &[
    (Lspv, 2, 2, 0), (Lspv, 1, 6, 0), (Lspv, 0, 5, 0), (Lspv, 4, 5, 0), (Lspv, 3, 5, 0),
    (Lspv, 2, 6, 3), (Cbgain, 3, 3, 0), (Cbgain, 2, 3, 0), (Cbgain, 1, 3, 0), (Cbgain, 0, 3, 0),
    (Reserved, 0, 1, 0), (Cbgain, 4, 3, 0),
];

pub const EIGHTH: &[Run] = &[
    (Cbseed, 0, 3, 3), (Lsp, 0, 0, 0), (Lsp, 1, 0, 0), (Lsp, 2, 0, 0), (Cbseed, 0, 2, 2),
    (Lsp, 3, 0, 0), (Lsp, 4, 0, 0), (Lsp, 5, 0, 0), (Cbseed, 0, 1, 1), (Lsp, 6, 0, 0),
    (Lsp, 7, 0, 0), (Lsp, 8, 0, 0), (Cbseed, 0, 0, 0), (Lsp, 9, 0, 0), (Cbgain, 0, 1, 0),
    (Reserved, 0, 3, 0),
];
