# MERITUM II Disk Station — Command Set

Extracted from the DTR (section 4, *Rozkazy*, scan pages 15–19) and cross-checked against the `DSKDSK.MAC` firmware. The disk station is a CP/M 2.2 disk computer that talks to the host **MERITUM‑I/II** over the 25‑pin parallel (8255 ↔ 8255) link.

**Direction column key** (the DTR labels them from the *host's* point of view):

* **M→S** = byte the host sends to the station (DTR column *wy* / *wyjście*).
* **S→M** = byte the station returns to the host (DTR column *we* / *wejście*).

The `wy` and `we` byte numbers are *independent* sequences, interleaved in time by the
protocol below.

---

## Command summary

| Code | Mnemonic | Function |
|----:|----------|----------|
| 01H | DEFD | Define disk parameters |
| 02H | SDRS | Start disk rotation & sense drive status |
| 03H | RECL | Recalibrate (HOME) |
| 04H | MVHD | Move head (SEEK) |
| 05H | RDSC | Read sector |
| 06H | RDSK | Read & skip (verify) sector |
| 07H | WRSC | Write sector |
| 08H | WRDL | Write deleted‑data sector |
| 09H | FORM | Format track / diskette |
| 0AH–0CH | — | Reserved (dispatch to REST) |
| 0DH | LCPM | Load CP/M 2.2 — *dispatch slot present, routine is an unimplemented stub* |
| 0EH | TEST | Autotest / synchronisation test |
| 0FH | — | Reset disk computer (not used; → REST) |

Only codes 01H–09H and 0EH are documented in the DTR command section. Codes 0AH–0CH and 0FH map to the `REST` stub in firmware. Code 0DH (LCPM) has a dispatch entry and an `;load CP/M 2.2 to disk computer` comment, but its body is an unimplemented stub (see below).

---

## Link bring-up & controller detection

Before any command, the link is established by an initial dialog (the DTR calls it the *dialog wstępny*), driven by the **station** right after reset/power‑up; the host listens for it.

1. The station initializes (8255, IM 2 vector, drive‑motor control) and sends its greeting on Port B: `SYN` (16H), `SYN` (16H), `ENQ` (05H).
2. The station then busy‑reads Port A until it receives `ACK` (06H), ignoring anything else. The host, having waited a bounded time for the greeting, takes `ENQ` (05H) to mean "station present and ready" and replies on its side with `SYN`, `SYN`, `ACK` (06H). The
   station's loop skips the SYNs and exits on the `ACK`. The station then clears its RAM, loads default disk parameters, homes the drives, and
   drops into the command loop.

**Detection.** The host detects the controller simply by waiting (with a timeout) for the `ENQ` greeting after a reset: `ENQ` arriving in time ⇒ connected and ready; timeout ⇒ no (ready) station. There is no dedicated "present" status pin. The host can force a fresh greeting at any time by resetting the controller via `RESIN/` (DB25 pin 12) or at power‑up. The detection logic lives in the host's base‑software EPROM, not in this firmware (MERITUM‑I units built from ~Aug 1985 need no change; earlier ones need an EPROM swap).

---

## Command frame & handshake

Every data command **01H–09H** opens with the same 3‑byte exchange:

1. **M→S** command code.
2. **S→M** *returned* command code (the station echoes what it received).
3. **M→S** *control* command code — the host re‑sends the code; the station compares it against byte 1 and aborts/re‑synchronises on mismatch.

Parameter bytes follow, then (for read/write) the 256‑byte sector data block, then a status byte. Codes **≥ 0EH** skip the echo step (see TEST). Each individual byte uses the 8255 Mode‑1 hardware handshake (poll `INTR_A`/`INTR_B` on Port C, then read PORTA / write PORTB). Before any command is accepted the link must first be brought up — see the next section.

Geometry encodings used throughout: **FM** = 10 sectors/track, **MFM** = 18 sectors/track, 256 bytes/sector, 35 (23H) or 40 (28H) tracks.

*Note:* the track tables' `00`–`28H` is the track count; the valid track numbers are `00`–`27H` (or `00`–`22H` for 35 tracks).

---

## 01H — DEFD · Define disk parameters

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **01H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | recording method: `00H` = FM, `40H` = MFM |
| 4 | | bytes per sector: `00H` = 256 bytes |
| 5 | | sector‑size code: `01H` for 256‑byte sectors |
| 6 | | last sector on track: `0AH` (FM, =10), `12H` (MFM, =18) |
| 7 | | gap‑3 length, read/write: `0AH` (FM & MFM) |
| 8 | | gap‑3 length, format: `0CH` (FM & MFM) |
| 9 | | number of tracks: `23H` (35) or `28H` (40) |
| | 2 | status: `0` = OK, `≠0` = error |

Sets the firmware fields MFM, BPS, BPSC, EOT, GPL, FGPL, NTRK respectively.

## 02H — SDRS · Start rotation & sense drive status

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **02H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| | 2 | drive status (see below) |

Status byte:
* `b7..b0 = 0` — drive ready, write‑protect **off**
* `b7 = 0` and `b6..b0 ≠ 0` — drive **not ready**
* `b7 = 1` and `b6..b0 = 0` — drive ready, write‑protect **on**

## 03H — RECL · Recalibrate (HOME)

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **03H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| | 2 | status: `0` = OK, `≠0` = error |

## 04H — MVHD · Move head (SEEK)

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **04H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| 4 | | track number (`00`–`28H`) |
| | 2 | status: `0` = OK, `≠0` = error |

## 05H — RDSC · Read sector

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **05H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| 4 | | track number (`00`–`28H`) |
| 5 | | physical sector number (`01`–`0AH` FM, `01`–`12H` MFM) |
| | 2…257 | 256 data bytes read from the sector |
| | 258 | status (see below) |

Status byte: `0` = OK · `3` = lost data · `4` = CRC error · `5` = sector not found ·
`6` = deleted‑data ("special") sector.

## 06H — RDSK · Read & skip (verify) sector

Same parameters as RDSC but **no data is transferred** — the sector is read for
verification only.

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **06H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| 4 | | track number (`00`–`28H`) |
| 5 | | physical sector number (`01`–`0AH` FM, `01`–`12H` MFM) |
| | 2 | status (same codes as RDSC) |

Status byte: same as RDSC — `0` = OK · `3` = lost data · `4` = CRC error ·
`5` = sector not found · `6` = deleted‑data ("special") sector. Verified on real
hardware; a deleted sector is reported as `6`, not as OK.

## 07H — WRSC · Write sector

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **07H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| 4 | | track number (`00`–`28H`) |
| 5 | | physical sector number (`01`–`0AH` FM, `01`–`12H` MFM) |
| 6…261 | | 256 data bytes to write |
| | 2 | status (see below) |

Status byte: `0` = OK · `0BH` = lost data · `0CH` = CRC error · `0DH` = sector not found ·
`0EH` = write fault · `0FH` = write‑protect set.

> **Two transcription notes on this table in the scan:** the data block is printed as bytes "6 … **231**", but a sector is 256 bytes, so it should read 6 … 261 (the read table correctly shows byte 257 as the last data byte). And the lost‑data status is printed `08H`, but it is `0BH` (=11) — a B→8 misread consistent with the firmware (`WLDERC EQU 11`). The other write‑error codes match exactly.

## 08H — WRDL · Write deleted‑data sector

Identical to **WRSC** in every field except the command code = **08H**; it writes the sector with a *deleted‑data* address mark. Same parameter list, data block and status codes as 07H.

## 09H — FORM · Format track / diskette

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **09H** |
| | 1 | returned command code |
| 2 | | control command code |
| 3 | | drive number (0–3, `4` = RAM floppy) |
| | 2 | status: `0` = OK, `≠0` = error |

Formats using the parameters previously loaded by **DEFD** (density, sectors/track, sector‑size code, format gap, track count) and the built‑in sector‑interleave tables (PDD for MFM, PSD for FM).

## 0EH — TEST · Autotest / synchronisation test

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | command code = **0EH** |
| | 1 | first confirmation = `06H` |
| | 2 | second confirmation = `06H` |

No echo/control preamble — for command codes ≥ 0EH the firmware bypasses the command‑echo handshake and the routine performs its own confirmation exchange.

---

*Codes 0DH (LCPM) and 0FH (reset) are not given command tables in the DTR.*

**LCPM is a stub, not a working loader.** Its entire body is `LD A,1` / `CALL TIMER` with no `RET`, so it sends the byte `01H` to the host and then falls through into the `TIMER` primitive (sending `01H` once more) before returning to the command loop. It performs no sector reads, no transfer of an image into RAM, and no jump to loaded code.

