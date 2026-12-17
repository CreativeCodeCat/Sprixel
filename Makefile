CARGO ?= cargo
BIN   := target/release/sprixel
ICON_SIZES := 16x16 24x24 32x32 48x48 64x64 128x128 256x256

.PHONY: all check install uninstall clean

all:
	$(CARGO) build --release --locked

check:
	$(CARGO) test --release --locked

PREFIX  ?= /usr
DESTDIR ?=

# Installs what `make` built; run `make` first.
install:
	test -x $(BIN) || { echo "Run 'make' before 'make install'." >&2; exit 1; }
	install -Dm 755 $(BIN) $(DESTDIR)$(PREFIX)/bin/sprixel
	install -Dm 644 data/sprixel.desktop $(DESTDIR)$(PREFIX)/share/applications/sprixel.desktop
	install -Dm 644 data/sprixel.xml $(DESTDIR)$(PREFIX)/share/mime/packages/sprixel.xml
	for s in $(ICON_SIZES); do \
	    install -Dm 644 data/icons/hicolor/$$s/apps/sprixel.png \
	        $(DESTDIR)$(PREFIX)/share/icons/hicolor/$$s/apps/sprixel.png; \
	done
	install -Dm 644 data/icons/hicolor/scalable/apps/sprixel.svg \
	    $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/sprixel.svg
	for f in data/palettes/*.gpl; do install -Dm 644 "$$f" $(DESTDIR)$(PREFIX)/share/sprixel/palettes/$$(basename "$$f"); done

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/sprixel
	rm -f $(DESTDIR)$(PREFIX)/share/applications/sprixel.desktop
	rm -f $(DESTDIR)$(PREFIX)/share/mime/packages/sprixel.xml
	rm -rf $(DESTDIR)$(PREFIX)/share/sprixel/palettes
	for s in $(ICON_SIZES); do rm -f $(DESTDIR)$(PREFIX)/share/icons/hicolor/$$s/apps/sprixel.png; done
	rm -f $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/sprixel.svg

clean:
	$(CARGO) clean
