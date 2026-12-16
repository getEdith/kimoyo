use std::collections::VecDeque;

use crate::tools::media::h265_decoder::decoder::Frame;
use crate::tools::media::h265_decoder::sps::Sps;

#[derive(Clone, Copy, Debug)]
pub(crate) struct OutputLimits {
    max_num_reorder: usize,
    max_latency_pictures: Option<u32>,
    max_dec_pic_buffering: usize,
}

impl OutputLimits {
    pub(crate) fn from_sps(sps: &Sps) -> Self {
        let reorder = sps.sps_max_num_reorder_pics;
        let plus1 = sps.sps_max_latency_increase_plus1;
        Self {
            max_num_reorder: reorder as usize,
            max_latency_pictures: (plus1 != 0).then(|| reorder.saturating_add(plus1 - 1)),
            max_dec_pic_buffering: sps.sps_max_dec_pic_buffering_minus1 as usize + 1,
        }
    }
}

enum Slot {
    Ready(Frame),
    Pending(u64),
    Gone,
}

struct Waiting {
    poc: i32,
    slot: Slot,
    latency: u32,
}

#[derive(Default)]
pub(crate) struct OutputQueue {
    waiting: Vec<Waiting>,
    ready: VecDeque<Slot>,
}

impl OutputQueue {
    fn bump(&mut self) -> bool {
        let Some(i) = (0..self.waiting.len()).min_by_key(|&i| self.waiting[i].poc) else {
            return false;
        };
        let w = self.waiting.remove(i);
        self.ready.push_back(w.slot);
        true
    }

    fn latency_exceeded(&self, limits: &OutputLimits) -> bool {
        limits
            .max_latency_pictures
            .is_some_and(|max| self.waiting.iter().any(|w| w.latency >= max))
    }

    pub(crate) fn output_all(&mut self) {
        while self.bump() {}
    }

    pub(crate) fn start_new_sequence(&mut self, no_output_of_prior_pics: bool) {
        if no_output_of_prior_pics {
            self.waiting.clear();
        } else {
            self.output_all();
        }
    }

    pub(crate) fn before_picture(
        &mut self,
        limits: &OutputLimits,
        referenced: usize,
        is_referenced: impl Fn(i32) -> bool,
    ) {
        loop {
            let waiting_only = self
                .waiting
                .iter()
                .filter(|w| !is_referenced(w.poc))
                .count();
            let fullness = referenced + waiting_only;
            let must_bump = self.waiting.len() > limits.max_num_reorder
                || self.latency_exceeded(limits)
                || fullness >= limits.max_dec_pic_buffering;
            if !must_bump || !self.bump() {
                break;
            }
        }
    }

    pub(crate) fn after_picture(&mut self, limits: &OutputLimits, frame: Option<Frame>) {
        let entry = frame.map(|f| (f.pic_order_cnt, Slot::Ready(f)));
        self.add_picture(limits, entry);
    }

    pub(crate) fn after_picture_pending(&mut self, limits: &OutputLimits, id: u64, poc: i32) {
        self.add_picture(limits, Some((poc, Slot::Pending(id))));
    }

    pub(crate) fn resolve(&mut self, id: u64, frame: Option<Frame>) {
        let mut frame = Some(frame);
        let slots = self
            .waiting
            .iter_mut()
            .map(|w| &mut w.slot)
            .chain(self.ready.iter_mut());
        for slot in slots {
            if matches!(slot, Slot::Pending(p) if *p == id) {
                *slot = match frame.take().flatten() {
                    Some(f) => Slot::Ready(f),
                    None => Slot::Gone,
                };
                return;
            }
        }
    }

    fn add_picture(&mut self, limits: &OutputLimits, entry: Option<(i32, Slot)>) {
        if let Some((poc, slot)) = entry {
            for w in &mut self.waiting {
                if w.poc > poc {
                    w.latency += 1;
                }
            }
            self.waiting.push(Waiting {
                poc,
                slot,
                latency: 0,
            });
        }
        while (self.waiting.len() > limits.max_num_reorder || self.latency_exceeded(limits))
            && self.bump()
        {}
    }

    pub(crate) fn pop(&mut self) -> Option<Frame> {
        loop {
            match self.ready.front()? {
                Slot::Pending(_) => return None,
                Slot::Gone => {
                    self.ready.pop_front();
                }
                Slot::Ready(_) => match self.ready.pop_front() {
                    Some(Slot::Ready(f)) => return Some(f),
                    _ => unreachable!(),
                },
            }
        }
    }
}
