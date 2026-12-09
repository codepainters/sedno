//! Extended DSK images (`EXTENDED CPC DSK File`). Only the geometry the Meritum
//! uses is accepted: 40 tracks, one side, 18 sectors of 256 bytes. Unlike a raw image,
//! each sector carries its own deleted-data mark.

use crate::img::{
    logical_sector, Backing, DiskImage, ImageError, OpenError, Sector, SectorFlags, FORMAT_FILL,
    SECTORS_PER_TRACK, SECTOR_SIZE, TRACKS,
};
use std::io::{self, SeekFrom};

/// Size of the Disk and Track Information Blocks, and the unit of track sizes.
const INFO_BLOCK_LEN: usize = 256;
const SPT: usize = SECTORS_PER_TRACK as usize;
/// A track as the Meritum needs it: its information block and 18 sectors.
const TRACK_SIZE: u64 = (INFO_BLOCK_LEN + SPT * SECTOR_SIZE) as u64;
/// The N parameter of a 256-byte sector.
const SIZE_CODE_256: u8 = 1;
/// ST2 bit 6, CM: the sector has a deleted-data address mark.
const ST2_DELETED: u8 = 0x40;

/// The standard format's `MV - CPC` images aren't supported.
const DISK_MAGIC: &[u8] = b"EXTENDED";
const TRACK_MAGIC: &[u8] = b"Track-Info";
/// Size of a sector information entry.
const SECTOR_INFO_SIZE: usize = 8;

/// Byte offsets in the Disk Information Block.
mod dib_offset {
    pub const TRACKS: usize = 0x30;
    pub const SIDES: usize = 0x31;
    pub const TRACK_SIZES: usize = 0x34;
}

/// Byte offsets in a Track Information Block.
mod tib_offset {
    pub const NUMBER: usize = 0x10;
    pub const SIDE: usize = 0x11;
    pub const SECTOR_SIZE: usize = 0x14;
    pub const SECTORS: usize = 0x15;
    /// The sector information list.
    pub const ENTRIES: usize = 0x18;
}

/// Byte offsets in a sector information entry.
mod sector_info_offset {
    pub const ID: usize = 2;
    pub const SIZE: usize = 3;
    pub const ST1: usize = 4;
    pub const ST2: usize = 5;
    /// Actual data length, little endian.
    pub const LENGTH: usize = 6;
}

/// Marks an unused `Track::slot` entry while parsing.
const NO_SLOT: u8 = u8::MAX;

/// A track's layout, read once at mount.
struct Track {
    /// Start of the Track Information Block.
    offset: u64,
    /// Storage index of each sector, by sector ID − 1. Sectors are usually stored
    /// interleaved.
    slot: [u8; SPT],
    /// ST2 of each sector, by storage index.
    st2: [u8; SPT],
}

impl Track {
    fn parse(cylinder: usize, offset: u64, header: &[u8; INFO_BLOCK_LEN]) -> Result<Self, OpenError> {
        // Track-Info - check track parameters matches our hardcoded assumptions
        if !header.starts_with(TRACK_MAGIC)
            || usize::from(header[tib_offset::NUMBER]) != cylinder
            || header[tib_offset::SIDE] != 0
            || header[tib_offset::SECTOR_SIZE] != SIZE_CODE_256
            || usize::from(header[tib_offset::SECTORS]) != SPT
        {
            return Err(OpenError::Invalid);
        }

        // note: slot is indexed by (sector ID - 1), while st2 is indexed by physical index
        let mut slot = [NO_SLOT; SPT];
        let mut st2 = [0; SPT];

        // parse the sector table entries
        let entries = header[tib_offset::ENTRIES..].chunks_exact(SECTOR_INFO_SIZE);
        for (index, info) in entries.take(SPT).enumerate() {
            // Older writers leave the actual length 0.
            let length =
                u16::from_le_bytes([info[sector_info_offset::LENGTH], info[sector_info_offset::LENGTH + 1]]);
            if info[sector_info_offset::SIZE] != SIZE_CODE_256
                || !(length == 0 || length == SECTOR_SIZE as u16)
            {
                return Err(OpenError::Invalid);
            }
            // IDs are 1..=18, each once, so every slot gets filled.
            let entry = usize::from(info[sector_info_offset::ID])
                .checked_sub(1)
                .and_then(|i| slot.get_mut(i))
                .filter(|entry| **entry == NO_SLOT)
                .ok_or(OpenError::Invalid)?;

            // entry points to (ID-1)-th entry in slot array, index is a physical layout index
            *entry = index as u8;
            st2[index] = info[sector_info_offset::ST2];
        }
        Ok(Self { offset, slot, st2 })
    }

    fn data_offset(&self, index: usize) -> u64 {
        self.offset + (INFO_BLOCK_LEN + index * SECTOR_SIZE) as u64
    }

    fn st2_offset(&self, index: usize) -> u64 {
        self.offset + (tib_offset::ENTRIES + index * SECTOR_INFO_SIZE + sector_info_offset::ST2) as u64
    }
}

pub struct DskImage<B> {
    backing: B,
    tracks: Vec<Track>,
}

impl<B: Backing> DskImage<B> {
    /// Checks the whole image and caches where each sector is.
    pub fn open(mut backing: B) -> Result<Self, OpenError> {
        let size = backing.size().map_err(|_| OpenError::Io)?;
        let mut block = [0; INFO_BLOCK_LEN];
        read_block(&mut backing, 0, size, &mut block)?;
        if !block.starts_with(DISK_MAGIC)
            || block[dib_offset::TRACKS] != TRACKS
            || block[dib_offset::SIDES] != 1
        {
            return Err(OpenError::Invalid);
        }

        let sizes = block[dib_offset::TRACK_SIZES..][..usize::from(TRACKS)].to_vec();
        let mut tracks = Vec::with_capacity(sizes.len());
        let mut offset = INFO_BLOCK_LEN as u64;
        for (cylinder, units) in sizes.into_iter().enumerate() {
            // A size of 0 is an unformatted track.
            let length = u64::from(units) * INFO_BLOCK_LEN as u64;
            if length < TRACK_SIZE || offset + TRACK_SIZE > size {
                return Err(OpenError::Invalid);
            }
            read_block(&mut backing, offset, size, &mut block)?;
            tracks.push(Track::parse(cylinder, offset, &block)?);
            offset += length;
        }
        Ok(Self { backing, tracks })
    }

    /// The track and storage index of a sector. The image has the geometry the
    /// host assumes, so this finds sector ID `sector` on cylinder `track`. `open`
    /// checked there are `TRACKS` tracks, which `logical_sector` stays within.
    fn locate(&self, track: u8, sector: u8) -> Result<(usize, usize), ImageError> {
        let lsn = logical_sector(track, sector)? as usize;
        let (cylinder, id_index) = (lsn / SPT, lsn % SPT);
        Ok((cylinder, usize::from(self.tracks[cylinder].slot[id_index])))
    }

    fn seek(&mut self, offset: u64) -> Result<&mut B, ImageError> {
        self.backing
            .seek(SeekFrom::Start(offset))
            .map_err(|_| ImageError::Io)?;
        Ok(&mut self.backing)
    }
}

/// Reads a whole block that must lie within the image.
fn read_block<B: Backing>(
    backing: &mut B,
    offset: u64,
    size: u64,
    block: &mut [u8; INFO_BLOCK_LEN],
) -> Result<(), OpenError> {
    if offset + INFO_BLOCK_LEN as u64 > size {
        return Err(OpenError::Invalid);
    }
    let result = backing
        .seek(SeekFrom::Start(offset))
        .and_then(|_| backing.read_exact(block));
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(OpenError::Invalid),
        Err(_) => Err(OpenError::Io),
    }
}

impl<B: Backing> DiskImage for DskImage<B> {
    fn read_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &mut Sector,
    ) -> Result<SectorFlags, ImageError> {
        let (cylinder, index) = self.locate(track, sector)?;
        let offset = self.tracks[cylinder].data_offset(index);
        // `open` checked the size, so a short read is the card's fault.
        self.seek(offset)?
            .read_exact(buf)
            .map_err(|_| ImageError::Io)?;
        Ok(SectorFlags {
            deleted: self.tracks[cylinder].st2[index] & ST2_DELETED != 0,
        })
    }

    /// Also records the deleted-data mark, keeping the other ST2 bits.
    fn write_sector(
        &mut self,
        track: u8,
        sector: u8,
        buf: &Sector,
        flags: SectorFlags,
    ) -> Result<(), ImageError> {
        let (cylinder, index) = self.locate(track, sector)?;
        let offset = self.tracks[cylinder].data_offset(index);
        self.seek(offset)?
            .write_all(buf)
            .map_err(|_| ImageError::Io)?;
        let old = self.tracks[cylinder].st2[index];
        let new = if flags.deleted {
            old | ST2_DELETED
        } else {
            old & !ST2_DELETED
        };
        if new != old {
            let offset = self.tracks[cylinder].st2_offset(index);
            self.seek(offset)?
                .write_all(&[new])
                .map_err(|_| ImageError::Io)?;
            self.tracks[cylinder].st2[index] = new;
        }
        self.backing.sync().map_err(|_| ImageError::Io)
    }

    /// Fresh sectors: filled, with no status bits. The layout stays as it is.
    fn format(&mut self) -> Result<(), ImageError> {
        let fill = [FORMAT_FILL; SECTOR_SIZE];
        for cylinder in 0..self.tracks.len() {
            let offset = self.tracks[cylinder].offset;
            let mut header = [0; INFO_BLOCK_LEN];
            self.seek(offset)?
                .read_exact(&mut header)
                .map_err(|_| ImageError::Io)?;
            for info in header[tib_offset::ENTRIES..]
                .chunks_exact_mut(SECTOR_INFO_SIZE)
                .take(SPT)
            {
                info[sector_info_offset::ST1] = 0;
                info[sector_info_offset::ST2] = 0;
            }
            let backing = self.seek(offset)?;
            backing.write_all(&header).map_err(|_| ImageError::Io)?;
            for _ in 0..SPT {
                backing.write_all(&fill).map_err(|_| ImageError::Io)?;
            }
            self.tracks[cylinder].st2 = [0; SPT];
        }
        self.backing.sync().map_err(|_| ImageError::Io)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::img::tests::Memory;
    use std::io::Cursor;

    const DELETED: SectorFlags = SectorFlags { deleted: true };
    const NORMAL: SectorFlags = SectorFlags { deleted: false };
    const IMAGE_SIZE: usize = INFO_BLOCK_LEN + TRACKS as usize * TRACK_SIZE as usize;

    /// Sector ID stored at `index`: the interleave of the sample image,
    /// 11, 4, 15, 8, 1, ...
    fn id_at(index: usize) -> u8 {
        ((10 + 11 * index) % SPT) as u8 + 1
    }

    fn track_at(cylinder: usize) -> usize {
        INFO_BLOCK_LEN + cylinder * TRACK_SIZE as usize
    }

    fn info_at(cylinder: usize, index: usize) -> usize {
        track_at(cylinder) + tib_offset::ENTRIES + index * SECTOR_INFO_SIZE
    }

    /// The bytes of sector `id` on `cylinder`.
    fn contents(cylinder: usize, id: u8) -> Sector {
        let mut data = [0; SECTOR_SIZE];
        for pair in data.chunks_exact_mut(2) {
            pair.copy_from_slice(&[cylinder as u8, id]);
        }
        data
    }

    /// An image like the sample: track 9, sectors 9-18 deleted. Sector 3 on
    /// cylinder 20 also has the mark, and sector 5 on cylinder 1 has the DD bit.
    fn bytes() -> Vec<u8> {
        let mut image = vec![0; IMAGE_SIZE];
        image[..34].copy_from_slice(b"EXTENDED CPC DSK File\r\nDisk-Info\r\n");
        image[0x22..0x26].copy_from_slice(b"test");
        image[dib_offset::TRACKS] = TRACKS;
        image[dib_offset::SIDES] = 1;
        image[dib_offset::TRACK_SIZES..][..TRACKS as usize]
            .fill((TRACK_SIZE / INFO_BLOCK_LEN as u64) as u8);
        for cylinder in 0..TRACKS as usize {
            let track = &mut image[track_at(cylinder)..][..TRACK_SIZE as usize];
            track[..12].copy_from_slice(b"Track-Info\r\n");
            track[tib_offset::NUMBER] = cylinder as u8;
            track[tib_offset::SECTOR_SIZE] = SIZE_CODE_256;
            track[tib_offset::SECTORS] = SPT as u8;
            track[0x16] = 0x4E;
            track[0x17] = 0xE5;
            for index in 0..SPT {
                let id = id_at(index);
                let info = &mut track[tib_offset::ENTRIES + index * SECTOR_INFO_SIZE..][..SECTOR_INFO_SIZE];
                info[..4].copy_from_slice(&[cylinder as u8, 0, id, SIZE_CODE_256]);
                info[sector_info_offset::ST2] = match (cylinder, id) {
                    (9, 9..) | (20, 3) => ST2_DELETED,
                    (1, 5) => 0x20,
                    _ => 0,
                };
                info[sector_info_offset::LENGTH + 1] = 1; // 256, little endian
                let data = &mut track[INFO_BLOCK_LEN + index * SECTOR_SIZE..][..SECTOR_SIZE];
                data.copy_from_slice(&contents(cylinder, id));
            }
        }
        image
    }

    fn open_bytes(bytes: Vec<u8>) -> Result<DskImage<Memory>, OpenError> {
        DskImage::open(Memory {
            data: Cursor::new(bytes),
            fail: false,
        })
    }

    fn open_edited(edit: impl FnOnce(&mut Vec<u8>)) -> Result<DskImage<Memory>, OpenError> {
        let mut image = bytes();
        edit(&mut image);
        open_bytes(image)
    }

    pub(crate) fn image() -> DskImage<Memory> {
        open_bytes(bytes()).unwrap()
    }

    fn file(image: &DskImage<Memory>) -> &Vec<u8> {
        image.backing.data.get_ref()
    }

    #[test]
    fn reads_follow_the_interleave() {
        let mut image = image();
        let mut buf = [0; SECTOR_SIZE];
        for track in 0..TRACKS {
            for sector in 1..=SPT as u8 {
                image.read_sector(track, sector, &mut buf).unwrap();
                assert_eq!(buf, contents(track.into(), sector), "{track}/{sector}");
            }
        }
    }

    #[test]
    fn out_of_range_sectors_are_not_found() {
        let mut image = image();
        let mut buf = [0; SECTOR_SIZE];
        for (track, sector) in [(0, 0), (0, 19), (TRACKS, 1), (0xFF, 1)] {
            assert_eq!(
                image.read_sector(track, sector, &mut buf),
                Err(ImageError::NotFound)
            );
            assert_eq!(
                image.write_sector(track, sector, &buf, NORMAL),
                Err(ImageError::NotFound)
            );
        }
    }

    #[test]
    fn deleted_mark_comes_from_st2() {
        let mut image = image();
        let mut buf = [0; SECTOR_SIZE];
        let mut deleted = |t, s| image.read_sector(t, s, &mut buf).unwrap().deleted;
        assert!(!deleted(9, 8));
        assert!(deleted(9, 9));
        assert!(deleted(9, 18));
        assert!(deleted(20, 3));
        assert!(!deleted(20, 4));
        assert!(!deleted(1, 5)); // another ST2 bit
    }

    #[test]
    fn writes_round_trip() {
        let mut image = image();
        let data = [0x5A; SECTOR_SIZE];
        image.write_sector(3, 7, &data, NORMAL).unwrap();
        let mut buf = [0; SECTOR_SIZE];
        assert_eq!(image.read_sector(3, 7, &mut buf), Ok(NORMAL));
        assert_eq!(buf, data);
        // The neighbours in storage order are untouched.
        image.read_sector(3, 6, &mut buf).unwrap();
        assert_eq!(buf, contents(3, 6));
        image.read_sector(3, 8, &mut buf).unwrap();
        assert_eq!(buf, contents(3, 8));
        assert_eq!(file(&image).len(), IMAGE_SIZE);
    }

    #[test]
    fn writes_record_the_deleted_mark() {
        let mut image = image();
        let data = [0; SECTOR_SIZE];
        let mut buf = [0; SECTOR_SIZE];
        let index = |id| (0..SPT).find(|&i| id_at(i) == id).unwrap();
        let st2 = |image: &DskImage<Memory>, cylinder, id| {
            file(image)[info_at(cylinder, index(id)) + sector_info_offset::ST2]
        };

        image.write_sector(1, 5, &data, DELETED).unwrap();
        assert_eq!(image.read_sector(1, 5, &mut buf), Ok(DELETED));
        assert_eq!(st2(&image, 1, 5), 0x60);
        image.write_sector(1, 5, &data, NORMAL).unwrap();
        assert_eq!(image.read_sector(1, 5, &mut buf), Ok(NORMAL));
        assert_eq!(st2(&image, 1, 5), 0x20);

        image.write_sector(9, 10, &data, NORMAL).unwrap();
        assert_eq!(st2(&image, 9, 10), 0);
        image.write_sector(9, 11, &data, DELETED).unwrap();
        assert_eq!(st2(&image, 9, 11), ST2_DELETED);

        // The cache was updated too: a reopened image agrees.
        let mut image = open_bytes(file(&image).clone()).unwrap();
        assert_eq!(image.read_sector(9, 10, &mut buf), Ok(NORMAL));
        assert_eq!(image.read_sector(9, 11, &mut buf), Ok(DELETED));
        assert_eq!(image.read_sector(1, 5, &mut buf), Ok(NORMAL));
    }

    #[test]
    fn format_fills_sectors_and_clears_status() {
        let mut image = image();
        let before = file(&image).clone();
        image.format().unwrap();
        let after = file(&image);
        assert_eq!(after.len(), before.len());
        assert_eq!(after[..INFO_BLOCK_LEN], before[..INFO_BLOCK_LEN]);
        for cylinder in 0..TRACKS as usize {
            let track = track_at(cylinder);
            let data = &after[track + INFO_BLOCK_LEN..][..SPT * SECTOR_SIZE];
            assert!(data.iter().all(|&b| b == FORMAT_FILL));
            for index in 0..SPT {
                let info = info_at(cylinder, index);
                assert_eq!(after[info + sector_info_offset::ST1..][..2], [0, 0]);
                // Everything else in the header stays.
                assert_eq!(after[info..][..4], before[info..][..4]);
                assert_eq!(after[info + 6..][..2], before[info + 6..][..2]);
            }
            assert_eq!(
                after[track..][..tib_offset::ENTRIES],
                before[track..][..tib_offset::ENTRIES]
            );
        }
        let mut buf = [0; SECTOR_SIZE];
        assert_eq!(image.read_sector(9, 9, &mut buf), Ok(NORMAL));
        assert_eq!(buf, [FORMAT_FILL; SECTOR_SIZE]);
    }

    #[test]
    fn accepts_zero_data_length() {
        let image = open_edited(|image| {
            for index in 0..SPT {
                image[info_at(5, index) + sector_info_offset::LENGTH + 1] = 0;
            }
        });
        assert!(image.is_ok());
    }

    #[test]
    fn accepts_padded_tracks() {
        let image = open_edited(|image| {
            image[dib_offset::TRACK_SIZES + 39] += 1; // the last track, padding past the end
            image.extend([0; INFO_BLOCK_LEN]);
        });
        assert!(image.is_ok());
    }

    #[test]
    fn rejects_other_formats_and_geometries() {
        type Edit = fn(&mut Vec<u8>);
        let cases: [(&str, Edit); 15] = [
            ("standard DSK", |i| {
                i[..34].copy_from_slice(b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n")
            }),
            ("two sides", |i| i[dib_offset::SIDES] = 2),
            ("35 tracks", |i| i[dib_offset::TRACKS] = 35),
            ("unformatted track", |i| i[dib_offset::TRACK_SIZES + 7] = 0),
            ("short track", |i| i[dib_offset::TRACK_SIZES + 7] = 0x12),
            ("track magic", |i| i[track_at(3)] = b't'),
            ("track number", |i| {
                i[track_at(3) + tib_offset::NUMBER] = 4
            }),
            ("side number", |i| i[track_at(3) + tib_offset::SIDE] = 1),
            ("10 sectors", |i| {
                i[track_at(3) + tib_offset::SECTORS] = 10
            }),
            ("512-byte sectors", |i| {
                i[track_at(3) + tib_offset::SECTOR_SIZE] = 2
            }),
            ("sector size code", |i| {
                i[info_at(3, 4) + sector_info_offset::SIZE] = 2
            }),
            ("data length", |i| {
                i[info_at(3, 4) + sector_info_offset::LENGTH + 1] = 2
            }),
            ("duplicate ID", |i| {
                i[info_at(3, 4) + sector_info_offset::ID] = i[info_at(3, 5) + sector_info_offset::ID]
            }),
            ("ID 19", |i| i[info_at(3, 4) + sector_info_offset::ID] = 19),
            ("truncated", |i| i.truncate(IMAGE_SIZE - 1)),
        ];
        for (name, edit) in cases {
            assert_eq!(open_edited(edit).err(), Some(OpenError::Invalid), "{name}");
        }
        assert_eq!(open_bytes(vec![]).err(), Some(OpenError::Invalid));
        assert_eq!(
            open_bytes(bytes()[..100].to_vec()).err(),
            Some(OpenError::Invalid)
        );
    }

    #[test]
    fn io_failures_are_reported() {
        let failing = DskImage::open(Memory {
            data: Cursor::new(bytes()),
            fail: true,
        });
        assert_eq!(failing.err(), Some(OpenError::Io));

        let mut image = image();
        image.backing.fail = true;
        let mut buf = [0; SECTOR_SIZE];
        assert_eq!(image.read_sector(0, 1, &mut buf), Err(ImageError::Io));
        assert_eq!(image.write_sector(0, 1, &buf, NORMAL), Err(ImageError::Io));
        assert_eq!(image.format(), Err(ImageError::Io));
    }
}
