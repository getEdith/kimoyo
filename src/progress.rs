use std::cell::RefCell;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;

#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the call was cancelled")
    }
}

impl std::error::Error for Cancelled {}

pub type Notify = Arc<dyn Fn(f64, Option<f64>, Option<&str>) + Send + Sync>;

#[derive(Clone)]
pub struct Reporter {
    cancel: Arc<AtomicBool>,
    notify: Option<Notify>,
}

impl Reporter {
    pub fn new(cancel: Arc<AtomicBool>, notify: Option<Notify>) -> Self {
        Self { cancel, notify }
    }
}

const INTERVAL: Duration = Duration::from_millis(250);

thread_local! {
    static CURRENT: RefCell<Option<Reporter>> = const { RefCell::new(None) };
}

pub fn scope<T>(reporter: Reporter, run: impl FnOnce() -> T) -> T {
    let previous = CURRENT.with(|current| current.borrow_mut().replace(reporter));
    let result = run();
    CURRENT.with(|current| *current.borrow_mut() = previous);
    result
}

fn reporter() -> Option<Reporter> {
    CURRENT.with(|current| current.borrow().clone())
}

pub fn muted() -> Reporter {
    reporter().map_or_else(
        || Reporter::new(Arc::default(), None),
        |reporter| Reporter {
            notify: None,
            ..reporter
        },
    )
}

pub struct Tracker {
    reporter: Option<Reporter>,
    total: u64,
    label: String,
    done: AtomicU64,
    last: Mutex<Option<Instant>>,
}

impl Tracker {
    pub fn new(total: u64, label: impl Into<String>) -> Self {
        Self {
            reporter: reporter(),
            total,
            label: label.into(),
            done: AtomicU64::new(0),
            last: Mutex::new(None),
        }
    }

    pub fn cancelled(&self) -> bool {
        self.reporter
            .as_ref()
            .is_some_and(|reporter| reporter.cancel.load(Ordering::Relaxed))
    }

    pub fn advance(&self, count: u64) -> Result<()> {
        let Some(reporter) = &self.reporter else {
            return Ok(());
        };
        if reporter.cancel.load(Ordering::Relaxed) {
            return Err(anyhow::Error::new(Cancelled));
        }
        let done = self.done.fetch_add(count, Ordering::Relaxed) + count;
        let Some(notify) = &reporter.notify else {
            return Ok(());
        };
        let now = Instant::now();
        {
            let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            let finished = self.total > 0 && done >= self.total;
            if !finished && last.is_some_and(|last| now.duration_since(last) < INTERVAL) {
                return Ok(());
            }
            *last = Some(now);
        }
        let message = if self.total > 0 {
            format!("{done} of {} {}", self.total, self.label)
        } else {
            format!("{done} {}", self.label)
        };
        notify(
            done as f64,
            (self.total > 0).then_some(self.total as f64),
            Some(&message),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn tracker_counts_across_threads() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let cancel = Arc::new(AtomicBool::new(false));
        let notify: Notify = Arc::new(move |done, total, message| {
            sink.lock()
                .unwrap()
                .push((done, total, message.map(str::to_owned)));
        });
        let reporter = Reporter::new(Arc::clone(&cancel), Some(notify));
        let tracker = scope(reporter, || Tracker::new(4, "frames"));
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| tracker.advance(1).unwrap());
            }
        });
        let seen = seen.lock().unwrap();
        assert!(seen.contains(&(4.0, Some(4.0), Some("4 of 4 frames".to_owned()))));
        cancel.store(true, Ordering::Relaxed);
        assert!(tracker.advance(1).is_err());
        assert!(Tracker::new(1, "x").advance(1).is_ok());
    }
}
