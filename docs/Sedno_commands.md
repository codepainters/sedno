# Sedno — Own Commands

Sedno adds commands of its own to the disk station protocol (see
[DSKDSK_commands.md](DSKDSK_commands.md)), so a program on the Meritum can list the
card's images, see what each drive holds, and mount images.

## Detecting Sedno

Send IDNT (40H) and wait a bounded time for the echo: no echo means a real station,
or no station at all. The DTR doesn't say what the original station does with codes
from 10H up; Sedno, like the PoC, ignores them unless they are its own.

## Framing

Every command opens like 01H–09H:

1. **M→S** command code.
2. **S→M** the same code, echoed.
3. **M→S** the code again, as a control byte. On a mismatch the command is dropped
   and the station waits for the next one.

Then come the parameters and the reply below.

* **16-bit values** are little endian: low byte first.
* **Strings** are a length byte followed by that many characters, one byte each, in
  the Meritum character set (see below). An empty string is just `00`.

## Status byte

| Code | Meaning |
|---:|---|
| `00` | OK |
| `01` | No card |
| `02` | Image not found |
| `03` | Not a valid image (wrong format or geometry) |
| `04` | Image in use in another drive (a writable image can't be shared) |
| `05` | Bad drive number |
| `06` | Index past the end of the list |
| `07` | Card error, or the station was busy too long |
| `08` | The list changed (the card was reinserted): LIST again |

## 40H — IDNT · Identify

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| | 1…5 | `S` `E` `D` `N` `O` |
| | 6 | protocol version, `01` |
| | 7… | firmware version, string |

## 41H — CARD · Card state

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| | 1 | `00` no card · `01` mounting · `02` ready · `03` fault |

## 42H — LIST · Image list

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1, 2 | | offset of the first entry wanted (16-bit) |
| 3 | | number of entries wanted |
| | 1 | status. On an error nothing else follows. |
| | 2 | list id |
| | 3, 4 | number of images on the card (16-bit) |
| | 5 | *n*, the number of entries that follow: at most the number wanted, 0 past the end |
| | … | *n* times: name string, description string (empty if none) |

The list is sorted by name and stays the same until the card is removed, so a
program can page through it forwards and backwards. The first LIST after the card
goes in reads the whole directory; with hundreds of images that can take seconds,
and if it takes too long the status is `07`. Asking again then answers at once.

The **list id** changes every time the list is rebuilt, after each card insertion.
MOUNT needs it.

## 43H — DRIV · Drives

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| | … | 4 times, for drives 0–3: flags, name string, description string |

Flags: `b0` an image is mounted, `b1` it is read-only. An empty drive is `00 00 00`.

## 44H — MOUNT · Mount or eject

| M→S | S→M | Meaning |
|:--:|:--:|---------|
| 1 | | drive (0–3) |
| 2 | | flags: `b0` read-only, `b1` eject |
| 3 | | list id, from LIST |
| 4, 5 | | index in the list (16-bit) |
| | 1 | status |

Images are mounted by their index in the list, not by name: two names can look
the same in the Meritum character set. If the list id isn't the current list's, or
no list has been read since the card went in, the status is `08` and nothing
changes.

With `b1` set the drive is emptied instead, and the list id and index are ignored.

A mount or eject is saved like one from the web page, and restored at power-on.

## 45H — RSET · Reset the Meritum

No parameters and no reply: right after the control byte the station resets the
Meritum, which then boots from what is mounted. A program can mount several drives
first and reset once.

## Meritum character set

From the character generator ROM (IC72). Only uppercase letters exist; the Polish
capitals sit at some of the lowercase positions. Names and descriptions are
converted like this:

| Card (UTF-8) | Sent |
|---|---|
| space to `_` (20H–5FH) | unchanged |
| `a`–`z` | `A`–`Z` |
| `Ą ą` | `61` |
| `Ć ć` | `63` |
| `Ę ę` | `65` |
| `Ł ł` | `6C` |
| `Ń ń` | `6E` |
| `Ó ó` | `6F` |
| `Ś ś` | `73` |
| `Ź ź` | `78` |
| `Ż ż` | `7A` |
| anything else | `?` |
