; User interface: drives, images and info screens.
;
; Strings: lowercase letters stand for the Polish capitals, see macros.inc.

DRV_ROW0    equ 6              ; first drive block; blocks are 2 rows each
DRV_COL     equ 3               ; name and description column
DRV_W       equ SCR_COLS - DRV_COL

PAGE_SIZE   equ 10              ; images per page, keys A-J
TABLE_ROW   equ 6
NAME_COL    equ 2
NAME_W      equ 20
DESC_COL    equ NAME_COL + NAME_W + 1
DESC_W      equ SCR_COLS - DESC_COL
PAGE_COL    equ 50              ; "STRONA 1/3"
INFO_ROW    equ 6

; Clear the screen and draw the common header: logo, version info and the
; help text.
; In: HL = help, two Pascal strings (the second may be empty).
header:
        push hl
        call cls_logo
        ld  hl, s_url
        ld  c, 0
        call print_right
        ld  a, (s_fw)           ; "FW: " + fw_version, right-aligned
        ld  hl, fw_version
        add a, (hl)
        ld  b, a
        ld  a, SCR_COLS
        sub b
        ld  b, a
        ld  c, 1
        ld  hl, s_fw
        call print_at
        ld  hl, fw_version
        ld  a, 0xFF
        call print_de_fit
        ld  hl, s_menu_ver
        ld  c, 2
        call print_right
        pop hl
        ld  bc, 0x0003
        call print_at
        ld  bc, 0x0004
        jp  print_at

; Show the error status A on a row.
; In: A = status, C = row.
show_error:
        cp  SD_NO_LINK
        jr  nz, se_status
        ld  hl, s_no_link
        ld  b, NAME_COL
        jp  print_at
se_status:
        push af
        ld  hl, s_error
        ld  b, NAME_COL
        call print_at
        pop af
        ld  l, a
        ld  h, 0
        jp  print_dec16

; ---------------------------------------------------------------------------
; Drives screen. Never returns.

view_drives:
        ld  hl, help_drives
        call header
        call sd_drives
        jr  z, vd_draw
        ld  c, DRV_ROW0
        call show_error
        jp  vd_key
vd_draw:
        ld  hl, drv_buf
        xor a
vd_drive_loop:
        ld  (vd_drive), a
        add a, a                ; row = DRV_ROW0 + 2 * drive
        add a, DRV_ROW0
        ld  (vd_row), a
        ld  c, a
        ld  b, 0
        call scr_addr
        ld  a, ':'
        ld  (de), a
        inc de
        ld  a, (vd_drive)
        add a, '0'
        ld  (de), a
        ld  e, (hl)             ; flags
        inc hl
        ld  a, (vd_drive)       ; drv_flags[drive] = flags
        push hl
        ld  hl, drv_flags
        add a, l
        ld  l, a
        jr  nc, vd_flags
        inc h
vd_flags:
        ld  (hl), e
        pop hl
        ld  a, e
        ld  (vd_cur_flags), a
        bit 0, e                ; DRV_MOUNTED
        jr  z, vd_empty
        ld  a, (vd_row)
        ld  c, a
        ld  b, DRV_COL
        ld  e, DRV_W
        ld  a, (vd_cur_flags)
        and DRV_READ_ONLY
        jr  z, vd_name
        ld  e, DRV_W - 2        ; room for " *"
vd_name:
        call print_fit          ; name
        ld  a, (vd_cur_flags)
        and DRV_READ_ONLY
        jr  z, vd_desc
        ld  a, ' '              ; " *": read-only
        ld  (de), a
        inc de
        ld  a, '*'
        ld  (de), a
vd_desc:
        ld  a, (vd_row)
        inc a
        ld  c, a
        ld  b, DRV_COL
        ld  e, DRV_W
        call print_fit          ; description
        jr  vd_next
vd_empty:
        call skip_pstr
        call skip_pstr
        push hl
        ld  hl, s_empty
        ld  a, (vd_row)
        ld  c, a
        ld  b, DRV_COL
        call print_at
        pop hl
vd_next:
        ld  a, (vd_drive)
        inc a
        cp  4
        jr  nz, vd_drive_loop

vd_key: call kbd_get
        cp  KEY_0
        jr  c, vd_not_digit
        cp  KEY_3 + 1
        jr  nc, vd_not_digit
        sub KEY_0
        call view_images
        jp  view_drives
vd_not_digit:
        cp  KEY_I
        jr  nz, vd_not_info
        call view_info
        jp  view_drives
vd_not_info:
        cp  KEY_R
        jr  nz, vd_key
        call sd_reset           ; doesn't come back from a real station
        jp  view_drives

; ---------------------------------------------------------------------------
; Images screen: pick an image for drive A. Returns when done.

view_images:
        ld  (cur_drive), a
        ld  hl, 0
        ld  (img_offset), hl
vi_page:
        ld  hl, help_images
        call header
        ld  hl, s_drive         ; "NAPĘD :n"
        ld  bc, 0x0005
        call print_at
        ld  a, (cur_drive)
        add a, '0'
        ld  (de), a

        xor a
        ld  (list_n), a         ; nothing selectable unless the list is good
        ld  hl, (img_offset)    ; may take seconds after a card insertion
        ld  a, PAGE_SIZE
        call sd_list
        jr  z, vi_list_ok
        ld  c, TABLE_ROW + 1
        call show_error
        jr  vi_keys
vi_list_ok:
        ld  a, (list_buf + LIST_ID)
        ld  (list_id), a
        ld  hl, (list_buf + LIST_TOTAL)
        ld  (list_total), hl
        ld  a, h
        or  l
        jr  nz, vi_have_images
        ld  hl, s_no_images
        ld  bc, NAME_COL * 256 + TABLE_ROW + 1
        call print_at
        jr  vi_keys
vi_have_images:
        ld  hl, s_page          ; "STRONA p/n"
        ld  bc, PAGE_COL * 256 + 5
        call print_at
        ld  hl, (img_offset)
        ld  c, PAGE_SIZE
        call div_hl_c
        inc hl
        call print_dec16
        ld  a, '/'
        ld  (de), a
        inc de
        ld  hl, (list_total)
        ld  bc, PAGE_SIZE - 1
        add hl, bc
        ld  c, PAGE_SIZE
        call div_hl_c
        call print_dec16

        ld  a, (list_buf + LIST_N)
        ld  (list_n), a
        or  a
        jr  z, vi_keys
        ld  b, a
        ld  c, TABLE_ROW
        ld  hl, list_buf + LIST_ENTRIES
vi_row: push bc
        ld  b, 0
        call scr_addr
        ld  a, c                ; letter
        add a, 'A' - TABLE_ROW
        ld  (de), a
        ld  b, NAME_COL
        ld  e, NAME_W
        call print_fit
        pop bc
        push bc
        ld  b, DESC_COL
        ld  e, DESC_W
        call print_fit
        pop bc
        inc c
        djnz vi_row

vi_keys:
        call kbd_get
        cp  KEY_BREAK
        ret z
        cp  KEY_X
        jr  z, vi_eject
        cp  KEY_COMMA
        jr  z, vi_prev
        cp  KEY_DOT
        jr  z, vi_next
        sub KEY_A               ; A-J -> 0-9
        jr  c, vi_keys
        ld  hl, list_n
        cp  (hl)
        jr  nc, vi_keys         ; no such row
        ld  e, a
        ld  d, 0
        ld  hl, (img_offset)
        add hl, de
        ex  de, hl              ; DE = index in the list
        ld  c, 0                ; read-write,
        call kbd_shift
        jr  z, vi_flags
        ld  c, MNT_READ_ONLY    ; or read-only with SHIFT
vi_flags:
        ld  a, (list_id)
        jr  vi_mount

vi_eject:
        ld  a, (cur_drive)
        ld  hl, drv_flags
        add a, l
        ld  l, a
        jr  nc, vi_eject_flags
        inc h
vi_eject_flags:
        bit 0, (hl)             ; DRV_MOUNTED
        ret z                   ; already empty
        ld  c, MNT_EJECT
vi_mount:
        push af
        ld  a, (cur_drive)
        ld  b, a
        pop af
        call sd_mount
        or  a
        ret z
        ld  c, SCR_ROWS - 1     ; show the error until a key is pressed
        call show_error
        jp  kbd_get

vi_prev:
        ld  hl, (img_offset)
        ld  a, h
        or  l
        jr  z, vi_keys          ; first page
        ld  de, PAGE_SIZE
        or  a
        sbc hl, de
        ld  (img_offset), hl
        jp  vi_page

vi_next:
        ld  hl, (img_offset)
        ld  de, PAGE_SIZE
        add hl, de
        ex  de, hl              ; DE = next page's offset
        ld  hl, (list_total)
        or  a
        sbc hl, de
        jr  c, vi_keys          ; last page
        jr  z, vi_keys
        ld  (img_offset), de
        jp  vi_page

; ---------------------------------------------------------------------------
; Info screen: static text until a key is pressed.

view_info:
        ld  hl, help_info
        call header
        ld  hl, info_text
        ld  c, INFO_ROW
vin_line:
        ld  a, (hl)
        cp  0xFF
        jr  z, vin_wait
        push bc
        ld  b, NAME_COL
        call print_at
        pop bc
        inc c
        jr  vin_line
vin_wait:
        jp  kbd_get

; ---------------------------------------------------------------------------

; Uppercase only, see macros.inc.
s_url:          pstr "HTTPS://GITHUB.COM/CODEPAINTERS/SEDNO/"
s_fw:           pstr "FW: "
s_menu_ver:     pstr "SEDNO MENU V1.0"

help_drives:    pstr "0-3 - WYBoR OBRAZU DLA DANeGO NAPeDU"
                pstr "R - RESET MERITUM   I - INFORMACJE"
help_images:    pstr "A-J - WYBoR   SHIFT+A-J - TYLKO DO ODCZYTU  BREAK - POWRoT"
                pstr "X - OPRozNIJ NAPeD   , . - POPRZEDNIA/NASTePNA STRONA"
help_info:      pstr "DOWOLNY KLAWISZ - POWRoT"
                defb 0

s_empty:        pstr "PUSTO :("
s_drive:        pstr "NAPeD :"
s_page:         pstr "STRONA "
s_no_images:    pstr "BRAK OBRAZoW"
s_error:        pstr "BlaD "
s_no_link:      pstr "BRAK POlaCZENIA Z SEDNO"

; Pascal strings, one per row, ended by FF.
info_text:
        pstr "SEDNO - EMULATOR STACJI DYSKoW DLA MERITUM"
        pstr "AUTOR: PRZEMYSlAW 'CZAJNIK' WeGRZYN"
        pstr "       PWEGRZYN@CODEPAINTERS.COM"
        defb 0
        pstr "PODZIeKOWANIA: "
        pstr "   KRIS3D, DAREK MAJCHRZAK, DANIEL TOMCZYK,"
        pstr "   KRZYSZTOF ODACHOWSKI, MIKSOL I DAMIK!"
        defb 0xFF
