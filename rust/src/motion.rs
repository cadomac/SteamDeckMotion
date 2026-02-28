//! Motion data conversion and JSON serialization.
//!
//! Converts Steam Deck HID frames to SimpleMotionData with correct
//! "no gyro" header check: (frame.Header & 0xFF) == 0xDD.

use crate::frame::SdHidFrame;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

const ACC_1G: f32 = 0x4000 as f32;
const GYRO_1DEGPERSEC: f32 = 16.0;
const GYRO_DEADZONE: i16 = 8;
const ACCEL_SMOOTH: i16 = 0x1FF;

/// Motion data matching the JSON format from the C++ service.
#[derive(Debug, Clone, Serialize)]
pub struct SimpleMotionData {
    pub timestamp: u64,
    pub accel: AccelData,
    pub gyro: GyroData,
    #[serde(rename = "frameId")]
    pub frame_id: u32,
    pub magnitude: MagnitudeData,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccelData {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct GyroData {
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MagnitudeData {
    pub accel: f32,
    pub gyro: f32,
}

/// State for accelerometer smoothing (carried across frames)
#[derive(Default)]
pub struct SmoothState {
    pub last_accel_rtl: f32,
    pub last_accel_ftb: f32,
    pub last_accel_ttb: f32,
}

fn smooth_accel(last: &mut f32, curr: i16) -> f32 {
    let curr_f = curr as f32;
    if (curr as i32 - *last as i32).abs() < ACCEL_SMOOTH as i32 {
        *last = *last * 0.95 + curr_f * 0.05;
    } else {
        *last = curr_f;
    }
    *last / ACC_1G
}

fn apply_gyro_deadzone(v: i16) -> i16 {
    if v > -GYRO_DEADZONE && v < GYRO_DEADZONE {
        0
    } else {
        v
    }
}

/// Convert HID frame to SimpleMotionData.
/// Uses correct (header & 0xFF) == 0xDD for no-gyro check.
pub fn frame_to_motion(
    frame: &SdHidFrame,
    frame_id: u32,
    smooth: &mut SmoothState,
) -> SimpleMotionData {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64;

    let accel_x = -smooth_accel(&mut smooth.last_accel_rtl, frame.accel_axis_right_to_left);
    let accel_y = -smooth_accel(&mut smooth.last_accel_ftb, frame.accel_axis_front_to_back);
    let accel_z = smooth_accel(&mut smooth.last_accel_ttb, frame.accel_axis_top_to_bottom);

    let (gyro_pitch, gyro_yaw, gyro_roll) = if frame.has_no_gyro() {
        (0.0, 0.0, 0.0)
    } else {
        let rtl = apply_gyro_deadzone(frame.gyro_axis_right_to_left);
        let ftb = apply_gyro_deadzone(frame.gyro_axis_front_to_back);
        let ttb = apply_gyro_deadzone(frame.gyro_axis_top_to_bottom);
        (
            rtl as f32 / GYRO_1DEGPERSEC,
            -(ftb as f32) / GYRO_1DEGPERSEC,
            ttb as f32 / GYRO_1DEGPERSEC,
        )
    };

    let accel_mag = (accel_x * accel_x + accel_y * accel_y + accel_z * accel_z).sqrt();
    let gyro_mag = (gyro_pitch * gyro_pitch + gyro_yaw * gyro_yaw + gyro_roll * gyro_roll).sqrt();

    SimpleMotionData {
        timestamp,
        accel: AccelData {
            x: accel_x,
            y: accel_y,
            z: accel_z,
        },
        gyro: GyroData {
            pitch: gyro_pitch,
            yaw: gyro_yaw,
            roll: gyro_roll,
        },
        frame_id,
        magnitude: MagnitudeData {
            accel: accel_mag,
            gyro: gyro_mag,
        },
    }
}
