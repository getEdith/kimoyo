use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::nal::NalUnitType;
use crate::once::OnceLock;
use crate::picture_sync::{RowProgress, SharedPlane};
use crate::slice::SliceHeader;
use crate::sps::Sps;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceStatus {
    Unused,
    ShortTerm,
    LongTerm(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureStructure {
    Frame,
    TopField,
    BottomField,
}

#[derive(Debug, Default)]
pub struct Motion {
    pub mv_l0: Vec<[i16; 2]>,
    pub ref_idx_l0: Vec<i8>,
    pub ref_poc_l0: Vec<i32>,
    pub ref_poc_l1: Vec<i32>,
    pub mv_l1: Vec<[i16; 2]>,
    pub ref_idx_l1: Vec<i8>,
    pub mb_field: Vec<bool>,
}

impl Motion {
    fn unavailable(total_mbs: usize) -> Self {
        let n = total_mbs * 16;
        Self {
            mv_l0: vec![[0; 2]; n],
            ref_idx_l0: vec![-1; n],
            ref_poc_l0: vec![-1; n],
            ref_poc_l1: vec![-1; n],
            mv_l1: vec![[0; 2]; n],
            ref_idx_l1: vec![-1; n],
            mb_field: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PictureMeta {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) frame_num: u32,
    pub(crate) pic_order_cnt: i32,
    pub(crate) field_poc: [i32; 2],
    pub(crate) mb_width: u32,
    pub(crate) is_intra: bool,
    pub(crate) structure: PictureStructure,
    pub(crate) chroma_format: crate::decoder::ChromaFormat,
    pub(crate) sample_bytes: u8,
}

pub struct DecodedPicture {
    pub width: u32,
    pub height: u32,
    pub frame_num: u32,
    pub pic_order_cnt: i32,
    pub field_poc: [i32; 2],
    pub mb_width: u32,
    pub is_intra: bool,
    pub structure: PictureStructure,
    pub(crate) chroma_format: crate::decoder::ChromaFormat,
    pub(crate) sample_bytes: u8,
    planes: [SharedPlane; 3],
    progress: RowProgress,
    motion: OnceLock<Motion>,
    pub(crate) view_source: Option<ViewSource>,
}

pub(crate) enum ViewSource {
    Pair([Arc<DecodedPicture>; 2]),
    FieldOf(Arc<DecodedPicture>),
}

impl core::fmt::Debug for DecodedPicture {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DecodedPicture")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("frame_num", &self.frame_num)
            .field("pic_order_cnt", &self.pic_order_cnt)
            .field("structure", &self.structure)
            .field("rows", &(self.progress.rows(), self.progress.total()))
            .finish()
    }
}

impl DecodedPicture {
    fn with_planes(meta: PictureMeta, planes: [SharedPlane; 3], progress: RowProgress) -> Self {
        Self {
            width: meta.width,
            height: meta.height,
            frame_num: meta.frame_num,
            pic_order_cnt: meta.pic_order_cnt,
            field_poc: meta.field_poc,
            mb_width: meta.mb_width,
            is_intra: meta.is_intra,
            structure: meta.structure,
            chroma_format: meta.chroma_format,
            sample_bytes: meta.sample_bytes,
            planes,
            progress,
            motion: OnceLock::new(),
            view_source: None,
        }
    }

    fn mb_rows(width: u32, sample_bytes: u8, len: usize) -> u32 {
        let row_bytes = width as usize * 16 * sample_bytes as usize;
        if row_bytes == 0 {
            0
        } else {
            len.div_ceil(row_bytes) as u32
        }
    }

    pub(crate) fn field_view(self: &Arc<Self>, bottom: bool) -> DecodedPicture {
        self.wait_complete();
        let lines = |plane: &[u8], stride: usize| -> Vec<u8> {
            plane
                .chunks(stride.max(1))
                .skip(bottom as usize)
                .step_by(2)
                .flatten()
                .copied()
                .collect()
        };
        let w = self.row_bytes();
        let poc = self.field_poc[bottom as usize];
        let meta = PictureMeta {
            width: self.width,
            height: self.height / 2,
            frame_num: self.frame_num,
            pic_order_cnt: poc,
            field_poc: [poc, poc],
            mb_width: self.mb_width,
            is_intra: self.is_intra,
            chroma_format: self.chroma_format,
            sample_bytes: self.sample_bytes,
            structure: if bottom {
                PictureStructure::BottomField
            } else {
                PictureStructure::TopField
            },
        };
        let total_mbs = self.mb_width as usize * (self.height as usize / 32);
        let mut view = DecodedPicture::new_complete(
            meta,
            lines(self.luma(), w),
            lines(self.chroma(0), self.chroma_row_bytes()),
            lines(self.chroma(1), self.chroma_row_bytes()),
            Motion::unavailable(total_mbs),
        );
        view.view_source = Some(ViewSource::FieldOf(self.clone()));
        view
    }

    pub(crate) fn pair_frame(
        top: &Arc<DecodedPicture>,
        bottom: &Arc<DecodedPicture>,
    ) -> DecodedPicture {
        top.wait_complete();
        bottom.wait_complete();
        let interleave = |t: &[u8], b: &[u8], stride: usize| -> Vec<u8> {
            let stride = stride.max(1);
            let mut out = Vec::with_capacity(t.len() + b.len());
            for (lt, lb) in t.chunks(stride).zip(b.chunks(stride)) {
                out.extend_from_slice(lt);
                out.extend_from_slice(lb);
            }
            out
        };
        let w = top.row_bytes();
        let meta = PictureMeta {
            width: top.width,
            height: top.height * 2,
            frame_num: top.frame_num,
            pic_order_cnt: top.pic_order_cnt.min(bottom.pic_order_cnt),
            field_poc: [top.pic_order_cnt, bottom.pic_order_cnt],
            mb_width: top.mb_width,
            is_intra: top.is_intra && bottom.is_intra,
            chroma_format: top.chroma_format,
            sample_bytes: top.sample_bytes,
            structure: PictureStructure::Frame,
        };
        let total_mbs = top.mb_width as usize * (top.height as usize / 8);
        let mut view = DecodedPicture::new_complete(
            meta,
            interleave(top.luma(), bottom.luma(), w),
            interleave(top.chroma(0), bottom.chroma(0), top.chroma_row_bytes()),
            interleave(top.chroma(1), bottom.chroma(1), top.chroma_row_bytes()),
            Motion::unavailable(total_mbs),
        );
        view.view_source = Some(ViewSource::Pair([top.clone(), bottom.clone()]));
        view
    }

    pub(crate) fn new_complete(
        meta: PictureMeta,
        y: Vec<u8>,
        u: Vec<u8>,
        v: Vec<u8>,
        motion: Motion,
    ) -> Self {
        let rows = Self::mb_rows(meta.width, meta.sample_bytes, y.len());
        let pic = Self::with_planes(
            meta,
            [
                SharedPlane::from_vec(y),
                SharedPlane::from_vec(u),
                SharedPlane::from_vec(v),
            ],
            RowProgress::complete(rows),
        );
        let _ = pic.motion.set(motion);
        pic
    }

    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) fn new_in_progress(meta: PictureMeta) -> (Arc<Self>, PictureWriter) {
        let luma_len = meta.width as usize * meta.height as usize * meta.sample_bytes as usize;
        let chroma_len = luma_len >> (meta.chroma_format.shift_x() + meta.chroma_format.shift_y());
        let rows = Self::mb_rows(meta.width, meta.sample_bytes, luma_len);
        let pic = Arc::new(Self::with_planes(
            meta,
            [
                SharedPlane::from_vec(vec![0; luma_len]),
                SharedPlane::from_vec(vec![0; chroma_len]),
                SharedPlane::from_vec(vec![0; chroma_len]),
            ],
            RowProgress::start(rows),
        ));
        let writer = PictureWriter {
            pic: Arc::clone(&pic),
            rows: 0,
            done: false,
        };
        (pic, writer)
    }

    #[inline]
    fn plane_bytes(&self, p: usize, rows: u32) -> usize {
        let len = self.planes[p].len();
        if rows >= self.progress.total() {
            return len;
        }
        let (w, h) = if p == 0 {
            (self.row_bytes(), 16)
        } else {
            (self.chroma_row_bytes(), self.chroma_mb_rows())
        };
        (rows as usize * h * w).min(len)
    }

    #[inline]
    fn plane(&self, p: usize) -> &[u8] {
        let len = self.plane_bytes(p, self.progress.rows());
        unsafe { self.planes[p].prefix(len) }
    }

    #[inline]
    pub(crate) fn luma(&self) -> &[u8] {
        self.plane(0)
    }

    #[inline]
    pub(crate) fn sample_plane(&self, p: usize) -> &[u8] {
        self.plane(p)
    }

    #[inline]
    pub(crate) fn chroma(&self, plane: usize) -> &[u8] {
        self.plane(1 + plane.min(1))
    }

    #[inline]
    pub(crate) fn luma_len(&self) -> usize {
        self.planes[0].len()
    }

    #[inline]
    pub(crate) fn chroma_len(&self) -> usize {
        self.planes[1].len()
    }

    #[inline]
    pub(crate) fn wait_luma(&self, end: usize) {
        self.wait_plane_bytes(self.row_bytes(), 16, end);
    }

    #[inline]
    pub(crate) fn wait_chroma(&self, end: usize) {
        self.wait_plane_bytes(self.chroma_row_bytes(), self.chroma_mb_rows(), end);
    }

    #[inline]
    pub(crate) fn row_bytes(&self) -> usize {
        self.width as usize * self.sample_bytes as usize
    }

    #[inline]
    pub(crate) fn chroma_row_bytes(&self) -> usize {
        self.row_bytes() >> self.chroma_format.shift_x()
    }

    #[inline]
    pub(crate) fn chroma_mb_rows(&self) -> usize {
        16 >> self.chroma_format.shift_y()
    }

    #[inline]
    fn wait_plane_bytes(&self, stride: usize, lines_per_row: usize, end: usize) {
        if stride == 0 || end == 0 {
            return;
        }
        let lines = end.div_ceil(stride);
        let rows = lines.div_ceil(lines_per_row);
        self.progress.wait(rows.min(u32::MAX as usize) as u32);
    }

    #[inline]
    pub(crate) fn wait_complete(&self) {
        self.progress.wait(self.progress.total());
    }

    pub(crate) fn motion(&self) -> &Motion {
        self.wait_complete();
        self.motion
            .get()
            .expect("motion data is set before the picture completes")
    }

    #[inline]
    pub(crate) fn chroma_ref(&self, plane: usize, offset: usize) -> ChromaRef<'_> {
        ChromaRef {
            pic: self,
            plane,
            offset,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ChromaRef<'a> {
    pub(crate) pic: &'a DecodedPicture,
    pub(crate) plane: usize,
    pub(crate) offset: usize,
}

#[cfg_attr(not(feature = "std"), allow(dead_code))]
pub(crate) struct PictureWriter {
    pic: Arc<DecodedPicture>,
    rows: u32,
    done: bool,
}

#[cfg_attr(not(feature = "std"), allow(dead_code))]
impl PictureWriter {
    pub(crate) fn publish(&mut self, y: &[u8], u: &[u8], v: &[u8], upto: u32) {
        let upto = upto.min(self.pic.progress.total().saturating_sub(1));
        if upto <= self.rows {
            return;
        }
        self.copy_rows(y, u, v, upto);
        self.pic.progress.publish(upto);
    }

    pub(crate) fn finish(mut self, y: &[u8], u: &[u8], v: &[u8], motion: Motion) {
        let total = self.pic.progress.total();
        self.copy_rows(y, u, v, total);
        let _ = self.pic.motion.set(motion);
        self.pic.progress.publish(total);
        self.done = true;
    }

    fn copy_rows(&mut self, y: &[u8], u: &[u8], v: &[u8], upto: u32) {
        for (p, src) in [y, u, v].into_iter().enumerate() {
            let from = self.pic.plane_bytes(p, self.rows);
            let to = self.pic.plane_bytes(p, upto).min(src.len()).max(from);
            unsafe { self.pic.planes[p].write(from, &src[from..to]) };
        }
        self.rows = upto;
    }

    fn abandon(&mut self) {
        let total = self.pic.progress.total();
        for p in 0..3 {
            let from = self.pic.plane_bytes(p, self.rows);
            let len = self.pic.planes[p].len() - from;
            unsafe { self.pic.planes[p].fill(from, len, 128) };
        }
        let total_mbs = self.pic.mb_width as usize * total as usize;
        let _ = self.pic.motion.set(Motion::unavailable(total_mbs));
        self.rows = total;
        self.pic.progress.publish(total);
        self.done = true;
    }
}

impl Drop for PictureWriter {
    fn drop(&mut self) {
        if !self.done {
            self.abandon();
        }
    }
}

struct DpbEntry {
    pic: Arc<DecodedPicture>,
    reference: ReferenceStatus,
    field_views: core::cell::OnceCell<[Arc<DecodedPicture>; 2]>,
    frame_view: core::cell::OnceCell<Arc<DecodedPicture>>,
}

pub struct Dpb {
    max_ref_frames: usize,
    entries: Vec<DpbEntry>,
    prev_poc_msb: i32,
    prev_poc_lsb: u32,
    prev_frame_num: u32,
    prev_frame_num_offset: i32,
    prev_ref_frame_num: Option<u32>,
}

impl Dpb {
    pub fn new(max_ref_frames: usize) -> Self {
        Self {
            max_ref_frames,
            entries: Vec::new(),
            prev_poc_msb: 0,
            prev_poc_lsb: 0,
            prev_frame_num: 0,
            prev_frame_num_offset: 0,
            prev_ref_frame_num: None,
        }
    }

    pub fn set_max_ref_frames(&mut self, max_ref_frames: u32) {
        self.max_ref_frames = max_ref_frames as usize;
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.prev_poc_msb = 0;
        self.prev_poc_lsb = 0;
        self.prev_frame_num = 0;
        self.prev_frame_num_offset = 0;
    }

    pub(crate) fn set_prev_ref_frame_num(&mut self, frame_num: u32) {
        self.prev_ref_frame_num = Some(frame_num);
    }

    pub(crate) fn fill_frame_num_gap(&mut self, frame_num: u32, max_frame_num: u32) {
        let Some(prev) = self.prev_ref_frame_num else {
            return;
        };
        if max_frame_num == 0
            || frame_num >= max_frame_num
            || prev >= max_frame_num
            || frame_num == prev
            || frame_num == (prev + 1) % max_frame_num
        {
            return;
        }
        let missing = (frame_num + max_frame_num - prev - 1) % max_frame_num;
        let skip = missing.saturating_sub(self.max_ref_frames.max(1) as u32);
        let mut unused = (prev + 1 + skip) % max_frame_num;
        while unused != frame_num {
            let Some(latest) = self
                .short_term_ref_list(unused, max_frame_num, false, false)
                .into_iter()
                .find(|p| p.structure == PictureStructure::Frame)
            else {
                break;
            };
            latest.wait_complete();
            let meta = PictureMeta {
                width: latest.width,
                height: latest.height,
                frame_num: unused,
                pic_order_cnt: latest.pic_order_cnt.wrapping_add(2),
                field_poc: latest.field_poc.map(|p| p.wrapping_add(2)),
                mb_width: latest.mb_width,
                is_intra: true,
                structure: PictureStructure::Frame,
                chroma_format: latest.chroma_format,
                sample_bytes: latest.sample_bytes,
            };
            let total_mbs = latest.mb_width as usize * (latest.height as usize / 16);
            let pic = DecodedPicture::new_complete(
                meta,
                latest.luma().to_vec(),
                latest.chroma(0).to_vec(),
                latest.chroma(1).to_vec(),
                Motion::unavailable(total_mbs),
            );
            self.insert(Arc::new(pic), ReferenceStatus::ShortTerm);
            unused = (unused + 1) % max_frame_num;
        }
        self.prev_ref_frame_num = Some((frame_num + max_frame_num - 1) % max_frame_num);
    }

    pub fn insert(&mut self, pic: Arc<DecodedPicture>, reference: ReferenceStatus) {
        self.insert_marked(pic, reference, true);
    }

    pub(crate) fn insert_marked(
        &mut self,
        pic: Arc<DecodedPicture>,
        reference: ReferenceStatus,
        sliding_window: bool,
    ) {
        if sliding_window && reference == ReferenceStatus::ShortTerm {
            let completes_pair = pic.structure != PictureStructure::Frame
                && self.entries.iter().any(|e| {
                    e.reference == ReferenceStatus::ShortTerm
                        && e.pic.frame_num == pic.frame_num
                        && e.pic.structure != pic.structure
                        && e.pic.structure != PictureStructure::Frame
                });
            if !completes_pair {
                self.sliding_window_mark();
            }
        }
        self.entries.push(DpbEntry {
            pic,
            reference,
            field_views: core::cell::OnceCell::new(),
            frame_view: core::cell::OnceCell::new(),
        });
        self.remove_unused();
    }

    pub fn short_term_ref_list(
        &self,
        frame_num: u32,
        max_frame_num: u32,
        is_field_pic: bool,
        bottom_field_flag: bool,
    ) -> Vec<Arc<DecodedPicture>> {
        let mut refs: Vec<_> = self.short_term_refs(is_field_pic);

        let frame_num_wrap = |p: &DecodedPicture| {
            if p.frame_num > frame_num {
                i64::from(p.frame_num) - i64::from(max_frame_num)
            } else {
                i64::from(p.frame_num)
            }
        };
        if is_field_pic {
            let mut frames = Self::field_groups(refs);
            frames.sort_by_key(|f| core::cmp::Reverse(frame_num_wrap(&f[0])));
            let mut list = Self::alternate_parity(&frames, bottom_field_flag);
            list.extend(self.long_term_fields(bottom_field_flag));
            return list;
        }
        refs.sort_by_key(|p| core::cmp::Reverse(frame_num_wrap(p)));
        refs.extend(self.long_term_ref_list());
        refs
    }

    fn field_groups(pics: Vec<Arc<DecodedPicture>>) -> Vec<Vec<Arc<DecodedPicture>>> {
        let mut groups: Vec<Vec<Arc<DecodedPicture>>> = Vec::new();
        for p in pics {
            let pair = groups.iter_mut().find(|g| {
                p.structure != PictureStructure::Frame
                    && g[0].structure != PictureStructure::Frame
                    && g[0].frame_num == p.frame_num
            });
            match pair {
                Some(g) => g.push(p),
                None => groups.push(vec![p]),
            }
        }
        groups
    }

    fn alternate_parity(
        frames: &[Vec<Arc<DecodedPicture>>],
        bottom_field_flag: bool,
    ) -> Vec<Arc<DecodedPicture>> {
        let field = |f: &Vec<Arc<DecodedPicture>>, bottom: bool| {
            f.iter()
                .find(|p| match p.structure {
                    PictureStructure::Frame => true,
                    PictureStructure::BottomField => bottom,
                    PictureStructure::TopField => !bottom,
                })
                .cloned()
        };
        let same: Vec<_> = frames
            .iter()
            .filter_map(|f| field(f, bottom_field_flag))
            .collect();
        let other: Vec<_> = frames
            .iter()
            .filter_map(|f| field(f, !bottom_field_flag))
            .collect();
        let mut out = Vec::with_capacity(same.len() + other.len());
        let (mut a, mut b) = (same.into_iter(), other.into_iter());
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                break;
            }
            out.extend(x);
            out.extend(y);
        }
        out
    }

    fn long_term_fields(&self, bottom_field_flag: bool) -> Vec<Arc<DecodedPicture>> {
        let mut lt = self.long_term_refs(true);
        lt.sort_by_key(|(_, idx)| *idx);
        let mut frames: Vec<Vec<Arc<DecodedPicture>>> = Vec::new();
        let mut idxs: Vec<u32> = Vec::new();
        for (p, idx) in lt {
            match idxs.iter().position(|&i| i == idx) {
                Some(k) => frames[k].push(p),
                None => {
                    idxs.push(idx);
                    frames.push(vec![p]);
                }
            }
        }
        Self::alternate_parity(&frames, bottom_field_flag)
    }

    fn b_field_list(
        &self,
        current_poc: i32,
        bottom_field_flag: bool,
        after_first: bool,
    ) -> Vec<Arc<DecodedPicture>> {
        let short_term: Vec<_> = self.short_term_refs(true);
        let frames = Self::field_groups(short_term);
        let poc =
            |f: &Vec<Arc<DecodedPicture>>| f.iter().map(|p| p.pic_order_cnt).min().unwrap_or(0);
        let mut before: Vec<_> = frames
            .iter()
            .filter(|f| poc(f) <= current_poc)
            .cloned()
            .collect();
        before.sort_by_key(|f| core::cmp::Reverse(poc(f)));
        let mut after: Vec<_> = frames
            .iter()
            .filter(|f| poc(f) > current_poc)
            .cloned()
            .collect();
        after.sort_by_key(|f| poc(f));
        let ordered: Vec<_> = if after_first {
            after.into_iter().chain(before).collect()
        } else {
            before.into_iter().chain(after).collect()
        };
        let mut list = Self::alternate_parity(&ordered, bottom_field_flag);
        list.extend(self.long_term_fields(bottom_field_flag));
        list
    }

    fn ref_pictures(&self, long_term: bool, is_field_pic: bool) -> Vec<(Arc<DecodedPicture>, u32)> {
        let status = |e: &DpbEntry| match e.reference {
            ReferenceStatus::ShortTerm if !long_term => Some(0),
            ReferenceStatus::LongTerm(idx) if long_term => Some(idx),
            _ => None,
        };
        let mut out = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            let Some(idx) = status(e) else { continue };
            let is_frame = e.pic.structure == PictureStructure::Frame;
            if is_field_pic {
                if is_frame {
                    let views = e.field_views.get_or_init(|| {
                        [false, true].map(|bottom| Arc::new(e.pic.field_view(bottom)))
                    });
                    out.extend(views.iter().map(|v| (v.clone(), idx)));
                } else {
                    out.push((e.pic.clone(), idx));
                }
            } else if is_frame {
                out.push((e.pic.clone(), idx));
            } else {
                let partner = self.entries[..i].iter().find(|o| {
                    o.pic.structure != PictureStructure::Frame
                        && o.pic.structure != e.pic.structure
                        && o.pic.frame_num == e.pic.frame_num
                        && status(o) == Some(idx)
                });
                if let Some(o) = partner {
                    let (top, bottom) = if e.pic.structure == PictureStructure::TopField {
                        (&e.pic, &o.pic)
                    } else {
                        (&o.pic, &e.pic)
                    };
                    let frame = e
                        .frame_view
                        .get_or_init(|| Arc::new(DecodedPicture::pair_frame(top, bottom)));
                    out.push((frame.clone(), idx));
                }
            }
        }
        out
    }

    pub fn long_term_refs(&self, is_field_pic: bool) -> Vec<(Arc<DecodedPicture>, u32)> {
        self.ref_pictures(true, is_field_pic)
    }

    pub fn short_term_refs(&self, is_field_pic: bool) -> Vec<Arc<DecodedPicture>> {
        self.ref_pictures(false, is_field_pic)
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    }

    pub fn ref_list_l0_b(
        &self,
        current_poc: i32,
        is_field_pic: bool,
        bottom_field_flag: bool,
    ) -> Vec<Arc<DecodedPicture>> {
        if is_field_pic {
            return self.b_field_list(current_poc, bottom_field_flag, false);
        }
        let short_term: Vec<_> = self.short_term_refs(false);

        let mut before: Vec<_> = short_term
            .iter()
            .filter(|p| p.pic_order_cnt <= current_poc)
            .cloned()
            .collect();
        before.sort_by_key(|a| core::cmp::Reverse(a.pic_order_cnt));

        let mut after: Vec<_> = short_term
            .iter()
            .filter(|p| p.pic_order_cnt > current_poc)
            .cloned()
            .collect();
        after.sort_by_key(|a| a.pic_order_cnt);

        before.extend(after);

        before.extend(self.long_term_ref_list());
        before
    }

    pub fn ref_list_l1_b(
        &self,
        current_poc: i32,
        is_field_pic: bool,
        bottom_field_flag: bool,
    ) -> Vec<Arc<DecodedPicture>> {
        let mut after = if is_field_pic {
            self.b_field_list(current_poc, bottom_field_flag, true)
        } else {
            self.frame_list_l1_b(current_poc)
        };

        let l0 = self.ref_list_l0_b(current_poc, is_field_pic, bottom_field_flag);
        if after.len() > 1
            && after.len() == l0.len()
            && after.iter().zip(l0.iter()).all(|(a, b)| Arc::ptr_eq(a, b))
        {
            after.swap(0, 1);
        }

        after
    }

    fn frame_list_l1_b(&self, current_poc: i32) -> Vec<Arc<DecodedPicture>> {
        let short_term: Vec<_> = self.short_term_refs(false);

        let mut after: Vec<_> = short_term
            .iter()
            .filter(|p| p.pic_order_cnt > current_poc)
            .cloned()
            .collect();
        after.sort_by_key(|a| a.pic_order_cnt);

        let mut before: Vec<_> = short_term
            .iter()
            .filter(|p| p.pic_order_cnt <= current_poc)
            .cloned()
            .collect();
        before.sort_by_key(|a| core::cmp::Reverse(a.pic_order_cnt));

        after.extend(before);

        after.extend(self.long_term_ref_list());
        after
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_ref_list_modification(
        ref_list: &mut Vec<Arc<DecodedPicture>>,
        ops: &[(u32, u32)],
        curr_pic_num: u32,
        max_pic_num: u32,
        is_field_pic: bool,
        bottom_field_flag: bool,
        short_term: &[Arc<DecodedPicture>],
        long_term: &[(Arc<DecodedPicture>, u32)],
    ) {
        if ops.is_empty() || ref_list.is_empty() {
            return;
        }
        let num_active = ref_list.len();
        let mut pred_pic_num = curr_pic_num;
        let mut ref_idx_lx = 0usize;

        for &(idc, val) in ops {
            if ref_idx_lx >= num_active {
                return;
            }
            if idc == 2 {
                let named = long_term.iter().find(|(p, idx)| {
                    let lt_pic_num = if is_field_pic {
                        let same_parity =
                            (p.structure == PictureStructure::BottomField) == bottom_field_flag;
                        2 * idx + same_parity as u32
                    } else {
                        *idx
                    };
                    lt_pic_num == val
                });
                if let Some((pic, _)) = named {
                    Self::insert_at(ref_list, ref_idx_lx, pic, num_active);
                }
                ref_idx_lx += 1;
                continue;
            }
            if idc > 1 {
                continue;
            }
            let abs_diff = val + 1;
            let pic_num = if idc == 0 {
                if pred_pic_num >= abs_diff {
                    pred_pic_num - abs_diff
                } else {
                    pred_pic_num
                        .wrapping_add(max_pic_num)
                        .wrapping_sub(abs_diff)
                }
            } else {
                let sum = pred_pic_num.wrapping_add(abs_diff);
                if sum >= max_pic_num {
                    sum.wrapping_sub(max_pic_num)
                } else {
                    sum
                }
            };
            pred_pic_num = pic_num;

            let pic_num_match = |p: &DecodedPicture| -> bool {
                if is_field_pic {
                    let p_is_bottom = p.structure == PictureStructure::BottomField;
                    let same_parity = p_is_bottom == bottom_field_flag;
                    let p_pic_num = p.frame_num * 2 + if same_parity { 1 } else { 0 };
                    p_pic_num == pic_num
                } else {
                    p.frame_num == pic_num
                }
            };
            if let Some(pic) = short_term.iter().find(|p| pic_num_match(p)) {
                Self::insert_at(ref_list, ref_idx_lx, pic, num_active);
            }

            ref_idx_lx += 1;
        }
    }

    fn insert_at(
        ref_list: &mut Vec<Arc<DecodedPicture>>,
        ref_idx: usize,
        pic: &Arc<DecodedPicture>,
        num_active: usize,
    ) {
        ref_list.insert(ref_idx, pic.clone());
        let mut n = ref_idx + 1;
        for c in ref_idx + 1..ref_list.len() {
            if !Arc::ptr_eq(&ref_list[c], pic) {
                ref_list.swap(n, c);
                n += 1;
            }
        }
        ref_list.truncate(num_active);
    }

    pub(crate) fn frame_field_pocs(sps: &Sps, header: &SliceHeader, poc: i32) -> [i32; 2] {
        if header.field_pic_flag {
            return [poc, poc];
        }
        let bottom_delta = match sps.pic_order_cnt_type {
            0 => header.delta_pic_order_cnt_bottom,
            1 => sps
                .offset_for_top_to_bottom_field
                .wrapping_add(header.delta_pic_order_cnt[1]),
            _ => 0,
        };
        if bottom_delta >= 0 {
            [poc, poc.wrapping_add(bottom_delta)]
        } else {
            [poc.wrapping_sub(bottom_delta), poc]
        }
    }

    pub fn compute_poc(
        &mut self,
        sps: &Sps,
        header: &SliceHeader,
        nal_unit_type: NalUnitType,
        nal_ref_idc: u8,
    ) -> i32 {
        match sps.pic_order_cnt_type {
            0 => self.compute_poc_type0(sps, header, nal_unit_type, nal_ref_idc),
            1 => {
                let offset = self.frame_num_offset(sps, header, nal_unit_type);
                Self::compute_poc_type1(sps, header, offset, nal_ref_idc)
            }
            2 => {
                let offset = self.frame_num_offset(sps, header, nal_unit_type);
                Self::compute_poc_type2(header.frame_num, offset, nal_unit_type, nal_ref_idc)
            }
            _ => 0,
        }
    }

    fn frame_num_offset(
        &mut self,
        sps: &Sps,
        header: &SliceHeader,
        nal_unit_type: NalUnitType,
    ) -> i32 {
        let max_frame_num = 1i32 << (sps.log2_max_frame_num_minus4 + 4).min(16);
        let offset = if nal_unit_type == NalUnitType::SliceIdr {
            0
        } else if self.prev_frame_num > header.frame_num {
            self.prev_frame_num_offset.wrapping_add(max_frame_num)
        } else {
            self.prev_frame_num_offset
        };
        self.prev_frame_num = header.frame_num;
        self.prev_frame_num_offset = offset;
        offset
    }

    fn compute_poc_type0(
        &mut self,
        sps: &Sps,
        header: &SliceHeader,
        nal_unit_type: NalUnitType,
        nal_ref_idc: u8,
    ) -> i32 {
        if nal_unit_type == NalUnitType::SliceIdr {
            self.prev_poc_msb = 0;
            self.prev_poc_lsb = 0;
        }

        let shift = (sps.log2_max_pic_order_cnt_lsb_minus4 + 4).min(31);
        let max_poc_lsb = 1u32 << shift;
        let poc_lsb = header.pic_order_cnt_lsb;

        let poc_msb = if poc_lsb < self.prev_poc_lsb
            && (self.prev_poc_lsb - poc_lsb) >= max_poc_lsb / 2
        {
            self.prev_poc_msb.wrapping_add(max_poc_lsb as i32)
        } else if poc_lsb > self.prev_poc_lsb && (poc_lsb - self.prev_poc_lsb) > max_poc_lsb / 2 {
            self.prev_poc_msb.wrapping_sub(max_poc_lsb as i32)
        } else {
            self.prev_poc_msb
        };

        let top_field_order_cnt = poc_msb.wrapping_add(poc_lsb as i32);
        let poc = if header.field_pic_flag {
            if header.bottom_field_flag {
                top_field_order_cnt.wrapping_add(header.delta_pic_order_cnt_bottom)
            } else {
                top_field_order_cnt
            }
        } else {
            let bottom_field_order_cnt =
                top_field_order_cnt.wrapping_add(header.delta_pic_order_cnt_bottom);
            top_field_order_cnt.min(bottom_field_order_cnt)
        };

        if nal_ref_idc > 0 {
            self.prev_poc_msb = poc_msb;
            self.prev_poc_lsb = poc_lsb;
        }

        poc
    }

    fn compute_poc_type1(
        sps: &Sps,
        header: &SliceHeader,
        frame_num_offset: i32,
        nal_ref_idc: u8,
    ) -> i32 {
        let cycle_len = sps.num_ref_frames_in_pic_order_cnt_cycle as i32;
        let mut abs_frame_num = if cycle_len != 0 {
            frame_num_offset.wrapping_add(header.frame_num as i32)
        } else {
            0
        };
        if nal_ref_idc == 0 && abs_frame_num > 0 {
            abs_frame_num -= 1;
        }
        let mut expected_poc = 0i32;
        if abs_frame_num > 0 {
            let delta_per_cycle = sps
                .offset_for_ref_frame
                .iter()
                .fold(0i32, |a, &b| a.wrapping_add(b));
            let cycle = (abs_frame_num - 1) / cycle_len;
            let in_cycle = ((abs_frame_num - 1) % cycle_len) as usize;
            expected_poc = cycle.wrapping_mul(delta_per_cycle);
            for &o in sps.offset_for_ref_frame.iter().take(in_cycle + 1) {
                expected_poc = expected_poc.wrapping_add(o);
            }
        }
        if nal_ref_idc == 0 {
            expected_poc = expected_poc.wrapping_add(sps.offset_for_non_ref_pic);
        }

        let top_field_order_cnt = expected_poc.wrapping_add(header.delta_pic_order_cnt[0]);
        let bottom_from_top = |top: i32| {
            top.wrapping_add(sps.offset_for_top_to_bottom_field)
                .wrapping_add(header.delta_pic_order_cnt[1])
        };
        if !header.field_pic_flag {
            top_field_order_cnt.min(bottom_from_top(top_field_order_cnt))
        } else if header.bottom_field_flag {
            expected_poc
                .wrapping_add(sps.offset_for_top_to_bottom_field)
                .wrapping_add(header.delta_pic_order_cnt[0])
        } else {
            top_field_order_cnt
        }
    }

    fn compute_poc_type2(
        frame_num: u32,
        frame_num_offset: i32,
        nal_unit_type: NalUnitType,
        nal_ref_idc: u8,
    ) -> i32 {
        if nal_unit_type == NalUnitType::SliceIdr {
            return 0;
        }
        let abs = frame_num_offset.wrapping_add(frame_num as i32);
        if nal_ref_idc > 0 {
            abs.wrapping_mul(2)
        } else {
            abs.wrapping_mul(2) - 1
        }
    }

    fn sliding_window_mark(&mut self) {
        let max = self.max_ref_frames.max(1);
        while self.max_ref_frames > 0 {
            let mut seen_frames = BTreeSet::new();
            for e in &self.entries {
                match e.reference {
                    ReferenceStatus::ShortTerm => seen_frames.insert((false, e.pic.frame_num)),
                    ReferenceStatus::LongTerm(idx) => seen_frames.insert((true, idx)),
                    ReferenceStatus::Unused => false,
                };
            }
            let total_ref_count = seen_frames.len();
            if total_ref_count < max {
                break;
            }
            if let Some(idx) = self
                .entries
                .iter()
                .position(|e| e.reference == ReferenceStatus::ShortTerm)
            {
                let evict_fn = self.entries[idx].pic.frame_num;
                for e in &mut self.entries {
                    if e.reference == ReferenceStatus::ShortTerm && e.pic.frame_num == evict_fn {
                        e.reference = ReferenceStatus::Unused;
                    }
                }
            } else {
                break;
            }
        }
    }

    pub fn frame_num_for_pic_num(pic_num: i32, max_frame_num: u32) -> u32 {
        pic_num.rem_euclid(max_frame_num.max(1) as i32) as u32
    }

    fn names(pic: &DecodedPicture, frame_num: u32, field: Option<PictureStructure>) -> bool {
        pic.frame_num == frame_num
            && field.is_none_or(|f| pic.structure == f || pic.structure == PictureStructure::Frame)
    }

    fn is_pair_field(pic: &DecodedPicture, other: &DecodedPicture) -> bool {
        pic.structure != PictureStructure::Frame
            && other.structure != PictureStructure::Frame
            && other.structure != pic.structure
            && other.frame_num == pic.frame_num
    }

    pub fn mark_short_term_unused(&mut self, frame_num: u32, field: Option<PictureStructure>) {
        for entry in &mut self.entries {
            if entry.reference == ReferenceStatus::ShortTerm
                && Self::names(&entry.pic, frame_num, field)
            {
                entry.reference = ReferenceStatus::Unused;
            }
        }
        self.remove_unused();
    }

    pub fn mark_long_term_unused(
        &mut self,
        long_term_frame_idx: u32,
        field: Option<PictureStructure>,
    ) {
        for entry in &mut self.entries {
            if entry.reference == ReferenceStatus::LongTerm(long_term_frame_idx)
                && field.is_none_or(|f| {
                    entry.pic.structure == f || entry.pic.structure == PictureStructure::Frame
                })
            {
                entry.reference = ReferenceStatus::Unused;
            }
        }
        self.remove_unused();
    }

    pub fn assign_long_term(
        &mut self,
        frame_num: u32,
        field: Option<PictureStructure>,
        long_term_frame_idx: u32,
    ) {
        let targets: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                e.reference == ReferenceStatus::ShortTerm && Self::names(&e.pic, frame_num, field)
            })
            .collect();
        let Some(&first) = targets.first() else {
            return;
        };
        let pic = Arc::clone(&self.entries[first].pic);
        for entry in &mut self.entries {
            if entry.reference == ReferenceStatus::LongTerm(long_term_frame_idx)
                && !Self::is_pair_field(&pic, &entry.pic)
            {
                entry.reference = ReferenceStatus::Unused;
            }
        }
        for i in targets {
            self.entries[i].reference = ReferenceStatus::LongTerm(long_term_frame_idx);
        }
        self.remove_unused();
    }

    pub fn set_max_long_term_frame_idx(&mut self, max_long_term_frame_idx_plus1: u32) {
        if max_long_term_frame_idx_plus1 == 0 {
            for entry in &mut self.entries {
                if matches!(entry.reference, ReferenceStatus::LongTerm(_)) {
                    entry.reference = ReferenceStatus::Unused;
                }
            }
        } else {
            let max_idx = max_long_term_frame_idx_plus1 - 1;
            for entry in &mut self.entries {
                if let ReferenceStatus::LongTerm(idx) = entry.reference {
                    if idx > max_idx {
                        entry.reference = ReferenceStatus::Unused;
                    }
                }
            }
        }
        self.remove_unused();
    }

    pub fn clear_all_refs(&mut self) {
        for entry in &mut self.entries {
            entry.reference = ReferenceStatus::Unused;
        }
        self.remove_unused();
        self.prev_poc_msb = 0;
        self.prev_poc_lsb = 0;
        self.prev_frame_num = 0;
        self.prev_frame_num_offset = 0;
    }

    pub fn mark_current_as_long_term(&mut self, long_term_frame_idx: u32, frame_num: u32) {
        let current = self.entries.last().map(|e| Arc::clone(&e.pic));
        for entry in &mut self.entries {
            if entry.reference == ReferenceStatus::LongTerm(long_term_frame_idx)
                && !current
                    .as_ref()
                    .is_some_and(|c| Self::is_pair_field(c, &entry.pic))
            {
                entry.reference = ReferenceStatus::Unused;
            }
        }
        for entry in self.entries.iter_mut().rev() {
            if entry.reference == ReferenceStatus::ShortTerm && entry.pic.frame_num == frame_num {
                entry.reference = ReferenceStatus::LongTerm(long_term_frame_idx);
                break;
            }
        }
        self.remove_unused();
    }

    pub fn long_term_ref_list(&self) -> Vec<Arc<DecodedPicture>> {
        let mut refs = self.long_term_refs(false);
        refs.sort_by_key(|(_, idx)| *idx);
        refs.into_iter().map(|(p, _)| p).collect()
    }

    fn remove_unused(&mut self) {
        self.entries
            .retain(|e| e.reference != ReferenceStatus::Unused);
    }
}
