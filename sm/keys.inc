; Keyboard (TRS-80 compatible): row r is read at KBD_BASE + (1 << r),
; bits are columns, active high. Key index = row * 8 + bit.

KBD_BASE    equ 0x3800

; row 0 - 3801H
KEY_AT      equ 0
KEY_A       equ 1
KEY_B       equ 2
KEY_C       equ 3
KEY_D       equ 4
KEY_E       equ 5
KEY_F       equ 6
KEY_G       equ 7
; row 1 - 3802H
KEY_H       equ 8
KEY_I       equ 9
KEY_J       equ 10
KEY_K       equ 11
KEY_L       equ 12
KEY_M       equ 13
KEY_N       equ 14
KEY_O       equ 15
; row 2 - 3804H
KEY_P       equ 16
KEY_Q       equ 17
KEY_R       equ 18
KEY_S       equ 19
KEY_T       equ 20
KEY_U       equ 21
KEY_V       equ 22
KEY_W       equ 23
; row 3 - 3808H
KEY_X       equ 24
KEY_Y       equ 25
KEY_Z       equ 26
; row 4 - 3810H
KEY_0       equ 32
KEY_1       equ 33
KEY_2       equ 34
KEY_3       equ 35
KEY_4       equ 36
KEY_5       equ 37
KEY_6       equ 38
KEY_7       equ 39
; row 5 - 3820H
KEY_8       equ 40
KEY_9       equ 41
KEY_STAR    equ 42
KEY_PLUS    equ 43
KEY_COMMA   equ 44
KEY_MINUS   equ 45
KEY_DOT     equ 46
KEY_SLASH   equ 47
; row 6 - 3840H
KEY_ENTER   equ 48
KEY_CLEAR   equ 49
KEY_BREAK   equ 50
KEY_UP      equ 51
KEY_DOWN    equ 52
KEY_LEFT    equ 53
KEY_RIGHT   equ 54
KEY_SPACE   equ 55
; row 7 - 3880H
KEY_SHIFT   equ 56
KEY_CTRL    equ 57
KEY_BLANK   equ 58
