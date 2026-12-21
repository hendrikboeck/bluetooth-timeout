# The Rust code is compiled by cargo (see Cargo.toml). This Makefile wraps the release build,
# the checks every change must pass, and installation as a service of the user: `make install-<init>` for
# systemd, openrc, dinit, runit or s6.

CARGO ?= cargo
OUT   := $(or $(CARGO_TARGET_DIR),target)

BIN_DIR     ?= $(HOME)/.local/bin
CONFIG_HOME := $(or $(XDG_CONFIG_HOME),$(HOME)/.config)
CONFIG_DIR  := $(CONFIG_HOME)/bluetooth-timeout
# Not for systemd and OpenRC, which have a log of their own.
LOG_DIR     ?= $(or $(XDG_STATE_HOME),$(HOME)/.local/state)/bluetooth-timeout

SYSTEMD_UNIT   := $(CONFIG_HOME)/systemd/user/bluetooth-timeout.service
OPENRC_SERVICE := $(CONFIG_HOME)/rc/init.d/bluetooth-timeout
DINIT_SERVICE  := $(CONFIG_HOME)/dinit.d/bluetooth-timeout
RUNIT_DIR      ?= $(error Set RUNIT_DIR to the directory your runsvdir watches, e.g. ~/.config/service)
S6_DIR         ?= $(error Set S6_DIR to the scan directory of your s6-svscan, e.g. ~/.config/s6/service)

# Copies a file of init/ with the directories filled in: $(call put,FROM,TO,MODE)
put = sed 's|@BIN_DIR@|$(BIN_DIR)|; s|@LOG_DIR@|$(LOG_DIR)|' init/$(1) | install -Dm$(3) /dev/stdin $(2)

.PHONY: build check ascii format format-check lint test install install-files install-systemd \
	install-openrc install-dinit install-runit install-s6 uninstall \
	start stop restart status logs enable disable

# Default goal: build the release binary.
build:
	$(CARGO) build --release

# Lint and test everything.
check: ascii format-check lint test

# Dashes, quotes and arrows that only look like those of the keyboard are not wanted. Cargo.toml
# and LICENSE are left out: they have the name of the author. AGENTS.md is not in every clone.
ascii:
	@! grep -rnIP '[^\x00-\x7F]' src tests contrib init .config README.md Makefile clippy.toml rustfmt.toml \
		$(wildcard AGENTS.md) || { echo "Only ASCII characters, please" >&2; exit 1; }

format:
	$(CARGO) +nightly fmt --all

format-check:
	$(CARGO) +nightly fmt --all --check

lint:
	$(CARGO) clippy --all-targets -- -D warnings
	$(CARGO) clippy --all-targets --features tokio-console -- -D warnings
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --no-deps --document-private-items

test:
	$(CARGO) nextest run

# Installs for the current user, with systemd. The other goals are for other init systems: they
# need a supervisor that runs as the user, within the session, and do not start the service.
install: install-systemd

# The binary, and the example config unless there is a config already.
install-files: build
	install -Dm755 $(OUT)/release/bluetooth-timeout $(BIN_DIR)/bluetooth-timeout
	test -e $(CONFIG_DIR)/config.lua || install -Dm644 contrib/config/config.example.lua $(CONFIG_DIR)/config.lua

install-systemd: install-files
	$(call put,systemd/bluetooth-timeout.service,$(SYSTEMD_UNIT),644)
	systemctl --user daemon-reload
	systemctl --user enable bluetooth-timeout
	systemctl --user restart bluetooth-timeout

install-openrc: install-files
	$(call put,openrc/bluetooth-timeout,$(OPENRC_SERVICE),755)
	@echo "Start: rc-update --user add bluetooth-timeout default && rc-service --user bluetooth-timeout start"

install-dinit: install-files
	mkdir -p $(LOG_DIR)
	$(call put,dinit/bluetooth-timeout,$(DINIT_SERVICE),644)
	@echo "Start: dinitctl --user enable bluetooth-timeout"

# The file `run` comes last, as the supervisor may find the directory at once.
install-runit: install-files
	mkdir -p $(LOG_DIR)
	$(call put,runit/log/run,$(RUNIT_DIR)/bluetooth-timeout/log/run,755)
	$(call put,runit/run,$(RUNIT_DIR)/bluetooth-timeout/run,755)
	@echo "runsvdir starts it by itself. Restart: sv restart $(RUNIT_DIR)/bluetooth-timeout"

install-s6: install-files
	mkdir -p $(LOG_DIR)
	$(call put,s6/log/run,$(S6_DIR)/bluetooth-timeout/log/run,755)
	$(call put,s6/run,$(S6_DIR)/bluetooth-timeout/run,755)
	@echo "Start: s6-svscanctl -a $(S6_DIR)"

# Keeps the config and logs.
uninstall:
	-test ! -e $(SYSTEMD_UNIT) || systemctl --user disable --now bluetooth-timeout
	-test ! -e $(OPENRC_SERVICE) || rc-service --user bluetooth-timeout stop
	-test ! -e $(OPENRC_SERVICE) || rc-update --user del bluetooth-timeout
	-test ! -e $(DINIT_SERVICE) || dinitctl --user disable bluetooth-timeout
	-test ! -e $(DINIT_SERVICE) || dinitctl --user stop bluetooth-timeout
	rm -f $(BIN_DIR)/bluetooth-timeout $(SYSTEMD_UNIT) $(OPENRC_SERVICE) $(DINIT_SERVICE)
	@echo "With runit or s6, stop the service and remove its directory by hand."

# These goals are for systemd only.
start stop restart status enable disable:
	systemctl --user $@ bluetooth-timeout

logs:
	journalctl --user -u bluetooth-timeout -f
