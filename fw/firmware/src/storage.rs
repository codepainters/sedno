//! The storage task: the only code that touches the card. Requests are served one
//! at a time, so an image can't change under a sector operation.

use crate::shared::{now_ms, SharedState};
use crate::task::{self, Task};
use crate::{setup, update};
use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::gpio::{
    AnyIOPin, Gpio10, Gpio11, Gpio12, Gpio13, Gpio14, Gpio21, Gpio47, Input, PinDriver, Pull,
};
use esp_idf_svc::hal::sd::mmc::{SdMmcHostConfiguration, SdMmcHostDriver, SDMMC1};
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::io::vfs::MountedFatfs;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::{error, info, warn};
use sedno_core::api::{
    image_format, is_image_file, is_valid_image_name, CardState, CtrlError, ImageEntry,
    ImageFormat, ImageList, ImagePage, ImageSelection,
};
use sedno_core::drives::{DriveTable, MountError, DRIVE_COUNT};
use sedno_core::fdc::{DriveError, DriveOps, Drives};
use sedno_core::img::{DiskImage, OpenError, Sector, SectorFlags};
use sedno_core::img_dsk::DskImage;
use sedno_core::img_raw::RawImage;
use sedno_core::metadata::{
    self, image_name_of_nfo, metadata_name, ImageMetadata, MAX_METADATA_FILE_SIZE,
};
use sedno_core::queue::{Item, PriorityQueue, ReplyChannel, ReplyTo};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const TASK: Task = Task {
    name: c"storage",
    stack_size: 8192,
    priority: 5,
    core: Core::Core0,
};

const BASE_PATH: &str = "/sdcard";
const IMAGE_DIR: &str = "/sdcard/meritum";
const MAX_OPEN_FILES: usize = DRIVE_COUNT + 1; // drives + a directory listing
const MAX_IMAGES: usize = 512;
const LISTING_STEP: usize = 8;

const TICK: Duration = Duration::from_millis(100);
const FIRST_RETRY_MS: u64 = 2000;
const MAX_RETRY_MS: u64 = 30000;

const IO_REPLY_TIMEOUT: Duration = Duration::from_secs(3);
const FORMAT_REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const CTRL_REPLY_TIMEOUT: Duration = Duration::from_secs(5);

const NVS_NAMESPACE: &str = "drives";
const NVS_KEYS: [&str; DRIVE_COUNT] = ["drive0", "drive1", "drive2", "drive3"];
const NVS_VALUE_MAX: usize = 320;

/// Sector data is copied by value: a late reply after a timeout shares nothing.
#[allow(clippy::large_enum_variant)]
enum IoOp {
    IsReadOnly,
    Seek {
        track: u8,
    },
    Read {
        track: u8,
        sector: u8,
    },
    Write {
        track: u8,
        sector: u8,
        data: Sector,
        flags: SectorFlags,
    },
    Format,
}

struct IoRequest {
    drive: u8,
    op: IoOp,
    reply: ReplyTo<IoResult>,
}

#[allow(clippy::large_enum_variant)]
enum IoReply {
    Done,
    ReadOnly(bool),
    Read(Sector, SectorFlags),
}

type IoResult = Result<IoReply, DriveError>;

enum CtrlOp {
    Mount {
        drive: usize,
        selection: ImageSelection,
    },
    Eject {
        drive: usize,
    },
    ImageList,
    ImageListPage {
        offset: u16,
        count: u8,
    },
    MountByIndex {
        drive: usize,
        list_id: u8,
        index: u16,
        read_only: bool,
    },
}

enum CtrlReply {
    Done,
    Images(ImageList),
    Page(ImagePage),
}

type CtrlResult = Result<CtrlReply, CtrlError>;

struct CtrlRequest {
    op: CtrlOp,
    reply: ReplyTo<CtrlResult>,
}

type Queue = PriorityQueue<IoRequest, CtrlRequest>;

/// Handle for the web UI and the host's control commands. Each clone has its own
/// reply channel, so give every user its own clone; one can't be shared between
/// threads.
pub struct StorageControl {
    queue: Arc<Queue>,
    replies: ReplyChannel<CtrlResult>,
}

impl Clone for StorageControl {
    fn clone(&self) -> Self {
        Self {
            queue: self.queue.clone(),
            replies: ReplyChannel::new(),
        }
    }
}

impl StorageControl {
    fn request(&self, op: CtrlOp) -> CtrlResult {
        let reply = self.replies.reply_to();
        self.queue.push_low(CtrlRequest { op, reply });
        self.replies
            .wait(CTRL_REPLY_TIMEOUT)
            .unwrap_or(Err(CtrlError::Timeout))
    }

    pub fn mount(&self, drive: usize, selection: ImageSelection) -> Result<(), CtrlError> {
        self.request(CtrlOp::Mount { drive, selection }).map(|_| ())
    }

    pub fn eject(&self, drive: usize) -> Result<(), CtrlError> {
        self.request(CtrlOp::Eject { drive }).map(|_| ())
    }

    pub fn list(&self) -> Result<ImageList, CtrlError> {
        match self.request(CtrlOp::ImageList)? {
            CtrlReply::Images(list) => Ok(list),
            _ => Err(CtrlError::Io),
        }
    }

    pub fn page(&self, offset: u16, count: u8) -> Result<ImagePage, CtrlError> {
        match self.request(CtrlOp::ImageListPage { offset, count })? {
            CtrlReply::Page(page) => Ok(page),
            _ => Err(CtrlError::Io),
        }
    }

    /// Mounts entry `index` of the list `list_id` identifies, saved like `mount`.
    pub fn mount_by_index(
        &self,
        drive: usize,
        list_id: u8,
        index: u16,
        read_only: bool,
    ) -> Result<(), CtrlError> {
        let op = CtrlOp::MountByIndex {
            drive,
            list_id,
            index,
            read_only,
        };
        self.request(op).map(|_| ())
    }
}

/// The FDC task's view of the disks. A reply that doesn't arrive in time becomes
/// an I/O error; `ReplyChannel` drops it if it arrives later.
pub struct StorageIo {
    queue: Arc<Queue>,
    replies: ReplyChannel<IoResult>,
}

impl StorageIo {
    fn request(&mut self, drive: u8, op: IoOp) -> IoResult {
        let timeout = match op {
            IoOp::Format => FORMAT_REPLY_TIMEOUT,
            _ => IO_REPLY_TIMEOUT,
        };
        let reply = self.replies.reply_to();
        self.queue.push_high(IoRequest { drive, op, reply });
        self.replies.wait(timeout).unwrap_or_else(|| {
            warn!("Storage didn't reply in time");
            Err(DriveError::Io)
        })
    }
}

/// Mounting is decided by the storage task, so every drive number gets a
/// `RemoteDrive`; an empty drive answers `DriveError::NotReady`.
impl Drives for StorageIo {
    fn drive(&mut self, n: u8) -> Option<impl DriveOps + '_> {
        Some(RemoteDrive { io: self, drive: n })
    }
}

/// A drive in the storage task, reached by request.
struct RemoteDrive<'a> {
    io: &'a mut StorageIo,
    drive: u8,
}

impl RemoteDrive<'_> {
    /// execute() is a little helper that executes given IoOp
    /// with no response data.
    fn execute(&mut self, op: IoOp) -> Result<(), DriveError> {
        match self.io.request(self.drive, op)? {
            IoReply::Done => Ok(()),
            _ => Err(DriveError::Io),
        }
    }
}

impl DriveOps for RemoteDrive<'_> {
    fn is_read_only(&mut self) -> Result<bool, DriveError> {
        match self.io.request(self.drive, IoOp::IsReadOnly)? {
            IoReply::ReadOnly(read_only) => Ok(read_only),
            _ => Err(DriveError::Io),
        }
    }

    fn seek(&mut self, track: u8) -> Result<(), DriveError> {
        self.execute(IoOp::Seek { track })
    }

    fn read(&mut self, track: u8, sector: u8, buf: &mut Sector) -> Result<SectorFlags, DriveError> {
        match self.io.request(self.drive, IoOp::Read { track, sector })? {
            IoReply::Read(data, flags) => {
                *buf = data;
                Ok(flags)
            }
            _ => Err(DriveError::Io),
        }
    }

    fn write(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), DriveError> {
        let data = *buf;
        self.execute(IoOp::Write {
            track,
            sector,
            data,
            flags,
        })
    }

    fn format(&mut self) -> Result<(), DriveError> {
        self.execute(IoOp::Format)
    }
}

/// Starts the storage task and returns the handles of its two kinds of clients.
pub fn start(
    shared: Arc<SharedState>,
    nvs: EspDefaultNvsPartition,
    det: Gpio10<'static>,
    sd_pins: SdPins,
) -> anyhow::Result<(StorageIo, StorageControl)> {
    let det = PinDriver::input(det, Pull::Floating)?;
    let boot_card_pending = card_inserted(&det);
    let queue = Arc::new(Queue::default());
    let nvs = EspNvs::new(nvs, NVS_NAMESPACE, true)?;
    let storage = Storage {
        queue: queue.clone(),
        shared,
        nvs,
        drive_table: DriveTable::default(),
        card: None,
        images: None,
        list_id: 0,
        state: CardState::NoCard,
        last_det: None,
        retry_at: 0,
        retry_delay: FIRST_RETRY_MS,
        last_tick: 0,
        det,
        sd_pins,
        boot_card_pending,
    };
    task::spawn(&TASK, move || storage.run())?;
    let io = StorageIo {
        queue: queue.clone(),
        replies: ReplyChannel::new(),
    };
    let control = StorageControl {
        queue,
        replies: ReplyChannel::new(),
    };
    Ok((io, control))
}

/// The SD socket's SDMMC slot and pins. `Storage` keeps them so nothing else can
/// use them, and every mount drives them anew. They're never read: holding them
/// is what makes taking them in `Card::mount` sound.
#[allow(dead_code)]
pub struct SdPins {
    pub slot: SDMMC1<'static>,
    pub clk: Gpio13<'static>,
    pub cmd: Gpio14<'static>,
    pub d0: Gpio12<'static>,
    pub d1: Gpio11<'static>,
    pub d2: Gpio47<'static>,
    pub d3: Gpio21<'static>,
}

/// A mounted card. Dropping it unmounts the filesystem, then releases the card and
/// the SD host.
struct Card {
    _fs: MountedFatfs<Fatfs<SdCardDriver<SdMmcHostDriver<'static>>>>,
}

// SAFETY: the drivers hold raw pointers to ESP-IDF state, used only by the task
// owning `Card`.
unsafe impl Send for Card {}

impl Card {
    /// # Safety
    ///
    /// No other `Card` may exist: it would be driving the same slot and pins.
    unsafe fn mount(_pins: &mut SdPins) -> anyhow::Result<Self> {
        // SAFETY: `_pins` holds the only instances outside of a `Card`, and the
        // caller guarantees there is no `Card`. The drivers built from these are
        // dropped with the `Card`, never forgotten.
        let (slot, clk, cmd, d0, d1, d2, d3) = unsafe {
            (
                SDMMC1::steal(),
                Gpio13::steal(),
                Gpio14::steal(),
                Gpio12::steal(),
                Gpio11::steal(),
                Gpio47::steal(),
                Gpio21::steal(),
            )
        };
        let mut host_config = SdMmcHostConfiguration::new();
        host_config.enable_internal_pullups = false; // the board has its own
        let host = SdMmcHostDriver::new_4bits(
            slot,
            cmd,
            clk,
            d0,
            d1,
            d2,
            d3,
            // Card detection is polled in `Storage`.
            None::<AnyIOPin>,
            None::<AnyIOPin>,
            &host_config,
        )?;
        // The defaults: 20 MHz, 3.3 V, no command timeout override.
        let card = SdCardDriver::new_mmc(host, &SdCardConfiguration::new())?;
        let fatfs = Fatfs::new_sdcard(0, card)?;
        let mounted = MountedFatfs::mount(fatfs, BASE_PATH, MAX_OPEN_FILES)?;
        // `MountedFatfs` mounts lazily and ignores the result, so reading the root
        // mounts it now: a card without a FAT filesystem fails here, not later.
        std::fs::read_dir(BASE_PATH)?;
        Ok(Self { _fs: mounted })
    }
}

struct Storage {
    queue: Arc<Queue>,
    shared: Arc<SharedState>,
    nvs: EspNvs<NvsDefault>,
    drive_table: DriveTable,
    card: Option<Card>,
    /// The listing, built on first request. The card can't change while mounted.
    images: Option<ImageList>,
    /// Identifies `images`: it changes each time the list is built.
    list_id: u8,
    state: CardState,
    /// SD_DET: the socket's switch closes to GND with a card inserted.
    det: PinDriver<'static, Input>,
    sd_pins: SdPins,
    last_det: Option<bool>,
    retry_at: u64,
    retry_delay: u64,
    last_tick: u64,
    /// The card was there at power-on and hasn't been mounted yet. Its first
    /// mount checks for a firmware update, then restores the saved drives.
    boot_card_pending: bool,
}

impl Storage {
    fn run(mut self) -> ! {
        // Requests queued meanwhile wait here, so an early boot read finds the disk.
        if card_inserted(&self.det) {
            self.try_mount();
        }
        self.publish();
        loop {
            match self.queue.pop(TICK) {
                Some(Item::High(request)) => self.serve_io(request),
                Some(Item::Low(request)) => self.serve_ctrl(request),
                None => {}
            }
            if now_ms() - self.last_tick >= TICK.as_millis() as u64 {
                self.tick();
            }
        }
    }

    fn tick(&mut self) {
        self.last_tick = now_ms();
        let inserted = card_inserted(&self.det);
        // Debounce: a change has to be seen on two ticks in a row.
        let stable = self.last_det == Some(inserted);
        self.last_det = Some(inserted);
        if stable {
            if !inserted && self.state != CardState::NoCard {
                info!("Card removed");
                self.boot_card_pending = false;
                self.teardown(CardState::NoCard);
                self.retry_delay = FIRST_RETRY_MS;
                self.retry_at = 0;
            } else if inserted && self.card.is_none() && self.last_tick >= self.retry_at {
                self.try_mount();
            }
        }
        self.publish();
    }

    fn try_mount(&mut self) {
        self.state = CardState::Mounting;
        self.publish();
        // Releases the pins of any previous mount before they're taken again.
        self.card = None;
        // SAFETY: there is no other `Card`: `self.card` was just emptied.
        match unsafe { Card::mount(&mut self.sd_pins) } {
            Ok(card) => {
                info!("Card mounted");
                self.card = Some(card);
                self.state = CardState::Ready;
                self.retry_delay = FIRST_RETRY_MS;
                if std::mem::take(&mut self.boot_card_pending) {
                    self.try_install_update();
                    self.restore_drives();
                }
            }
            Err(e) => {
                warn!("Card mount failed: {e}");
                self.state = CardState::Fault;
                self.retry_at = now_ms() + self.retry_delay;
                self.retry_delay = (self.retry_delay * 2).min(MAX_RETRY_MS);
            }
        }
    }

    /// Restarts if an update from the card was installed. Queued I/O requests
    /// wait meanwhile, and time out while an update is being written.
    fn try_install_update(&mut self) {
        // note: &self.shared is passed only for the SharedState.updating flag to be set
        // during the update installation.
        if update::check_card(&self.shared) {
            // Unmounting flushes the rename to the card.
            self.teardown(CardState::NoCard);
            info!("Restarting into the new firmware");
            setup::restart();
        }
    }

    /// Empties all drives. Saved assignments stay, they're only applied at boot.
    fn teardown(&mut self, state: CardState) {
        self.drive_table.eject_all();
        self.images = None;
        self.card = None;
        self.state = state;
        self.publish();
    }

    fn restore_drives(&mut self) {
        for (drive, key) in NVS_KEYS.iter().enumerate() {
            let mut buf = [0; NVS_VALUE_MAX];
            let Ok(Some(saved)) = self.nvs.get_str(key, &mut buf) else {
                continue;
            };
            let Ok(selection) = serde_json::from_str::<ImageSelection>(saved) else {
                continue;
            };
            match self.mount_image(drive, &selection) {
                Ok(()) => info!("Drive {drive}: restored {}", selection.image),
                Err(e) => warn!("Drive {drive}: can't restore {}: {e:?}", selection.image),
            }
        }
    }

    fn mount_image(&mut self, drive: usize, selection: &ImageSelection) -> Result<(), CtrlError> {
        if self.card.is_none() {
            return Err(CtrlError::NoCard);
        }
        if !is_valid_image_name(&selection.image) {
            return Err(CtrlError::BadName);
        }
        let path = format!("{IMAGE_DIR}/{}", selection.image);
        let metadata = std::fs::metadata(&path).map_err(|_| CtrlError::NotFound)?;
        if !metadata.is_file() {
            return Err(CtrlError::NotFound);
        }
        let read_only = selection.read_only || metadata.permissions().readonly();
        self.drive_table
            .check_mount(drive, &selection.image, read_only)
            .map_err(mount_error)?;
        let description = self.description(&selection.image);
        // Replacing a drive's image closes the old file first.
        self.drive_table.eject(drive);
        let file = OpenOptions::new()
            .read(true)
            .write(!read_only)
            .open(&path)
            .map_err(|_| CtrlError::Io)?;
        let image: Box<dyn DiskImage + Send> = match image_format(&selection.image) {
            Some(ImageFormat::Dsk) => Box::new(DskImage::open(file).map_err(open_error)?),
            Some(ImageFormat::Raw) => Box::new(RawImage::open(file).map_err(open_error)?),
            None => return Err(CtrlError::BadName),
        };
        self.drive_table
            .mount(drive, &selection.image, description, read_only, image)
            .map_err(mount_error)
    }

    fn serve_io(&mut self, request: IoRequest) {
        self.shared.disk_activity.fetch_add(1, Ordering::Relaxed);
        self.drive_table.set_now(now_ms());
        let result = match self.drive_table.drive(request.drive) {
            None => Err(DriveError::NotReady),
            Some(mut drive) => match request.op {
                IoOp::IsReadOnly => drive.is_read_only().map(IoReply::ReadOnly),
                IoOp::Seek { track } => drive.seek(track).map(|()| IoReply::Done),
                IoOp::Read { track, sector } => {
                    let mut buf = [0; 256];
                    let result = drive.read(track, sector, &mut buf);
                    result.map(|flags| IoReply::Read(buf, flags))
                }
                IoOp::Write {
                    track,
                    sector,
                    data,
                    flags,
                } => drive
                    .write(track, sector, &data, flags)
                    .map(|()| IoReply::Done),
                IoOp::Format => drive.format().map(|()| IoReply::Done),
            },
        };
        let io_fault = matches!(result, Err(DriveError::Io));
        request.reply.send(result);
        if io_fault {
            error!("Card I/O error");
            self.teardown(CardState::Fault);
            self.retry_at = now_ms() + self.retry_delay;
        }
    }

    fn serve_ctrl(&mut self, request: CtrlRequest) {
        let result = match request.op {
            CtrlOp::Mount { drive, selection } => self.ctrl_mount(drive, selection),
            CtrlOp::Eject { drive } => self.ctrl_eject(drive),
            CtrlOp::ImageList => self.ctrl_list().map(CtrlReply::Images),
            CtrlOp::ImageListPage { offset, count } => {
                self.ctrl_page(offset, count).map(CtrlReply::Page)
            }
            CtrlOp::MountByIndex {
                drive,
                list_id,
                index,
                read_only,
            } => self.ctrl_mount_index(drive, list_id, index, read_only),
        };
        self.publish();
        request.reply.send(result);
    }

    fn ctrl_mount(
        &mut self,
        drive: usize,
        selection: ImageSelection,
    ) -> Result<CtrlReply, CtrlError> {
        self.mount_image(drive, &selection)?;
        let saved = serde_json::to_string(&selection).map_err(|_| CtrlError::Io)?;
        if let Err(e) = self.nvs.set_str(NVS_KEYS[drive], &saved) {
            warn!("Can't save drive {drive}: {e}");
        }
        Ok(CtrlReply::Done)
    }

    fn ctrl_eject(&mut self, drive: usize) -> Result<CtrlReply, CtrlError> {
        if drive >= DRIVE_COUNT {
            return Err(CtrlError::BadDrive);
        }
        self.drive_table.eject(drive);
        if let Err(e) = self.nvs.remove(NVS_KEYS[drive]) {
            warn!("Can't forget drive {drive}: {e}");
        }
        Ok(CtrlReply::Done)
    }

    fn ctrl_list(&mut self) -> Result<ImageList, CtrlError> {
        self.image_list().cloned()
    }

    fn ctrl_page(&mut self, offset: u16, count: u8) -> Result<ImagePage, CtrlError> {
        let list = self.image_list()?;
        let images = list.images.iter().skip(offset.into()).take(count.into());
        let images = images.cloned().collect();
        let total = list.images.len() as u16;
        Ok(ImagePage {
            list_id: self.list_id,
            total,
            images,
        })
    }

    /// Only an index into the current list is accepted: one from before the card
    /// was reinserted could name a different image.
    fn ctrl_mount_index(
        &mut self,
        drive: usize,
        list_id: u8,
        index: u16,
        read_only: bool,
    ) -> Result<CtrlReply, CtrlError> {
        if self.card.is_none() {
            return Err(CtrlError::NoCard);
        }
        let list = self
            .images
            .as_ref()
            .filter(|_| list_id == self.list_id)
            .ok_or(CtrlError::ListChanged)?;
        let entry = list
            .images
            .get(usize::from(index))
            .ok_or(CtrlError::BadIndex)?;
        let selection = ImageSelection {
            image: entry.name.clone(),
            read_only,
        };
        self.ctrl_mount(drive, selection)
    }

    /// The cached list, built first if needed.
    fn image_list(&mut self) -> Result<&ImageList, CtrlError> {
        if self.card.is_none() {
            return Err(CtrlError::NoCard);
        }
        if self.images.is_none() {
            let list = self.scan_images()?;
            self.list_id = self.list_id.wrapping_add(1);
            self.images = Some(list);
        }
        Ok(self.images.as_ref().unwrap())
    }

    /// Lists the images with their descriptions.
    fn scan_images(&mut self) -> Result<ImageList, CtrlError> {
        let mut list = ImageList::default();
        let Ok(entries) = std::fs::read_dir(IMAGE_DIR) else {
            return Ok(list); // no directory yet means no images
        };
        // Metadata file names by lowercased image name, gathered in the same pass:
        // on FAT, looking up a missing file scans the whole directory.
        let mut metadata_files = HashMap::new();
        for (i, entry) in entries.enumerate() {
            // A large directory mustn't stall the host.
            if i % LISTING_STEP == 0 {
                self.serve_waiting_io()?;
            }
            let Ok(entry) = entry else { break };
            let name = entry.file_name().to_string_lossy().into_owned();

            // if name was a nfo file, insert the pair to metadata_files
            if let Some(image) = image_name_of_nfo(&name) {
                metadata_files.insert(image.to_lowercase(), name);
                continue;
            }
            // not nfo, not image -> continue to next file
            if !is_image_file(&name) {
                continue;
            }

            // note: metadata below is filesystem metadata, not nfo file
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            if list.images.len() == MAX_IMAGES {
                list.truncated = true;
                break;
            }
            list.images.push(ImageEntry {
                name,
                size: metadata.len(),
                description: None,
            });
        }
        // The directory is closed by now, freeing its file for the metadata reads.
        for image in &mut list.images {
            let Some(file) = metadata_files.get(&image.name.to_lowercase()) else {
                continue;
            };
            self.serve_waiting_io()?;
            // A broken metadata file only costs the image its description.
            let path = format!("{IMAGE_DIR}/{file}");
            match read_metadata(&path) {
                Ok(metadata) => image.description = metadata.description,
                Err(e) => warn!("{path}: {e}"),
            }
        }
        list.images.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    /// Serves the I/O requests that came in meanwhile. Fails if one of them
    /// faulted the card.
    fn serve_waiting_io(&mut self) -> Result<(), CtrlError> {
        while let Some(request) = self.queue.pop_high() {
            self.serve_io(request);
        }
        if self.card.is_none() {
            return Err(CtrlError::NoCard);
        }
        Ok(())
    }

    /// From the listing if it holds the image. Otherwise, the metadata file is read:
    /// mounts don't wait for a listing (drives restored at power-on, the button's
    /// boot image, a mount right after the card was inserted), and a truncated
    /// listing misses some images.
    fn description(&self, image: &str) -> Option<String> {
        let listed = self.images.as_ref().and_then(|list| {
            list.images
                .iter()
                .find(|entry| entry.name.to_lowercase() == image.to_lowercase())
        });
        match listed {
            Some(entry) => entry.description.clone(),
            None => {
                // Most images have no metadata file. A broken one doesn't stop
                // the mount.
                let path = format!("{IMAGE_DIR}/{}", metadata_name(image));
                match read_metadata(&path) {
                    Ok(metadata) => metadata.description,
                    Err(e) => {
                        if e.kind() != ErrorKind::NotFound {
                            warn!("{path}: {e}");
                        }
                        None
                    }
                }
            }
        }
    }

    fn publish(&self) {
        let mut status = self.shared.status.lock().unwrap();
        status.card = self.state;
        status.drives = self.drive_table.snapshot();
    }
}

fn mount_error(e: MountError) -> CtrlError {
    match e {
        MountError::BadDrive => CtrlError::BadDrive,
        MountError::InUse => CtrlError::InUse,
    }
}

fn open_error(e: OpenError) -> CtrlError {
    match e {
        OpenError::Invalid => CtrlError::BadImage,
        OpenError::Io => CtrlError::Io,
    }
}

/// Reads and parses a metadata file.
fn read_metadata(path: &str) -> io::Result<ImageMetadata> {
    let mut file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > MAX_METADATA_FILE_SIZE {
        let message = format!("not a file of at most {MAX_METADATA_FILE_SIZE} bytes");
        return Err(io::Error::new(ErrorKind::InvalidData, message));
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?; // fails on text that isn't UTF-8
    metadata::parse(&text).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))
}

fn card_inserted(det: &PinDriver<'_, Input>) -> bool {
    det.is_low()
}
