//! HID read pipeline: reads frames, parses, converts to motion, updates shared state.

use crate::frame::{SdHidFrame, FRAME_LEN};
use crate::hid::SteamDeckHid;
use crate::motion::{self, SimpleMotionData, SmoothState};
use std::sync::Arc;
use std::sync::RwLock;

/// Shared state for latest motion data (read by HTTP/WS and UDP).
pub struct MotionState {
    inner: RwLock<Option<SimpleMotionData>>,
}

impl MotionState {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(None),
        }
    }

    pub fn get(&self) -> Option<SimpleMotionData> {
        self.inner.read().unwrap().clone()
    }

    pub fn set(&self, data: SimpleMotionData) {
        *self.inner.write().unwrap() = Some(data);
    }
}

/// HID read loop: blocks on HID read, parses, converts, updates state.
/// Runs via spawn_blocking since HID read is blocking.
pub async fn hid_read_loop(
    hid: Arc<SteamDeckHid>,
    state: Arc<MotionState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut buf = [0u8; FRAME_LEN];
    let mut frame_id: u32 = 0;
    let mut smooth = SmoothState::default();

    loop {
        let (n, buf_copy) = tokio::task::spawn_blocking({
            let hid = Arc::clone(&hid);
            let mut buf = buf;
            move || -> Result<(usize, [u8; FRAME_LEN]), hidapi::HidError> {
                let n = hid.read_frame(&mut buf)?;
                Ok((n, buf))
            }
        })
        .await
        .map_err(|e| format!("spawn_blocking join: {}", e))?
        .map_err(|e| format!("HID read: {}", e))?;

        buf = buf_copy;

        if n < FRAME_LEN {
            continue;
        }

        if let Some(frame) = SdHidFrame::from_bytes(&buf) {
            frame_id = frame_id.wrapping_add(1);
            let motion = motion::frame_to_motion(frame, frame_id, &mut smooth);
            state.set(motion);
        }
    }
}
