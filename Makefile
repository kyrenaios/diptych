# make && sudo make install
# For one user: make install PREFIX=$HOME/.local

PREFIX ?= /usr/local
DESTDIR ?=
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
# Where earlier versions put their service
UNITDIR ?= $(DATADIR)/systemd/user
BINARIES = diptych diptych-dictionary

.PHONY: build check install uninstall

build:
	cargo build --release --locked

check:
	cargo test --locked --workspace

install: build
	for b in $(BINARIES); do install -Dm755 target/release/$$b "$(DESTDIR)$(BINDIR)/$$b" || exit 1; done
	rm -f "$(DESTDIR)$(BINDIR)/diptych-sync" "$(DESTDIR)$(UNITDIR)/diptych-sync.service"
	install -d "$(DESTDIR)$(DATADIR)/applications"
	sed 's#@bindir@#$(BINDIR)#' desktop/data/io.github.kyrenaios.Diptych.desktop.in > "$(DESTDIR)$(DATADIR)/applications/io.github.kyrenaios.Diptych.desktop"
	install -Dm644 desktop/data/diptych.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/diptych.svg"
	install -Dm644 -t "$(DESTDIR)$(DATADIR)/licenses/diptych" LICENSE licenses/third-party.txt

uninstall:
	for b in $(BINARIES) diptych-sync; do rm -f "$(DESTDIR)$(BINDIR)/$$b"; done
	rm -f "$(DESTDIR)$(DATADIR)/applications/io.github.kyrenaios.Diptych.desktop"
	rm -f "$(DESTDIR)$(UNITDIR)/diptych-sync.service"
	rm -f "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/diptych.svg"
	rm -f "$(DESTDIR)$(DATADIR)/licenses/diptych/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/diptych/third-party.txt"
