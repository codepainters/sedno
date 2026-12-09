; Sedno Menu
;
; Boot sector: loaded by the Meritum's RDBOOT from drive 0 / track 0 / sector 1
; to 4200H and executed from there. It must start with 00 FE 11. It loads the
; rest of the image (stage 2) from the following sectors of track 0 to 4300H,
; so the whole image ends up contiguous from 4200H, and jumps to it.

#target bin
#include "hw.inc"
#include "sedno.inc"
#include "macros.inc"

#code BOOT, 0x4200, 0x100       ; boot sector, padded to 256 bytes

boot:   nop                     ; boot signature 00 FE 11
        cp  0x11
start:  di
        ld  sp, 0x41FC          ; same as TRSDOS boot code
        call cls_logo

        ; print message centred on row 7
        ld  hl, msg
        ld  de, SCREEN + 7*SCR_COLS + (SCR_COLS-(msg_end-msg))/2
        ld  bc, msg_end-msg
        ldir

        ; load stage 2: sectors 2.. of track 0, drive 0, to 4300H
        ld  hl, main
        ld  de, 0x0002          ; D = track 0, E = sector 2
load:   ld  b, 0                ; drive 0
        call fdc_read_sector
        jr  nz, load_error
        inc e
        ld  a, e
        cp  2 + MAIN_SECTORS
        jr  nz, load
        jp  main

        ; show "LOAD ERROR n" on row 9, n = RDSC status
load_error:
        add a, '0'
        ld  (SCREEN + 9*SCR_COLS + (err_msg_end-err_msg)), a
        ld  hl, err_msg
        ld  de, SCREEN + 9*SCR_COLS
        ld  bc, err_msg_end-err_msg
        ldir
hang:   jr  hang

; Clear the screen and draw the logo in the top-left corner.
; Clobbers AF, BC, DE, HL.
cls_logo:
        ld  hl, SCREEN
        ld  de, SCREEN+1
        ld  bc, SCR_COLS*SCR_ROWS-1
        ld  (hl), ' '
        ldir
        ld  hl, logo
        ld  de, SCREEN
        ld  a, LOGO_H
logo_row:
        ld  bc, LOGO_W
        ldir
        ex  de, hl              ; DE += SCR_COLS - LOGO_W
        ld  bc, SCR_COLS - LOGO_W
        add hl, bc
        ex  de, hl
        dec a
        jr  nz, logo_row
        ret

#include "fdc.asm"

; Uppercase only: lowercase letters are Polish capitals, see macros.inc.
msg:    defm "lADOWANIE..."
msg_end:
err_msg:
        defm "LOAD ERROR "
err_msg_end:

#include "build/logo.inc"


#code MAIN, 0x4300              ; stage 2

#include "main.asm"
#include "ui.asm"
#if defined(MOCK)
#include "sedno_mock.asm"
#else
#include "sedno.asm"
#endif
#include "screen.asm"
#include "kbd.asm"

main_end:
        defs (0x100 - (main_end & 0xFF)) & 0xFF ; pad to whole sectors

MAIN_SECTORS equ (main_end - main + 0xFF) / 0x100
#assert MAIN_SECTORS >= 1 && MAIN_SECTORS <= 17 ; sectors 2-18 of track 0


#data RAM, 0x4200 + 18 * 0x100  ; past the largest possible image

; DRIV reply - 4 x (status byte, image pstr, description pstr)
drv_buf:    defs 4 * (1 + 1 + NAME_MAX + 1 + DESC_MAX)

; LIST reply - status byte, list id, list size (word), PAGE_SIZE * (name pstr, description pstr)
list_buf:   defs LIST_ENTRIES + PAGE_SIZE * (1 + NAME_MAX + 1 + DESC_MAX)

drv_flags:  defs 4              ; flags of each drive, from the last DRIV
cur_drive:  defs 1              ; drive the images screen picks for
img_offset: defs 2              ; list offset of the page shown
list_id:    defs 1
list_total: defs 2
list_n:     defs 1              ; entries on the page shown
fw_version: defs 1 + NAME_MAX   ; from IDNT
sd_sp:      defs 2              ; SP to abort a Sedno command to
sd_code:    defs 1              ; code of the command being sent
vd_drive:   defs 1              ; drives screen drawing state
vd_row:     defs 1
vd_cur_flags: defs 1            ; flags of the drive being drawn
ram_end:

#assert ram_end <= 0x8000       ; 16K Meritum
