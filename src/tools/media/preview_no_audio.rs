#![allow(clippy::unused_self)]

use std::sync::Arc;

use anyhow::Result;

pub(super) struct Feed;

impl Feed {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(super) fn push(&self, _block: &[f32]) {}

    pub(super) const fn buffered_seconds(&self, _rate: u32) -> f64 {
        f64::INFINITY
    }

    pub(super) fn finish(&self) {}
}

pub(super) struct Output;

impl Output {
    pub(super) fn start(_feed: Arc<Feed>, _rate: u32, _gain: f32) -> Result<Self> {
        Err(crate::spec::unsupported(format!(
            "audio output is not available on {}",
            std::env::consts::OS
        )))
    }

    pub(super) fn set_gain(&self, _gain: f32) {}

    pub(super) const fn played_seconds(&self) -> Option<f64> {
        None
    }

    pub(super) const fn starved(&self) -> u32 {
        0
    }
}
