use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use crate::tools::media::h265_decoder::shared::SharedTable;

use crate::tools::media::h265_decoder::pixel::PixelData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PictureReferenceStatus {
    UnusedForReference,
    ShortTerm,
    LongTerm,
}

#[derive(Debug, Clone, Default)]
pub struct SliceRefLists {
    pub pocs: [Vec<i32>; 2],
    pub is_long_term: [Vec<bool>; 2],
}

#[derive(Debug)]
pub enum PicturePlanes {
    U8([SharedTable<u8>; 3]),
    U16([SharedTable<u16>; 3]),
}

impl PicturePlanes {
    pub fn from_pixel_data(y: PixelData, u: PixelData, v: PixelData) -> Self {
        match (y, u, v) {
            (PixelData::U8(y), PixelData::U8(u), PixelData::U8(v)) => {
                PicturePlanes::U8([y.into(), u.into(), v.into()])
            }
            (PixelData::U16(y), PixelData::U16(u), PixelData::U16(v)) => {
                PicturePlanes::U16([y.into(), u.into(), v.into()])
            }
            _ => panic!("planes of different sample types"),
        }
    }
}

#[derive(Debug)]
pub struct PictureProgress {
    decoded_ctb_rows: AtomicUsize,
    final_rows: AtomicUsize,
    lock: Mutex<()>,
    wake: Condvar,
}

impl PictureProgress {
    pub fn complete() -> Self {
        Self::with(usize::MAX, usize::MAX)
    }

    pub fn started() -> Self {
        Self::with(0, 0)
    }

    fn with(decoded: usize, final_rows: usize) -> Self {
        Self {
            decoded_ctb_rows: AtomicUsize::new(decoded),
            final_rows: AtomicUsize::new(final_rows),
            lock: Mutex::new(()),
            wake: Condvar::new(),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.final_rows.load(Ordering::Acquire) == usize::MAX
            && self.decoded_ctb_rows.load(Ordering::Acquire) == usize::MAX
    }

    pub fn publish(&self, decoded_ctb_rows: usize, final_rows: usize) {
        self.decoded_ctb_rows
            .store(decoded_ctb_rows, Ordering::Release);
        self.final_rows.store(final_rows, Ordering::Release);
        drop(self.lock.lock().unwrap());
        self.wake.notify_all();
    }

    pub fn set_complete(&self) {
        self.publish(usize::MAX, usize::MAX);
    }

    fn wait_for(&self, ready: impl Fn() -> bool) {
        if ready() {
            return;
        }
        let mut guard = self.lock.lock().unwrap();
        while !ready() {
            guard = self.wake.wait(guard).unwrap();
        }
    }

    pub fn wait_decoded_ctb_rows(&self, n: usize) {
        self.wait_for(|| self.decoded_ctb_rows.load(Ordering::Acquire) >= n);
    }

    pub fn wait_final_rows(&self, n: usize) {
        self.wait_for(|| self.final_rows.load(Ordering::Acquire) >= n);
    }

    pub fn wait_complete(&self) {
        self.wait_for(|| self.is_complete());
    }
}

#[derive(Debug)]
pub struct DecodedPicture {
    pub planes: PicturePlanes,
    pub progress: PictureProgress,
    pub width: u32,
    pub height: u32,
    pub poc: i32,
    reference_status: AtomicU8,
    pub output: AtomicBool,

    pub tab_mvf: SharedTable<crate::tools::media::h265_decoder::cu_tree::MvField>,
    pub log2_min_pu_size: u8,
    pub min_pu_width: usize,
    pub log2_ctb_size: u8,
    pub ref_pic_list_pocs: [Vec<i32>; 2],

    pub y_stride: usize,
    pub uv_stride: usize,
    pub chroma_shift_w: u32,
    pub chroma_shift_h: u32,
    pub slice_ref_pic_list_pocs: OnceLock<Vec<(i32, SliceRefLists)>>,
    pub ctb_slice_addr: SharedTable<i32>,
}

impl DecodedPicture {
    pub fn new(
        y: PixelData,
        u: PixelData,
        v: PixelData,
        width: u32,
        height: u32,
        poc: i32,
    ) -> Self {
        Self {
            planes: PicturePlanes::from_pixel_data(y, u, v),
            progress: PictureProgress::complete(),
            width,
            height,
            poc,
            reference_status: AtomicU8::new(PictureReferenceStatus::ShortTerm as u8),
            output: AtomicBool::new(false),
            tab_mvf: SharedTable::default(),
            log2_min_pu_size: 2,
            min_pu_width: 0,
            log2_ctb_size: 0,
            ref_pic_list_pocs: [Vec::new(), Vec::new()],
            y_stride: width as usize,
            uv_stride: (width / 2) as usize,
            chroma_shift_w: 1,
            chroma_shift_h: 1,
            slice_ref_pic_list_pocs: OnceLock::new(),
            ctb_slice_addr: SharedTable::default(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_mvf(
        y: PixelData,
        u: PixelData,
        v: PixelData,
        width: u32,
        height: u32,
        poc: i32,
        tab_mvf: Vec<crate::tools::media::h265_decoder::cu_tree::MvField>,
        log2_min_pu_size: u8,
        min_pu_width: usize,
        log2_ctb_size: u8,
        ref_pic_list_pocs: [Vec<i32>; 2],
    ) -> Self {
        Self {
            planes: PicturePlanes::from_pixel_data(y, u, v),
            progress: PictureProgress::complete(),
            width,
            height,
            poc,
            reference_status: AtomicU8::new(PictureReferenceStatus::ShortTerm as u8),
            output: AtomicBool::new(false),
            tab_mvf: tab_mvf.into(),
            log2_min_pu_size,
            min_pu_width,
            log2_ctb_size,
            ref_pic_list_pocs,
            y_stride: width as usize,
            uv_stride: (width / 2) as usize,
            chroma_shift_w: 1,
            chroma_shift_h: 1,
            slice_ref_pic_list_pocs: OnceLock::new(),
            ctb_slice_addr: SharedTable::default(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn in_progress(
        planes: PicturePlanes,
        tab_mvf: SharedTable<crate::tools::media::h265_decoder::cu_tree::MvField>,
        ctb_slice_addr: SharedTable<i32>,
        (width, height): (u32, u32),
        poc: i32,
        (log2_min_pu_size, min_pu_width, log2_ctb_size): (u8, usize, u8),
        (y_stride, uv_stride): (usize, usize),
        (chroma_shift_w, chroma_shift_h): (u32, u32),
    ) -> Self {
        Self {
            planes,
            progress: PictureProgress::started(),
            width,
            height,
            poc,
            reference_status: AtomicU8::new(PictureReferenceStatus::ShortTerm as u8),
            output: AtomicBool::new(false),
            tab_mvf,
            log2_min_pu_size,
            min_pu_width,
            log2_ctb_size,
            ref_pic_list_pocs: [Vec::new(), Vec::new()],
            y_stride,
            uv_stride,
            chroma_shift_w,
            chroma_shift_h,
            slice_ref_pic_list_pocs: OnceLock::new(),
            ctb_slice_addr,
        }
    }

    pub fn ref_lists_at(&self, x: u32, y: u32) -> Option<&SliceRefLists> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let ctb = 1u32 << self.log2_ctb_size;
        let w_ctbs = self.width.div_ceil(ctb);
        let rs = ((y / ctb) * w_ctbs + x / ctb) as usize;
        let addr = self.ctb_slice_addr.get(rs)?;
        self.slice_ref_pic_list_pocs
            .get()?
            .iter()
            .find(|(a, _)| a == addr)
            .map(|(_, l)| l)
    }

    pub fn mark(&self, status: PictureReferenceStatus) {
        self.reference_status.store(status as u8, Ordering::Relaxed);
    }

    pub fn reference_status(&self) -> PictureReferenceStatus {
        match self.reference_status.load(Ordering::Relaxed) {
            0 => PictureReferenceStatus::UnusedForReference,
            1 => PictureReferenceStatus::ShortTerm,
            _ => PictureReferenceStatus::LongTerm,
        }
    }

    pub fn is_output(&self) -> bool {
        self.output.load(Ordering::Relaxed)
    }

    pub fn set_output(&self) {
        self.output.store(true, Ordering::Relaxed);
    }

    pub fn is_reference(&self) -> bool {
        !matches!(
            self.reference_status(),
            PictureReferenceStatus::UnusedForReference
        )
    }
}

#[derive(Debug, Default)]
pub struct DecodedPictureBuffer {
    pictures: Vec<Arc<DecodedPicture>>,
}

impl DecodedPictureBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.pictures.clear();
    }

    pub fn insert(&mut self, pic: Arc<DecodedPicture>) {
        self.pictures.push(pic);
    }

    pub fn len(&self) -> usize {
        self.pictures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty()
    }

    pub fn find_by_poc(&self, poc: i32) -> Option<Arc<DecodedPicture>> {
        self.pictures.iter().find(|p| p.poc == poc).cloned()
    }

    pub fn find_st_ref(&self, poc: i32) -> Option<Arc<DecodedPicture>> {
        self.pictures
            .iter()
            .find(|p| p.poc == poc && p.reference_status() == PictureReferenceStatus::ShortTerm)
            .cloned()
    }

    pub fn unmark_all_references(&self) {
        for p in &self.pictures {
            p.mark(PictureReferenceStatus::UnusedForReference);
        }
    }

    pub fn cleanup_unused(&mut self) -> std::vec::Drain<'_, Arc<DecodedPicture>> {
        let mut kept = 0;
        for i in 0..self.pictures.len() {
            let p = &self.pictures[i];
            if p.is_reference() || !p.is_output() {
                self.pictures.swap(kept, i);
                kept += 1;
            }
        }
        self.pictures.drain(kept..)
    }

    pub fn pictures(&self) -> &[Arc<DecodedPicture>] {
        &self.pictures
    }
}

#[derive(Debug, Default, Clone)]
pub struct ReferencePictureSets {
    pub st_curr_before: Vec<i32>,
    pub st_curr_after: Vec<i32>,
    pub st_foll: Vec<i32>,
    pub lt_curr: Vec<i32>,
    pub lt_foll: Vec<i32>,
    pub lt_poc_msb_present: Vec<bool>,
}

impl ReferencePictureSets {
    pub fn num_poc_total_curr(&self) -> usize {
        self.st_curr_before.len() + self.st_curr_after.len() + self.lt_curr.len()
    }
}

pub fn build_ref_pic_list_temp0(
    rps: &ReferencePictureSets,
    num_rps_curr_temp_list: usize,
) -> Vec<i32> {
    build_ref_pic_list_temp(
        &[&rps.st_curr_before, &rps.st_curr_after, &rps.lt_curr],
        num_rps_curr_temp_list,
    )
}

pub fn build_ref_pic_list_temp1(
    rps: &ReferencePictureSets,
    num_rps_curr_temp_list: usize,
) -> Vec<i32> {
    build_ref_pic_list_temp(
        &[&rps.st_curr_after, &rps.st_curr_before, &rps.lt_curr],
        num_rps_curr_temp_list,
    )
}

fn build_ref_pic_list_temp(sub_lists: &[&Vec<i32>], target_len: usize) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(target_len);
    if target_len == 0 {
        return out;
    }
    let total_in_sub_lists: usize = sub_lists.iter().map(|s| s.len()).sum();
    if total_in_sub_lists == 0 {
        return out;
    }
    while out.len() < target_len {
        for sub in sub_lists {
            for poc in sub.iter() {
                if out.len() >= target_len {
                    break;
                }
                out.push(*poc);
            }
            if out.len() >= target_len {
                break;
            }
        }
    }
    out
}

pub fn apply_ref_pic_list_modification(
    temp_list: &[i32],
    modification_flag: bool,
    list_entry: &[u32],
    num_active: usize,
) -> Result<Vec<i32>, crate::tools::media::h265_decoder::error::DecodeError> {
    let mut out: Vec<i32> = Vec::with_capacity(num_active);
    if modification_flag {
        if list_entry.len() < num_active {
            return Err(
                crate::tools::media::h265_decoder::error::DecodeError::InvalidSyntax(
                    "ref_pic_list_modification has fewer entries than active ref count",
                ),
            );
        }
        for &idx in list_entry.iter().take(num_active) {
            let idx = idx as usize;
            if idx >= temp_list.len() {
                return Err(
                    crate::tools::media::h265_decoder::error::DecodeError::InvalidSyntax(
                        "list_entry index out of temp list bounds",
                    ),
                );
            }
            out.push(temp_list[idx]);
        }
    } else {
        if temp_list.len() < num_active {
            return Err(
                crate::tools::media::h265_decoder::error::DecodeError::InvalidSyntax(
                    "temp list shorter than active ref count",
                ),
            );
        }
        out.extend_from_slice(&temp_list[..num_active]);
    }
    Ok(out)
}

pub fn resolve_ref_pics(
    dpb: &DecodedPictureBuffer,
    pocs: &[i32],
    current: Option<&Arc<DecodedPicture>>,
) -> Result<Vec<Arc<DecodedPicture>>, crate::tools::media::h265_decoder::error::DecodeError> {
    let candidates = |poc: i32| {
        dpb.pictures()
            .iter()
            .filter(move |p| p.poc == poc && !current.is_some_and(|c| Arc::ptr_eq(c, p)))
    };
    let mut out: Vec<Arc<DecodedPicture>> = Vec::with_capacity(pocs.len());
    for &poc in pocs {
        let pic = candidates(poc)
            .find(|p| p.reference_status() == PictureReferenceStatus::ShortTerm)
            .or_else(|| {
                candidates(poc).find(|p| p.reference_status() == PictureReferenceStatus::LongTerm)
            })
            .or_else(|| candidates(poc).next());
        match pic {
            Some(p) => out.push(Arc::clone(p)),
            None => {
                return Err(
                    crate::tools::media::h265_decoder::error::DecodeError::InvalidSyntax(
                        "reference picture POC not present in DPB",
                    ),
                );
            }
        }
    }
    Ok(out)
}
