//! Raw `.img` disk images.

use crate::img::{
    logical_sector, Backing, DiskImage, ImageError, OpenError, Sector, SectorFlags, FORMAT_FILL,
    SECTOR_SIZE,
};
use std::io::{self, SeekFrom};

/// Sector bytes only, no metadata. The layout follows the PoC, which works with
/// the test image on a real Meritum: 18 sectors per track, whatever DEFD says.
pub struct RawImage<B> {
    backing: B,
}

impl<B: Backing> RawImage<B> {
    /// At least one whole sector; a partial last sector reads zero-padded.
    pub fn open(mut backing: B) -> Result<Self, OpenError> {
        let size = backing.size().map_err(|_| OpenError::Io)?;
        if size < SECTOR_SIZE as u64 {
            return Err(OpenError::Invalid);
        }
        Ok(Self { backing })
    }

    fn offset(track: u8, sector: u8) -> Result<u64, ImageError> {
        Ok(u64::from(logical_sector(track, sector)?) * SECTOR_SIZE as u64)
    }

    /// Raw images have nowhere to store the deleted-data mark. These sectors are
    /// written as deleted on a real disk and the system expects that status.
    fn is_deleted(track: u8, sector: u8) -> bool {
        track == 9 && sector >= 9
    }
}

impl<B: Backing> DiskImage for RawImage<B> {
    fn read_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &mut Sector,
    ) -> Result<SectorFlags, ImageError> {
        let offset = Self::offset(track, sector)?;
        buf.fill(0);
        self.backing
            .seek(SeekFrom::Start(offset))
            .map_err(|_| ImageError::Io)?;
        // Past the end of the file the rest of the sector stays zero, as in the PoC.
        let mut filled = 0;
        while filled < buf.len() {
            match self.backing.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(ImageError::Io),
            }
        }
        Ok(SectorFlags {
            deleted: Self::is_deleted(track, sector),
        })
    }

    /// The flags are dropped: a raw image has nowhere to keep them.
    fn write_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        _flags: SectorFlags,
    ) -> Result<(), ImageError> {
        let offset = Self::offset(track, sector)?;
        let size = self.backing.size().map_err(|_| ImageError::Io)?;
        if offset + SECTOR_SIZE as u64 > size {
            return Err(ImageError::NotFound); // an image never grows
        }
        self.backing
            .seek(SeekFrom::Start(offset))
            .map_err(|_| ImageError::Io)?;
        self.backing.write_all(buf).map_err(|_| ImageError::Io)?;
        self.backing.sync().map_err(|_| ImageError::Io)
    }

    fn format(&mut self) -> Result<(), ImageError> {
        let mut remaining = self.backing.size().map_err(|_| ImageError::Io)?;
        self.backing
            .seek(SeekFrom::Start(0))
            .map_err(|_| ImageError::Io)?;
        let fill = [FORMAT_FILL; SECTOR_SIZE];
        while remaining > 0 {
            let n = remaining.min(SECTOR_SIZE as u64) as usize;
            self.backing
                .write_all(&fill[..n])
                .map_err(|_| ImageError::Io)?;
            remaining -= n as u64;
        }
        self.backing.sync().map_err(|_| ImageError::Io)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::img::tests::Memory;
    use crate::img::TRACKS;
    use std::io::Cursor;

    pub(crate) fn memory(size: usize) -> RawImage<Memory> {
        let data = (0..size).map(|i| (i / SECTOR_SIZE) as u8).collect();
        RawImage::open(Memory {
            data: Cursor::new(data),
            fail: false,
        })
        .unwrap()
    }

    const FULL: usize = 40 * 18 * SECTOR_SIZE;

    #[test]
    fn offset_matches_poc_formula() {
        for (track, sector) in [(0u8, 1u8), (0, 18), (1, 1), (9, 9), (39, 18)] {
            let poc = (u64::from(track) * 18 + u64::from(sector) - 1) * 256;
            assert_eq!(RawImage::<Memory>::offset(track, sector), Ok(poc));
        }
    }

    #[test]
    fn open_needs_one_sector() {
        let open = |size: usize| {
            RawImage::open(Memory {
                data: Cursor::new(vec![0; size]),
                fail: false,
            })
            .map(|_| ())
        };
        assert_eq!(open(0), Err(OpenError::Invalid));
        assert_eq!(open(SECTOR_SIZE - 1), Err(OpenError::Invalid));
        assert_eq!(open(SECTOR_SIZE), Ok(()));
    }

    #[test]
    fn range_checks() {
        let mut image = memory(FULL);
        let mut buf = [0; SECTOR_SIZE];
        for (track, sector) in [(0, 0), (0, 19), (TRACKS, 1)] {
            assert_eq!(
                image.read_sector(track, sector, &mut buf),
                Err(ImageError::NotFound)
            );
        }
    }

    #[test]
    fn deleted_rule_is_the_poc_rule() {
        let mut image = memory(FULL);
        let mut buf = [0; SECTOR_SIZE];
        let deleted = |image: &mut RawImage<Memory>, t, s, buf: &mut Sector| {
            image.read_sector(t, s, buf).unwrap().deleted
        };
        assert!(!deleted(&mut image, 9, 8, &mut buf));
        assert!(deleted(&mut image, 9, 9, &mut buf));
        assert!(deleted(&mut image, 9, 18, &mut buf));
        assert!(!deleted(&mut image, 8, 9, &mut buf));
        assert!(!deleted(&mut image, 10, 18, &mut buf));
    }

    #[test]
    fn reads_past_end_are_zero_filled() {
        let mut image = memory(SECTOR_SIZE + 10);
        let mut buf = [0xAA; SECTOR_SIZE];
        image.read_sector(0, 2, &mut buf).unwrap();
        assert_eq!(&buf[..10], &[1; 10]);
        assert_eq!(&buf[10..], &[0; SECTOR_SIZE - 10]);
        image.read_sector(5, 1, &mut buf).unwrap();
        assert_eq!(buf, [0; SECTOR_SIZE]);
    }

    #[test]
    fn writes_round_trip_and_never_grow() {
        let mut image = memory(SECTOR_SIZE * 2);
        let data = [0x5A; SECTOR_SIZE];
        image
            .write_sector(0, 2, &data, SectorFlags::default())
            .unwrap();
        let mut buf = [0; SECTOR_SIZE];
        image.read_sector(0, 2, &mut buf).unwrap();
        assert_eq!(buf, data);
        assert_eq!(
            image.write_sector(0, 3, &data, SectorFlags::default()),
            Err(ImageError::NotFound)
        );
        assert_eq!(image.backing.size().unwrap(), SECTOR_SIZE as u64 * 2);
    }

    #[test]
    fn format_fills_and_keeps_size() {
        let size = SECTOR_SIZE * 3 + 7;
        let mut image = memory(size);
        image.format().unwrap();
        assert_eq!(image.backing.data.get_ref(), &vec![0xE5; size]);
    }

    #[test]
    fn io_failures_are_reported() {
        let mut image = memory(FULL);
        image.backing.fail = true;
        let mut buf = [0; SECTOR_SIZE];
        assert_eq!(image.read_sector(0, 1, &mut buf), Err(ImageError::Io));
        assert_eq!(
            image.write_sector(0, 1, &buf, SectorFlags::default()),
            Err(ImageError::Io)
        );
        assert_eq!(image.format(), Err(ImageError::Io));
    }
}
