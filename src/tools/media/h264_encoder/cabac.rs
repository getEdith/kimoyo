#[allow(unused_imports)]
use std::vec::Vec;

use rusty_h264_common::cabac_tables::{CTX_INIT, RANGE_LPS, STATE_TRANS};

fn init_ctx(qp: i32, init_idc: u32, is_i: bool) -> [u8; 460] {
    let model = if is_i {
        0
    } else {
        ((init_idc + 1) as usize).min(3)
    };
    let q = qp.clamp(0, 51);
    let mut ctx = [0u8; 460];
    for (i, slot) in ctx.iter_mut().enumerate() {
        let (m, n) = CTX_INIT[i][model];
        let pre = (((m as i32 * q) >> 4) + n as i32).clamp(1, 126);
        *slot = if pre <= 63 {
            ((63 - pre) as u8) << 1
        } else {
            (((pre - 64) as u8) << 1) | 1
        };
    }
    ctx
}

const LPS_SHIFT: [u8; 32] = [
    6, 5, 4, 4, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
];

static CTX_LPS: [[[u8; 2]; 4]; 256] = {
    let mut t = [[[0u8; 2]; 4]; 256];
    let mut s = 0;
    while s < 128 {
        let mut q = 0;
        while q < 4 {
            let lps = RANGE_LPS[s >> 1][q];
            t[s][q] = [lps, LPS_SHIFT[(lps >> 3) as usize]];
            q += 1;
        }
        s += 1;
    }
    t
};

static CTX_NEXT: [[u8; 2]; 256] = {
    let mut t = [[0u8; 2]; 256];
    let mut s = 0;
    while s < 128 {
        let st = s >> 1;
        let mps = (s & 1) as u8;
        t[s][0] = (STATE_TRANS[st][1] << 1) | mps;
        let nm = if st == 0 { 1 - mps } else { mps };
        t[s][1] = (STATE_TRANS[st][0] << 1) | nm;
        s += 1;
    }
    t
};

pub struct CabacEncoder {
    low: u64,

    range: u32,

    queue: i32,

    trigger: i32,

    lead: bool,

    out: Vec<u8>,

    ctx: [u8; 460],

    pub bins: u64,
}

impl CabacEncoder {
    pub fn new(qp: i32, init_idc: u32, is_i: bool) -> Self {
        Self::new_with_out(qp, init_idc, is_i, Vec::with_capacity(4096))
    }

    pub fn new_with_out(qp: i32, init_idc: u32, is_i: bool, mut out: Vec<u8>) -> Self {
        out.clear();
        CabacEncoder {
            low: 0,
            range: 510,
            queue: -33,
            trigger: i32::MIN,
            lead: true,
            out,
            ctx: init_ctx(qp, init_idc, is_i),
            bins: 0,
        }
    }

    #[inline(never)]
    fn slow(&mut self) {
        if self.lead {
            if self.low < (1u64 << (self.queue + 42)) - 512 {
                self.lead = false;
                self.trigger = 0;
            }
            if self.queue < 0 {
                return;
            }
        }
        let sh = (self.queue + 10) as u32;
        let chunk = self.low >> sh;
        self.low &= (1u64 << sh) - 1;
        self.queue -= 32;
        if chunk >> 32 != 0 {
            self.carry();
        }
        self.out.extend_from_slice(&(chunk as u32).to_be_bytes());
    }

    fn carry(&mut self) {
        for b in self.out.iter_mut().rev() {
            let (v, c) = b.overflowing_add(1);
            *b = v;
            if !c {
                return;
            }
        }
    }

    pub fn encode_decision(&mut self, ctx_idx: usize, bin: u32) {
        self.bins += 1;

        let slot = &mut self.ctx[ctx_idx];
        let s = *slot as usize;

        let [lps, shift] = CTX_LPS[s][((self.range >> 6) & 3) as usize];
        let range = self.range - lps as u32;
        if bin != (s & 1) as u32 {
            *slot = CTX_NEXT[s][1];
            self.low = (self.low + range as u64) << shift;
            self.range = (lps as u32) << shift;
            self.queue += shift as i32;
            if self.queue >= self.trigger {
                self.slow();
            }
        } else {
            *slot = CTX_NEXT[s][0];
            if range < 256 {
                self.low <<= 1;
                self.range = range << 1;
                self.queue += 1;
                if self.queue >= self.trigger {
                    self.slow();
                }
            } else {
                self.range = range;
            }
        }
    }

    pub fn encode_bypass(&mut self, bin: u32) {
        self.low <<= 1;
        if bin != 0 {
            self.low += self.range as u64;
        }
        self.queue += 1;
        if self.queue >= self.trigger {
            self.slow();
        }
        self.bins += 1;
    }

    pub fn encode_bypass_bits(&mut self, val: u32, n: u32) {
        for i in (0..n).rev() {
            self.encode_bypass((val >> i) & 1);
        }
    }

    pub fn encode_terminate(&mut self, end: bool) {
        self.range -= 2;
        if !end {
            if self.range < 256 {
                self.low <<= 1;
                self.range <<= 1;
                self.queue += 1;
                if self.queue >= self.trigger {
                    self.slow();
                }
            }
        } else {
            self.low = (self.low + self.range as u64) << 7;
            self.range = 2 << 7;
            self.queue += 7;
            if self.queue >= self.trigger {
                self.slow();
            }

            let nbits = (self.queue + 35) as u32;
            let v = (self.low >> 7) | 1;
            if v >> nbits != 0 {
                self.carry();
            }
            self.lead = false;

            let mut rem = nbits;
            while rem >= 8 {
                rem -= 8;
                self.out.push((v >> rem) as u8);
            }
            self.low = v & ((1u64 << rem) - 1);
            self.queue = rem as i32 - 32;
            self.trigger = i32::MAX;
        }
        self.bins += 1;
    }

    #[inline]
    pub fn pos(&self) -> u64 {
        (self.out.len() as u64 * 8 + self.lead as u64).wrapping_add((self.queue + 32) as i64 as u64)
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        let rem = self.queue + 32;
        if rem > 0 {
            self.out.push((self.low << (8 - rem)) as u8);
        }
        self.out
    }
}
