//! The virtual drives. Owned by the storage task, which is the only code that
//! touches the card.

use crate::api::DriveStatus;
use crate::fdc::{DriveError, DriveOps, Drives};
use crate::img::{DiskImage, ImageError, Sector, SectorFlags, TRACKS};

pub const DRIVE_COUNT: usize = 4;

/// Mounted represents an image mounted in a drive.
struct Mounted {
    name: String,
    description: Option<String>,
    read_only: bool,
    image: Box<dyn DiskImage + Send>,
    last_track: u8,
    last_access_ms: Option<u64>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum MountError {
    BadDrive,
    /// Writable images can't be shared; read-only ones can.
    InUse,
}

#[derive(Default)]
pub struct DriveTable {
    drives: [Option<Mounted>; DRIVE_COUNT],
    now_ms: u64,
}

impl DriveTable {
    /// Timestamp recorded by the operations that follow.
    pub fn set_now(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
    }

    /// Checks the sharing rule without touching any drive.
    pub fn check_mount(&self, drive: usize, name: &str, read_only: bool) -> Result<(), MountError> {
        if drive >= DRIVE_COUNT {
            return Err(MountError::BadDrive);
        }
        let conflict = self.drives.iter().enumerate().any(|(i, slot)| {
            i != drive
                && slot.as_ref().is_some_and(|m| {
                    m.name.eq_ignore_ascii_case(name) && !(m.read_only && read_only)
                })
        });
        if conflict {
            return Err(MountError::InUse);
        }
        Ok(())
    }

    pub fn mount(
        &mut self,
        drive: usize,
        name: &str,
        description: Option<String>,
        read_only: bool,
        image: Box<dyn DiskImage + Send>,
    ) -> Result<(), MountError> {
        self.check_mount(drive, name, read_only)?;
        self.drives[drive] = Some(Mounted {
            name: name.into(),
            description,
            read_only,
            image,
            last_track: 0,
            last_access_ms: None,
        });
        Ok(())
    }

    pub fn eject(&mut self, drive: usize) {
        if let Some(slot) = self.drives.get_mut(drive) {
            *slot = None;
        }
    }

    pub fn eject_all(&mut self) {
        self.drives = Default::default();
    }

    pub fn snapshot(&self) -> [DriveStatus; DRIVE_COUNT] {
        std::array::from_fn(|i| match &self.drives[i] {
            Some(m) => DriveStatus {
                image: Some(m.name.clone()),
                description: m.description.clone(),
                read_only: m.read_only,
                last_track: Some(m.last_track),
                last_access_ms: m.last_access_ms,
            },
            None => DriveStatus::default(),
        })
    }
}

/// Drive 4 (RAM floppy) and anything above is simply never mounted.
impl Drives for DriveTable {
    fn drive(&mut self, n: u8) -> Option<impl DriveOps> {
        let now_ms = self.now_ms;
        let mounted = self.drives.get_mut(usize::from(n))?.as_mut()?;
        mounted.last_access_ms = Some(now_ms);
        Some(mounted)
    }
}

impl From<ImageError> for DriveError {
    fn from(e: ImageError) -> Self {
        match e {
            ImageError::NotFound => DriveError::NotFound,
            ImageError::Io => DriveError::Io,
        }
    }
}

impl Mounted {
    fn check_writable(&self) -> Result<(), DriveError> {
        if self.read_only {
            return Err(DriveError::WriteProtected);
        }
        Ok(())
    }
}

impl DriveOps for Mounted {
    fn is_read_only(&mut self) -> Result<bool, DriveError> {
        Ok(self.read_only)
    }

    fn seek(&mut self, track: u8) -> Result<(), DriveError> {
        if track >= TRACKS {
            return Err(DriveError::BadTrack);
        }
        self.last_track = track;
        Ok(())
    }

    fn read(&mut self, track: u8, sector: u8, buf: &mut Sector) -> Result<SectorFlags, DriveError> {
        self.last_track = track;
        Ok(self.image.read_sector(track, sector, buf)?)
    }

    fn write(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), DriveError> {
        self.check_writable()?;
        self.last_track = track;
        Ok(self.image.write_sector(track, sector, buf, flags)?)
    }

    fn format(&mut self) -> Result<(), DriveError> {
        self.check_writable()?;
        Ok(self.image.format()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::img::SECTOR_SIZE;
    use crate::img_raw::tests::memory;

    const SIZE: usize = 40 * 18 * SECTOR_SIZE;

    fn table(read_only: bool) -> DriveTable {
        let mut t = DriveTable::default();
        let description = Some("Games".into());
        t.mount(0, "a.img", description, read_only, Box::new(memory(SIZE)))
            .unwrap();
        t
    }

    fn mounted(t: &mut DriveTable, n: u8) -> bool {
        t.drive(n).is_some()
    }

    #[test]
    fn only_mounted_drives_are_found() {
        let mut t = table(false);
        assert!(mounted(&mut t, 0));
        assert!(!mounted(&mut t, 1));
        assert!(!mounted(&mut t, 4)); // RAM floppy
        assert_eq!(t.drive(0).unwrap().is_read_only(), Ok(false));
        assert_eq!(table(true).drive(0).unwrap().is_read_only(), Ok(true));
    }

    #[test]
    fn read_results() {
        let mut t = table(true);
        let mut d = t.drive(0).unwrap();
        let mut buf = [0xAA; 256];
        assert_eq!(d.read(0, 2, &mut buf), Ok(SectorFlags::default()));
        assert_eq!(buf, [1; 256]);
        assert_eq!(d.read(9, 9, &mut buf), Ok(SectorFlags { deleted: true }));
        assert_eq!(d.read(0, 19, &mut buf), Err(DriveError::NotFound));
    }

    #[test]
    fn write_results() {
        let buf = [0; 256];
        let flags = SectorFlags::default();
        let mut t = table(false);
        let mut d = t.drive(0).unwrap();
        assert_eq!(d.write(0, 1, &buf, flags), Ok(()));
        assert_eq!(d.write(0, 19, &buf, flags), Err(DriveError::NotFound));
        let mut t = table(true);
        let result = t.drive(0).unwrap().write(0, 1, &buf, flags);
        assert_eq!(result, Err(DriveError::WriteProtected));
    }

    #[test]
    fn seek_and_format_results() {
        let mut t = table(false);
        let mut d = t.drive(0).unwrap();
        assert_eq!(d.seek(TRACKS - 1), Ok(()));
        assert_eq!(d.seek(TRACKS), Err(DriveError::BadTrack));
        assert_eq!(d.format(), Ok(()));
        let mut t = table(true);
        assert_eq!(
            t.drive(0).unwrap().format(),
            Err(DriveError::WriteProtected)
        );
    }

    #[test]
    fn snapshot_tracks_activity() {
        let mut t = table(false);
        t.set_now(1234);
        let mut buf = [0; 256];
        t.drive(0).unwrap().read(7, 1, &mut buf).unwrap();
        let s = t.snapshot();
        assert_eq!(s[0].image.as_deref(), Some("a.img"));
        assert_eq!(s[0].description.as_deref(), Some("Games"));
        assert_eq!(s[0].last_track, Some(7));
        assert_eq!(s[0].last_access_ms, Some(1234));
        assert_eq!(s[1].image, None);
        assert_eq!(s[1].description, None);
    }

    #[test]
    fn writable_images_are_not_shared() {
        let t = table(false);
        assert_eq!(t.check_mount(1, "A.IMG", true), Err(MountError::InUse));
        assert_eq!(t.check_mount(0, "a.img", true), Ok(())); // replacing itself
        assert_eq!(t.check_mount(4, "b.img", true), Err(MountError::BadDrive));
        let t = table(true);
        assert_eq!(t.check_mount(1, "a.img", true), Ok(()));
        assert_eq!(t.check_mount(1, "a.img", false), Err(MountError::InUse));
    }

    #[test]
    fn eject_empties_drives() {
        let mut t = table(false);
        t.eject(0);
        assert!(!mounted(&mut t, 0));
        let mut t = table(false);
        t.eject_all();
        assert!(!mounted(&mut t, 0));
    }
}
