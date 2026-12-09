; Screen output and string helpers

; Screen address of a position.
; In:  B = column (0-63), C = row (0-15)
; Out: DE = screen address. Preserves BC, HL.
scr_addr:
        push hl
        push bc
        ld  l, c
        ld  h, 0
        add hl, hl              ; row * 64
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        ld  c, b
        ld  b, 0
        add hl, bc              ; + column
        ld  bc, SCREEN
        add hl, bc
        ex  de, hl
        pop bc
        pop hl
        ret

; Print a Pascal string right-aligned on a row.
; In:  C = row, HL = string. Out and clobbers: as print_at.
print_right:
        ld  a, SCR_COLS
        sub (hl)
        ld  b, a
        ; fall through

; Print a Pascal string at a screen position.
; In:  B = column (0-63), C = row (0-15), HL = string (length byte, then chars)
; Out: HL = byte after the string, DE = screen address after the last char
;      AF, BC, E clobbered
print_at:
        ld  e, SCR_COLS
        ; fall through

; As print_at, but prints at most E characters. HL still ends up after the
; whole string, so strings in a buffer can be walked while printing them cut.
print_fit:
        ld  a, e
        call scr_addr           ; DE = screen
        ; fall through

; As print_fit, but at screen address DE, at most A characters.
print_de_fit:
        ld  c, (hl)             ; C = length
        inc hl
        cp  c
        jr  c, pf_cut           ; max < length
        ld  a, c
pf_cut: ld  b, 0
        push hl
        add hl, bc
        ex  (sp), hl            ; stack = end of string, HL = chars
        or  a
        jr  z, pf_done
        ld  c, a
        ldir
pf_done:
        pop hl
        ret

; Print HL as a decimal number at DE, advance DE (used to print page number and error code)
; Clobbers AF, BC, HL.
print_dec16:
        ld  b, 0                ; digit count
pd_div: ld  c, 10
        call div_hl_c           ; HL - div, A - mod
        push af                 ; push from least-significant digit
        inc b
        ld  a, h
        or  l
        jr  nz, pd_div
pd_out: pop af                  ; ...then pop and print in the right order
        add a, '0'
        ld  (de), a
        inc de
        djnz pd_out
        ret

; HL = HL / C, A = remainder. C must be < 128. Preserves BC, DE.
div_hl_c:
        push bc
        xor a
        ld  b, 16       ; 16 bits of HL
dhc_loop:
        add hl, hl      ; (A:HL) <<= 1
        rla
        cp  c           ; if (A >= c)
        jr  c, dhc_next ; A < C, go to next bit
        sub c           ; A -= c
        inc l           ; set L[0] = 1
dhc_next:
        djnz dhc_loop
        pop bc
        ret

; Move HL past a Pascal string. Clobbers AF.
skip_pstr:
        ld  a, (hl)
        inc hl
        add a, l
        ld  l, a
        ret nc
        inc h
        ret

; Copy a Pascal string from HL to DE, advancing both. Clobbers BC.
copy_pstr:
        ld  c, (hl)
        ld  b, 0
        inc bc
        ldir
        ret
