; MOCK of the Sedno commands, for developing the UI without the station.
; Same entry points as the real implementation will have, writing the same
; reply formats (docs/Sedno_commands.md) into the same buffers.

MOCK_LIST_ID    equ 0x01

; DRIV: drive states into drv_buf, 4 x (flags, name, description).
; Out: A = 0. Clobbers BC, DE, HL.
sd_drives:
        ld  de, drv_buf
        ld  hl, mock_drv
        ld  b, 4
sdd_loop:
        ld  a, (hl)             ; index
        inc hl
        ld  c, (hl)             ; read-only, 0 or 1
        inc hl
        push hl
        push bc
        cp  0xFF
        jr  z, sdd_empty
        call mock_entry         ; HL = name, description; preserves C
        ld  a, c
        add a, a                ; DRV_READ_ONLY
        or  DRV_MOUNTED
        ld  (de), a
        inc de
        call copy_pstr
        call copy_pstr
        jr  sdd_next
sdd_empty:
        xor a                   ; 00 00 00
        ld  (de), a
        inc de
        ld  (de), a
        inc de
        ld  (de), a
        inc de
sdd_next:
        pop bc
        pop hl
        djnz sdd_loop
        xor a
        ret

; LIST: image list page into list_buf.
; In:  HL = offset of the first entry, A = number of entries wanted
; Out: A = status. Clobbers BC, DE, HL.
sd_list:
        ld  de, list_buf
        ld  c, a                ; C = wanted
        
        ; constant part
        xor a
        ld  (de), a             ; status OK
        inc de
        ld  a, MOCK_LIST_ID
        ld  (de), a
        inc de
        ld  a, MOCK_COUNT & 0xFF ; total - lower byte       
        ld  (de), a
        inc de
        ld  a, MOCK_COUNT >> 8  ; total - higher byte
        ld  (de), a
        inc de

        push hl                 ; offset
        ex  de, hl
        push hl                 ; buffer
        ld  hl, MOCK_COUNT
        or  a                   ; clear CY
        sbc hl, de              ; HL = entries from offset on
        pop de
        jr  c, sdl_none         ; jump if offset >= MOCK_COUNT
        jr  z, sdl_none         ; jump if offset == MOCK_COUNT
        ld  a, h                ; A = n = min(left, wanted); HL = left, C = wanted
        or  a
        jr  nz, sdl_wanted      ; 256 or more left: always enough, n = wanted
        ld  a, l                ; less than 256 left: 8-bit compare is enough
        cp  c
        jr  c, sdl_n            ; fewer left than wanted: n = left (in A)
sdl_wanted:
        ld  a, c                ; n = wanted
        jr  sdl_n
sdl_none:
        xor a                   ; offset at or past the end: n = 0
sdl_n:  pop hl                  ; offset (pushed above); stack balanced on all paths
        ld  (de), a             ; n
        inc de                  ; DE -> first entry
        or  a
        ret z                   ; return in case of zero entries
        ld  b, a                ; B - DJNZ counter
        ld  a, l                ; the mock list is shorter than 256
        push bc
        call mock_entry         ; HL - pointer to the first entry
        pop bc
sdl_copy:
        push bc
        call copy_pstr          ; name
        call copy_pstr          ; description
        pop bc
        djnz sdl_copy
        xor a
        ret

; MOUNT: mount an image on a drive, or empty the drive.
; In:  B = drive, C = flags (MNT_*), DE = index in the list, A = list id
; Out: A = status. Clobbers HL.
sd_mount:
        bit 1, c                ; MNT_EJECT: list id ignored
        jr  nz, sdm_id_ok
        cp  MOCK_LIST_ID
        ld  a, SD_LIST_CHANGED
        ret nz
sdm_id_ok:
        ld  a, b
        cp  4
        ld  a, SD_BAD_DRIVE
        ret nc
        ld  hl, mock_drv
        ld  a, b
        add a, a                ; 2 bytes per drive
        add a, l
        ld  l, a
        jr  nc, sdm_set
        inc h                   ; HL points to B-th mock_drv entry
sdm_set:
        ld  a, 0xFF
        bit 1, c                ; MNT_EJECT flag
        jr  nz, sdm_store
        ld  a, e                ; normal mount: store DE
sdm_store:
        ld  (hl), a             ; store index (or FF)
        inc hl
        ld  a, c
        and MNT_READ_ONLY       ; 0 on eject
        ld  (hl), a
        xor a
        ret

; IDNT: firmware version into fw_version (Pascal string).
; Out: A = 0 and Z set if a Sedno answered. Clobbers BC, DE, HL.
sd_ident:
        ld  hl, mock_fw
        ld  de, fw_version
        call copy_pstr
        xor a
        ret

mock_fw:
        pstr "0.0-MOCK"

; RSET: the real station resets the Meritum, which boots again. The mock just
; reloads the menu from disk.
sd_reset:
        jp  boot

; HL = mock entry A (name, description). Clobbers AF, B.
mock_entry:
        ld  hl, mock_images
        or  a
        ret z
        ld  b, a
me_loop:
        call skip_pstr
        call skip_pstr
        djnz me_loop
        ret

; per drive: list index (FF = empty), read-only (0 or 1)
mock_drv:
        defb 0, 0               ; list index (FF = empty), read-only
        defb 3, 0
        defb 0xFF, 0
        defb 0xFF, 0

mock_images:
        pstr "BOOT.IMG"
        pstr "SEDNO MENU"
        pstr "CPM22.DSK"
        pstr "CP/M 2.2 - SYSTEM"
        pstr "CPM22-DEV.DSK"
        pstr "CP/M 2.2 Z NARZeDZIAMI PROGRAMISTY"
        pstr "GAMES.DSK"
        pstr "SOME GAMES, ENJOY!"
        pstr "GAMES2.DSK"
        defb 0
        pstr "LDOS.DSK"
        pstr "LDOS 5.3"
        pstr "MERITUM-BASIC.DSK"
        pstr "PROGRAMY W BASICU Z CZASOPISM"
        pstr "NEWDOS80.DSK"
        pstr "NEWDOS/80 2.0"
        pstr "PASCAL.DSK"
        pstr "TURBO PASCAL 3.0"
        pstr "SCRIPSIT.DSK"
        pstr "EDYTOR TEKSTU"
        pstr "TRSDOS.DSK"
        pstr "TRSDOS 2.3"
        pstr "VISICALC.DSK"
        defb 0
        pstr "WORDSTAR.DSK"
        pstr "WORDSTAR 3.0 - BARDZO DlUGI OPIS, KToRY NIE ZMIESCI SIe W JEDNEJ LINII EKRANU"
        pstr "A-VERY-LONG-IMAGE-FILE-NAME.DSK"
        pstr "DlUGA NAZWA PLIKU"
        pstr "ASM.DSK"
        pstr "ASEMBLER Z80"
        pstr "BACKUP.IMG"
        defb 0
        pstr "DEMO.DSK"
        pstr "DEMA GRAFICZNE"
        pstr "EMPTY.DSK"
        pstr "PUSTA DYSKIETKA"
        pstr "FORTH.DSK"
        pstr "FIG-FORTH"
        pstr "LOGO.DSK"
        pstr "JeZYK LOGO DLA DZIECI"
        pstr "MUSIC.DSK"
        defb 0
        pstr "TEST.IMG"
        pstr "TESTY SPRZeTU"
        pstr "ZORK.DSK"
        pstr "ZORK I"
MOCK_COUNT equ 23
