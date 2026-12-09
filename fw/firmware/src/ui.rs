//! The button and the LEDs.

use crate::boot;
use crate::setup;
use crate::shared::{now_ms, SharedState};
use crate::storage::StorageControl;
use crate::task::{self, Task};
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::gpio::{Gpio40, Gpio41, Gpio42, Input, Output, PinDriver, Pull};
use log::info;
use sedno_core::api::CardState;
use sedno_core::button::{Button, ButtonEvent};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const TASK: Task = Task {
    name: c"ui",
    stack_size: 4096,
    priority: 5,
    core: Core::Core0,
};
const TICK: Duration = Duration::from_millis(20);
/// Both LEDs blink together in WiFi Setup Mode: this long on, then this long off.
const SETUP_BLINK_MS: u64 = 500;
const UPDATE_BLINK_MS: u64 = 250;
/// Red blinks this fast, for `FAILED_MS`, when a short press couldn't mount the
/// boot image.
const FAILED_BLINK_MS: u64 = 100;
const FAILED_MS: u64 = 1000;

/// The button and LED pins, owned by the UI task.
struct Io {
    green: PinDriver<'static, Output>,
    red: PinDriver<'static, Output>,
    /// BTN1: active low, pulled up on the board.
    button: PinDriver<'static, Input>,
}

impl Io {
    fn leds(&mut self, green: bool, red: bool) {
        // Setting the level of an output pin can't fail.
        let _ = self.green.set_level(green.into());
        let _ = self.red.set_level(red.into());
    }

    fn pressed(&self) -> bool {
        self.button.is_low()
    }
}

/// Without storage, which is WiFi Setup Mode, the button is ignored.
/// StorageControl is used to request boot image after short press.
pub fn start(
    shared: Arc<SharedState>,
    storage: Option<StorageControl>,
    green: Gpio40<'static>,
    button: Gpio41<'static>,
    red: Gpio42<'static>,
) -> anyhow::Result<()> {
    let mut io = Io {
        green: PinDriver::output(green)?,
        red: PinDriver::output(red)?,
        button: PinDriver::input(button, Pull::Floating)?,
    };
    task::spawn(&TASK, move || match storage {
        Some(storage) => run(&mut io, shared, storage),
        None => run_setup(&mut io),
    })?;
    Ok(())
}

fn run(io: &mut Io, shared: Arc<SharedState>, storage: StorageControl) -> ! {
    let mut button = Button::default();
    let mut last_activity = 0;
    let mut failed_until = 0;
    loop {
        let now = now_ms();
        if shared.updating.load(Ordering::Relaxed) {
            // Red and green alternate while a firmware update is written. The
            // button is ignored.
            let phase = now / UPDATE_BLINK_MS % 2 == 0;
            io.leds(phase, !phase);
            std::thread::sleep(TICK);
            continue;
        }

        let event = button.update(io.pressed(), now);
        if event == Some(ButtonEvent::Long) {
            info!("Button held, restarting into WiFi Setup Mode");
            setup::request_setup_and_restart();
        }
        if event == Some(ButtonEvent::Short) && boot::boot_image(&storage).is_err() {
            failed_until = now_ms() + FAILED_MS;
        }
        if now < failed_until {
            io.leds(false, now / FAILED_BLINK_MS % 2 == 0);
            std::thread::sleep(TICK);
            continue;
        }

        let card = shared.status.lock().unwrap().card;
        let activity = shared.disk_activity.load(Ordering::Relaxed);
        let busy = activity != last_activity;
        last_activity = activity;
        io.leds(card == CardState::Ready && !busy, card != CardState::Ready);
        std::thread::sleep(TICK);
    }
}

/// Setup mode ends only when the configuration is saved, so the button is ignored.
fn run_setup(io: &mut Io) -> ! {
    loop {
        let on = now_ms() / SETUP_BLINK_MS % 2 == 0;
        io.leds(on, on);
        std::thread::sleep(TICK);
    }
}
