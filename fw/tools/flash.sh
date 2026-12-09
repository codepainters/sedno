#!/bin/sh
# Cargo runner: flashes over UART0 with the bootloader this build produced,
# which has rollback enabled (espflash's bundled one doesn't). Erasing otadata
# makes the freshly flashed ota_0 boot even after an update switched to ota_1.
#
# Usage, as cargo calls it: flash.sh ELF [espflash flash options...]
set -eu
elf=$1
shift
firmware=$(cd "$(dirname "$0")/../firmware" && pwd)
exec espflash flash --monitor \
    --bootloader "$(dirname "$elf")/bootloader.bin" \
    --partition-table "$firmware/partitions.csv" \
    --erase-parts otadata \
    "$@" "$elf"
