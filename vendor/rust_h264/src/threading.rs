use std::collections::{BTreeMap, HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::bitstream::BitstreamReader;
use crate::decoder::{
    apply_reference_marking, decoded_numbering, finish_output, has_mmco5, is_redundant_slice,
    prepare_slice, run_slice, store_parameter_set, Frame, PictureState, RowSync, SlicePlan,
};
use crate::dpb::{DecodedPicture, Dpb, PictureMeta, PictureStructure, PictureWriter};
use crate::error::DecodeError;
use crate::nal::{NalUnit, NalUnitType};
use crate::pps::Pps;
use crate::slice::SliceType;
use crate::sps::Sps;

type WorkerResult = Result<PictureState, DecodeError>;

struct OpenPicture {
    seq: u64,
    slices: Vec<SlicePlan>,
}

pub struct ThreadedDecoder {
    threads: usize,
    sps_table: BTreeMap<u32, Arc<Sps>>,
    pps_table: BTreeMap<u32, Arc<Pps>>,
    dpb: Dpb,
    open: Option<OpenPicture>,
    next_seq: u64,
    commit_next: u64,
    gops: HashMap<u64, u32>,
    results: BTreeMap<u64, WorkerResult>,
    done_tx: Sender<(u64, WorkerResult)>,
    done_rx: Receiver<(u64, WorkerResult)>,
    inflight: VecDeque<JoinHandle<()>>,
    pending_field: Option<Frame>,
    last_commit_output: bool,
    first_error: Option<DecodeError>,
    buffer: Vec<(u32, Frame)>,
    gop_id: u32,
    max_depth: usize,
}

impl ThreadedDecoder {
    pub fn new(threads: usize) -> Self {
        Self::with_max_depth(threads, 16)
    }

    pub fn with_max_depth(threads: usize, max_depth: usize) -> Self {
        let (done_tx, done_rx) = channel();
        Self {
            threads: threads.max(1),
            sps_table: BTreeMap::new(),
            pps_table: BTreeMap::new(),
            dpb: Dpb::new(0),
            open: None,
            next_seq: 0,
            commit_next: 0,
            gops: HashMap::new(),
            results: BTreeMap::new(),
            done_tx,
            done_rx,
            inflight: VecDeque::new(),
            pending_field: None,
            last_commit_output: false,
            first_error: None,
            buffer: Vec::new(),
            gop_id: 0,
            max_depth: max_depth.max(1),
        }
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    pub fn frame_rate(&self) -> Option<(u32, u32)> {
        self.sps_table.values().find_map(|s| s.frame_rate())
    }

    pub fn frame_rate_f64(&self) -> Option<f64> {
        let (n, d) = self.frame_rate()?;
        Some(n as f64 / d as f64)
    }

    pub fn decode_nal(&mut self, nal: &NalUnit) -> Result<Vec<Frame>, DecodeError> {
        let mut out = Vec::new();
        match nal.nal_unit_type {
            NalUnitType::Sps | NalUnitType::Pps => {
                store_parameter_set(&mut self.sps_table, &mut self.pps_table, &mut self.dpb, nal)?;
            }
            NalUnitType::SliceIdr | NalUnitType::Slice => {
                if is_redundant_slice(&self.sps_table, &self.pps_table, nal) {
                    return Ok(out);
                }
                let mut peek = BitstreamReader::new(&nal.rbsp);
                let first_mb = peek.read_ue().unwrap_or(0);
                let is_new_picture = first_mb == 0;

                if is_new_picture {
                    self.close_open_picture();
                    self.pump(&mut out);
                    while self.inflight.len() >= self.threads {
                        self.wait_one_completion();
                        self.pump(&mut out);
                    }
                }

                match prepare_slice(&self.sps_table, &self.pps_table, &mut self.dpb, nal) {
                    Ok(plan) => {
                        if self.open.is_none() {
                            let seq = self.next_seq;
                            self.next_seq += 1;
                            self.open = Some(OpenPicture {
                                seq,
                                slices: Vec::new(),
                            });
                        }
                        self.open.as_mut().unwrap().slices.push(plan);
                    }
                    Err(_) if self.open.is_some() => {}
                    Err(e) => return Err(e),
                }

                if nal.nal_unit_type == NalUnitType::SliceIdr {
                    self.gop_id += 1;
                }
            }
            _ => {}
        }
        self.pump(&mut out);
        if let Some(e) = self.first_error.take() {
            return Err(e);
        }
        Ok(out)
    }

    pub fn flush(&mut self) -> Vec<Frame> {
        let closed = self.close_open_picture();
        let mut out = Vec::new();
        while let Some(handle) = self.inflight.pop_front() {
            let _ = handle.join();
            self.pump(&mut out);
        }
        self.pump(&mut out);
        self.first_error = None;
        if !closed || !self.last_commit_output {
            if let Some(field) = self.pending_field.take() {
                self.buffer.push((self.gop_id, field));
            }
        }
        self.buffer.sort_by_key(|(g, f)| (*g, f.pic_order_cnt));
        out.extend(self.buffer.drain(..).map(|(_, f)| f));
        out
    }

    fn close_open_picture(&mut self) -> bool {
        let Some(open) = self.open.take() else {
            return false;
        };
        let (Some(first), Some(last)) = (open.slices.first(), open.slices.last()) else {
            return false;
        };

        let (frame_num, pic_order_cnt, field_poc) = decoded_numbering(
            &last.header.mmco_ops,
            last.header.frame_num,
            last.current_poc,
            last.field_poc,
        );
        let meta = PictureMeta {
            width: first.coded_width,
            height: first.coded_height,
            frame_num,
            pic_order_cnt,
            field_poc,
            mb_width: first.mb_width,
            is_intra: last.header.slice_type == SliceType::I,
            structure: if last.header.field_pic_flag {
                if last.header.bottom_field_flag {
                    PictureStructure::BottomField
                } else {
                    PictureStructure::TopField
                }
            } else {
                PictureStructure::Frame
            },
            chroma_format: crate::decoder::ChromaFormat::from_idc(first.sps.chroma_format_idc),
            sample_bytes: if first.sps.bit_depth_luma_minus8 > 0 {
                2
            } else {
                1
            },
        };
        let (pic, writer) = DecodedPicture::new_in_progress(meta);
        apply_reference_marking(
            &mut self.dpb,
            pic,
            last.nal_unit_type,
            last.nal_ref_idc,
            last.header.frame_num,
            1u32 << (last.sps.log2_max_frame_num_minus4 + 4).min(31),
            last.header.field_pic_flag,
            &last.header.mmco_ops,
            last.header.adaptive_ref_pic_marking,
            last.header.long_term_reference_flag,
        );
        if has_mmco5(&last.header.mmco_ops) {
            self.gop_id += 1;
        }
        self.gops.insert(open.seq, self.gop_id);

        let seq = open.seq;
        let slices = open.slices;
        let done_tx = self.done_tx.clone();
        let handle = std::thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(move || run_picture(slices, writer)))
                .unwrap_or(Err(DecodeError::InvalidSyntax("decode worker panicked")));
            let _ = done_tx.send((seq, result));
        });
        self.inflight.push_back(handle);
        true
    }

    fn pump(&mut self, out: &mut Vec<Frame>) {
        while let Ok((seq, res)) = self.done_rx.try_recv() {
            self.results.insert(seq, res);
        }
        self.inflight.retain(|h| !h.is_finished());

        while let Some(res) = self.results.remove(&self.commit_next) {
            let gop = self.gops.remove(&self.commit_next).unwrap_or(self.gop_id);
            self.commit_next += 1;
            match res {
                Ok(ps) => match finish_output(ps, &mut self.pending_field) {
                    Some(frame) => {
                        self.last_commit_output = true;
                        self.push_frame(gop, frame, out);
                    }
                    None => self.last_commit_output = false,
                },
                Err(e) => {
                    if self.first_error.is_none() {
                        self.first_error = Some(e);
                    }
                    self.last_commit_output = false;
                }
            }
        }
    }

    fn wait_one_completion(&mut self) {
        match self.done_rx.recv_timeout(Duration::from_millis(20)) {
            Ok((seq, res)) => {
                self.results.insert(seq, res);
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {}
        }
    }

    fn push_frame(&mut self, gop: u32, frame: Frame, out: &mut Vec<Frame>) {
        if self.buffer.iter().any(|(g, _)| *g < gop) {
            let mut completed: Vec<(u32, Frame)> = Vec::new();
            let mut remaining: Vec<(u32, Frame)> = Vec::with_capacity(self.buffer.len());
            for entry in self.buffer.drain(..) {
                if entry.0 < gop {
                    completed.push(entry);
                } else {
                    remaining.push(entry);
                }
            }
            completed.sort_by_key(|(g, f)| (*g, f.pic_order_cnt));
            out.extend(completed.into_iter().map(|(_, f)| f));
            self.buffer = remaining;
        }
        self.buffer.push((gop, frame));
        while self.buffer.len() > self.max_depth {
            let idx = self
                .buffer
                .iter()
                .enumerate()
                .min_by_key(|(_, (g, f))| (*g, f.pic_order_cnt))
                .map(|(i, _)| i)
                .unwrap();
            out.push(self.buffer.remove(idx).1);
        }
    }
}

impl Drop for ThreadedDecoder {
    fn drop(&mut self) {
        while let Some(handle) = self.inflight.pop_front() {
            let _ = handle.join();
        }
    }
}

fn first_mb_index(plan: &SlicePlan) -> usize {
    let first = plan.header.first_mb_in_slice as usize;
    if plan.header.mbaff_frame_flag {
        first * 2
    } else {
        first
    }
}

fn run_picture(slices: Vec<SlicePlan>, writer: PictureWriter) -> WorkerResult {
    let starts: Vec<usize> = slices.iter().map(first_mb_index).collect();
    let mut sync = RowSync {
        writer,
        next_unit: 0,
        limit_mb: 0,
    };
    let mut pending: Option<PictureState> = None;
    let mut first_error: Option<DecodeError> = None;
    for (k, plan) in slices.iter().enumerate() {
        sync.limit_mb = starts[k + 1..].iter().copied().min().unwrap_or(usize::MAX);
        let backup = pending.clone();
        let saved_unit = sync.next_unit;
        match run_slice(plan, pending.take(), Some(&mut sync)) {
            Ok(ps) => pending = Some(ps),
            Err(e) => {
                pending = backup;
                sync.next_unit = saved_unit;
                if first_error.is_none() {
                    first_error = Some(e);
                }
            }
        }
    }
    let mut ps = match pending {
        Some(ps) => ps,
        None => return Err(first_error.unwrap_or(DecodeError::InvalidSyntax("empty picture"))),
    };
    sync.finish(&mut ps);
    Ok(ps)
}
