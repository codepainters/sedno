//! WiFi Setup Mode is requested across a reboot. The request lives in RTC memory,
//! which survives a software reset but not a power cycle, so cutting the power
//! leaves setup mode without saving anything.

use esp_idf_svc::hal::reset;
use std::sync::atomic::{AtomicU32, Ordering};

/// RTC memory holds garbage after power-on, so only this value counts as a request.
const MAGIC: u32 = 0x5E70_5E70;

/// Not initialised at boot: ESP-IDF's linker script places `.rtc_noinit` there.
#[link_section = ".rtc_noinit"]
static SETUP_REQUEST: AtomicU32 = AtomicU32::new(0);

/// True if the previous run asked for setup mode. Clears the request, so any later
/// reset, including the one after saving, returns to normal operation.
pub fn take_setup_request() -> bool {
    SETUP_REQUEST.swap(0, Ordering::Relaxed) == MAGIC
}

pub fn request_setup_and_restart() -> ! {
    SETUP_REQUEST.store(MAGIC, Ordering::Relaxed);
    restart()
}

pub fn restart() -> ! {
    reset::restart()
}
