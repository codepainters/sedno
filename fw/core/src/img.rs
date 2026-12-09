//! Disk images: what the formats share. Raw `.img` files are in `crate::img_raw`,
//! Extended DSK files in `crate::img_dsk`.
//!
//! Both formats hold the same geometry, 40 tracks of 18 sectors, and the host's
//! (track, sector) reaches either one through a logical sector number.

use std::fs::File;
use std::io::{self, Read, Seek, Write};

pub const SECTOR_SIZE: usize = 256;
pub type Sector = [u8; SECTOR_SIZE];

pub const SECTORS_PER_TRACK: u8 = 18;
/// Tracks on a disk, numbered from 0. Both formats have this many, and the
/// host's track parameter must be below it.
pub const TRACKS: u8 = 40;
pub(crate) const FORMAT_FILL: u8 = 0xE5;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ImageError {
    /// Track or sector outside the image.
    NotFound,
    /// The card failed underneath the image.
    Io,
}

/// Why an image can't be mounted.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum OpenError {
    /// Not an image of the supported format and geometry.
    Invalid,
    /// The card failed while reading it.
    Io,
}

/// Per-sector information returned with a read and given with a write.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Default)]
pub struct SectorFlags {
    pub deleted: bool,
}

pub trait DiskImage {
    fn read_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &mut Sector,
    ) -> Result<SectorFlags, ImageError>;
    fn write_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), ImageError>;
    fn format(&mut self) -> Result<(), ImageError>;
}

/// The host's (track, sector) as a 0-based logical sector number. Tracks are
/// 0-39, sectors 1-18, whatever `DEFD` says.
pub fn logical_sector(track: u8, sector: u8) -> Result<u32, ImageError> {
    if track >= TRACKS || !(1..=SECTORS_PER_TRACK).contains(&sector) {
        return Err(ImageError::NotFound);
    }
    Ok(u32::from(track) * u32::from(SECTORS_PER_TRACK) + u32::from(sector - 1))
}

/// Storage underneath an image: `File` on the target, in-memory in tests.
pub trait Backing: Read + Write + Seek {
    fn sync(&mut self) -> io::Result<()>;
    fn size(&mut self) -> io::Result<u64>;
}

impl Backing for File {
    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }

    fn size(&mut self) -> io::Result<u64> {
        Ok(self.metadata()?.len())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Cursor, SeekFrom};

    /// In-memory backing; `fail` makes every access fail like a pulled card.
    pub(crate) struct Memory {
        pub data: Cursor<Vec<u8>>,
        pub fail: bool,
    }

    fn failure() -> io::Error {
        io::Error::other("card gone")
    }

    impl Read for Memory {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.fail {
                return Err(failure());
            }
            self.data.read(buf)
        }
    }

    impl Write for Memory {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.fail {
                return Err(failure());
            }
            self.data.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Memory {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.data.seek(pos)
        }
    }

    impl Backing for Memory {
        fn sync(&mut self) -> io::Result<()> {
            if self.fail {
                Err(failure())
            } else {
                Ok(())
            }
        }

        fn size(&mut self) -> io::Result<u64> {
            Ok(self.data.get_ref().len() as u64)
        }
    }
}
