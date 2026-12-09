# Sedno firmware

Rust firmware for the ESP32-S3-WROOM-1 that emulates the Meritum I model 2 floppy disk
controller and drives. Sedno sits on the Meritum's 25-pin parallel link in place of the
disk station and serves disk images from an SD card.

This file is for developers. For using Sedno, see the
[Sedno manual](../docs/manual.en.md).

## Layout

| Directory       | Contents                                                                    |
| --------------- | --------------------------------------------------------------------------- |
| `core/`         | Protocol engine, image formats, update header, API types. No ESP dependencies, tested on a PC. |
| `firmware/`     | ESP32-S3 side: link driver, storage, WiFi, HTTP, button and LEDs, firmware update. |
| `firmware/web/` | Web panel (Svelte), bundled into the firmware as one gzipped page.          |
| `tools/`        | `flash.sh` (cargo runner), `make_fw.py` (update file), `webmock.py` (fake API for the web panel). |

## How it works

`firmware/src/main.rs` starts these threads:

- **`fdc`**, alone on core 1, runs
  `sedno_core::fdc::Fdc`, the disk station protocol, over `link.rs`. The link is
  bit-banged: two shift registers plus 8255 mode 1 handshakes.
- **`storage`** is the only code that touches the card. It serves one request at a
  time, so an image can't change under a sector operation. Its queue
  (`core/src/queue.rs`) puts the host's disk operations before web requests, and
  each client gets its reply on its own `ReplyChannel`.
- **`ui`** handles the button and the LEDs.
- **`wifi`** runs the saved mode. When WiFi is on, the HTTP server and mDNS
  (`sedno.local`) start on top of it.

Storage and WiFi publish their state in `SharedState` (`shared.rs`), and the UI and HTTP
handlers read it there without messaging. Sedno's own protocol commands reach storage
through `HostControl` (`control.rs`).

Startup order:

1. The link goes idle first, so the greeting can go out as early as possible (part of Mertium's FDC detection procedure).
2. Storage starts and checks the card for a firmware update (`update.rs`).
3. FDC, UI, WiFi and HTTP start.
4. The running firmware is marked valid, which cancels the rollback.

WiFi Setup Mode (`setup.rs`) is requested across a restart through RTC memory, which a
power cycle clears. In that mode storage and `fdc` aren't started, so the Meritum sees
no station.

Modules in `core/src`:

| Module                         | Contents                                                     |
| ------------------------------ | ------------------------------------------------------------ |
| `fdc`                          | The disk station protocol, including Sedno's own commands    |
| `drives`                       | The virtual drives, owned by the storage task                |
| `img`, `img_dsk`, `img_raw`    | Disk images: shared geometry, Extended DSK, raw `.img`        |
| `metadata`                     | Image descriptions from `.nfo` files                         |
| `queue`                        | The storage task's queue and `ReplyChannel`                  |
| `api`                          | JSON types of the HTTP API and validation of its input       |
| `update`                       | The `sedno_fw.bin` header and CRC-32                         |
| `button`                       | Button timing                                                |
| `charset`                      | The Meritum's character set                                  |

Modules in `firmware/src`:

| Module                         | Contents                                                     |
| ------------------------------ | ------------------------------------------------------------ |
| `main`                         | Startup                                                      |
| `link`                         | The bit-banged Meritum link                                  |
| `storage`                      | The storage task: card, drives, saved mounts                 |
| `control`                      | Sedno's own protocol commands, on top of storage             |
| `boot`                         | Mounting the boot image and resetting the Meritum            |
| `update`                       | Firmware update from the card                                |
| `ui`                           | Button and LEDs                                              |
| `wifi`, `setup`                | WiFi manager, WiFi Setup Mode request                        |
| `http`                         | The HTTP API and the web page                                |
| `shared`                       | State the tasks publish for each other                       |
| `build_info`                   | Version and build time, also in the ESP-IDF app descriptor   |
| `task`                         | Spawning threads with explicit FreeRTOS settings             |

## Toolchain

```sh
cargo install espup ldproxy espflash
espup update --std --targets esp32s3    # Xtensa Rust, built and tested with 1.97
cd firmware/web && npm ci               # esbuild, for the web panel; needs Node.js
```

No environment script is needed: the first build downloads ESP-IDF v5.5.5, its compiler
and clang into `firmware/.embuild`. Allow about 10 GB of disk for the toolchain, ESP-IDF
and build output.

`target/` must stay inside `firmware/` (a symlink is fine). With `CARGO_TARGET_DIR`
pointing elsewhere, `esp-idf-sys` can't find the project and silently ignores
`sdkconfig.defaults` and the mDNS component.

## Build and test

```sh
cd core && cargo test                # on the PC
cd firmware && cargo build --release
```

`build.rs` sets the build's identity. The version is the one in `firmware/Cargo.toml`
plus the short git hash, with `-dirty` if `core/` or `firmware/` has uncommitted changes
(for example `1.0.0+a041e69-dirty`). The build time is the current time, or
`SOURCE_DATE_EPOCH` if set. Both go into the ESP-IDF app descriptor, where `make_fw.py`
reads them, and the firmware update compares them.

The web panel is a Svelte app in `firmware/web/src`. The build bundles it into one
gzipped page (`firmware/web/build.mjs`, run by `build.rs`). To work on the panel without
the device, rebuild it on every change and serve it with a fake API:

```sh
cd firmware/web && npm run dev      # rebuilds web/dist on every change
python3 tools/webmock.py             # in another terminal: http://localhost:8080
```

## Flash

The USB-C socket only supplies power: flashing and the console use `UART0` on header `J3`.
Close the `BOOT` jumper (`JP1`), pulse `RESET` (`JP2`), open `BOOT` again after flashing.

```sh
cd firmware && cargo run --release   # flashes, then opens the monitor
```

The runner, `tools/flash.sh`, flashes the bootloader from this build, which has rollback
enabled, and the partition table. It also erases `otadata`, so the freshly flashed
firmware boots even after an update from the card switched to the other slot.

`firmware/partitions.csv` targets 4 MB flash: two 1920 KB OTA slots, `ota_0` and
`ota_1`, plus `nvs`, `otadata` and `phy_init`. It also runs on larger modules.

## Firmware update file

```sh
cd firmware && cargo build --release
../tools/make_fw.py                  # writes sedno_fw.bin; needs espflash
../tools/make_fw.py --show sedno_fw.bin
```

`sedno_fw.bin` is a 128-byte header (layout in `core/src/update.rs`) followed by the
ESP-IDF application image. The checksums are CRC-32: they catch a corrupt copy, but
anyone with the card can install firmware.

At boot, the storage task checks the card's root for `sedno_fw.bin`
(`firmware/src/update.rs`). It doesn't check cards inserted later. A file with a
different version or build time goes to the other OTA slot, even if it's older, and the
file is renamed `sedno_fw.ok`. The running build becomes `.skip` and an invalid file
`.bad`. A flash or OTA failure leaves the file as it is, so the next boot tries again.
The new firmware only becomes permanent once `main.rs` marks it valid. If it crashes or
hangs before that, the next reset goes back to the previous slot. The manual covers the
user's side of updating.

## HTTP API

The web panel's API, also faked by `tools/webmock.py`. It has no authentication.

| Request                    | Purpose                                                   |
| -------------------------- | --------------------------------------------------------- |
| `GET /api/status`          | Card, WiFi and drive status, with each mounted image's `description` |
| `GET /api/images`          | Image files on the card: `name`, `size`, `description`    |
| `PUT /api/drives/{0-3}`    | Select an image: `{"image": "a.dsk", "read_only": false}` |
| `DELETE /api/drives/{0-3}` | Empty the drive                                           |
| `POST /api/reset`          | Reset the Meritum                                         |
| `GET /api/wifi`            | `setup`, saved `mode` and `ssid`, `connected`, `ip`; never the password |
| `PUT /api/wifi`            | Setup mode only: save and restart, see below              |
| `GET /api/wifi/scan`       | Setup mode only: visible networks                         |

`PUT /api/wifi` takes one of:

```json
{"mode": "off"}
{"mode": "access_point", "ssid": "Sedno", "password": "8 to 63 characters"}
{"mode": "client", "ssid": "net", "password": "..."}
```

An empty or missing password means an open network.

Errors have a body of `{"error": "err_..."}`. The value is a stable code, not text: the
panel translates it in `firmware/web/src/lib/api.js`, so a new or renamed code needs an
entry there.

| Status | `error`                                   | When                                                  |
| ------ | ----------------------------------------- | ----------------------------------------------------- |
| 400    | `err_bad_request`, `err_bad_image_name`, `err_bad_wifi_settings` | Malformed body, image name or WiFi settings |
| 404    | `err_bad_drive`, `err_image_not_found`    | No such drive or image                                |
| 409    | `err_image_in_use`                        | The image is in another drive                         |
| 409    | `err_not_setup_mode`                      | A WiFi change outside setup mode                      |
| 422    | `err_bad_image`                           | A `.dsk` of another format or geometry, or an `.img` shorter than one sector |
| 503    | `err_no_card`                             | No card                                               |
| 503    | `err_setup_mode`                          | An image, drive or reset request in setup mode        |
| 504    | `err_storage_busy`, `err_scan_timeout`    | Storage or the WiFi scan didn't answer in time        |
| 500    | `err_card_io`, `err_wifi_save`, `err_internal` | Card I/O, saving WiFi settings, anything else    |

## Disk protocol

The Meritum talks to Sedno with the disk station's command set,
[`docs/DSKDSK_commands.md`](../docs/DSKDSK_commands.md), implemented in
`core/src/fdc.rs`. Sedno adds commands of its own, through which a program on the
Meritum can list the images, see the drives and mount images:
[`docs/Sedno_commands.md`](../docs/Sedno_commands.md). Sedno Menu (`../sm/`) uses them.
