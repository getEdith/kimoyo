use std::sync::{Arc, Mutex};

use crate::tools::media::h265_decoder::cabac::{CabacContexts, CabacReader};
use crate::tools::media::h265_decoder::cu_tree::{
    PictureState, SliceParams, decode_coding_quadtree,
};
use crate::tools::media::h265_decoder::error::DecodeError;
use crate::tools::media::h265_decoder::pixel::Pixel;
use crate::tools::media::h265_decoder::pps::Pps;
use crate::tools::media::h265_decoder::shared::RowProgress;
use crate::tools::media::h265_decoder::slice::SliceHeader;
use crate::tools::media::h265_decoder::sps::Sps;

pub(crate) struct SliceContext<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub sh: &'a SliceHeader,
    pub slice_params: &'a SliceParams,
    pub recorded_slice_addr: i32,
}

pub(crate) fn decode_ctb<P: Pixel>(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    state: &mut PictureState<P>,
    ctx: &SliceContext,
    ctb_addr_rs: u32,
    ctb_addr_ts: u32,
) -> Result<bool, DecodeError> {
    let (sps, sh) = (ctx.sps, ctx.sh);
    let w = sps.pic_width_in_ctbs_y();
    let ctb_size = 1u32 << sps.ctb_log2_size_y;
    let (col, row) = (ctb_addr_rs % w, ctb_addr_rs / w);
    let rs = ctb_addr_rs as usize;
    state.tab_slice_addr_rs[rs] = ctx.recorded_slice_addr;
    state.tab_ctb_ts[rs] = ctb_addr_ts;
    state.tab_deblock_offsets[rs] = (
        (sh.slice_beta_offset_div2 * 2) as i8,
        (sh.slice_tc_offset_div2 * 2) as i8,
    );
    state.filter_slice_edges[rs] = sh.slice_loop_filter_across_slices_enabled_flag;
    crate::tools::media::h265_decoder::sao::decode_sao_param(
        cabac,
        contexts,
        state,
        sps,
        ctx.pps,
        sh,
        col as usize,
        row as usize,
    );
    let result = decode_coding_quadtree(
        cabac,
        contexts,
        state,
        sps,
        ctx.pps,
        sh.slice_qp_y,
        ctx.slice_params,
        col * ctb_size,
        row * ctb_size,
        sps.ctb_log2_size_y,
        0,
    );
    if result.is_err() {
        state.tab_slice_addr_rs[rs] = -1;
    }
    result
}

pub(crate) struct Substreams<'a> {
    pub rbsp: &'a [u8],
    pub data_start: usize,
    pub nal_data_start: u32,
    pub epb_positions: &'a [u32],
    pub entry_point_offsets: &'a [u32],
}

impl Substreams<'_> {
    pub fn count(&self) -> usize {
        self.entry_point_offsets.len() + 1
    }

    pub fn start(&self, i: usize) -> Result<usize, DecodeError> {
        if i == 0 {
            return Ok(self.data_start);
        }
        let nal_offset = *self
            .entry_point_offsets
            .get(i - 1)
            .ok_or(DecodeError::InvalidSyntax(
                "slice missing entry_point_offset for substream",
            ))?;
        let nal_target = self.nal_data_start.saturating_add(nal_offset);
        let epbs = self
            .epb_positions
            .iter()
            .filter(|&&p| p >= self.nal_data_start && p < nal_target)
            .count() as u32;
        Ok(self.data_start + (nal_offset - epbs) as usize)
    }
}

pub(crate) type SliceResult = Result<(u32, Option<CabacContexts>, CabacContexts), DecodeError>;

enum RowEnd {
    Complete,
    Ended { col: usize },
    Failed(DecodeError),
}

struct RowOutcome {
    end: RowEnd,
    started: std::ops::Range<usize>,
    decoded_end: usize,
    contexts: CabacContexts,
    worker: usize,
}

pub(crate) fn applies(sps: &Sps, pps: &Pps, sh: &SliceHeader, substreams: usize) -> bool {
    pps.entropy_coding_sync_enabled_flag
        && !pps.tiles_enabled_flag
        && !sh.cu_chroma_qp_offset_enabled_flag
        && sps.pic_width_in_ctbs_y() >= 2
        && substreams >= 2
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_rows<P: Pixel>(
    state: &mut PictureState<P>,
    ctx: &SliceContext,
    substreams: &Substreams,
    start_rs: u32,
    contexts: CabacContexts,
    seed: Option<CabacContexts>,
    threads: usize,
) -> SliceResult {
    let (sps, sh) = (ctx.sps, ctx.sh);
    let w = sps.pic_width_in_ctbs_y() as usize;
    let h = sps.pic_height_in_ctbs_y() as usize;
    let (r0, c0) = (start_rs as usize / w, start_rs as usize % w);
    let rows = r0..(r0 + substreams.count()).min(h);
    let n_workers = threads.clamp(1, rows.len());

    let progress = Arc::new(RowProgress::new((0..h).map(|r| {
        if r < r0 {
            w
        } else if r == r0 {
            c0
        } else {
            0
        }
    })));
    let saved: Vec<Mutex<Option<CabacContexts>>> = (0..h)
        .map(|r| Mutex::new(if r == r0 { seed } else { None }))
        .collect();
    let saved_above = |r: usize| -> Option<CabacContexts> {
        if r == r0 {
            seed
        } else {
            *saved[r - 1].lock().unwrap()
        }
    };

    let frozen_from = state
        .decoded_rows
        .first_frozen(start_rs as usize)
        .unwrap_or(usize::MAX);
    let workers: Vec<PictureState<P>> = (0..n_workers)
        .map(|_| unsafe { state.worker_view() })
        .collect();

    let outcomes: Vec<Mutex<Option<RowOutcome>>> = (0..h).map(|_| Mutex::new(None)).collect();

    let decode_row = |ws: &mut PictureState<P>, r: usize, worker: usize| -> RowOutcome {
        struct FailOnPanic<'a>(&'a RowProgress, usize);
        impl Drop for FailOnPanic<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    self.0.fail(self.1);
                }
            }
        }
        let _guard = FailOnPanic(&progress, r);
        #[cfg(test)]
        let check = {
            let c = Arc::new(crate::tools::media::h265_decoder::shared::AccessCheck::new(
                Arc::clone(&progress),
            ));
            ws.attach_checks(&c);
            c
        };
        let first = r == r0;
        let col0 = if first { c0 } else { 0 };
        let mut outcome = RowOutcome {
            end: RowEnd::Complete,
            started: col0..col0,
            decoded_end: col0,
            contexts,
            worker,
        };
        let fail = |outcome: &mut RowOutcome, e: DecodeError| {
            outcome.end = RowEnd::Failed(e);
        };
        let opened = substreams.start(r - r0).and_then(|o| {
            let mut c = CabacReader::new(substreams.rbsp, substreams.data_start)?;
            if !first {
                c.reinit_at(o)?;
            }
            Ok(c)
        });
        let mut cabac = match opened {
            Ok(c) => c,
            Err(e) => {
                fail(&mut outcome, e);
                return outcome;
            }
        };
        let mut ctxs = if first {
            contexts
        } else {
            if !progress.wait(r - 1, 2) {
                outcome.end = RowEnd::Failed(DecodeError::InvalidSyntax("discarded"));
                return outcome;
            }
            let tr = (r - 1) * w + 1;
            if ws.tab_slice_addr_rs[tr] == ctx.recorded_slice_addr {
                match saved_above(r) {
                    Some(s) => s,
                    None => {
                        fail(
                            &mut outcome,
                            DecodeError::InvalidSyntax(
                                "WPP row start without a saved context state",
                            ),
                        );
                        return outcome;
                    }
                }
            } else {
                CabacContexts::init(sh.slice_qp_y, sh.slice_type, sh.cabac_init_flag)
            }
        };
        if !first {
            ws.first_qp_group = true;
        }
        for c in col0..w {
            if r > r0 && !progress.wait(r - 1, (c + 2).min(w)) {
                outcome.end = RowEnd::Failed(DecodeError::InvalidSyntax("discarded"));
                break;
            }
            if r * w + c >= frozen_from {
                fail(
                    &mut outcome,
                    DecodeError::InvalidSyntax("slice segment overlaps CTB rows already decoded"),
                );
                break;
            }
            outcome.started.end = c + 1;
            #[cfg(test)]
            check.set_current(Some((r, c)));
            let rs = (r * w + c) as u32;
            let result = decode_ctb(&mut cabac, &mut ctxs, ws, ctx, rs, rs);
            #[cfg(test)]
            check.set_current(None);
            let more = match result {
                Ok(m) => {
                    outcome.decoded_end = c + 1;
                    m
                }
                Err(e) => {
                    fail(&mut outcome, e);
                    break;
                }
            };
            if c == 1 {
                *saved[r].lock().unwrap() = Some(ctxs);
            }
            progress.publish(r, c + 1);
            if !more {
                outcome.end = RowEnd::Ended { col: c };
                break;
            }
        }
        outcome.contexts = ctxs;
        if !matches!(outcome.end, RowEnd::Complete) {
            progress.fail(r);
        }
        outcome
    };

    let mut workers = std::thread::scope(|s| {
        let handles: Vec<_> = workers
            .into_iter()
            .enumerate()
            .map(|(k, mut ws)| {
                let (rows, decode_row, outcomes, progress) =
                    (rows.clone(), &decode_row, &outcomes, &progress);
                s.spawn(move || {
                    for r in rows.skip(k).step_by(n_workers) {
                        if progress.failed_above(r) {
                            break;
                        }
                        let o = decode_row(&mut ws, r, k);
                        *outcomes[r].lock().unwrap() = Some(o);
                    }
                    ws
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("wavefront worker panicked"))
            .collect::<Vec<_>>()
    });

    let mut result = None;
    let mut stop = rows.end - 1;
    let mut decoded: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    for r in rows.clone() {
        let o = outcomes[r]
            .lock()
            .unwrap()
            .take()
            .expect("every row up to the stop is decoded");
        decoded.push((r, o.started.start..o.decoded_end));
        let last_row = r + 1 == rows.end;
        let end = match o.end {
            RowEnd::Complete if !last_row => continue,
            RowEnd::Complete => Err(DecodeError::InvalidSyntax(if r + 1 == h {
                "slice did not end on terminate bin"
            } else {
                "slice missing entry_point_offset for substream"
            })),
            RowEnd::Ended { col } => {
                let saved_state = (r0..=r)
                    .rev()
                    .find_map(|q| *saved[q].lock().unwrap())
                    .or(seed);
                Ok(((r * w + col + 1) as u32, saved_state, o.contexts))
            }
            RowEnd::Failed(e) => Err(e),
        };
        result = Some((end, o.worker));
        stop = r;
        break;
    }
    let (result, last_worker) = result.expect("the last row always stops");

    for ws in &mut workers {
        ws.release_views();
    }
    state.take_worker_state(&workers[last_worker], &workers);
    drop(workers);
    let mut rows_completed = false;
    for (r, cols) in decoded {
        for c in cols {
            rows_completed |= state.decoded_rows.mark(r * w + c);
        }
    }
    if rows_completed && let Some(mut filter) = state.row_filter.take() {
        filter.rows_decoded(state);
        state.row_filter = Some(filter);
    }

    for (r, outcome) in outcomes.iter().enumerate().take(rows.end).skip(stop + 1) {
        if let Some(o) = outcome.lock().unwrap().take() {
            state.reset_ctbs(r, o.started);
        } else {
            let done = progress.done(r);
            if done > 0 {
                state.reset_ctbs(r, 0..done);
            }
        }
    }
    result
}
