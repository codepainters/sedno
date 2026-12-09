; Keyboard

KBD_STABLE  equ 10              ; debounce: same reading this many times, 1 ms apart

; Wait for a key to go down and return its index (row * 8 + bit, see keys.inc)
; in A. Debounced. A key is reported once, when it goes down: holding it, or
; releasing another key, reports nothing. If several keys go down in the same
; reading, the lowest index wins.
; Clobbers BC, DE, HL.
kbd_get:
        call kbd_stable
        ld  hl, kbd_cur
        ld  de, kbd_prev
        ld  bc, 0x08FF          ; B = rows left, C = result (FF = none yet)
kg_row: ld  a, (de)
        cpl
        and (hl)                ; keys that went down in this row
        jr  z, kg_copy
        bit 7, c                ; already have one (C no longer FF) ?
        jr  z, kg_copy
        ld  c, a                ; C = new keys

        ld  a, 8
        sub b                   ; row number
        add a, a
        add a, a
        add a, a                ; row * 8

kg_bit: rr  c                   ; find the lowest set bit
        jr  c, kg_found
        inc a
        jr  kg_bit
kg_found:
        ld  c, a                ; C = key index (< 64, bit 7 clear)

kg_copy:
        ld  a, (hl)             ; kbd_prev = kbd_cur
        ld  (de), a
        inc hl
        inc de
        djnz kg_row             ; loop - next row

        ld  a, c
        cp  0xFF
        jr  z, kbd_get          ; nothing new, keep waiting
        ret

; After kbd_get: NZ if SHIFT is held (in the reading that reported the key).
; Clobbers A.
kbd_shift:
        ld  a, (kbd_cur + KEY_SHIFT / 8)
        and 1 << (KEY_SHIFT & 7)
        ret

; Wait until the matrix reads the same KBD_STABLE times in a row, leaving it
; in kbd_cur. Clobbers AF, BC, DE, HL.
kbd_stable:
        ld  b, KBD_STABLE
ks_loop:
        call kbd_read
        jr  nz, kbd_stable      ; changed: start counting again
        call delay_1ms
        djnz ks_loop
        ret

; Read the matrix into kbd_cur. NZ if any row differs from what was there.
; Clobbers AF, C, DE, HL; preserves B.
kbd_read:
        ld  hl, kbd_cur
        ld  de, KBD_BASE + 1
        ld  c, 0
kr_row: ld  a, (de)
        cp  (hl)
        jr  z, kr_same
        ld  (hl), a
        ld  c, 1
kr_same:
        inc hl
        sla e                   ; next row; carry out after row 7
        jr  nc, kr_row
        ld  a, c
        or  a
        ret

; Busy-wait about 1 ms. Clobbers AF.
delay_1ms:
        push bc
        ld  bc, CPU_KHZ / 26    ; 26 T-states per iteration
dl_loop:
        dec bc
        ld  a, b
        or  c
        jr  nz, dl_loop
        pop bc
        ret

kbd_cur:    defs 8              ; last reading
kbd_prev:   defs 8              ; reading at the previous kbd_get
