mod boot;
mod build_info;
mod control;
mod http;
mod link;
mod setup;
mod shared;
mod storage;
mod task;
mod ui;
mod update;
mod wifi;

use esp_idf_svc::sys;
use link::Link;
use log::info;
use std::time::Duration;

fn log_system_info() {
    let mut flash_size = 0u32;
    // SAFETY: a null chip selects the main flash; the out pointer is valid.
    unsafe { sys::esp_flash_get_size(core::ptr::null_mut(), &mut flash_size) };
    // SAFETY: plain query functions with no preconditions.
    let (heap, psram) = unsafe {
        (
            sys::esp_get_free_heap_size(),
            sys::heap_caps_get_total_size(sys::MALLOC_CAP_SPIRAM),
        )
    };
    info!(
        "Sedno {} built {}: flash {} KiB, free heap {} KiB, PSRAM {} KiB",
        build_info::VERSION,
        build_info::BUILD_TIME,
        flash_size / 1024,
        heap / 1024,
        psram / 1024
    );
}

/// The only thread on core 1, so the link timing isn't disturbed.
const FDC_TASK: task::Task = task::Task {
    name: c"fdc",
    stack_size: 8192,
    priority: 10,
    core: esp_idf_svc::hal::cpu::Core::Core1,
};

fn main() -> anyhow::Result<()> {
    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::hal::peripherals::Peripherals;
    use esp_idf_svc::mdns::EspMdns;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use sedno_core::fdc::Fdc;
    use shared::SharedState;
    use std::sync::Arc;

    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    // First of all: the bus idle, so the greeting can go out as early as possible.
    let link = Link::new()?;
    log_system_info();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    let sysloop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    let shared_state = Arc::new(SharedState::default());
    let setup_mode = setup::take_setup_request();

    // In WiFi Setup Mode disk emulation doesn't run at all: the link stays idle
    // and the Meritum sees no station.
    let storage_control = if setup_mode {
        info!("WiFi Setup Mode, disk emulation suspended");
        None
    } else {
        // storage_io is passed to FDC for actual drive emulation, storage_control is accessed
        // by HostControl, HTTP interface and leds/button interface.
        let (storage_io, storage_control) = storage::start(
            shared_state.clone(),
            nvs.clone(),
            pins.gpio10,
            storage::SdPins {
                slot: peripherals.sdmmc1,
                clk: pins.gpio13,
                cmd: pins.gpio14,
                d0: pins.gpio12,
                d1: pins.gpio11,
                d2: pins.gpio47,
                d3: pins.gpio21,
            },
        )?;

        // HostControl implements Control interface - operations triggered from Sedno Menu
        // running on host - mounting/unmounting image, gettings status, listing drives and images.
        // Implementation simply delegates to storage and shared state.
        let control = control::HostControl::new(storage_control.clone(), shared_state.clone());

        task::spawn(&FDC_TASK, move || Fdc::new(link, storage_io, control).run())?;
        Some(storage_control)
    };

    // button and LEDs
    ui::start(
        shared_state.clone(),
        storage_control.clone(),
        pins.gpio40,
        pins.gpio41,
        pins.gpio42,
    )?;

    // start WiFi if enabled
    let wifi = wifi::start(peripherals.modem, sysloop, nvs, shared_state.clone(),
                           setup_mode)?;
    // start HTTP server if WiFi was enabled, configure mDNS
    let _server = wifi
        .map(|wifi| -> anyhow::Result<_> {
            let server = http::start(shared_state, storage_control, wifi)?;
            let mut mdns = EspMdns::take()?;
            mdns.set_hostname("sedno")?;
            mdns.add_service(None, "_http", "_tcp", 80, &[])?;
            Ok((server, mdns))
        })
        .transpose()?;

    // Everything started: a freshly installed firmware is marked valid, so the
    // bootloader stops being ready to roll back to the previous slot.
    // SAFETY: no preconditions; already valid firmware just returns OK.
    if let Err(e) = sys::esp!(unsafe { sys::esp_ota_mark_app_valid_cancel_rollback() }) {
        log::warn!("Can't mark the firmware valid: {e}");
    }

    log_system_info();
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
