//! The bit-banged Meritum link: two shift registers plus 8255 mode 1 handshakes,
//! see `req/dysk_hw.md`. All pins are below GPIO32, so one register covers them.

use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::sys;
use sedno_core::fdc::{HostLink, LinkError};
use std::time::Duration;

const IO_CLK: u32 = 8; // HC595 SRCLK + HC165 CLK
const O_DI: u32 = 7; // serial data into the HC595
const O_STRB: u32 = 19; // HC595 RCLK and, inverted, /STBA to the Meritum
const O_N_OE: u32 = 15; // HC595 output enable, active low, pulled up on the board
const I_ACK: u32 = 6;
const O_RST: u32 = 5; // pulls RESIN low through a BSS123

const I_DO: u32 = 18; // HC165 Q7, inverted on the board
const I_STRB: u32 = 16; // high while the HC165 /PL is low, so it can't shift
const O_ACK: u32 = 17;
const I_RST: u32 = 4;

const GPIO_OUT_W1TS: *mut u32 = 0x6000_4008 as *mut u32;
const GPIO_OUT_W1TC: *mut u32 = 0x6000_400C as *mut u32;
const GPIO_IN: *const u32 = 0x6000_403C as *const u32;

/// Register reads spent on each half of the shift clock. Each one is a bus access
/// taking tens of ns, enough for the shift registers and their inverters to settle.
const CLOCK_SETTLE_READS: u32 = 2;

/// Polls between clock checks, as reading the clock costs more than reading a pin.
const POLLS_PER_CLOCK_CHECK: u32 = 64;

const fn bit(pin: u32) -> u32 {
    1 << pin
}

#[inline(always)]
fn set(mask: u32) {
    // SAFETY: a write-only set register of the GPIO peripheral; pins are configured in `new`.
    unsafe { GPIO_OUT_W1TS.write_volatile(mask) }
}

#[inline(always)]
fn clear(mask: u32) {
    // SAFETY: as in `set`.
    unsafe { GPIO_OUT_W1TC.write_volatile(mask) }
}

#[inline(always)]
fn inputs() -> u32 {
    // SAFETY: reading the GPIO input register has no side effects.
    unsafe { GPIO_IN.read_volatile() }
}

#[inline(always)]
fn clock_settle() {
    for _ in 0..CLOCK_SETTLE_READS {
        inputs();
    }
}

fn now_us() -> i64 {
    // SAFETY: no preconditions.
    unsafe { sys::esp_timer_get_time() }
}

fn sleep_tick() {
    FreeRtos::delay_ms(1); // one tick at CONFIG_FREERTOS_HZ=1000
}

pub struct Link;

impl Link {
    /// Takes the pins and enables the bus with every line idle. Must run first
    /// during boot; GPIO19 is released from the USB pad by `gpio_config`.
    pub fn new() -> Result<Self, sys::EspError> {
        clear(bit(IO_CLK) | bit(O_DI) | bit(O_STRB) | bit(I_ACK) | bit(O_RST));
        set(bit(O_N_OE));
        let outputs = bit(IO_CLK) | bit(O_DI) | bit(O_STRB) | bit(O_N_OE) | bit(I_ACK) | bit(O_RST);
        let input_pins = bit(I_DO) | bit(I_STRB) | bit(O_ACK) | bit(I_RST);
        configure(outputs, sys::gpio_mode_t_GPIO_MODE_OUTPUT)?;
        configure(input_pins, sys::gpio_mode_t_GPIO_MODE_INPUT)?;
        clear(bit(O_N_OE));
        Ok(Self)
    }

    /// Waits for `pin` to reach `level`. The reset line is checked on every poll.
    /// Returns LinkError::Timeout or LinkError:HostReset if unsuccessful.
    fn wait(&self, pin: u32, level: bool, timeout: Duration) -> Result<(), LinkError> {
        let start = now_us();
        let limit = timeout.as_micros() as i64;
        loop {
            for _ in 0..POLLS_PER_CLOCK_CHECK {
                let state = inputs();
                if state & bit(I_RST) != 0 {
                    return Err(LinkError::HostReset);
                }
                if (state & bit(pin) != 0) == level {
                    return Ok(());
                }
            }
            if now_us() - start >= limit {
                return Err(LinkError::Timeout);
            }
        }
    }

    /// Shifts one byte into the HC595, without latching it.
    fn shift_out(&self, byte: u8) {
        for i in (0..8).rev() {
            if byte >> i & 1 != 0 {
                set(bit(O_DI));
            } else {
                clear(bit(O_DI));
            }
            set(bit(IO_CLK));
            clock_settle();
            clear(bit(IO_CLK));
            clock_settle();
        }
    }

    /// Shifts one byte out of the HC165. Read-then-clock, MSB first.
    fn shift_in(&self) -> u8 {
        let mut value = 0;
        for _ in 0..8 {
            clock_settle();
            let bit_value = u8::from(inputs() & bit(I_DO) == 0);
            value = value << 1 | bit_value;
            set(bit(IO_CLK));
            clock_settle();
            clear(bit(IO_CLK));
        }
        value
    }

    /// Reads the strobe-to-ack part of a receive once the strobe is high.
    /// Shared by rx_byte() and rx_idle().
    fn finish_rx(&self) -> Result<u8, LinkError> {
        // When we get here, I_STRB is already checked high, and byte is
        // on the data lines.
        set(bit(I_ACK));
        // The HC165 stays in load mode until the strobe falls, so it must fall
        // (as a response to our I_ACK going high) before the first clock.
        let result = self
            .wait(I_STRB, false, ACK_RESPONSE_TIMEOUT)
            .map(|()| self.shift_in());
        // Then clear I_ACK, we are done.
        clear(bit(I_ACK));
        result
    }
}

/// The Meritum's 8255 drops the strobe within about 350 ns of the ack.
const ACK_RESPONSE_TIMEOUT: Duration = Duration::from_millis(100);

impl HostLink for Link {
    /// Receives a byte from Meritum with timeout. See rx_idle() for
    /// a version that waits for I_STRB indefinitely.
    fn rx_byte(&mut self, timeout: Duration) -> Result<u8, LinkError> {
        self.wait(I_STRB, true, timeout)?;
        self.finish_rx()
    }

    fn tx_byte(&mut self, byte: u8, timeout: Duration) -> Result<(), LinkError> {
        // Wait for the host to be ready.
        self.wait(O_ACK, true, timeout)?;
        self.shift_out(byte);
        set(bit(O_STRB)); // latches the HC595 and asserts /STBA
        let result = self.wait(O_ACK, false, timeout);
        // The Meritum's 8255 only flags the byte to its CPU once the strobe ends.
        clear(bit(O_STRB));
        result
    }

    fn rx_idle(&mut self) -> Result<u8, LinkError> {
        loop {
            let state = inputs();
            if state & bit(I_RST) != 0 {
                return Err(LinkError::HostReset);
            }
            if state & bit(I_STRB) != 0 {
                return self.finish_rx();
            }
            sleep_tick(); // one check per tick, core 1 idles in between
        }
    }

    fn wait_reset_asserted(&mut self) {
        while inputs() & bit(I_RST) == 0 {
            sleep_tick();
        }
    }

    fn wait_reset_released(&mut self) {
        while inputs() & bit(I_RST) != 0 {
            sleep_tick();
        }
    }

    fn reset_host(&mut self) {
        reset_host();
    }
}

/// How long `reset_host` holds the Meritum's `RESIN` low.
const RESET_PULSE: Duration = Duration::from_millis(100);

/// Resets the Meritum by pulsing `O_RST`. Safe from any task: the set and clear
/// registers touch only this pin, and the FDC task only reads it, through
/// `I_RST`, which makes it start a new session. `Link::new` must have run.
pub fn reset_host() {
    set(bit(O_RST));
    std::thread::sleep(RESET_PULSE);
    clear(bit(O_RST));
}

/// Sets all pins in `mask` to `mode`, without pulls.
fn configure(mask: u32, mode: sys::gpio_mode_t) -> Result<(), sys::EspError> {
    let config = sys::gpio_config_t {
        pin_bit_mask: u64::from(mask),
        mode,
        pull_up_en: sys::gpio_pullup_t_GPIO_PULLUP_DISABLE,
        pull_down_en: sys::gpio_pulldown_t_GPIO_PULLDOWN_DISABLE,
        intr_type: sys::gpio_int_type_t_GPIO_INTR_DISABLE,
    };
    // SAFETY: the config is valid for the duration of the call.
    sys::esp!(unsafe { sys::gpio_config(&config) })
}
