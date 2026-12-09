; Stage 2 entry, loaded by the boot sector to 4300H.

main:   call sd_ident           ; ping Sedno for firmware version
        jr  z, main_ui          ; if ok, jump to view_drives
        ld  hl, s_fw_unknown    ; no Sedno answered, show "?"
        ld  de, fw_version      
        call copy_pstr
main_ui:
        jp  view_drives

s_fw_unknown:
        pstr "?"
