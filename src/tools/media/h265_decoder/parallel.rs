use std::ops::Range;

use crate::tools::media::h265_decoder::shared::SharedTable;

pub(crate) type Band<'a, P> = [(&'a mut [P], usize); 3];

pub(crate) fn split_units(units: usize, threads: usize) -> Vec<Range<usize>> {
    let n = threads.clamp(1, units.max(1));
    (0..n)
        .map(|i| units * i / n..units * (i + 1) / n)
        .filter(|r| !r.is_empty())
        .collect()
}

pub(crate) fn for_each_band<P, F>(
    planes: &mut [SharedTable<P>; 3],
    strides: [usize; 3],
    starts: &[[usize; 3]],
    work: F,
) where
    P: Send,
    F: Fn(usize, Band<'_, P>) + Sync,
{
    let mut cut: Vec<std::vec::IntoIter<&mut [P]>> = planes
        .iter_mut()
        .enumerate()
        .map(|(p, plane)| {
            let len = plane.len();
            let mut cuts: Vec<usize> = starts
                .iter()
                .map(|s| (s[p] * strides[p]).min(len))
                .collect();
            cuts.push(len);
            plane.split_mut(&cuts).into_iter()
        })
        .collect();
    let mut bands: Vec<Band<'_, P>> = starts
        .iter()
        .map(|start| {
            std::array::from_fn(|p| (cut[p].next().expect("one slice per band"), start[p]))
        })
        .collect();
    if bands.len() == 1 {
        let band = bands.pop().unwrap();
        work(0, band);
        return;
    }
    std::thread::scope(|s| {
        let work = &work;
        let mut iter = bands.into_iter().enumerate();
        let first = iter.next();
        for (i, band) in iter {
            s.spawn(move || work(i, band));
        }
        if let Some((i, band)) = first {
            work(i, band);
        }
    });
}

type Job = Box<dyn FnOnce() + Send>;

pub(crate) struct ThreadPool {
    jobs: Option<std::sync::mpsc::Sender<Job>>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl ThreadPool {
    pub(crate) fn new(threads: usize, name: &str) -> Self {
        let (jobs, receiver) = std::sync::mpsc::channel::<Job>();
        let receiver = std::sync::Arc::new(std::sync::Mutex::new(receiver));
        let workers = (0..threads.max(1))
            .map(|_| {
                let receiver = std::sync::Arc::clone(&receiver);
                std::thread::Builder::new()
                    .name(name.to_string())
                    .spawn(move || {
                        loop {
                            let job = receiver.lock().unwrap().recv();
                            match job {
                                Ok(job) => job(),
                                Err(_) => break,
                            }
                        }
                    })
                    .expect("spawn a worker thread")
            })
            .collect();
        Self {
            jobs: Some(jobs),
            workers,
        }
    }

    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> TaskHandle<T> {
        let (result, receiver) = std::sync::mpsc::channel();
        let job: Job = Box::new(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            let _ = result.send(r);
        });
        self.jobs
            .as_ref()
            .expect("pool alive")
            .send(job)
            .expect("worker threads alive");
        TaskHandle {
            receiver,
            result: None,
        }
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        drop(self.jobs.take());
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

pub(crate) struct TaskHandle<T> {
    receiver: std::sync::mpsc::Receiver<std::thread::Result<T>>,
    result: Option<std::thread::Result<T>>,
}

impl<T> TaskHandle<T> {
    pub(crate) fn is_finished(&mut self) -> bool {
        if self.result.is_none()
            && let Ok(r) = self.receiver.try_recv()
        {
            self.result = Some(r);
        }
        self.result.is_some()
    }

    pub(crate) fn join(mut self) -> std::thread::Result<T> {
        match self.result.take() {
            Some(r) => r,
            None => self
                .receiver
                .recv()
                .unwrap_or_else(|_| Err(Box::new("worker thread lost"))),
        }
    }
}
