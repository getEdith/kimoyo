use std::num::NonZeroUsize;

pub fn threads() -> usize {
    std::env::var("KIMOYO_THREADS")
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|threads| *threads > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, NonZeroUsize::get))
}

pub fn workers(jobs: usize) -> usize {
    threads().min(jobs).max(1)
}
