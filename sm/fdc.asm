; Disk station link routines (8255 mode 1 handshake, as in the Meritum ROM)
;
; Note: this code is used by the bootsector to load subsequent sectors of the app.
; Actual app uses sd_rx/tx with timoeut handling, see sedno.asm

; Send A to the station. Preserves all registers.
fdc_tx: push af
fdc_tx_wait:
        in  a, (PPI_C)
        and PPI_TX_RDY
        jr  z, fdc_tx_wait
        pop af
        out (PPI_B), a
        ret

; Receive a byte from the station into A.
fdc_rx: in  a, (PPI_C)
        and PPI_RX_RDY
        jr  z, fdc_rx
        in  a, (PPI_A)
        ret

; Read one sector (RDSC).
; In:  B = drive, D = track, E = sector (1-based), HL = 256-byte buffer
; Out: A = status (0 = OK), Z set if OK, HL advanced by 256
;      B clobbered, DE preserved
fdc_read_sector:
        ld  a, CMD_RDSC
        call fdc_tx
        call fdc_rx             ; echo
        ld  a, CMD_RDSC         ; control code
        call fdc_tx
        ld  a, b                ; drive
        call fdc_tx
        ld  a, d                ; track
        call fdc_tx
        ld  a, e                ; sector
        call fdc_tx
        ld  b, 0                ; 256 data bytes
fdc_rs_data:
        call fdc_rx
        ld  (hl), a
        inc hl
        djnz fdc_rs_data
        call fdc_rx             ; status
        or  a
        ret
