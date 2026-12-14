use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

pub(crate) struct SharedPlane {
    data: Box<UnsafeCell<[u8]>>,
}

unsafe impl Sync for SharedPlane {}

impl SharedPlane {
    pub(crate) fn from_vec(v: Vec<u8>) -> Self {
        let raw: *mut [u8] = Box::into_raw(v.into_boxed_slice());
        let data = unsafe { Box::from_raw(raw as *mut UnsafeCell<[u8]>) };
        Self { data }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.data.get().len()
    }

    #[inline]
    pub(crate) unsafe fn prefix(&self, len: usize) -> &[u8] {
        debug_assert!(len <= self.len());
        core::slice::from_raw_parts(self.data.get() as *const u8, len)
    }

    #[inline]
    pub(crate) unsafe fn write(&self, at: usize, src: &[u8]) {
        debug_assert!(at + src.len() <= self.len());
        core::ptr::copy_nonoverlapping(
            src.as_ptr(),
            (self.data.get() as *mut u8).add(at),
            src.len(),
        );
    }

    #[inline]
    pub(crate) unsafe fn fill(&self, at: usize, len: usize, value: u8) {
        debug_assert!(at + len <= self.len());
        core::ptr::write_bytes((self.data.get() as *mut u8).add(at), value, len);
    }
}

pub(crate) struct RowProgress {
    rows: AtomicU32,
    total: u32,
    #[cfg(feature = "std")]
    lock: std::sync::Mutex<()>,
    #[cfg(feature = "std")]
    cv: std::sync::Condvar,
}

impl RowProgress {
    fn with_rows(rows: u32, total: u32) -> Self {
        Self {
            rows: AtomicU32::new(rows),
            total,
            #[cfg(feature = "std")]
            lock: std::sync::Mutex::new(()),
            #[cfg(feature = "std")]
            cv: std::sync::Condvar::new(),
        }
    }

    pub(crate) fn complete(total: u32) -> Self {
        Self::with_rows(total, total)
    }

    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) fn start(total: u32) -> Self {
        Self::with_rows(0, total)
    }

    #[inline]
    pub(crate) fn total(&self) -> u32 {
        self.total
    }

    #[inline]
    pub(crate) fn rows(&self) -> u32 {
        self.rows.load(Ordering::Acquire)
    }

    #[inline]
    pub(crate) fn wait(&self, need: u32) -> u32 {
        let need = need.min(self.total);
        let rows = self.rows();
        if rows >= need {
            return rows;
        }
        self.wait_slow(need)
    }

    #[cold]
    fn wait_slow(&self, need: u32) -> u32 {
        #[cfg(feature = "std")]
        {
            let mut guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let rows = self.rows();
                if rows >= need {
                    return rows;
                }
                guard = self.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
        }
        #[cfg(not(feature = "std"))]
        loop {
            let rows = self.rows();
            if rows >= need {
                return rows;
            }
            core::hint::spin_loop();
        }
    }

    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) fn publish(&self, rows: u32) {
        self.rows.store(rows.min(self.total), Ordering::Release);
        #[cfg(feature = "std")]
        {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.cv.notify_all();
        }
    }
}
