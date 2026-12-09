; Sedno commands (docs/Sedno_commands.md)

; commands
CMD_IDNT        equ 0x40        ; identify
CMD_CARD        equ 0x41        ; card state
CMD_LIST        equ 0x42        ; image list
CMD_DRIV        equ 0x43        ; drives
CMD_MOUNT       equ 0x44        ; mount or eject
CMD_RSET        equ 0x45        ; reset the Meritum

; status codes
SD_OK           equ 0x00
SD_NO_CARD      equ 0x01
SD_NOT_FOUND    equ 0x02
SD_INVALID      equ 0x03
SD_IN_USE       equ 0x04
SD_BAD_DRIVE    equ 0x05
SD_PAST_END     equ 0x06
SD_CARD_ERROR   equ 0x07
SD_LIST_CHANGED equ 0x08
SD_NO_LINK      equ 0xFF        ; ours: the station didn't answer

; DRIV flags
DRV_MOUNTED     equ 0x01
DRV_READ_ONLY   equ 0x02

; MOUNT flags
MNT_READ_ONLY   equ 0x01
MNT_EJECT       equ 0x02

; LIST reply layout in list_buf
LIST_STATUS     equ 0           ; status
LIST_ID         equ 1           ; list id
LIST_TOTAL      equ 2           ; images on the card, 16-bit
LIST_N          equ 4           ; entries that follow
LIST_ENTRIES    equ 5           ; n x (name, description)

; largest strings the replies can carry
NAME_MAX        equ 255
DESC_MAX        equ 255
