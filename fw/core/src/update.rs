//! The firmware update file, `sedno_fw.bin`: a fixed header followed by an ESP-IDF
//! application image. `fw/tools/make_fw.py` writes it.
//!
//! | Offset | Size | Field                                   |
//! | ------ | ---- | --------------------------------------- |
//! | 0      | 8    | magic `SEDNO_FW`                        |
//! | 8      | 2    | format, 1                               |
//! | 10     | 2    | header size, 128                        |
//! | 12     | 4    | image size                              |
//! | 16     | 32   | version, UTF-8, NUL-padded              |
//! | 48     | 8    | build time, Unix seconds UTC            |
//! | 56     | 4    | image CRC-32                            |
//! | 60     | 64   | reserved, zero                          |
//! | 124    | 4    | header CRC-32 over bytes 0..124         |
//!
//! Little-endian. Both checksums are CRC-32/ISO-HDLC, as in zlib.

pub const HEADER_SIZE: usize = 128;
pub const MAGIC: [u8; 8] = *b"SEDNO_FW";
pub const FORMAT: u16 = 1;
pub const VERSION_SIZE: usize = 32;

const HEADER_CRC_OFFSET: usize = HEADER_SIZE - 4;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Header {
    pub version: String,
    pub build_time: u64,
    pub image_size: u32,
    pub image_crc: u32,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum HeaderError {
    Magic,
    Format,
    HeaderSize,
    HeaderCrc,
    Version,
    /// Empty, or bigger than the slot it would go into.
    ImageSize,
}

impl Header {
    /// Checks everything the header alone can tell. `max_image_size` is the size
    /// of the OTA slot.
    pub fn parse(bytes: &[u8; HEADER_SIZE], max_image_size: u32) -> Result<Self, HeaderError> {
        if bytes[0..8] != MAGIC {
            return Err(HeaderError::Magic);
        }
        if crc32(&bytes[..HEADER_CRC_OFFSET]) != u32_at(bytes, HEADER_CRC_OFFSET) {
            return Err(HeaderError::HeaderCrc);
        }
        if u16_at(bytes, 8) != FORMAT {
            return Err(HeaderError::Format);
        }
        if usize::from(u16_at(bytes, 10)) != HEADER_SIZE {
            return Err(HeaderError::HeaderSize);
        }
        let image_size = u32_at(bytes, 12);
        if image_size == 0 || image_size > max_image_size {
            return Err(HeaderError::ImageSize);
        }
        let field = &bytes[16..16 + VERSION_SIZE];
        let len = field.iter().position(|&b| b == 0).unwrap_or(VERSION_SIZE);
        let version = std::str::from_utf8(&field[..len]).map_err(|_| HeaderError::Version)?;
        if version.is_empty() || field[len..].iter().any(|&b| b != 0) {
            return Err(HeaderError::Version);
        }
        Ok(Self {
            version: version.into(),
            build_time: u64::from_le_bytes(bytes[48..56].try_into().unwrap()),
            image_size,
            image_crc: u32_at(bytes, 56),
        })
    }

    /// The inverse of `parse`. The version must be shorter than `VERSION_SIZE`.
    pub fn encode(&self) -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[0..8].copy_from_slice(&MAGIC);
        bytes[8..10].copy_from_slice(&FORMAT.to_le_bytes());
        bytes[10..12].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
        bytes[12..16].copy_from_slice(&self.image_size.to_le_bytes());
        bytes[16..16 + self.version.len()].copy_from_slice(self.version.as_bytes());
        bytes[48..56].copy_from_slice(&self.build_time.to_le_bytes());
        bytes[56..60].copy_from_slice(&self.image_crc.to_le_bytes());
        let crc = crc32(&bytes[..HEADER_CRC_OFFSET]);
        bytes[HEADER_CRC_OFFSET..].copy_from_slice(&crc.to_le_bytes());
        bytes
    }

    /// The file holds the running build: same version and same build time. The
    /// version alone isn't enough, two `-dirty` builds of one commit share it.
    /// Any other difference, also an older version, is an update.
    pub fn is_same_build(&self, version: &str, build_time: u64) -> bool {
        self.version == version && self.build_time == build_time
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Streaming CRC-32/ISO-HDLC.
#[derive(Clone, Copy)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Self(!0)
    }
}

impl Crc32 {
    pub fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 = CRC_TABLE[usize::from((self.0 as u8) ^ byte)] ^ (self.0 >> 8);
        }
    }

    pub fn finish(self) -> u32 {
        !self.0
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = Crc32::default();
    crc.update(data);
    crc.finish()
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT: u32 = 0x1E_0000;

    /// Generated by Python's `struct` and `zlib`, and checked by
    /// `fw/tools/make_fw.py --self-test`: both sides must produce exactly these
    /// bytes for `vector_header()`.
    const VECTOR_HEX: [&str; 4] = [
        "5345444e4f5f46570100800030201000302e312e302b65353032353231000000",
        "000000000000000000000000000000004c2a6b69000000007856341200000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000000000000003a7cba12",
    ];

    fn vector_header() -> Header {
        Header {
            version: "0.1.0+e502521".into(),
            build_time: 1_768_630_860,
            image_size: 0x0010_2030,
            image_crc: 0x1234_5678,
        }
    }

    #[test]
    fn crc32_matches_zlib() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let mut streamed = Crc32::default();
        streamed.update(b"1234");
        streamed.update(b"56789");
        assert_eq!(streamed.finish(), 0xCBF4_3926);
    }

    #[test]
    fn round_trip() {
        let header = vector_header();
        assert_eq!(Header::parse(&header.encode(), SLOT), Ok(header));
    }

    #[test]
    fn matches_the_shared_vector() {
        let hex: String = vector_header()
            .encode()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, VECTOR_HEX.concat());
    }

    /// Changes one field and recomputes the header CRC, so only that check fails.
    fn patched(f: impl FnOnce(&mut [u8; HEADER_SIZE])) -> [u8; HEADER_SIZE] {
        let mut bytes = vector_header().encode();
        f(&mut bytes);
        let crc = crc32(&bytes[..HEADER_CRC_OFFSET]);
        bytes[HEADER_CRC_OFFSET..].copy_from_slice(&crc.to_le_bytes());
        bytes
    }

    #[test]
    fn rejects_bad_headers() {
        let parse = |bytes: [u8; HEADER_SIZE]| Header::parse(&bytes, SLOT);
        assert_eq!(parse(patched(|b| b[0] = b'X')), Err(HeaderError::Magic));
        assert_eq!(parse(patched(|b| b[8] = 2)), Err(HeaderError::Format));
        assert_eq!(parse(patched(|b| b[10] = 64)), Err(HeaderError::HeaderSize));
        let mut corrupt = vector_header().encode();
        corrupt[20] ^= 1;
        assert_eq!(parse(corrupt), Err(HeaderError::HeaderCrc));
        let empty = patched(|b| b[12..16].fill(0));
        assert_eq!(parse(empty), Err(HeaderError::ImageSize));
        let too_big = patched(|b| b[12..16].copy_from_slice(&(SLOT + 1).to_le_bytes()));
        assert_eq!(parse(too_big), Err(HeaderError::ImageSize));
        let no_version = patched(|b| b[16..48].fill(0));
        assert_eq!(parse(no_version), Err(HeaderError::Version));
        let gap = patched(|b| b[40] = b'x');
        assert_eq!(parse(gap), Err(HeaderError::Version));
        let not_utf8 = patched(|b| b[16] = 0xFF);
        assert_eq!(parse(not_utf8), Err(HeaderError::Version));
    }

    #[test]
    fn same_build_needs_version_and_time() {
        let header = vector_header();
        assert!(header.is_same_build("0.1.0+e502521", 1_768_630_860));
        assert!(!header.is_same_build("0.1.0+e502521", 1_768_630_861));
        assert!(!header.is_same_build("0.1.1+aaaaaaa", 1_768_630_860));
    }
}
