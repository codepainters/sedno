//! Firmware update from `sedno_fw.bin` in the card's root, checked once at boot.
//! The file format is in `sedno_core::update`; `fw/tools/make_fw.py` writes it.
//!
//! Afterwards the file is renamed to say what happened: `.ok` (installed), `.skip`
//! (this build is already running) or `.bad` (invalid or corrupt).

use crate::build_info::{BUILD_TIME, VERSION};
use crate::shared::SharedState;
use esp_idf_svc::ota::EspOta;
use esp_idf_svc::sys;
use log::{error, info, warn};
use sedno_core::update::{Crc32, Header, HEADER_SIZE};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::sync::atomic::Ordering;

const FW_BIN_PATH: &str = "/sdcard/sedno_fw.bin";
const RENAMED: &str = "/sdcard/sedno_fw";
const CHUNK: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Written and activated: the caller restarts.
    Installed,
    /// The running build: nothing to do.
    Same,
    /// Invalid header, wrong size, CRC mismatch or an image ESP-IDF rejects.
    Bad,
    /// Flash or OTA failure that isn't the file's fault. The file stays as it
    /// is, so the next boot tries again.
    Failed,
}

/// Returns true when a new firmware was installed and activated. The caller
/// must then unmount the card and restart.
pub fn check_card(shared: &SharedState) -> bool {
    let mut file = match File::open(FW_BIN_PATH) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return false,
        Err(e) => {
            warn!("Can't open {FW_BIN_PATH}: {e}");
            return false;
        }
    };
    let outcome = check(&mut file, shared);
    drop(file);
    let extension = match outcome {
        Outcome::Installed => "ok",
        Outcome::Same => "skip",
        Outcome::Bad => "bad",
        Outcome::Failed => return false,
    };
    rename(extension);
    outcome == Outcome::Installed
}

fn check(file: &mut File, shared: &SharedState) -> Outcome {
    let mut bytes = [0; HEADER_SIZE];
    if file.read_exact(&mut bytes).is_err() {
        warn!("Update file too short");
        return Outcome::Bad;
    }
    let header = match Header::parse(&bytes, slot_size()) {
        Ok(header) => header,
        Err(e) => {
            warn!("Update file invalid: {e:?}");
            return Outcome::Bad;
        }
    };
    info!(
        "Update file: {} built {}, running {VERSION} built {BUILD_TIME}",
        header.version, header.build_time
    );
    if header.is_same_build(VERSION, BUILD_TIME) {
        info!("That build is already running");
        return Outcome::Same;
    }
    let expected = HEADER_SIZE as u64 + u64::from(header.image_size);
    match file.metadata() {
        Ok(m) if m.len() == expected => {}
        Ok(m) => {
            warn!(
                "Update file is {} bytes, the header says {expected}",
                m.len()
            );
            return Outcome::Bad;
        }
        Err(e) => {
            warn!("Can't read the update file: {e}");
            return Outcome::Failed;
        }
    }
    shared.updating.store(true, Ordering::Relaxed);
    let outcome = install(file, &header);
    shared.updating.store(false, Ordering::Relaxed);
    outcome
}

/// Writes the image to the other OTA slot, checking its CRC on the way. Dropping
/// the update before it's finished aborts it, so the running slot stays active.
fn install(file: &mut File, header: &Header) -> Outcome {
    info!("Installing {}", header.version);
    let size = header.image_size as usize;
    let mut ota = match EspOta::new() {
        Ok(ota) => ota,
        Err(e) => {
            error!("OTA unavailable: {e}");
            return Outcome::Failed;
        }
    };
    let mut update = match ota.initiate_update_with_known_size(size) {
        Ok(update) => update,
        Err(e) => {
            error!("Can't start the update: {e}");
            return Outcome::Failed;
        }
    };
    let mut crc = Crc32::default();
    let mut buf = vec![0; CHUNK];
    let mut left = size;
    while left > 0 {
        let chunk = &mut buf[..left.min(CHUNK)];
        if let Err(e) = file.read_exact(chunk) {
            warn!("Update file unreadable: {e}");
            return Outcome::Bad;
        }
        crc.update(chunk);
        if let Err(e) = update.write(chunk) {
            error!("Flash write failed: {e}");
            return Outcome::Failed;
        }
        left -= chunk.len();
    }
    if crc.finish() != header.image_crc {
        warn!("Update image CRC mismatch");
        return Outcome::Bad;
    }
    // `finish` validates the image, including its own SHA-256.
    let finished = match update.finish() {
        Ok(finished) => finished,
        Err(e) => {
            warn!("Update image rejected: {e}");
            return Outcome::Bad;
        }
    };
    if let Err(e) = finished.activate() {
        error!("Can't activate the new firmware: {e}");
        return Outcome::Failed;
    }
    info!("Installed {}", header.version);
    Outcome::Installed
}

/// The size of the slot an update goes into.
fn slot_size() -> u32 {
    // SAFETY: a null argument means "after the running partition"; the result is
    // null or points to the static partition table.
    let partition = unsafe { sys::esp_ota_get_next_update_partition(core::ptr::null()) };
    if partition.is_null() {
        return 0;
    }
    // SAFETY: checked for null above.
    unsafe { (*partition).size }
}

/// FAT can't rename onto an existing file, so a previous result goes first.
fn rename(extension: &str) {
    let target = format!("{RENAMED}.{extension}");
    let _ = fs::remove_file(&target);
    match fs::rename(FW_BIN_PATH, &target) {
        Ok(()) => info!("Renamed the update file to {target}"),
        Err(e) => warn!("Can't rename the update file to {target}: {e}"),
    }
}
