#!/usr/bin/env python3
"""Builds sedno_fw.bin, the firmware update file Sedno installs from the SD card.

The file is a 128-byte header followed by the ESP-IDF application image. The
header layout is documented in fw/core/src/update.rs; both sides check it
against the same test vector (--self-test here, `cargo test` there).

    make_fw.py                      # from the release ELF, writes ./sedno_fw.bin
    make_fw.py --elf PATH -o FILE   # from another ELF
    make_fw.py --bin PATH           # from an app image made by espflash save-image
    make_fw.py --show FILE          # decode and verify an update file
    make_fw.py --self-test

The version and build time come from the image's app descriptor, which the
firmware fills from build.rs, so the header always matches the image.
Requires espflash for --elf, otherwise only the Python standard library.
"""

import argparse
import csv
import datetime
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

MAGIC = b"SEDNO_FW"
FORMAT = 1
HEADER_SIZE = 128
# magic, format, header size, image size, version, build time, image CRC, reserved
HEADER = struct.Struct("<8sHHI32sQI64s")
assert HEADER.size == HEADER_SIZE - 4  # the header CRC follows

IMAGE_MAGIC = 0xE9
APP_DESC_OFFSET = 0x20  # 24-byte image header, 8-byte segment header
APP_DESC_MAGIC = 0xABCD5432

FW_DIR = Path(__file__).resolve().parent.parent
DEFAULT_ELF = FW_DIR / "firmware/target/xtensa-esp32s3-espidf/release/sedno-firmware"
PARTITIONS = FW_DIR / "firmware/partitions.csv"

# Test data - see self_test() below. Shared with fw/core/src/update.rs.
VECTOR = dict(version="0.1.0+e502521", build_time=1_768_630_860,
              image_size=0x0010_2030, image_crc=0x1234_5678)
VECTOR_HEX = (
    "5345444e4f5f46570100800030201000302e312e302b65353032353231000000"
    "000000000000000000000000000000004c2a6b69000000007856341200000000"
    "0000000000000000000000000000000000000000000000000000000000000000"
    "000000000000000000000000000000000000000000000000000000003a7cba12"
)


class Error(Exception):
    pass


def encode_header(version, build_time, image_size, image_crc):
    raw = version.encode()
    if not 0 < len(raw) < 32:
        raise Error(f"version {version!r} must be 1 to 31 bytes")
    body = HEADER.pack(MAGIC, FORMAT, HEADER_SIZE, image_size, raw, build_time,
                       image_crc, bytes(64))
    return body + struct.pack("<I", zlib.crc32(body))


def decode_header(data):
    if len(data) < HEADER_SIZE:
        raise Error("shorter than the header")
    body, (crc,) = data[:HEADER_SIZE - 4], struct.unpack_from("<I", data, HEADER_SIZE - 4)
    magic, fmt, size, image_size, version, build_time, image_crc, _ = HEADER.unpack(body)
    if magic != MAGIC:
        raise Error("bad magic")
    if zlib.crc32(body) != crc:
        raise Error("header CRC mismatch")
    if fmt != FORMAT or size != HEADER_SIZE:
        raise Error(f"unknown format {fmt} or header size {size}")
    return dict(version=version.rstrip(b"\0").decode(), build_time=build_time,
                image_size=image_size, image_crc=image_crc)


def app_info(image):
    """Version and build time from the app descriptor of an ESP-IDF image."""
    if len(image) < APP_DESC_OFFSET + 0x80 or image[0] != IMAGE_MAGIC:
        raise Error("not an ESP-IDF application image")
    desc = image[APP_DESC_OFFSET:]
    (magic,) = struct.unpack_from("<I", desc)
    if magic != APP_DESC_MAGIC:
        raise Error("no app descriptor in the image")

    def text(offset, size):
        return desc[offset:offset + size].split(b"\0")[0].decode()

    version, clock, date = text(0x10, 32), text(0x50, 16), text(0x60, 16)
    try:
        when = datetime.datetime.strptime(f"{date} {clock}", "%Y-%m-%d %H:%M:%S")
    except ValueError:
        raise Error(f"app descriptor date {date!r} {clock!r} isn't from Sedno's build.rs")
    return version, int(when.replace(tzinfo=datetime.timezone.utc).timestamp())


def slot_size():
    """The size of ota_0 in partitions.csv."""
    with open(PARTITIONS, newline="") as f:
        rows = (row for row in csv.reader(f) if row and not row[0].lstrip().startswith("#"))
        for row in rows:
            if row[0].strip() == "ota_0":
                return int(row[4].strip(), 0)
    raise Error(f"no ota_0 in {PARTITIONS}")


def save_image(elf, out):
    command = ["espflash", "save-image", "--chip", "esp32s3",
               "--partition-table", str(PARTITIONS), str(elf), str(out)]
    try:
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
    except FileNotFoundError:
        raise Error("espflash not found; install it or pass --bin")
    except subprocess.CalledProcessError as e:
        raise Error(f"espflash save-image failed ({e.returncode})")


def describe(header):
    when = datetime.datetime.fromtimestamp(header["build_time"], datetime.timezone.utc)
    return (f"version {header['version']}, built {when:%Y-%m-%d %H:%M:%S} UTC, "
            f"image {header['image_size']} bytes, CRC {header['image_crc']:08x}")


def make(image, out):
    version, build_time = app_info(image)
    limit = slot_size()
    if len(image) > limit:
        raise Error(f"image is {len(image)} bytes, the OTA slot only {limit}")
    header = encode_header(version, build_time, len(image), zlib.crc32(image))
    out.write_bytes(header + image)
    print(f"{out}: {describe(decode_header(header))}")


def show(path):
    data = path.read_bytes()
    header = decode_header(data)
    image = data[HEADER_SIZE:]
    if len(image) != header["image_size"]:
        raise Error(f"image is {len(image)} bytes, the header says {header['image_size']}")
    if zlib.crc32(image) != header["image_crc"]:
        raise Error("image CRC mismatch")
    version, build_time = app_info(image)
    if (version, build_time) != (header["version"], header["build_time"]):
        raise Error("header doesn't match the image's app descriptor")
    print(f"{path}: OK, {describe(header)}")


def self_test():
    if encode_header(**VECTOR).hex() != VECTOR_HEX:
        raise Error("header encoding doesn't match the shared test vector")
    if decode_header(bytes.fromhex(VECTOR_HEX)) != VECTOR:
        raise Error("header decoding doesn't match the shared test vector")
    print("self-test OK")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--elf", type=Path, help=f"firmware ELF (default: {DEFAULT_ELF})")
    source.add_argument("--bin", type=Path, help="application image from espflash save-image")
    source.add_argument("--show", type=Path, metavar="FILE", help="decode and verify an update file")
    source.add_argument("--self-test", action="store_true", help="check against the shared test vector")
    parser.add_argument("-o", "--output", type=Path, default=Path("sedno_fw.bin"))
    args = parser.parse_args()
    try:
        if args.self_test:
            self_test()
        elif args.show:
            show(args.show)
        elif args.bin:
            make(args.bin.read_bytes(), args.output)
        else:
            with tempfile.TemporaryDirectory() as tmp:
                image = Path(tmp) / "app.bin"
                save_image(args.elf or DEFAULT_ELF, image)
                make(image.read_bytes(), args.output)
    except (Error, OSError) as e:
        sys.exit(f"make_fw.py: {e}")


if __name__ == "__main__":
    main()
