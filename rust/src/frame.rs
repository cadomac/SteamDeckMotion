//! Safe parsing of Steam Deck HID frames.
//!
//! Validates frame length before any cast to avoid undefined behavior.

use std::mem::size_of;

/// Steam Deck HID frame size (bytes)
pub const FRAME_LEN: usize = 64;

/// Steam Deck HID frame structure (matches C++ SdHidFrame layout).
/// Layout must match the 64-byte HID report from Steam Deck Controls.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SdHidFrame {
    pub header: u32,
    pub increment: u32,
    pub buttons1: u32,
    pub buttons2: u32,
    pub left_trackpad_x: i16,
    pub left_trackpad_y: i16,
    pub right_trackpad_x: i16,
    pub right_trackpad_y: i16,
    pub accel_axis_right_to_left: i16,
    pub accel_axis_top_to_bottom: i16,
    pub accel_axis_front_to_back: i16,
    pub gyro_axis_right_to_left: i16,
    pub gyro_axis_top_to_bottom: i16,
    pub gyro_axis_front_to_back: i16,
    pub unknown1: i16,
    pub unknown2: i16,
    pub unknown3: i16,
    pub unknown4: i16,
    pub l2_analog: i16,
    pub r2_analog: i16,
    pub left_stick_x: i16,
    pub left_stick_y: i16,
    pub right_stick_x: i16,
    pub right_stick_y: i16,
    pub left_trackpad_push_force: i16,
    pub right_trackpad_push_force: i16,
    pub left_stick_touch_coverage: i16,
    pub right_stick_touch_coverage: i16,
}

impl SdHidFrame {
    /// Parse a byte slice into SdHidFrame.
    /// Returns None if the slice is too short (safe - no UB).
    pub fn from_bytes(data: &[u8]) -> Option<&SdHidFrame> {
        if data.len() < size_of::<SdHidFrame>() {
            return None;
        }
        // SAFETY: We verified data.len() >= size_of::<SdHidFrame>().
        // The struct is repr(C) and matches the HID report layout.
        let ptr = data.as_ptr() as *const SdHidFrame;
        Some(unsafe { &*ptr })
    }

    /// Header byte 0xDD indicates no gyro data available.
    /// Fixed from C++ bug: (frame.Header & 0xFF) == 0xDD
    #[inline(always)]
    pub fn has_no_gyro(&self) -> bool {
        (self.header & 0xFF) == 0xDD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_is_64() {
        assert_eq!(size_of::<SdHidFrame>(), FRAME_LEN);
    }

    #[test]
    fn from_bytes_too_short() {
        let short = [0u8; 32];
        assert!(SdHidFrame::from_bytes(&short).is_none());
    }

    #[test]
    fn from_bytes_valid() {
        let mut buf = [0u8; 64];
        buf[0] = 0xDD; // header low byte
        let frame = SdHidFrame::from_bytes(&buf).unwrap();
        assert!(frame.has_no_gyro());
    }
}
