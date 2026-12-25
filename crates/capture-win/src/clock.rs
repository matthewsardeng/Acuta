#[cfg(not(target_os = "windows"))]
use crate::source::{CapturedFrameView, FrameMetadata};
#[cfg(not(target_os = "windows"))]
use std::sync::OnceLock;
#[cfg(not(target_os = "windows"))]
use std::time::Instant;

#[cfg(not(target_os = "windows"))]
fn monotonic_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

#[cfg(not(target_os = "windows"))]
pub fn qpc_freq() -> u64 {
    1_000_000_000
}

#[cfg(not(target_os = "windows"))]
pub fn qpc_now() -> i64 {
    let elapsed = monotonic_epoch().elapsed().as_nanos();
    elapsed.min(i64::MAX as u128) as i64
}

#[cfg(not(target_os = "windows"))]
pub fn windows_build_number() -> u32 {
    0
}

#[cfg(not(target_os = "windows"))]
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    metadata: FrameMetadata,
    bgra: Vec<u8>,
    row_pitch: u32,
}

#[cfg(not(target_os = "windows"))]
impl CapturedFrame {
    pub fn new(metadata: FrameMetadata, bgra: Vec<u8>, row_pitch: u32) -> Self {
        Self {
            metadata,
            bgra,
            row_pitch,
        }
    }

    pub fn bgra_bytes(&self) -> &[u8] {
        &self.bgra
    }

    pub fn row_pitch(&self) -> u32 {
        self.row_pitch
    }
}

#[cfg(not(target_os = "windows"))]
impl CapturedFrameView for CapturedFrame {
    fn metadata(&self) -> FrameMetadata {
        self.metadata
    }
}
