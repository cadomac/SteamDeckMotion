//! HID device access for Steam Deck IMU.
//!
//! Opens the Steam Deck Controls HID device (VID 0x28de, PID 0x1205, interface 2)
//! and provides blocking read of 64-byte frames.

use hidapi::HidApi;
use std::sync::Mutex;

const STEAM_DECK_VID: u16 = 0x28de;
const STEAM_DECK_PID: u16 = 0x1205;
const STEAM_DECK_INTERFACE: i32 = 2;
const FRAME_LEN: usize = 64;
const READ_TIMEOUT_MS: i32 = 8; // ~2x 4000us scan period

/// Wrapper around hidapi device for Steam Deck.
pub struct SteamDeckHid {
    device: Mutex<hidapi::HidDevice>,
}

impl SteamDeckHid {
    /// Read one 64-byte frame. Blocks until data is available or timeout.
    /// Returns number of bytes read, or error.
    pub fn read_frame(&self, buf: &mut [u8]) -> Result<usize, hidapi::HidError> {
        assert!(buf.len() >= FRAME_LEN);
        let mut device = self.device.lock().unwrap();
        let n = device.read_timeout(buf, READ_TIMEOUT_MS)?;
        Ok(n)
    }
}

/// Open the Steam Deck Controls HID device on interface 2 (motion data).
pub fn open_steam_deck_hid() -> Result<SteamDeckHid, Box<dyn std::error::Error + Send + Sync>> {
    let api = HidApi::new().map_err(|e| format!("HIDAPI init failed: {}", e))?;

    // Enumerate devices and find the one with matching interface number
    let device_info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == STEAM_DECK_VID
                && d.product_id() == STEAM_DECK_PID
                && d.interface_number() == STEAM_DECK_INTERFACE
        })
        .ok_or_else(|| {
            format!(
                "Steam Deck Controls HID device not found (VID {:04x} PID {:04x} interface {})",
                STEAM_DECK_VID, STEAM_DECK_PID, STEAM_DECK_INTERFACE
            )
        })?;

    let device = device_info
        .open_device(&api)
        .map_err(|e| format!("Failed to open Steam Deck HID: {}", e))?;

    device.set_blocking_mode(true).map_err(|e| {
        format!("Failed to set blocking mode: {}", e)
    })?;

    Ok(SteamDeckHid {
        device: Mutex::new(device),
    })
}
