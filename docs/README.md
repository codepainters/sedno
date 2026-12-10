# Docs

In this directory:

* [DTR_Meritum_FDD.djvu](DTR_Meritum_FDD.djvu) - scanned original Meritum FDD documentation, probably the single most useful file available.

* [DSKDSK.MAC](DSKDSK.MAC) - firmware listing extracted (OCR-ed) from the scanned documentation. Note: most likely actual controller used different firmware (ROM dump doesn't match at all), but this code seems to be valid with regards to the communication protocol used.

* [DSKDSK_interface.md](DSKDSK_interface.md) - description of the Meritum <-> FDD interface: DB25 pinout (disk-station 8255 signal names, directions relative to the station), the 8255 Mode 1 handshake.

* [DSKDSK_commands.md](DSKDSK_commands.md) - summary of the commands implemented by the disk controller, based on the DTR command description (section 4, *Rozkazy*), cross-checked against the firmware source and verified on real hardware.

* [Sedno_commands.md](Sedno_commands.md) - custom commands added to the protocol for Sedno Menu to communicate with Sedno hardware (polling status, image selection, etc.)

* [manual.en.md](manual.en.md) - user manual - English
* [manual.pl.md](manual.pl.md) - user manual - Polish
