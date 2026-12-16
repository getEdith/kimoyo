use std::sync::Arc;

use crate::tools::media::h265_decoder::cu_tree::PictureState;
use crate::tools::media::h265_decoder::dpb::DecodedPicture;
use crate::tools::media::h265_decoder::pixel::Pixel;
use crate::tools::media::h265_decoder::pps::Pps;
use crate::tools::media::h265_decoder::shared::SharedTable;
use crate::tools::media::h265_decoder::sps::Sps;

pub(crate) struct RowFilter<P: Pixel> {
    picture: Arc<DecodedPicture>,
    sps: Arc<Sps>,
    pps: Arc<Pps>,
    ctb: usize,
    h_ctbs: usize,
    deblocked_rows: usize,
    sao_rows: usize,
    sao: bool,
    snapshot: [SharedTable<P>; 3],
}

impl<P: Pixel> RowFilter<P> {
    pub(crate) fn new(
        state: &mut PictureState<P>,
        picture: Arc<DecodedPicture>,
        sps: Arc<Sps>,
        pps: Arc<Pps>,
    ) -> Self {
        let ctb = 1usize << state.log2_ctb_size;
        let h_ctbs = (state.height as usize).div_ceil(ctb);
        let sao = sps.sample_adaptive_offset_enabled_flag;
        let lens = [
            state.y_plane.len(),
            state.u_plane.len(),
            state.v_plane.len(),
        ];
        let mut snapshot = std::mem::take(&mut state.sao_snapshot);
        if sao {
            for (s, &n) in snapshot.iter_mut().zip(&lens) {
                s.resize(n, P::zero());
            }
        }
        Self {
            picture,
            sps,
            pps,
            ctb,
            h_ctbs,
            deblocked_rows: 0,
            sao_rows: 0,
            sao,
            snapshot: snapshot.map(SharedTable::from),
        }
    }

    pub(crate) fn rows_decoded(&mut self, state: &mut PictureState<P>) {
        self.advance(state, false);
    }

    fn advance(&mut self, state: &mut PictureState<P>, finishing: bool) {
        let decoded_rows = state.decoded_rows.rows();
        let target = if finishing {
            self.h_ctbs
        } else {
            decoded_rows.saturating_sub(1)
        };
        while self.deblocked_rows < target {
            self.deblock_row(state, self.deblocked_rows);
            self.deblocked_rows += 1;
        }
        while self.sao_rows < self.deblocked_rows
            && (self.sao_rows + 1 < self.deblocked_rows || self.deblocked_rows == self.h_ctbs)
        {
            self.sao_row(state, self.sao_rows);
            self.sao_rows += 1;
        }
        let final_rows = (self.sao_rows * self.ctb).min(state.height as usize);
        self.picture.progress.publish(decoded_rows, final_rows);
    }

    pub(crate) fn finish(mut self, state: &mut PictureState<P>) {
        self.advance(state, true);
        state.sao_snapshot = std::mem::take(&mut self.snapshot).map(SharedTable::into_vec);
    }

    fn rows(&self, state: &PictureState<P>, r: usize) -> (usize, usize) {
        let y0 = r * self.ctb;
        (y0, ((r + 1) * self.ctb).min(state.height as usize))
    }

    fn with_bands(
        state: &mut PictureState<P>,
        rows: [(usize, Option<usize>); 3],
        f: impl FnOnce(&PictureState<P>, [&mut [P]; 3]),
    ) {
        let strides = [state.y_stride, state.uv_stride, state.uv_stride];
        let mut planes = [
            std::mem::take(&mut state.y_plane),
            std::mem::take(&mut state.u_plane),
            std::mem::take(&mut state.v_plane),
        ];
        {
            let mut cut = planes.iter_mut().enumerate().map(|(p, plane)| {
                let len = plane.len();
                let (start, end) = rows[p];
                let a = (start * strides[p]).min(len);
                let b = end.map_or(len, |e| (e * strides[p]).clamp(a, len));
                plane.split_mut(&[a, b]).pop().expect("one slice")
            });
            let (y, u, v) = (
                cut.next().unwrap(),
                cut.next().unwrap(),
                cut.next().unwrap(),
            );
            f(state, [y, u, v]);
        }
        let [y, u, v] = planes;
        state.y_plane = y;
        state.u_plane = u;
        state.v_plane = v;
    }

    fn deblock_row(&self, state: &mut PictureState<P>, r: usize) {
        let (y0, y1) = self.rows(state, r);
        let last = r + 1 == self.h_ctbs;
        let sh = state.chroma_shift_h as usize;
        let (sps, pps) = (&*self.sps, &*self.pps);
        let end = |luma_row: usize, margin: usize| (!last).then(|| luma_row - margin);
        let end_c = |luma_row: usize, margin: usize| (!last).then(|| (luma_row >> sh) - margin);
        Self::with_bands(
            state,
            [
                (y0, end(y1, 0)),
                (y0 >> sh, end_c(y1, 0)),
                (y0 >> sh, end_c(y1, 0)),
            ],
            |st, [y, u, v]| {
                crate::tools::media::h265_decoder::deblock::luma_vertical_edges(
                    st,
                    sps,
                    y,
                    y0,
                    y0..y1,
                );
                crate::tools::media::h265_decoder::deblock::chroma_edges::<P, true>(
                    st,
                    sps,
                    pps,
                    [u, v],
                    y0 >> sh,
                    y0..y1,
                );
            },
        );
        let (hy, hc) = if r == 0 {
            (0, 0)
        } else {
            (y0 - 4, (y0 >> sh) - 4)
        };
        Self::with_bands(
            state,
            [(hy, end(y1, 4)), (hc, end_c(y1, 4)), (hc, end_c(y1, 4))],
            |st, [y, u, v]| {
                crate::tools::media::h265_decoder::deblock::luma_horizontal_edges(
                    st,
                    sps,
                    y,
                    hy,
                    y0..y1,
                );
                crate::tools::media::h265_decoder::deblock::chroma_edges::<P, false>(
                    st,
                    sps,
                    pps,
                    [u, v],
                    hc,
                    y0..y1,
                );
            },
        );
    }

    fn sao_row(&mut self, state: &mut PictureState<P>, r: usize) {
        if !self.sao {
            return;
        }
        let (y0, y1) = self.rows(state, r);
        let last = r + 1 == self.h_ctbs;
        let sh = state.chroma_shift_h as usize;
        let strides = [state.y_stride, state.uv_stride, state.uv_stride];
        for (p, snap) in self.snapshot.iter_mut().enumerate() {
            let (r0, r1) = if p == 0 {
                (y0, y1 + 1)
            } else {
                (y0 >> sh, (y1 >> sh) + 1)
            };
            let len = snap.len();
            let (a, b) = ((r0 * strides[p]).min(len), (r1 * strides[p]).min(len));
            let plane = match p {
                0 => &state.y_plane,
                1 => &state.u_plane,
                _ => &state.v_plane,
            };
            snap[a..b].copy_from_slice(&plane[a..b]);
        }
        let src = [
            &self.snapshot[0][..],
            &self.snapshot[1][..],
            &self.snapshot[2][..],
        ];
        let sps = &*self.sps;
        let end = (!last).then_some(y1);
        let end_c = (!last).then_some(y1 >> sh);
        Self::with_bands(
            state,
            [(y0, end), (y0 >> sh, end_c), (y0 >> sh, end_c)],
            |st, [y, u, v]| {
                crate::tools::media::h265_decoder::sao::sao_ctb_rows(
                    st,
                    sps,
                    src,
                    [(y, y0), (u, y0 >> sh), (v, y0 >> sh)],
                    r..r + 1,
                );
            },
        );
        let block_rows = state.tab_no_filter.len() / state.min_pu_width.max(1);
        let b1 = if last { block_rows } else { y1 >> 2 };
        crate::tools::media::h265_decoder::sao::restore_no_filter(
            state,
            src,
            (y0 >> 2)..b1.min(block_rows),
        );
    }
}

#[derive(Debug, Default)]
pub(crate) struct DecodedRows {
    w_ctbs: usize,
    decoded: Vec<bool>,
    row_done: Vec<usize>,
    rows: usize,
}

impl DecodedRows {
    pub(crate) fn new(w_ctbs: usize, h_ctbs: usize) -> Self {
        Self {
            w_ctbs,
            decoded: vec![false; w_ctbs * h_ctbs],
            row_done: vec![0; h_ctbs],
            rows: 0,
        }
    }

    pub(crate) fn rows(&self) -> usize {
        self.rows
    }

    pub(crate) fn frozen(&self, rs: usize) -> bool {
        self.w_ctbs > 0 && rs / self.w_ctbs < self.rows
    }

    pub(crate) fn first_frozen(&self, start: usize) -> Option<usize> {
        let len = self.decoded.len();
        if self.w_ctbs == 0 || self.decoded[..start.min(len)].iter().any(|&d| !d) {
            return None;
        }
        let mut row = start / self.w_ctbs;
        while row * self.w_ctbs < len {
            let (row_start, row_end) = (row * self.w_ctbs, (row + 1) * self.w_ctbs);
            let tail = (row_start..row_end)
                .rev()
                .find(|&rs| !self.decoded[rs])
                .map_or(row_start, |rs| rs + 1);
            let first = tail.max(start);
            if first < row_end {
                return Some(first);
            }
            row += 1;
        }
        None
    }

    pub(crate) fn mark(&mut self, rs: usize) -> bool {
        if rs >= self.decoded.len() || self.decoded[rs] {
            return false;
        }
        self.decoded[rs] = true;
        self.row_done[rs / self.w_ctbs] += 1;
        let before = self.rows;
        while self.rows < self.row_done.len() && self.row_done[self.rows] == self.w_ctbs {
            self.rows += 1;
        }
        self.rows > before
    }
}
