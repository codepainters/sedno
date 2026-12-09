# MERITUM II Disk Station — Parallel Interface (DB25), by function

The link is two 8255s facing each other, each configured **Port A = strobed input (Mode 1)**, **Port B = strobed output (Mode 1)**. The cable carries one 8‑bit channel in each direction plus two handshake lines per channel. Signal names below are the **disk‑station** 8255's names (as printed on the connector). Directions are given **relative to the station**; if your MCU plays the *host*, swap every "drive ⇄ sense".

All four handshake lines and the reset line are **active‑low** (`/`). Data lines are plain positive‑logic TTL (bit = 1 → high). The protocol is fully interlocked — there is **no clock or baud rate**; every byte waits on a flag, so the MCU can run it as slow as it likes.

---

## Input data channel — host → station (8255 Port A)

| Bit | Signal | DB25 pin | Station dir |
|----:|--------|---------:|-------------|
| 0 | PA0 | 10 | in |
| 1 | PA1 | 23 | in |
| 2 | PA2 | 6 | in |
| 3 | PA3 | 22 | in |
| 4 | PA4 | 5 | in |
| 5 | PA5 | 20 | in |
| 6 | PA6 | 18 | in |
| 7 | PA7 | 19 | in |

### Input handshake flags (2)

| Signal | DB25 pin | 8255 | Active | Driven by | Meaning |
|--------|---------:|------|:------:|-----------|---------|
| `STBA/` | 21 | PC4 (/STB_A) | low | **host** | Strobe: pulse low to latch the byte on PA0–7 into the station |
| `IBFA/` | 7 | PC5 (IBF_A, inverted) | low | **station** | Input‑Buffer‑Full: low = station's latch holds an unread byte; returns high when the station reads it |

> `IBFA/` is the 8255 `IBF` (active‑high) passed through an inverter so the cable line is active‑low — that lets it wire straight to the other end's active‑low `/ACK`.

---

## Output data channel — station → host (8255 Port B)

| Bit | Signal | DB25 pin | Station dir |
|----:|--------|---------:|-------------|
| 0 | PB0 | 14 | out |
| 1 | PB1 | 15 | out |
| 2 | PB2 | 2 | out |
| 3 | PB3 | 1 | out |
| 4 | PB4 | 16 | out |
| 5 | PB5 | 3 | out |
| 6 | PB6 | 4 | out |
| 7 | PB7 | 17 | out |

### Output handshake flags (2)

| Signal | DB25 pin | 8255 | Active | Driven by | Meaning |
|--------|---------:|------|:------:|-----------|---------|
| `OBFB/` | 24 | PC1 (/OBF_B) | low | **station** | Output‑Buffer‑Full: low = a fresh byte is valid on PB0–7 |
| `ACKB/` | 8 | PC2 (/ACK_B) | low | **host** | Acknowledge: host pulses low after reading PB0–7; clears `OBFB/` |

---

## Other pins

| Signal | DB25 pin | Active | Dir (station) | Meaning |
|--------|---------:|:------:|---------------|---------|
| `RESIN/` | 12 | low | in | Reset the disk computer (drives RESET/SYSRESET) |
| `0V` | 13 | — | — | Signal ground |
| n/c | 9, 11, 25 | — | — | Not connected |

---

## Handshake protocol

### Receiving one byte into the station (input channel)

![strb_in.png](strb_in.png)

Sender = host, receiver = station.

1. Host waits for `IBFA/` **high** (latch empty / ready).
2. Host drives the byte onto PA0–7.
3. Host pulses `STBA/` **low → high**:
   * `STBA/` **falling** edge → 8255 sets `IBF` → `IBFA/` goes **low** (tSIB), already while the strobe is low.
   * The byte is captured at the end of the strobe. Data must be valid tPS before the `STBA/` **rising** edge and held tPH after it, so the host keeps PA0–7 stable until after it releases `STBA/`.
   * `STBA/` **rising** edge → `INTR_A` goes high internally (tSIT), if `INTE_A` = 1.
4. Station polls `INTR_A` (PC3), then `IN A,(PORTA)`. `RD/` falling resets `INTR_A` (tRIT). `RD/` **rising** clears `IBF` (tRIB), so `IBFA/` goes **high** at the end of the read → host may send the next byte.

Host's per‑byte loop: `wait IBFA/ = high → put data → pulse STBA/ low`.

### Sending one byte from the station (output channel)

![strb_out](strb_out.png)Sender = station, receiver = host.

1. Station polls `INTR_B` (PC0) = ready, then `OUT (PORTB),A`. `WR/` falling resets `INTR_B` (tWIT). `WR/` **rising** drives `OBFB/` **low** (tWOB). The data on PB0–7 is valid tWB after `WR/` rising, i.e. before `OBFB/` falls.
2. Host waits for `OBFB/` **low**, then reads PB0–7.
3. Host pulses `ACKB/` **low → high**:
   * `ACKB/` **falling** edge → `OBFB/` returns **high** (tAOB).
   * `ACKB/` **rising** edge → `INTR_B` goes high internally (tAIT), if `INTE_B` = 1.
4. Station polls `INTR_B` and sends the next byte.

In Mode 1 output, Port B stays latched and driven until the next write; the ACK does not remove it. The host may read PB0–7 before or after the ACK pulse.

Host's per‑byte loop: `wait OBFB/ = low → read data → pulse ACKB/ low`.

---

## Above the byte layer (for completeness)

The byte stream carries the command protocol (see the command reference):

* **Link bring‑up / detection:** right after reset the station sends `SYN` (16H), `SYN` (16H), `ENQ` (05H) on its output channel, then busy‑reads its input channel until it sees `ACK` (06H). The host waits a bounded time for that greeting — receiving `ENQ` means the controller is present and ready, and it answers `SYN`, `SYN`, `ACK` (the station skips the SYNs and exits on `ACK`). A timeout ⇒ no (ready) station. There is no "present" pin: the host (re)detects the controller by resetting it — via `RESIN/` (pin 12) or power‑up — and listening for the `ENQ` greeting.
* **Command frame (codes 01H–09H):** host sends command code → station echoes it back → host sends a control copy (station verifies) → parameters → 256‑byte data block (read/ write) → status byte. Codes ≥ 0EH skip the echo step.
