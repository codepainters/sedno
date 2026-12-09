; Pascal string: length byte followed by the characters.
; Note: use "defb 0" for empty string, this macro can't handle it.
;
; Meritum has no lowercase letters; lowercase 'a' maps to 'Ą', etc.
; e.g. "NAPeD" shows NAPĘD. Other lowercase letters show blank.
;
pstr    macro &TEXT
#local
        defb e - $ - 1
        defm &TEXT
e:
#endlocal
        endm
