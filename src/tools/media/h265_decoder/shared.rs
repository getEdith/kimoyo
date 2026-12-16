use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, Index, IndexMut, Range};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

pub struct SharedTable<T> {
    ptr: *mut T,
    len: usize,
    cap: Option<usize>,
    #[cfg(test)]
    check: Option<(Arc<AccessCheck>, Geometry, &'static str)>,
    _owns: PhantomData<T>,
}

unsafe impl<T: Send> Send for SharedTable<T> {}
unsafe impl<T: Send + Sync> Sync for SharedTable<T> {}

impl<T> SharedTable<T> {
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn is_owner(&self) -> bool {
        self.cap.is_some()
    }

    pub fn into_vec(self) -> Vec<T> {
        let cap = self.cap.expect("into_vec on a worker view");
        let (ptr, len) = (self.ptr, self.len);
        std::mem::forget(self);
        unsafe { Vec::from_raw_parts(ptr, len, cap) }
    }

    pub unsafe fn view(&self) -> SharedTable<T> {
        SharedTable {
            ptr: self.ptr,
            len: self.len,
            cap: None,
            #[cfg(test)]
            check: None,
            _owns: PhantomData,
        }
    }

    #[cfg(test)]
    pub fn set_check(&mut self, check: Arc<AccessCheck>, geometry: Geometry, name: &'static str) {
        debug_assert!(!self.is_owner());
        self.check = Some((check, geometry, name));
    }

    #[inline(always)]
    fn check_read(&self, _range: Range<usize>) {
        #[cfg(test)]
        if let Some((c, g, name)) = &self.check {
            c.check(g, _range, false, name);
        }
    }

    #[inline(always)]
    fn check_write(&self, _range: Range<usize>) {
        #[cfg(test)]
        if let Some((c, g, name)) = &self.check {
            c.check(g, _range, true, name);
        }
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<&T> {
        if i < self.len {
            self.check_read(i..i + 1);
            Some(unsafe { &*self.ptr.add(i) })
        } else {
            None
        }
    }

    #[inline]
    pub fn get_range(&self, r: Range<usize>) -> Option<&[T]> {
        if r.start <= r.end && r.end <= self.len {
            Some(&self[r])
        } else {
            None
        }
    }

    #[inline]
    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        if i < self.len {
            self.check_write(i..i + 1);
            Some(unsafe { &mut *self.ptr.add(i) })
        } else {
            None
        }
    }

    pub fn split_mut(&mut self, cuts: &[usize]) -> Vec<&mut [T]> {
        assert!(
            cuts.windows(2).all(|w| w[0] <= w[1]),
            "cuts must not decrease"
        );
        if let Some(&end) = cuts.last() {
            assert!(
                end <= self.len,
                "cut {end} past the end of a table of length {}",
                self.len
            );
        }
        cuts.windows(2)
            .map(|w| {
                self.check_write(w[0]..w[1]);
                unsafe { std::slice::from_raw_parts_mut(self.ptr.add(w[0]), w[1] - w[0]) }
            })
            .collect()
    }

    #[inline(always)]
    fn range_bounds(&self, r: &Range<usize>) {
        if r.start > r.end || r.end > self.len {
            range_fail(r, self.len);
        }
    }
}

#[cold]
#[inline(never)]
fn range_fail(r: &Range<usize>, len: usize) -> ! {
    panic!(
        "range {}..{} out of bounds for table of length {len}",
        r.start, r.end
    )
}

#[cold]
#[inline(never)]
fn index_fail(i: usize, len: usize) -> ! {
    panic!("index {i} out of bounds for table of length {len}")
}

impl<T> Default for SharedTable<T> {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl<T> From<Vec<T>> for SharedTable<T> {
    fn from(v: Vec<T>) -> Self {
        let mut v = std::mem::ManuallyDrop::new(v);
        SharedTable {
            ptr: v.as_mut_ptr(),
            len: v.len(),
            cap: Some(v.capacity()),
            #[cfg(test)]
            check: None,
            _owns: PhantomData,
        }
    }
}

impl<T> From<SharedTable<T>> for Vec<T> {
    fn from(t: SharedTable<T>) -> Self {
        t.into_vec()
    }
}

impl<T> Drop for SharedTable<T> {
    fn drop(&mut self) {
        if let Some(cap) = self.cap {
            drop(unsafe { Vec::from_raw_parts(self.ptr, self.len, cap) });
        }
    }
}

impl<T: Clone> Clone for SharedTable<T> {
    fn clone(&self) -> Self {
        self.deref().to_vec().into()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for SharedTable<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_owner() {
            self.deref().fmt(f)
        } else {
            write!(f, "SharedTable view of {} elements", self.len)
        }
    }
}

impl<T> Deref for SharedTable<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        assert!(self.is_owner(), "whole-table access through a worker view");
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl<T> DerefMut for SharedTable<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        assert!(self.is_owner(), "whole-table access through a worker view");
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl<T> Index<usize> for SharedTable<T> {
    type Output = T;
    #[inline(always)]
    fn index(&self, i: usize) -> &T {
        if i >= self.len {
            index_fail(i, self.len);
        }
        self.check_read(i..i + 1);
        unsafe { &*self.ptr.add(i) }
    }
}

impl<T> IndexMut<usize> for SharedTable<T> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut T {
        if i >= self.len {
            index_fail(i, self.len);
        }
        self.check_write(i..i + 1);
        unsafe { &mut *self.ptr.add(i) }
    }
}

impl<T> Index<Range<usize>> for SharedTable<T> {
    type Output = [T];
    #[inline(always)]
    fn index(&self, r: Range<usize>) -> &[T] {
        self.range_bounds(&r);
        self.check_read(r.clone());
        unsafe { std::slice::from_raw_parts(self.ptr.add(r.start), r.end - r.start) }
    }
}

impl<T> IndexMut<Range<usize>> for SharedTable<T> {
    #[inline(always)]
    fn index_mut(&mut self, r: Range<usize>) -> &mut [T] {
        self.range_bounds(&r);
        self.check_write(r.clone());
        unsafe { std::slice::from_raw_parts_mut(self.ptr.add(r.start), r.end - r.start) }
    }
}

macro_rules! owner_range_index {
    ($($r:ty),*) => {$(
        impl<T> Index<$r> for SharedTable<T> {
            type Output = [T];
            #[inline]
            fn index(&self, r: $r) -> &[T] {
                &self.deref()[r]
            }
        }
        impl<T> IndexMut<$r> for SharedTable<T> {
            #[inline]
            fn index_mut(&mut self, r: $r) -> &mut [T] {
                &mut self.deref_mut()[r]
            }
        }
    )*};
}
owner_range_index!(
    std::ops::RangeFrom<usize>,
    std::ops::RangeTo<usize>,
    std::ops::RangeFull,
    std::ops::RangeInclusive<usize>
);

pub struct RowProgress {
    rows: Vec<RowSlot>,
    failed: AtomicUsize,
}

struct RowSlot {
    done: AtomicUsize,
    sleepers: AtomicUsize,
    lock: Mutex<()>,
    wake: Condvar,
}

impl RowProgress {
    pub fn new(initial: impl IntoIterator<Item = usize>) -> Self {
        Self {
            rows: initial
                .into_iter()
                .map(|n| RowSlot {
                    done: AtomicUsize::new(n),
                    sleepers: AtomicUsize::new(0),
                    lock: Mutex::new(()),
                    wake: Condvar::new(),
                })
                .collect(),
            failed: AtomicUsize::new(usize::MAX),
        }
    }

    #[inline]
    pub fn done(&self, r: usize) -> usize {
        self.rows[r].done.load(Ordering::Acquire)
    }

    #[inline]
    pub fn publish(&self, r: usize, n: usize) {
        let row = &self.rows[r];
        row.done.store(n, Ordering::SeqCst);
        if row.sleepers.load(Ordering::SeqCst) > 0 {
            Self::notify(row);
        }
    }

    fn notify(row: &RowSlot) {
        drop(row.lock.lock().unwrap());
        row.wake.notify_all();
    }

    pub fn fail(&self, r: usize) {
        self.failed.fetch_min(r, Ordering::SeqCst);
        for row in &self.rows {
            if row.sleepers.load(Ordering::SeqCst) > 0 {
                Self::notify(row);
            }
        }
    }

    pub fn failed_above(&self, r: usize) -> bool {
        self.failed.load(Ordering::Acquire) < r
    }

    pub fn wait(&self, r: usize, n: usize) -> bool {
        let ready = |s: &Self| {
            if s.done(r) >= n {
                Some(true)
            } else if s.failed.load(Ordering::SeqCst) <= r {
                Some(false)
            } else {
                None
            }
        };
        for _ in 0..2000 {
            if let Some(ok) = ready(self) {
                return ok;
            }
            std::hint::spin_loop();
        }
        let row = &self.rows[r];
        let mut guard = row.lock.lock().unwrap();
        row.sleepers.fetch_add(1, Ordering::SeqCst);
        let ok = loop {
            if let Some(ok) = ready(self) {
                break ok;
            }
            guard = row.wake.wait(guard).unwrap();
        };
        row.sleepers.fetch_sub(1, Ordering::SeqCst);
        drop(guard);
        ok
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub row_len: usize,
    pub ctb_rows: usize,
    pub ctb_cols: usize,
}

pub struct AccessCheck {
    progress: Arc<RowProgress>,
    current: std::sync::Mutex<Option<(usize, usize)>>,
}

impl AccessCheck {
    pub fn new(progress: Arc<RowProgress>) -> Self {
        Self {
            progress,
            current: std::sync::Mutex::new(None),
        }
    }

    pub fn set_current(&self, ctb: Option<(usize, usize)>) {
        *self.current.lock().unwrap() = ctb;
    }

    fn check(&self, g: &Geometry, range: Range<usize>, write: bool, table: &str) {
        if range.is_empty() {
            return;
        }
        let Some((row, col)) = *self.current.lock().unwrap() else {
            return;
        };
        for i in [range.start, range.end - 1] {
            let (r, c) = ((i / g.row_len) / g.ctb_rows, (i % g.row_len) / g.ctb_cols);
            let ok = if write {
                r == row && c == col
            } else {
                r == row || (r < row && self.progress.done(r) > c) || (r == row + 1 && c + 1 >= col)
            };
            assert!(
                ok,
                "wavefront violation: CTB ({row}, {col}) {} {table}[{i}] in CTB ({r}, {c})",
                if write { "writes" } else { "reads" },
            );
        }
        let (t0, t1) = (range.start / g.row_len, (range.end - 1) / g.row_len);
        assert!(
            t0 == t1,
            "wavefront violation: CTB ({row}, {col}) accesses {table}[{}..{}], spanning table rows {t0}..={t1}",
            range.start,
            range.end,
        );
    }
}
