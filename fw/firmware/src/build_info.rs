//! What this build is: version and build time from `build.rs`, also published in
//! the ESP-IDF app descriptor, where `make_fw.py` reads them from the image.

use esp_idf_svc::sys;

pub const VERSION: &str = env!("SEDNO_VERSION");

/// Unix seconds, UTC. Together with `VERSION` it identifies a build.
pub const BUILD_TIME: u64 = parse_u64(env!("SEDNO_BUILD_TIME"));

const fn parse_u64(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut value = 0;
    let mut i = 0;
    while i < bytes.len() {
        assert!(bytes[i].is_ascii_digit());
        value = value * 10 + (bytes[i] - b'0') as u64;
        i += 1;
    }
    value
}

const fn c_string<const N: usize>(s: &str) -> [core::ffi::c_char; N] {
    let bytes = s.as_bytes();
    assert!(bytes.len() < N, "doesn't fit the app descriptor");
    let mut out = [0; N];
    let mut i = 0;
    while i < bytes.len() {
        out[i] = bytes[i] as _;
        i += 1;
    }
    out
}

/// Replaces ESP-IDF's application descriptor, a weak symbol defined in
/// `esp_app_desc.c`. The descriptor is always at offset 0x20 of the application
/// image, so also of the OTA slot holding it.
///
/// We replace it to put our own version and build date and time in it. The C
/// default is compiled only when esp-idf-sys reruns the ESP-IDF CMake build
/// (after sdkconfig or ESP-IDF settings change), not on a normal `cargo build`.
/// So both its version (`git describe` at that time) and its date and time
/// (`__DATE__`, `__TIME__`) would be stale.
///
/// `make_fw.py` reads the version and build time from this descriptor to write
/// the update file's header, so the header always matches `VERSION` and
/// `BUILD_TIME`, which the running firmware compares it with.
///
/// The project name is the crate's; the remaining fields mirror what
/// `esp_app_desc.c` fills in from the same sdkconfig and ESP-IDF version.
#[no_mangle]
#[used]
#[link_section = ".rodata_desc"]
#[allow(non_upper_case_globals)]
pub static esp_app_desc: sys::esp_app_desc_t = sys::esp_app_desc_t {
    magic_word: sys::ESP_APP_DESC_MAGIC_WORD,
    secure_version: 0,
    reserv1: [0; 2],
    version: c_string(VERSION),
    project_name: c_string(env!("CARGO_PKG_NAME")),
    time: c_string(env!("SEDNO_BUILD_CLOCK")),
    date: c_string(env!("SEDNO_BUILD_DATE")),
    idf_ver: c_string(sys::const_format::formatcp!(
        "v{}.{}.{}",
        sys::ESP_IDF_VERSION_MAJOR,
        sys::ESP_IDF_VERSION_MINOR,
        sys::ESP_IDF_VERSION_PATCH
    )),
    app_elf_sha256: [0; 32],
    min_efuse_blk_rev_full: sys::CONFIG_ESP_EFUSE_BLOCK_REV_MIN_FULL as u16,
    max_efuse_blk_rev_full: sys::CONFIG_ESP_EFUSE_BLOCK_REV_MAX_FULL as u16,
    mmu_page_size: sys::CONFIG_MMU_PAGE_SIZE.trailing_zeros() as u8,
    reserv3: [0; 3],
    reserv2: [0; 18],
};
