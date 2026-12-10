# Sedno Menu

Z80 program that runs on the Meritum and controls Sedno: it lists the images on the
card, shows the drives and mounts images, using Sedno's own protocol commands
([`docs/Sedno_commands.md`](../docs/Sedno_commands.md)). For using Sedno Menu, see the
[Sedno manual](../docs/manual.en.md).

## Requirements

- [zasm](https://github.com/Megatokio/zasm) 4 (built with 4.4.10), on `PATH` or given as `make ZASM=...`
- Python 3, for `tools/semigfx.py` (turns `logo.txt` into semigraphic characters)
- GNU make; `make check` also needs `xxd` and GNU `stat`

## Build

```sh
make          # build/boot.img and build/boot-mock.img
make check    # checks both images' boot signature and size
make clean
```

`build/boot.img` is the boot image: Sedno mounts `boot.img` from the card in drive 0
when it boots the Meritum after a button press.

## Mock version

`build/boot-mock.img` is built from `menu_mock.asm`, which swaps the real Sedno commands
(`sedno.asm`) for `sedno_mock.asm`. The mock talks to no hardware: it serves a fixed image
list and in-memory drives (mounts change them) in the same reply formats, so the UI can
be worked on without Sedno, e.g. in an emulator.
