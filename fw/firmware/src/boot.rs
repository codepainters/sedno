//! Booting the Meritum from the boot image: one operation for the button, and
//! for the web interface later.

use crate::link;
use crate::storage::StorageControl;
use log::{info, warn};
use sedno_core::api::{CtrlError, ImageSelection};

/// Looked up in the card's image directory in this order; the first one found is
/// mounted.
const BOOT_IMAGES: [&str; 2] = ["boot.dsk", "boot.img"];
const BOOT_DRIVE: usize = 0;

/// Mounts the boot image read-write on drive 0, saved like a mount from the web
/// page, then resets the Meritum so it boots from it. If the image can't be
/// mounted the Meritum is left alone.
pub fn boot_image(storage: &StorageControl) -> Result<(), CtrlError> {
    let mut result = Err(CtrlError::NotFound);
    for image in BOOT_IMAGES {
        let selection = ImageSelection {
            image: image.into(),
            read_only: false,
        };
        result = storage.mount(BOOT_DRIVE, selection).map(|()| image);
        if result != Err(CtrlError::NotFound) {
            break;
        }
    }
    match result {
        Ok(image) => {
            info!("{image} on drive {BOOT_DRIVE}, resetting the host");
            link::reset_host();
            Ok(())
        }
        Err(e) => {
            warn!("Can't mount a boot image: {e:?}");
            Err(e)
        }
    }
}
