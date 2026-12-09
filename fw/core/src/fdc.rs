//! The disk station protocol, see `docs/DSKDSK_commands.md`. Where that document
//! disagrees with what the PoC confirmed on a real Meritum, the PoC wins.

use crate::api::{CardState, CtrlError, DriveStatus, ImagePage};
use crate::charset::to_meritum;
use crate::drives::DRIVE_COUNT;
use crate::img::{Sector, SectorFlags};
use log::{debug, info, warn};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

const SYN: u8 = 0x16;
const ENQ: u8 = 0x05;
const ACK: u8 = 0x06;

const CMD_DEFD: u8 = 0x01;
const CMD_SDRS: u8 = 0x02;
const CMD_RECL: u8 = 0x03;
const CMD_MVHD: u8 = 0x04;
const CMD_RDSC: u8 = 0x05;
const CMD_RDSK: u8 = 0x06;
const CMD_WRSC: u8 = 0x07;
const CMD_WRDL: u8 = 0x08;
const CMD_FORM: u8 = 0x09;
const CMD_LCPM: u8 = 0x0D;
const CMD_TEST: u8 = 0x0E;

// Sedno's own commands, see `docs/Sedno_commands.md`.
const CMD_IDNT: u8 = 0x40;
const CMD_CARD: u8 = 0x41;
const CMD_LIST: u8 = 0x42;
const CMD_DRIV: u8 = 0x43;
const CMD_MOUNT: u8 = 0x44;
const CMD_RSET: u8 = 0x45;
const SEDNO_COMMANDS: RangeInclusive<u8> = CMD_IDNT..=CMD_RSET;

/// Codes below this are echoed and confirmed, and so are Sedno's own.
const CMD_ECHO_LIMIT: u8 = 0x0E;
/// The original station's codes end here.
const CMD_LIMIT: u8 = 0x10;

/// IDNT's answer, before the protocol version.
const SIGNATURE: &[u8] = b"SEDNO";
const PROTOCOL_VERSION: u8 = 1;

/// MOUNT's flags byte.
mod mount_flags {
    pub const READ_ONLY: u8 = 0x01;
    pub const EJECT: u8 = 0x02;
}

/// Status bytes returned to the host, see `docs/DSKDSK_commands.md`.
mod status {
    pub const OK: u8 = 0x00;

    // SDRS. The doc has no specific not-ready value: any of b6..b0 means not ready.
    pub const SENSE_NOT_READY: u8 = 0x01;
    pub const SENSE_WRITE_PROTECT: u8 = 0x80;

    // RDSC, RDSK. There is no "no disk" code, sector not found is the closest fit.
    pub const READ_CRC_ERROR: u8 = 0x04;
    pub const READ_NOT_FOUND: u8 = 0x05;
    pub const READ_DELETED: u8 = 0x06;

    // WRSC, WRDL.
    pub const WRITE_NOT_FOUND: u8 = 0x0D;
    pub const WRITE_FAULT: u8 = 0x0E;
    pub const WRITE_PROTECTED: u8 = 0x0F;

    // RECL, MVHD, FORM only define non-zero as an error.
    pub const NOT_READY: u8 = 0x01;
    pub const SEEK_ERROR: u8 = 0x05;

    // Sedno's own commands.
    pub const NO_CARD: u8 = 0x01;
    pub const IMAGE_NOT_FOUND: u8 = 0x02;
    pub const BAD_IMAGE: u8 = 0x03;
    pub const IN_USE: u8 = 0x04;
    pub const BAD_DRIVE: u8 = 0x05;
    pub const BAD_INDEX: u8 = 0x06;
    pub const STORAGE_ERROR: u8 = 0x07;
    pub const LIST_CHANGED: u8 = 0x08;
}

const BYTE_TIMEOUT: Duration = Duration::from_secs(2);
const GREETING_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LinkError {
    Timeout,
    HostReset,
}

/// The byte-level connection to the Meritum.
pub trait HostLink {
    fn rx_byte(&mut self, timeout: Duration) -> Result<u8, LinkError>;
    fn tx_byte(&mut self, byte: u8, timeout: Duration) -> Result<(), LinkError>;
    /// Waits for a command. An idle host is normal, so this has no deadline, but
    /// it still returns `HostReset` as soon as the host resets.
    fn rx_idle(&mut self) -> Result<u8, LinkError>;
    /// Waits for the host to assert reset, without a deadline.
    fn wait_reset_asserted(&mut self);
    /// Waits for the host to release reset, without a deadline.
    fn wait_reset_released(&mut self);
    /// Resets the host, which then starts a new session.
    fn reset_host(&mut self);
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum DriveError {
    /// No image in the drive.
    NotReady,
    /// Track or sector outside the image.
    NotFound,
    WriteProtected,
    /// Seek beyond the last track.
    BadTrack,
    /// The card failed, or storage didn't answer in time.
    Io,
}

/// One drive. The methods take `&mut self` because on the target each one is a
/// request to the storage task.
pub trait DriveOps {
    fn is_read_only(&mut self) -> Result<bool, DriveError>;
    fn seek(&mut self, track: u8) -> Result<(), DriveError>;
    fn read(&mut self, track: u8, sector: u8, buf: &mut Sector) -> Result<SectorFlags, DriveError>;
    /// `flags.deleted` asks for a deleted-data mark (WRDL).
    fn write(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), DriveError>;
    fn format(&mut self) -> Result<(), DriveError>;
}

/// Lets `Drives::drive` return a borrowed drive (`&mut Mounted`), which trait
/// bounds don't auto-deref to `Mounted`.
impl<T: DriveOps + ?Sized> DriveOps for &mut T {
    fn is_read_only(&mut self) -> Result<bool, DriveError> {
        (**self).is_read_only()
    }

    fn seek(&mut self, track: u8) -> Result<(), DriveError> {
        (**self).seek(track)
    }

    fn read(&mut self, track: u8, sector: u8, buf: &mut Sector) -> Result<SectorFlags, DriveError> {
        (**self).read(track, sector, buf)
    }

    fn write(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), DriveError> {
        (**self).write(track, sector, buf, flags)
    }

    fn format(&mut self) -> Result<(), DriveError> {
        (**self).format()
    }
}

/// The set of drives behind the protocol, addressed by the host's drive number.
pub trait Drives {
    /// `None` when nothing is mounted. The protocol treats that the same as
    /// `DriveError::NotReady`, which is what a drive emptied in the meantime returns.
    fn drive(&mut self, n: u8) -> Option<impl DriveOps + '_>;
}

/// What Sedno's own commands act on: the card, the image list and the drive
/// assignments. On the target each call is a request to the storage task, or a
/// read of what it published.
pub trait Control {
    /// The firmware version.
    fn version(&self) -> &str;
    fn card(&mut self) -> CardState;
    fn drives(&mut self) -> [DriveStatus; DRIVE_COUNT];
    /// Up to `count` images from `offset`.
    fn images(&mut self, offset: u16, count: u8) -> Result<ImagePage, CtrlError>;
    /// Mounts entry `index` of the list `list_id` identifies.
    fn mount(
        &mut self,
        drive: u8,
        list_id: u8,
        index: u16,
        read_only: bool,
    ) -> Result<(), CtrlError>;
    fn eject(&mut self, drive: u8) -> Result<(), CtrlError>;
}

pub struct Fdc<L, D, C> {
    link: L,
    drives: D,
    control: C,
}

impl<L: HostLink, D: Drives, C: Control> Fdc<L, D, C> {
    pub fn new(link: L, drives: D, control: C) -> Self {
        Self {
            link,
            drives,
            control,
        }
    }

    /// Runs forever. Reset may already be over when the firmware has booted, so
    /// the first greeting doesn't wait for one.
    pub fn run(&mut self) -> ! {
        loop {
            self.session();
        }
    }

    /// One host session: greeting, then commands until something ends it.
    fn session(&mut self) {
        self.link.wait_reset_released();
        match self.greet() {
            Ok(()) => info!("Host connected"),
            Err(LinkError::HostReset) => return,
            Err(LinkError::Timeout) => {
                warn!("No answer to the greeting, waiting for a host reset");
                self.link.wait_reset_asserted();
                return;
            }
        }
        loop {
            match self.serve_command() {
                Ok(()) => {}
                Err(LinkError::Timeout) => warn!("Host stopped responding, command aborted"),
                Err(LinkError::HostReset) => {
                    info!("Host reset");
                    return;
                }
            }
        }
    }

    fn greet(&mut self) -> Result<(), LinkError> {
        for byte in [SYN, SYN, ENQ] {
            self.tx(byte)?;
        }
        // The host answers SYN, SYN, ACK, and we skip everything before the ACK.
        // A line glitch, or a host still running something else, may also send
        // bytes we don't expect. So GREETING_TIMEOUT covers the whole wait rather
        // than each byte: a per-byte timeout would restart on every unexpected
        // byte, and a steady stream of them would keep the greeting open forever.
        let deadline = Instant::now() + GREETING_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if self.link.rx_byte(remaining)? == ACK {
                return Ok(());
            }
        }
    }

    fn serve_command(&mut self) -> Result<(), LinkError> {
        let code = self.link.rx_idle()?;
        let sedno = SEDNO_COMMANDS.contains(&code);
        if code == 0 || (code >= CMD_LIMIT && !sedno) {
            return Ok(());
        }
        if code < CMD_ECHO_LIMIT || sedno {
            self.tx(code)?;
            if self.rx()? != code {
                return Ok(());
            }
        }
        debug!("Command {code:#04x}");
        match code {
            CMD_DEFD => self.defd(),
            CMD_SDRS => self.sdrs(),
            CMD_RECL => self.recl(),
            CMD_MVHD => self.mvhd(),
            CMD_RDSC => self.rdsc(),
            CMD_RDSK => self.rdsk(),
            CMD_WRSC => self.wrsc(),
            CMD_WRDL => self.wrdl(),
            CMD_FORM => self.form(),
            // The original firmware's unfinished CP/M loader stub.
            CMD_LCPM => {
                self.tx(0x01)?;
                self.tx(0x01)
            }
            CMD_TEST => {
                self.tx(ACK)?;
                self.tx(ACK)
            }
            CMD_IDNT => self.idnt(),
            CMD_CARD => self.card(),
            CMD_LIST => self.list(),
            CMD_DRIV => self.driv(),
            CMD_MOUNT => self.mount(),
            CMD_RSET => self.rset(),
            _ => Ok(()), // reserved codes, REST in the original firmware
        }
    }

    /// The values aren't accurate on the Meritum, so they're only logged. The doc
    /// lists a status byte here, but the real host doesn't expect one.
    fn defd(&mut self) -> Result<(), LinkError> {
        let mut params = [0; 7];
        for param in &mut params {
            *param = self.rx()?;
        }
        info!("DEFD {params:02x?}");
        Ok(())
    }

    fn sdrs(&mut self) -> Result<(), LinkError> {
        let drive = self.rx()?;
        let status = match self.with_drive(drive, |d| d.is_read_only()) {
            Ok(false) => status::OK,
            Ok(true) => status::SENSE_WRITE_PROTECT,
            Err(_) => status::SENSE_NOT_READY,
        };
        self.tx(status)
    }

    fn recl(&mut self) -> Result<(), LinkError> {
        let drive = self.rx()?;
        self.seek(drive, 0)
    }

    fn mvhd(&mut self) -> Result<(), LinkError> {
        let drive = self.rx()?;
        let track = self.rx()?;
        self.seek(drive, track)
    }

    fn seek(&mut self, drive: u8, track: u8) -> Result<(), LinkError> {
        let status = match self.with_drive(drive, |d| d.seek(track)) {
            Ok(()) => status::OK,
            Err(DriveError::BadTrack) => status::SEEK_ERROR,
            Err(_) => status::NOT_READY,
        };
        self.tx(status)
    }

    fn rdsc(&mut self) -> Result<(), LinkError> {
        let (drive, track, sector) = self.dts()?;
        let mut buf = [0; 256];
        let result = self.with_drive(drive, |d| d.read(track, sector, &mut buf));
        let status = match result {
            Ok(flags) if flags.deleted => status::READ_DELETED,
            Ok(_) => status::OK,
            Err(e) => {
                buf.fill(0);
                read_error(e)
            }
        };
        for byte in buf {
            self.tx(byte)?; // sent even on error, the host always expects the block
        }
        self.tx(status)
    }

    /// Verifies a sector: a read without the data block. Reports the same
    /// statuses as RDSC, including a deleted sector (checked on real hardware).
    fn rdsk(&mut self) -> Result<(), LinkError> {
        let (drive, track, sector) = self.dts()?;
        let mut buf = [0; 256];
        let status = match self.with_drive(drive, |d| d.read(track, sector, &mut buf)) {
            Ok(flags) if flags.deleted => status::READ_DELETED,
            Ok(_) => status::OK,
            Err(e) => read_error(e),
        };
        self.tx(status)
    }

    fn wrsc(&mut self) -> Result<(), LinkError> {
        self.write(SectorFlags { deleted: false })
    }

    fn wrdl(&mut self) -> Result<(), LinkError> {
        self.write(SectorFlags { deleted: true })
    }

    /// WRSC and WRDL. The block is received even when the drive will reject it,
    /// so the next command stays in sync.
    fn write(&mut self, flags: SectorFlags) -> Result<(), LinkError> {
        let (drive, track, sector) = self.dts()?;
        let mut buf = [0; 256];
        for byte in &mut buf {
            *byte = self.rx()?;
        }
        let status = match self.with_drive(drive, |d| d.write(track, sector, &buf, flags)) {
            Ok(()) => status::OK,
            Err(DriveError::WriteProtected) => status::WRITE_PROTECTED,
            Err(DriveError::Io) => status::WRITE_FAULT,
            Err(_) => status::WRITE_NOT_FOUND,
        };
        self.tx(status)
    }

    fn form(&mut self) -> Result<(), LinkError> {
        let drive = self.rx()?;
        let status = match self.with_drive(drive, |d| d.format()) {
            Ok(()) => status::OK,
            Err(DriveError::WriteProtected) => status::WRITE_PROTECTED,
            Err(DriveError::Io) => status::WRITE_FAULT,
            Err(_) => status::NOT_READY,
        };
        self.tx(status)
    }

    fn idnt(&mut self) -> Result<(), LinkError> {
        for &byte in SIGNATURE {
            self.tx(byte)?;
        }
        self.tx(PROTOCOL_VERSION)?;
        let version = to_meritum(self.control.version());
        self.tx_string(&version)
    }

    fn card(&mut self) -> Result<(), LinkError> {
        let state = match self.control.card() {
            CardState::NoCard => 0x00,
            CardState::Mounting => 0x01,
            CardState::Ready => 0x02,
            CardState::Fault => 0x03,
        };
        self.tx(state)
    }

    /// On an error only the status is sent.
    fn list(&mut self) -> Result<(), LinkError> {
        let offset = self.rx_u16()?;
        let count = self.rx()?;
        let page = match self.control.images(offset, count) {
            Ok(page) => page,
            Err(e) => return self.tx(sedno_status(e)),
        };
        let images = &page.images[..page.images.len().min(usize::from(count))];
        self.tx(status::OK)?;
        self.tx(page.list_id)?;
        self.tx_u16(page.total)?;
        self.tx(images.len() as u8)?;
        for image in images {
            self.tx_string(&to_meritum(&image.name))?;
            self.tx_string(&to_meritum(image.description.as_deref().unwrap_or("")))?;
        }
        Ok(())
    }

    fn driv(&mut self) -> Result<(), LinkError> {
        for drive in self.control.drives() {
            let mounted = u8::from(drive.image.is_some());
            let read_only = u8::from(drive.image.is_some() && drive.read_only);
            self.tx(mounted | read_only << 1)?;
            self.tx_string(&to_meritum(drive.image.as_deref().unwrap_or("")))?;
            self.tx_string(&to_meritum(drive.description.as_deref().unwrap_or("")))?;
        }
        Ok(())
    }

    fn mount(&mut self) -> Result<(), LinkError> {
        let drive = self.rx()?;
        let flags = self.rx()?;
        let list_id = self.rx()?;
        let index = self.rx_u16()?;
        let result = if flags & mount_flags::EJECT != 0 {
            self.control.eject(drive)
        } else {
            let read_only = flags & mount_flags::READ_ONLY != 0;
            self.control.mount(drive, list_id, index, read_only)
        };
        self.tx(result.map_or_else(sedno_status, |()| status::OK))
    }

    /// No reply: the host has sent the control byte, so it's ready for the reset.
    fn rset(&mut self) -> Result<(), LinkError> {
        info!("Host asked for a reset");
        self.link.reset_host();
        Ok(())
    }

    /// Runs `op` on a drive. An empty drive is `NotReady`.
    fn with_drive<T>(
        &mut self,
        drive: u8,
        op: impl FnOnce(&mut dyn DriveOps) -> Result<T, DriveError>,
    ) -> Result<T, DriveError> {
        match self.drives.drive(drive) {
            Some(mut d) => op(&mut d),
            None => Err(DriveError::NotReady),
        }
    }

    /// Helper receiving (drive, track, sector) tuple
    fn dts(&mut self) -> Result<(u8, u8, u8), LinkError> {
        Ok((self.rx()?, self.rx()?, self.rx()?))
    }

    fn rx(&mut self) -> Result<u8, LinkError> {
        self.link.rx_byte(BYTE_TIMEOUT)
    }

    /// Little endian.
    fn rx_u16(&mut self) -> Result<u16, LinkError> {
        Ok(u16::from_le_bytes([self.rx()?, self.rx()?]))
    }

    fn tx(&mut self, byte: u8) -> Result<(), LinkError> {
        self.link.tx_byte(byte, BYTE_TIMEOUT)
    }

    /// Little endian.
    fn tx_u16(&mut self, value: u16) -> Result<(), LinkError> {
        let [low, high] = value.to_le_bytes();
        self.tx(low)?;
        self.tx(high)
    }

    /// A length byte, then the bytes. Longer strings are cut at 255.
    fn tx_string(&mut self, s: &[u8]) -> Result<(), LinkError> {
        let s = &s[..s.len().min(usize::from(u8::MAX))];
        self.tx(s.len() as u8)?;
        for &byte in s {
            self.tx(byte)?;
        }
        Ok(())
    }
}

/// The status of Sedno's own commands.
fn sedno_status(e: CtrlError) -> u8 {
    match e {
        CtrlError::NoCard => status::NO_CARD,
        CtrlError::NotFound | CtrlError::BadName => status::IMAGE_NOT_FOUND,
        CtrlError::BadImage => status::BAD_IMAGE,
        CtrlError::InUse => status::IN_USE,
        CtrlError::BadDrive => status::BAD_DRIVE,
        CtrlError::BadIndex => status::BAD_INDEX,
        CtrlError::Io | CtrlError::Timeout => status::STORAGE_ERROR,
        CtrlError::ListChanged => status::LIST_CHANGED,
    }
}

/// RDSC and RDSK report the same errors.
fn read_error(e: DriveError) -> u8 {
    match e {
        DriveError::Io => status::READ_CRC_ERROR,
        _ => status::READ_NOT_FOUND,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::ImageEntry;
    use crate::drives::DriveTable;
    use crate::img_raw::tests::memory;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct MockLink {
        input: VecDeque<Result<u8, LinkError>>,
        output: Vec<u8>,
        /// Fail this tx call with a timeout, counting from 0.
        tx_timeout_at: Option<usize>,
        tx_calls: usize,
        reset_waits: usize,
        /// How much had been sent when the host was reset.
        reset_after: Option<usize>,
        rx_timeouts: Vec<Duration>,
    }

    impl MockLink {
        fn with(bytes: &[u8]) -> Self {
            Self {
                input: bytes.iter().map(|&b| Ok(b)).collect(),
                ..Default::default()
            }
        }
    }

    impl HostLink for MockLink {
        fn rx_byte(&mut self, timeout: Duration) -> Result<u8, LinkError> {
            self.rx_timeouts.push(timeout);
            self.input.pop_front().unwrap_or(Err(LinkError::HostReset))
        }

        fn tx_byte(&mut self, byte: u8, _: Duration) -> Result<(), LinkError> {
            let call = self.tx_calls;
            self.tx_calls += 1;
            if self.tx_timeout_at == Some(call) {
                return Err(LinkError::Timeout);
            }
            self.output.push(byte);
            Ok(())
        }

        fn rx_idle(&mut self) -> Result<u8, LinkError> {
            self.rx_byte(Duration::ZERO)
        }

        fn wait_reset_asserted(&mut self) {
            self.reset_waits += 1;
        }

        fn wait_reset_released(&mut self) {}

        fn reset_host(&mut self) {
            assert_eq!(self.reset_after, None, "reset twice");
            self.reset_after = Some(self.output.len());
        }
    }

    /// Drive 0 answers every operation with `result`; other drives are empty.
    #[derive(Default)]
    struct MockDrives {
        drive0: Option<MockDrive>,
    }

    #[derive(Clone, Copy)]
    struct MockDrive {
        result: Result<(), DriveError>,
        read_only: bool,
        deleted: bool,
        /// What the last write asked for.
        written: Option<SectorFlags>,
    }

    impl DriveOps for MockDrive {
        fn is_read_only(&mut self) -> Result<bool, DriveError> {
            self.result.map(|()| self.read_only)
        }

        fn seek(&mut self, _: u8) -> Result<(), DriveError> {
            self.result
        }

        fn read(&mut self, _: u8, _: u8, buf: &mut Sector) -> Result<SectorFlags, DriveError> {
            buf.fill(0x77); // also on error: the FDC must clear it
            let deleted = self.deleted;
            self.result.map(|()| SectorFlags { deleted })
        }

        fn write(
            &mut self,
            _: u8,
            _: u8,
            _: &Sector,
            flags: SectorFlags,
        ) -> Result<(), DriveError> {
            self.written = Some(flags);
            self.result
        }

        fn format(&mut self) -> Result<(), DriveError> {
            self.result
        }
    }

    impl Drives for MockDrives {
        fn drive(&mut self, n: u8) -> Option<impl DriveOps + '_> {
            if n == 0 {
                self.drive0.as_mut()
            } else {
                None
            }
        }
    }

    /// A card with `images`, list id 7. Mounts and ejects succeed unless `fail`
    /// is set, and are recorded.
    #[derive(Default)]
    struct MockControl {
        card: CardState,
        drives: [DriveStatus; DRIVE_COUNT],
        images: Vec<ImageEntry>,
        fail: Option<CtrlError>,
        mounted: Vec<(u8, u16, bool)>,
        ejected: Vec<u8>,
    }

    const LIST_ID: u8 = 7;

    impl Control for MockControl {
        fn version(&self) -> &str {
            "1.2-test"
        }

        fn card(&mut self) -> CardState {
            self.card
        }

        fn drives(&mut self) -> [DriveStatus; DRIVE_COUNT] {
            self.drives.clone()
        }

        fn images(&mut self, offset: u16, count: u8) -> Result<ImagePage, CtrlError> {
            if self.card != CardState::Ready {
                return Err(CtrlError::NoCard);
            }
            let images = self.images.iter().skip(offset.into()).take(count.into());
            Ok(ImagePage {
                list_id: LIST_ID,
                total: self.images.len() as u16,
                images: images.cloned().collect(),
            })
        }

        fn mount(
            &mut self,
            drive: u8,
            list_id: u8,
            index: u16,
            read_only: bool,
        ) -> Result<(), CtrlError> {
            if list_id != LIST_ID {
                return Err(CtrlError::ListChanged);
            }
            if usize::from(index) >= self.images.len() {
                return Err(CtrlError::BadIndex);
            }
            self.fail.map_or(Ok(()), Err)?;
            self.mounted.push((drive, index, read_only));
            Ok(())
        }

        fn eject(&mut self, drive: u8) -> Result<(), CtrlError> {
            self.fail.map_or(Ok(()), Err)?;
            self.ejected.push(drive);
            Ok(())
        }
    }

    fn fdc<D: Drives>(link: MockLink, drives: D) -> Fdc<MockLink, D, MockControl> {
        Fdc::new(link, drives, MockControl::default())
    }

    type MockFdc = Fdc<MockLink, MockDrives, MockControl>;
    type Command = fn(&mut MockFdc) -> Result<(), LinkError>;

    /// Runs one command method on drive 0 and returns everything it sent.
    fn run(command: Command, params: &[u8], drive0: Option<MockDrive>) -> Vec<u8> {
        let mut fdc = fdc(MockLink::with(params), MockDrives { drive0 });
        assert_eq!(command(&mut fdc), Ok(()));
        assert!(fdc.link.input.is_empty(), "parameters left unread");
        fdc.link.output
    }

    fn ok(read_only: bool, deleted: bool) -> Option<MockDrive> {
        Some(MockDrive {
            result: Ok(()),
            read_only,
            deleted,
            written: None,
        })
    }

    /// Not mounted, then each `DriveError`, in this order.
    const FAILURES: [Option<DriveError>; 6] = [
        None,
        Some(DriveError::NotReady),
        Some(DriveError::NotFound),
        Some(DriveError::WriteProtected),
        Some(DriveError::BadTrack),
        Some(DriveError::Io),
    ];

    /// Checks the status byte for success and for every failure.
    fn check_statuses(command: Command, params: &[u8], on_ok: u8, on_failure: [u8; 6]) {
        assert_eq!(run(command, params, ok(false, false)).last(), Some(&on_ok));
        for (failure, expected) in FAILURES.into_iter().zip(on_failure) {
            let drive0 = failure.map(|e| MockDrive {
                result: Err(e),
                read_only: false,
                deleted: false,
                written: None,
            });
            let out = run(command, params, drive0);
            assert_eq!(out.last(), Some(&expected), "{failure:?}");
        }
    }

    fn sector_params() -> Vec<u8> {
        let mut params = vec![0, 1, 1];
        params.extend([0x5A; 256]);
        params
    }

    #[test]
    fn sdrs_statuses() {
        check_statuses(MockFdc::sdrs, &[0], 0x00, [0x01; 6]);
        assert_eq!(run(MockFdc::sdrs, &[0], ok(true, false)), [0x80]);
    }

    #[test]
    fn seek_statuses() {
        let failures = [0x01, 0x01, 0x01, 0x01, 0x05, 0x01];
        check_statuses(MockFdc::recl, &[0], 0x00, failures);
        check_statuses(MockFdc::mvhd, &[0, 5], 0x00, failures);
    }

    const READ_FAILURES: [u8; 6] = [0x05, 0x05, 0x05, 0x05, 0x05, 0x04];

    #[test]
    fn rdsc_statuses() {
        check_statuses(MockFdc::rdsc, &[0, 1, 1], 0x00, READ_FAILURES);
        let out = run(MockFdc::rdsc, &[0, 1, 1], ok(false, true));
        assert_eq!(out.last(), Some(&0x06));
    }

    #[test]
    fn rdsc_sends_zeros_on_error() {
        let drive0 = Some(MockDrive {
            result: Err(DriveError::Io),
            read_only: false,
            deleted: false,
            written: None,
        });
        let out = run(MockFdc::rdsc, &[0, 1, 1], drive0);
        assert_eq!(&out[..256], &[0; 256]);
        let out = run(MockFdc::rdsc, &[0, 1, 1], ok(false, false));
        assert_eq!(&out[..256], &[0x77; 256]);
    }

    #[test]
    fn rdsk_statuses() {
        check_statuses(MockFdc::rdsk, &[0, 1, 1], 0x00, READ_FAILURES);
        assert_eq!(run(MockFdc::rdsk, &[0, 1, 1], ok(false, true)), [0x06]);
    }

    #[test]
    fn wrsc_statuses() {
        let params = sector_params();
        check_statuses(
            MockFdc::wrsc,
            &params,
            0x00,
            [0x0D, 0x0D, 0x0D, 0x0F, 0x0D, 0x0E],
        );
    }

    #[test]
    fn wrdl_statuses() {
        let params = sector_params();
        check_statuses(
            MockFdc::wrdl,
            &params,
            0x00,
            [0x0D, 0x0D, 0x0D, 0x0F, 0x0D, 0x0E],
        );
    }

    #[test]
    fn only_wrdl_asks_for_the_deleted_mark() {
        for (command, deleted) in [(MockFdc::wrsc as Command, false), (MockFdc::wrdl, true)] {
            let mut fdc = fdc(
                MockLink::with(&sector_params()),
                MockDrives {
                    drive0: ok(false, false),
                },
            );
            assert_eq!(command(&mut fdc), Ok(()));
            let written = fdc.drives.drive0.unwrap().written;
            assert_eq!(written, Some(SectorFlags { deleted }));
        }
    }

    #[test]
    fn form_statuses() {
        check_statuses(
            MockFdc::form,
            &[0],
            0x00,
            [0x01, 0x01, 0x01, 0x0F, 0x01, 0x0E],
        );
    }

    /// Serves commands until the mock runs out of input, which reads as a reset.
    fn serve(input: &[u8], read_only: bool) -> Vec<u8> {
        let mut drives = DriveTable::default();
        let image = Box::new(memory(40 * 18 * 256));
        drives.mount(0, "a.img", None, read_only, image).unwrap();
        let mut fdc = fdc(MockLink::with(input), drives);
        while fdc.serve_command() != Err(LinkError::HostReset) {}
        fdc.link.output
    }

    #[test]
    fn greeting_sends_signature_and_skips_until_ack() {
        let mut fdc = fdc(
            MockLink::with(&[SYN, SYN, 0x99, ACK]),
            DriveTable::default(),
        );
        assert_eq!(fdc.greet(), Ok(()));
        assert_eq!(fdc.link.output, [0x16, 0x16, 0x05]);
    }

    #[test]
    fn greeting_wait_is_bounded() {
        let link = MockLink {
            input: [Ok(SYN), Ok(0x99), Err(LinkError::Timeout)].into(),
            ..Default::default()
        };
        let mut fdc = fdc(link, DriveTable::default());
        assert_eq!(fdc.greet(), Err(LinkError::Timeout));
        // Unexpected bytes don't restart the wait: each byte gets what is left.
        let timeouts = &fdc.link.rx_timeouts;
        assert_eq!(timeouts.len(), 3);
        assert!(timeouts[0] <= GREETING_TIMEOUT);
        assert!(timeouts.windows(2).all(|w| w[1] <= w[0]));
    }

    #[test]
    fn unanswered_greeting_waits_for_reset() {
        let link = MockLink {
            tx_timeout_at: Some(1),
            ..Default::default()
        };
        let mut fdc = fdc(link, DriveTable::default());
        fdc.session();
        assert_eq!(fdc.link.reset_waits, 1);
    }

    #[test]
    fn out_of_range_codes_are_ignored() {
        assert_eq!(serve(&[0x00, 0x10, 0xFF], false), [0u8; 0]);
    }

    #[test]
    fn mismatched_control_code_restarts_the_loop() {
        // Echo of SDRS, bad control byte, then a clean TEST.
        assert_eq!(serve(&[0x02, 0x03, 0x0E], false), [0x02, 0x06, 0x06]);
    }

    #[test]
    fn test_command_has_no_echo() {
        assert_eq!(serve(&[0x0E], false), [0x06, 0x06]);
    }

    #[test]
    fn code_0f_has_no_echo_or_reply() {
        assert_eq!(serve(&[0x0F], false), [0u8; 0]);
    }

    #[test]
    fn reserved_codes_echo_only() {
        assert_eq!(serve(&[0x0A, 0x0A], false), [0x0A]);
    }

    #[test]
    fn lcpm_matches_the_original_stub() {
        assert_eq!(serve(&[0x0D, 0x0D], false), [0x0D, 0x01, 0x01]);
    }

    #[test]
    fn defd_consumes_parameters_and_sends_no_status() {
        let input = [0x01, 0x01, 0, 0, 1, 10, 10, 12, 40, 0x0E];
        assert_eq!(serve(&input, false), [0x01, 0x06, 0x06]);
    }

    #[test]
    fn sense_seek_and_recalibrate() {
        assert_eq!(serve(&[0x02, 0x02, 0], true), [0x02, 0x80]);
        assert_eq!(serve(&[0x02, 0x02, 4], false), [0x02, 0x01]);
        assert_eq!(serve(&[0x03, 0x03, 1], false), [0x03, 0x01]);
        assert_eq!(serve(&[0x04, 0x04, 0, 5], false), [0x04, 0x00]);
    }

    #[test]
    fn seek_stops_at_the_last_track() {
        assert_eq!(serve(&[0x04, 0x04, 0, 39], false), [0x04, 0x00]);
        assert_eq!(serve(&[0x04, 0x04, 0, 40], false), [0x04, 0x05]);
    }

    #[test]
    fn read_sends_block_then_status() {
        let out = serve(&[0x05, 0x05, 0, 0, 2], false);
        assert_eq!(out.len(), 258);
        assert_eq!(&out[1..257], &[1; 256]);
        assert_eq!(out[257], 0x00);
    }

    #[test]
    fn read_keeps_framing_on_errors() {
        let out = serve(&[0x05, 0x05, 1, 0, 1], false);
        assert_eq!(out.len(), 258);
        assert_eq!(&out[1..257], &[0; 256]);
        assert_eq!(out[257], 0x05);
    }

    #[test]
    fn read_of_track_9_sector_9_reports_deleted() {
        let out = serve(&[0x05, 0x05, 0, 9, 9], false);
        assert_eq!(out[257], 0x06);
    }

    #[test]
    fn verify_has_no_data_block() {
        assert_eq!(serve(&[0x06, 0x06, 0, 9, 9], false), [0x06, 0x06]);
    }

    fn write_input(code: u8, drive: u8) -> Vec<u8> {
        let mut input = vec![code, code, drive, 1, 1];
        input.extend([0x5A; 256]);
        input
    }

    #[test]
    fn write_then_read_back() {
        for code in [0x07, 0x08] {
            let mut input = write_input(code, 0);
            input.extend([0x05, 0x05, 0, 1, 1]);
            let out = serve(&input, false);
            assert_eq!(&out[..2], &[code, 0x00]);
            assert_eq!(&out[3..259], &[0x5A; 256]);
        }
    }

    #[test]
    fn dsk_keeps_the_deleted_mark_written() {
        let mut drives = DriveTable::default();
        let image = Box::new(crate::img_dsk::tests::image());
        drives.mount(0, "a.dsk", None, false, image).unwrap();
        let mut input = write_input(0x08, 0);
        input.extend([0x05, 0x05, 0, 1, 1]);
        input.extend(write_input(0x07, 0));
        input.extend([0x05, 0x05, 0, 1, 1]);
        let mut fdc = fdc(MockLink::with(&input), drives);
        while fdc.serve_command() != Err(LinkError::HostReset) {}
        let out = fdc.link.output;
        assert_eq!(&out[..2], &[0x08, 0x00]);
        assert_eq!(out[2 + 1 + 256], 0x06);
        let out = &out[2 + 258..];
        assert_eq!(&out[..2], &[0x07, 0x00]);
        assert_eq!(out[2 + 1 + 256], 0x00);
    }

    #[test]
    fn rejected_writes_still_consume_the_block() {
        // Read-only drive: the following TEST must stay in sync.
        let mut input = write_input(0x07, 0);
        input.push(0x0E);
        assert_eq!(serve(&input, true), [0x07, 0x0F, 0x06, 0x06]);
    }

    #[test]
    fn format_fills_the_image() {
        let out = serve(&[0x09, 0x09, 0, 0x05, 0x05, 0, 0, 1], false);
        assert_eq!(&out[..2], &[0x09, 0x00]);
        assert_eq!(&out[3..259], &[0xE5; 256]);
    }

    #[test]
    fn timeout_mid_command_resyncs_on_the_next_one() {
        let mut link = MockLink::with(&[0x05, 0x05, 0, 0, 1, 0x0E]);
        link.tx_timeout_at = Some(10); // inside the data block
        let mut drives = DriveTable::default();
        drives
            .mount(0, "a.img", None, false, Box::new(memory(40 * 18 * 256)))
            .unwrap();
        let mut fdc = fdc(link, drives);
        assert_eq!(fdc.serve_command(), Err(LinkError::Timeout));
        assert_eq!(fdc.serve_command(), Ok(()));
        assert_eq!(fdc.link.output.last(), Some(&0x06));
    }

    #[test]
    fn reset_mid_command_ends_the_session() {
        let mut link = MockLink::with(&[SYN, ACK, 0x05, 0x05, 0]);
        link.input.push_back(Err(LinkError::HostReset));
        let mut fdc = fdc(link, DriveTable::default());
        fdc.session();
        assert_eq!(fdc.link.reset_waits, 0);
    }

    fn image(name: &str, description: Option<&str>) -> ImageEntry {
        ImageEntry {
            name: name.into(),
            size: 0,
            description: description.map(Into::into),
        }
    }

    /// Serves one Sedno command, sent with its echo and control code, and checks
    /// the echo and that every parameter was read.
    fn sedno(code: u8, params: &[u8], control: MockControl) -> MockFdc {
        let mut input = vec![code, code];
        input.extend(params);
        let mut fdc = Fdc::new(MockLink::with(&input), MockDrives::default(), control);
        assert_eq!(fdc.serve_command(), Ok(()));
        assert!(fdc.link.input.is_empty(), "parameters left unread");
        assert_eq!(fdc.link.output.remove(0), code, "echo");
        fdc
    }

    fn ready_with(images: Vec<ImageEntry>) -> MockControl {
        MockControl {
            card: CardState::Ready,
            images,
            ..Default::default()
        }
    }

    #[test]
    fn sedno_commands_need_the_control_code() {
        let mut fdc = fdc(MockLink::with(&[0x40, 0x41, 0x0E]), MockDrives::default());
        while fdc.serve_command() != Err(LinkError::HostReset) {}
        assert_eq!(fdc.link.output, [0x40, 0x06, 0x06]);
    }

    #[test]
    fn codes_around_sedno_commands_are_ignored() {
        assert_eq!(serve(&[0x3F, 0x46, 0x80], false), [0u8; 0]);
    }

    #[test]
    fn idnt_sends_signature_version_and_firmware() {
        let out = sedno(0x40, &[], MockControl::default()).link.output;
        assert_eq!(out, b"SEDNO\x01\x081.2-TEST");
    }

    #[test]
    fn card_states() {
        let states = [
            (CardState::NoCard, 0),
            (CardState::Mounting, 1),
            (CardState::Ready, 2),
            (CardState::Fault, 3),
        ];
        for (card, code) in states {
            let control = MockControl {
                card,
                ..Default::default()
            };
            assert_eq!(sedno(0x41, &[], control).link.output, [code]);
        }
    }

    #[test]
    fn list_pages() {
        let images = vec![
            image("a.dsk", Some("Gry")),
            image("żółw.img", None),
            image("c.img", Some("Łódź")),
        ];
        let out = sedno(0x42, &[1, 0, 5], ready_with(images.clone()))
            .link
            .output;
        let mut expected = vec![0x00, LIST_ID, 3, 0, 2];
        expected.extend([8, 0x7A, 0x6F, 0x6C, b'W', b'.', b'I', b'M', b'G', 0]);
        expected.extend([5, b'C', b'.', b'I', b'M', b'G', 4, 0x6C, 0x6F, b'D', 0x78]);
        assert_eq!(out, expected);
        // Past the end: no entries, but the total.
        let out = sedno(0x42, &[3, 0, 5], ready_with(images)).link.output;
        assert_eq!(out, [0x00, LIST_ID, 3, 0, 0]);
    }

    #[test]
    fn list_error_is_only_a_status() {
        let out = sedno(0x42, &[0, 0, 5], MockControl::default()).link.output;
        assert_eq!(out, [0x01]);
    }

    #[test]
    fn driv_reports_every_drive() {
        let mut control = MockControl::default();
        control.drives[1] = DriveStatus {
            image: Some("a.dsk".into()),
            description: Some("Gry".into()),
            read_only: true,
            ..Default::default()
        };
        control.drives[2] = DriveStatus {
            image: Some("b.img".into()),
            ..Default::default()
        };
        let out = sedno(0x43, &[], control).link.output;
        let mut expected = vec![0, 0, 0];
        expected.extend([3, 5, b'A', b'.', b'D', b'S', b'K', 3, b'G', b'R', b'Y']);
        expected.extend([1, 5, b'B', b'.', b'I', b'M', b'G', 0]);
        expected.extend([0, 0, 0]);
        assert_eq!(out, expected);
    }

    fn two_images() -> MockControl {
        ready_with(vec![image("a.dsk", None), image("b.dsk", None)])
    }

    #[test]
    fn mount_by_index() {
        let fdc = sedno(0x44, &[2, 0x01, LIST_ID, 1, 0], two_images());
        assert_eq!(fdc.link.output, [0x00]);
        assert_eq!(fdc.control.mounted, [(2, 1, true)]);
        assert_eq!(fdc.link.reset_after, None);
    }

    #[test]
    fn mount_statuses() {
        let check = |params: &[u8], fail, status: u8| {
            let mut control = two_images();
            control.fail = fail;
            let fdc = sedno(0x44, params, control);
            assert_eq!(fdc.link.output, [status], "{params:?} {fail:?}");
            assert_eq!(fdc.link.reset_after, None);
        };
        check(&[0, 0x00, LIST_ID + 1, 0, 0], None, 0x08);
        check(&[0, 0x00, LIST_ID, 2, 0], None, 0x06);
        let failures = [
            (CtrlError::NoCard, 0x01),
            (CtrlError::NotFound, 0x02),
            (CtrlError::BadName, 0x02),
            (CtrlError::BadImage, 0x03),
            (CtrlError::InUse, 0x04),
            (CtrlError::BadDrive, 0x05),
            (CtrlError::Io, 0x07),
            (CtrlError::Timeout, 0x07),
        ];
        for (fail, status) in failures {
            check(&[0, 0x00, LIST_ID, 0, 0], Some(fail), status);
        }
    }

    #[test]
    fn mount_does_not_reset() {
        let fdc = sedno(0x44, &[0, 0xFC, LIST_ID, 0, 0], two_images());
        assert_eq!(fdc.link.output, [0x00]);
        assert_eq!(fdc.control.mounted, [(0, 0, false)]);
        assert_eq!(fdc.link.reset_after, None);
    }

    #[test]
    fn eject_ignores_list_and_index() {
        let fdc = sedno(0x44, &[3, 0x02, 0xEE, 0xFF, 0xFF], two_images());
        assert_eq!(fdc.link.output, [0x00]);
        assert_eq!(fdc.control.ejected, [3]);
        assert!(fdc.control.mounted.is_empty());
        assert_eq!(fdc.link.reset_after, None);
    }

    #[test]
    fn rset_resets_after_the_echo() {
        let fdc = sedno(0x45, &[], MockControl::default());
        assert!(fdc.link.output.is_empty());
        assert_eq!(fdc.link.reset_after, Some(1)); // the echo
    }
}
