; Sedno commands over the 8255 link (docs/Sedno_commands.md).
;
; Every byte is waited for with a timeout, so a missing or silent station
; can't hang the menu. Any failure aborts the whole command: each public
; sd_* routine saves SP on entry, and sd_abort returns straight to its caller
; with A = SD_NO_LINK and NZ.

POLLS_PER_S equ CPU_KHZ * 1000 / 48 ; ppi_wait polls per second
#assert POLLS_PER_S < 0x10000

ECHO_TIMEOUT    equ 1           ; s; a real station never echoes our codes
TX_TIMEOUT      equ 2           ; s
RX_TIMEOUT      equ 10          ; s; the station gives up on storage after 5 s

; IDNT: firmware version into fw_version (Pascal string).
; Out: A = 0 and Z if a Sedno answered, else A = SD_NO_LINK and NZ.
; Clobbers BC, DE, HL.
sd_ident:
        ld  (sd_sp), sp
        ld  a, CMD_IDNT
        call sd_start_cmd
        ld  hl, s_signature + 1
        ld  b, 5
sdi_sig:
        call sd_rx
        cp  (hl)
        jp  nz, sd_abort        ; not a Sedno
        inc hl
        djnz sdi_sig
        call sd_rx              ; protocol version
        ld  de, fw_version
        call sd_rx_str
        xor a
        ret

s_signature:
        pstr "SEDNO"

; DRIV: drive states into drv_buf, 4 x (flags, name, description).
; Out: A = 0 and Z, or SD_NO_LINK and NZ. Clobbers BC, DE, HL.
sd_drives:
        ld  (sd_sp), sp
        ld  a, CMD_DRIV
        call sd_start_cmd
        ld  de, drv_buf         ; 4 x (status byte, image pstr, description pstr)
        ld  b, 4                ; always 4 drives
sdd_drive:
        call sd_rx              ; flags
        ld  (de), a
        inc de
        call sd_rx_str          ; name
        call sd_rx_str          ; description
        djnz sdd_drive
        xor a
        ret

; LIST: image list page into list_buf.
; In:  HL = offset of the first entry, A = number of entries wanted
;      (at most PAGE_SIZE, the buffer's size)
; Out: A = status, Z if OK. Clobbers BC, DE, HL.
sd_list:
        ld  (sd_sp), sp
        ld  c, a
        ld  a, CMD_LIST
        call sd_start_cmd
        ld  a, l                ; offset
        call sd_tx
        ld  a, h
        call sd_tx
        ld  a, c                ; count
        call sd_tx
        ld  de, list_buf
        call sd_rx              ; status
        ld  (de), a
        inc de
        or  a
        ret nz                  ; nothing else follows an error
        call sd_rx              ; list id
        ld  (de), a
        inc de
        call sd_rx              ; total
        ld  (de), a
        inc de
        call sd_rx
        ld  (de), a
        inc de
        call sd_rx              ; n
        ld  (de), a
        inc de
        or  a
        ret z
        ld  b, a
sdl_entry:
        call sd_rx_str          ; name
        call sd_rx_str          ; description
        djnz sdl_entry
        xor a
        ret

; MOUNT: mount an image on a drive, or empty the drive.
; In:  B = drive, C = flags (MNT_*), DE = index in the list, A = list id
; Out: A = status, Z if OK. Clobbers BC, DE, HL.
sd_mount:
        ld  (sd_sp), sp
        ld  l, a                ; list id
        ld  a, CMD_MOUNT
        call sd_start_cmd
        ld  a, b                ; drive
        call sd_tx
        ld  a, c                ; flags
        call sd_tx
        ld  a, l                ; list id
        call sd_tx
        ld  a, e                ; index
        call sd_tx
        ld  a, d
        call sd_tx
        call sd_rx              ; status
        or  a
        ret

; RSET: the station resets the Meritum, so this only returns (with
; A = SD_NO_LINK) if the command couldn't be sent.
sd_reset:
        ld  (sd_sp), sp
        ld  a, CMD_RSET
        call sd_start_cmd
sdr_wait:
        jr  sdr_wait

; Start a command: send the code, wait for the echo, send the control byte.
; In: A = command code. Preserves BC, DE, HL.
sd_start_cmd:
        ld  (sd_code), a
        call sd_tx
        push bc
        ld  c, PPI_RX_RDY
        ld  b, ECHO_TIMEOUT
        call ppi_wait
        pop bc
        jr  c, sd_abort
        in  a, (PPI_A)          ; echo
        push hl
        ld  hl, sd_code
        cp  (hl)
        pop hl
        jr  nz, sd_abort
        ld  a, (sd_code)        ; control byte
        ; fall through

; Send A. Preserves all registers.
sd_tx:
        push bc
        push af
        ld  c, PPI_TX_RDY
        ld  b, TX_TIMEOUT
        call ppi_wait
        jr  c, sd_abort
        pop af
        pop bc
        out (PPI_B), a
        ret

; Receive a byte into A. Preserves BC, DE, HL.
sd_rx:
        push bc
        ld  c, PPI_RX_RDY
        ld  b, RX_TIMEOUT
        call ppi_wait
        pop bc
        jr  c, sd_abort
        in  a, (PPI_A)
        ret

; Receive a Pascal string to DE, advance DE. Preserves BC, HL.
sd_rx_str:
        push bc
        call sd_rx              ; length
        ld  (de), a
        inc de
        or  a
        jr  z, srs_done
        ld  b, a
srs_char:
        call sd_rx
        ld  (de), a
        inc de
        djnz srs_char
srs_done:
        pop bc
        ret

; Give up on the command: back to the sd_* routine's caller.
sd_abort:
        ld  sp, (sd_sp)
        ld  a, SD_NO_LINK
        or  a
        ret

; Wait until port C has any of the bits in C set, for at most about B
; seconds. Out: carry set on timeout. Clobbers AF, B.
ppi_wait:
        push de
pw_second:
        ld  de, POLLS_PER_S
pw_poll:
        in  a, (PPI_C)          ; 11 T
        and c                   ;  4
        jr  nz, pw_ready        ;  7
        dec de                  ;  6
        ld  a, d                ;  4
        or  e                   ;  4
        jr  nz, pw_poll         ; 12 = 48 T per poll
        djnz pw_second          ; repeat pw_poll loop B times
        pop de
        scf
        ret
pw_ready:
        pop de
        or  a                   ; clear carry
        ret
