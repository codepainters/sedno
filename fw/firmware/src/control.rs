//! Sedno's own protocol commands, through which a program on the Meritum
//! controls the station: what they act on.

use crate::build_info;
use crate::shared::SharedState;
use crate::storage::StorageControl;
use sedno_core::api::{CardState, CtrlError, DriveStatus, ImagePage};
use sedno_core::drives::DRIVE_COUNT;
use sedno_core::fdc::Control;
use std::sync::Arc;

pub struct HostControl {
    storage: StorageControl,
    shared: Arc<SharedState>,
}

impl HostControl {
    pub fn new(storage: StorageControl, shared: Arc<SharedState>) -> Self {
        Self { storage, shared }
    }
}

/// The card and drives are read from what the storage task published, the rest
/// are requests to it.
impl Control for HostControl {
    fn version(&self) -> &str {
        build_info::VERSION
    }

    fn card(&mut self) -> CardState {
        self.shared.status.lock().unwrap().card
    }

    fn drives(&mut self) -> [DriveStatus; DRIVE_COUNT] {
        self.shared.status.lock().unwrap().drives.clone()
    }

    fn images(&mut self, offset: u16, count: u8) -> Result<ImagePage, CtrlError> {
        self.storage.page(offset, count)
    }

    fn mount(
        &mut self,
        drive: u8,
        list_id: u8,
        index: u16,
        read_only: bool,
    ) -> Result<(), CtrlError> {
        self.storage
            .mount_by_index(drive.into(), list_id, index, read_only)
    }

    fn eject(&mut self, drive: u8) -> Result<(), CtrlError> {
        self.storage.eject(drive.into())
    }
}
