# Sedno

An ESP32-S3-based floppy disk station simulator for [Meritum I model 2](https://en.wikipedia.org/wiki/Mera-Elzab_Meritum#Meritum_I_model_2), a Polish clone of the [TRS-80 Model I](https://en.wikipedia.org/wiki/TRS-80). Sedno, plugged into Meritum's disk station connector, emulates the floppy disk controller and 4 drives.

**More information in the [User Manual](docs/manual.en.md).** 

**Więcej informacji w [Instrukcji Użytkownika](docs/manual.pl.md).**

![Sedno PCB](sedno_pcb.png)

In this repo:

* [hw](hw) - PCB and schematics in KiCad format
  * [Gerber files](hw/docs/sedno_jlcpcb.zip) - ready for PCB ordering at JLCPCB
  * [interactive BOM](hw/docs/sedno_ibom.html) file (download and open locally)
  * schematics as [color](hw/docs/sedno.pdf) and [b&w](hw/docs/sedno_bw.pdf) PDF
  * solder paste [stencil](hw/docs/sedno_f_paste.pdf)
* [fw](fw) - Rust source code of the Sedno firmware (including web control interface)
* [sm](sm) - Z80 assembly source code of the Sedno Menu program
* [docs](docs) - various documents, both harvested from the Internet and written during the development
