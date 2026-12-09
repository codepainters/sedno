; Meritum hardware

CPU_KHZ     equ 1670            ; CPU clock, for delay loops (approximate)

SCREEN      equ 0x3C00          ; 64 x 16, linear, one byte per char
SCR_COLS    equ 64
SCR_ROWS    equ 16

; 8255 link to the disk station, mode 1
PPI_A       equ 0xF0            ; data from the station
PPI_B       equ 0xF1            ; data to the station
PPI_C       equ 0xF2            ; status
PPI_TX_RDY  equ 0x01            ; port C: ready to send a byte
PPI_RX_RDY  equ 0x08            ; port C: byte received

; disk station commands
CMD_RDSC    equ 0x05            ; read sector

#include "keys.inc"
