# Sedno – User Manual

## Introduction

What Sedno can do:

* emulate 4 drives at once, both reading and writing
* support floppy images in the *EXTENDED CPC DSK* and *raw* formats
* be controlled (choosing an image for each drive) through a web interface over WiFi, or with the Sedno Menu program running on the Meritum
* reset the Meritum from Sedno Menu or the web interface
* update its firmware from a file on the SD card

Current limitations / possible issues:

* at startup the Meritum sets the drive up in FM mode – 1 side, 40 tracks, 10 sectors per track, 256 bytes per sector (100 kB). However, all the images I have are in MFM format – 18 sectors per track, 180 kB capacity, which is also the format MERDOS expects. For this reason the firmware has a fixed 18 sectors / 40 tracks format – supporting any other format would require changes to the firmware.
* the firmware supports the `FORM` command (disk formatting), but it can't create a new image file on the card while doing so – only existing images can be formatted. So prepare a few blank images on the card beforehand – it's like a trip to a computer fair for a box of floppies :) The simplest way is to create a *raw* file of exactly 184 320 bytes (e.g. `truncate -s 184320 blank.img`) or to copy any existing image.
* in theory Sedno could connect to the Internet over WiFi, which would allow e.g. downloading disk images or Internet access from Meritum programs, but this is a very niche topic and in my opinion not worth doing.

### Floppy images

Sedno supports two floppy image file formats:

* *EXTENDED CPC DSK* (files with the `.dsk` extension) – the preferred format, as it can store sector metadata (see below).

* *raw* (files with the `.img` extension) – a format containing only sector data – sectors 1..18 of track 0, then sectors 1..18 of track 1 and so on. A file in this format is exactly 40 * 18 * 256 = 184 320 bytes (180 kB).

The MERDOS system (and TRSDOS, which it is based on) uses a rather unusual feature of the 8272 controller – sectors on a disk can be marked as *deleted* (the so-called *Deleted Data Address Mark*). It can be treated as an extra bit of the sector number – when the controller wants to read a sector marked as *deleted*, sectors not marked as *deleted* are skipped, and vice versa.

To emulate this controller feature correctly, the *deleted* status has to be stored in the image file – this is possible with `.dsk` files, while *raw* files (which contain no metadata at all) can't do it. For these files the code makes a fixed assumption that sectors 9..18 on track 9 always have the *deleted* status – just as MERDOS/TRSDOS expects.

## Setting up the device

Sedno plugs directly into the Meritum's floppy drive connector (DB25) and needs no external power supply.

### Preparing the SD card

The microSD card should have a single partition formatted as FAT32. Floppy images (`.img` or `.dsk` files) go in the `meritum` directory.

Next to the images you can also put files with an extra `.nfo` suffix (e.g. `games2.dsk.nfo` for the image `games2.dsk`) containing a description of the image – these are files in a simplified `ini` format:

```toml
[image]
description = "MER-DOS + menu + some games"
```

The description read from the `.nfo` file is shown in the list of images to choose from, both in the web panel and in Sedno Menu. A description can be at most 128 characters long (longer ones are cut). Section and key names are case-sensitive.

### Setting up WiFi

After flashing the firmware WiFi is off by default – to use the web interface, set up the network first.

Pressing and holding the button for 5 seconds restarts the device in WiFi setup mode. In this mode both LEDs blink together, drive emulation is inactive and the button is ignored. The device starts an access point named `Sedno-XXXX` (where `XXXX` is the last 4 hex digits of the MAC address) with the password `sedno-setup`.

After connecting to the access point, open http://192.168.4.1 in a browser. There you can choose the operating mode – access point or client of an existing network – and enter the SSID (1–32 characters) and password (empty for an open network, or 8–63 characters). WiFi can also be turned off completely (in that case floppy images can only be changed with Sedno Menu).

Saving the settings restarts the device in normal mode. To leave setup mode without changing anything, just disconnect the power.

### Firmware update

Sedno can update its firmware from an update file placed in the root directory of the SD card, followed by a restart of the device. The file is only checked when the device starts (the card must already be inserted).

The update file must be named `sedno_fw.bin`. During the update the LEDs blink alternately, then Sedno restarts (the Meritum may need a reset, as it "didn't see" the device when it started – drive emulation is inactive during the update).

The file on the card is renamed so that the update isn't repeated after the restart. The new name is:

* `sedno_fw.ok` – if the update succeeded
* `sedno_fw.skip` – if the update file contains the same firmware version the device is already running
* `sedno_fw.bad` – if the update file is invalid (wrong format, checksum etc.)

If the update fails for reasons unrelated to the file (e.g. a flash write error), the file name stays the same and the update is tried again at the next start.

## Usage

### Physical interface

Sedno has two LEDs – red and green – and one button.

| LEDs | Meaning |
|---|---|
| green steady | ready, idle |
| green blinking | disk operations |
| red steady | no SD card or card error |
| red blinking fast for about 1 s | the `boot` image couldn't be mounted |
| both blinking together | WiFi setup mode |
| blinking alternately | firmware update |

Holding the button for 5 seconds starts WiFi setup mode, as described above. A short press tries to mount (read-write) the image `boot.dsk` – or, if there isn't one, `boot.img` – from the `meritum` directory in drive 0 and (if that succeeds) resets the computer. If it fails (no `boot.dsk` or `boot.img` file, or an invalid file), the red LED blinks fast for about 1 second to signal the failure, and the computer isn't reset.

The main use of this feature is getting back to Sedno Menu, which lets you quickly pick the floppy image to load software from, but nothing prevents the `boot` image from being any other bootable floppy image.

The images chosen for the drives (with the web interface, Sedno Menu or the button) are remembered and restored when the device is switched on again. Removing the SD card while running empties all drives – when the card is inserted again the images aren't restored automatically; mount them again or restart Sedno.

### Web interface

The web interface, available in a browser over WiFi, lets you choose a floppy image file for each of the 4 virtual drives and reset the Meritum. If access point mode is configured, the device uses the IP address 192.168.4.1; in WiFi client mode the IP address is obtained from a DHCP server (it can't be set manually). In both modes Sedno answers mDNS queries, so it can be reached at [http://sedno.local](http://sedno.local).

Image files can be mounted read-only (`R/O`) or read-write (`R/W`). A file can be used in several drives at once in read-only mode. A file mounted read-write can't be used in any other drive at the same time (not even read-only).

### Sedno Menu

The device can also be controlled directly from the Meritum, with the Sedno Menu program. In the standard setup the image containing Sedno Menu is stored on the card as `meritum/boot.img`, so the program starts automatically after pressing the device's button (which mounts the image in drive 0 and resets the Meritum). The `boot.img` image with Sedno Menu can be downloaded from the project's [releases](https://github.com/codepainters/sedno/releases) page.

The Sedno Menu start screen shows the images mounted in each drive and lets you:

* go to the image selection screen for the chosen drive (key `0`, `1`, `2` or `3`)
* show a screen with information about the project and the firmware version (key `I`)
* reset the Meritum (key `R`)

After you choose a drive, the program shows a screen with a list of images to choose from. Operations available on this screen:

* choose an image from the list in read-write mode (key `A`..`J`)
* choose an image from the list in read-only mode (key `A`..`J` with `SHIFT` held)
* remove the virtual floppy from the drive (key `X`)
* go to the previous or next page, respectively, if the image list doesn't fit on one screen (keys `,` and `.`)
* go back to the main screen without changing the image in the drive (key `BREAK`)

After an image is chosen or the floppy is removed, the program goes back to the start screen.
