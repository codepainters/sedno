ZASM    ?= zasm
BUILD   := build
IMG     := $(BUILD)/boot.img
MOCK    := $(BUILD)/boot-mock.img
SRC     := $(wildcard *.asm *.inc) $(BUILD)/logo.inc

.PHONY: all clean check emu-test emu-update

# boot-mock.img uses the mock Sedno commands, for UI work without Sedno hardware
all: $(IMG) $(MOCK)

$(BUILD)/%.bin: %.asm $(SRC)
	$(ZASM) -uwy $< -l $(BUILD)/$*.lst -o $@

$(BUILD)/logo.inc: logo.txt tools/semigfx.py | $(BUILD)
	python3 tools/semigfx.py logo.txt logo > $@

$(IMG): $(BUILD)/menu.bin
	cp $< $@

$(MOCK): $(BUILD)/menu_mock.bin
	cp $< $@

$(BUILD):
	mkdir -p $@

check: $(IMG) $(MOCK)
	@for img in $^; do \
	  test "$$(xxd -p -l 3 $$img)" = "00fe11" || { echo "$$img: bad boot signature"; exit 1; }; \
	  size=$$(stat -c %s $$img); \
	  test $$((size % 256)) -eq 0 -a $$size -le $$((18 * 256)) || { echo "$$img: bad image size $$size"; exit 1; }; \
	  echo "$$img: boot signature OK, size $$size bytes"; \
	done

# Emulator scenarios (tools/emu), need z88dk-ticks.
emu-test: all
	python3 tools/emu/emu.py --test

emu-update: all
	python3 tools/emu/emu.py --update

clean:
	rm -rf $(BUILD)
