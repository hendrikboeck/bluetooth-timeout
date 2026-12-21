# The Rust code is compiled by cargo (see Cargo.toml). This Makefile wraps the release build,
# the checks every change must pass, installation, and the systemd service of the user.

CARGO ?= cargo
OUT   := $(or $(CARGO_TARGET_DIR),target)

# The unit expects the binary in ~/.local/bin.
SERVICE     := bluetooth-timeout.service
BINARY      := $(HOME)/.local/bin/bluetooth-timeout
CONFIG_HOME := $(or $(XDG_CONFIG_HOME),$(HOME)/.config)
CONFIG_DIR  := $(CONFIG_HOME)/bluetooth-timeout
UNIT        := $(CONFIG_HOME)/systemd/user/$(SERVICE)

.PHONY: build check ascii format format-check lint test install uninstall \
	start stop restart status logs enable disable

# Default goal: build the release binary.
build:
	$(CARGO) build --release

# Lint and test everything.
check: ascii format-check lint test

# Dashes, quotes and arrows that only look like those of the keyboard are not wanted. Cargo.toml
# and LICENSE are left out: they have the name of the author. AGENTS.md is not in every clone.
ascii:
	@! grep -rnIP '[^\x00-\x7F]' src tests contrib .config README.md Makefile clippy.toml rustfmt.toml \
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

# Install for the current user, and start the service again. Keeps a config that is there already.
install: build
	install -Dm755 $(OUT)/release/bluetooth-timeout $(BINARY)
	test -e $(CONFIG_DIR)/config.lua || install -Dm644 contrib/config/config.example.lua $(CONFIG_DIR)/config.lua
	install -Dm644 contrib/systemd/$(SERVICE) $(UNIT)
	systemctl --user daemon-reload
	systemctl --user enable $(SERVICE)
	systemctl --user restart $(SERVICE)

# Keeps the config.
uninstall:
	-systemctl --user disable --now $(SERVICE)
	rm -f $(BINARY) $(UNIT)
	systemctl --user daemon-reload

start stop restart status enable disable:
	systemctl --user $@ $(SERVICE)

logs:
	journalctl --user -u $(SERVICE) -f
