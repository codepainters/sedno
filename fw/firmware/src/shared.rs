//! State that tasks publish for each other, without messaging.
//!
//! The storage and WiFi tasks own the card and the network. They write a
//! snapshot of their state here, and the UI task and HTTP handlers read it.
//! Readers therefore never send a request to the owning task, or wait for the
//! card or the network: they get the latest published state.
//!
//! Commands go the other way, as messages to the owning task (`StorageControl`,
//! `WifiControl`).

use sedno_core::api::Status;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::Mutex;

#[derive(Default)]
pub struct SharedState {
    /// Most of what `/api/status` returns: the card and drives from the storage
    /// task, the WiFi state from the WiFi task.
    pub status: Mutex<Status>,
    /// Bumped on every disk operation from the host, for the activity LED.
    pub disk_activity: AtomicU32,
    /// A firmware update is being written, for the LEDs.
    pub updating: AtomicBool,
}

pub fn now_ms() -> u64 {
    // SAFETY: no preconditions.
    (unsafe { esp_idf_svc::sys::esp_timer_get_time() } / 1000) as u64
}
