# The Rust code is compiled by cargo (see Cargo.toml). This Makefile wraps the release build,
# the checks every change must pass, installation, and the systemd service of the user.

CARGO ?= cargo

SERVICE := bluetooth-timeout.service

# Options for contrib/scripts/install.sh, such as ARGS=--skip-config.
ARGS ?=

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

# Install to ~/.local/bin for the current user, and start the service.
install: build
	bash contrib/scripts/install.sh $(ARGS)

uninstall:
	bash contrib/scripts/install.sh --uninstall $(ARGS)

start stop restart status enable disable:
	systemctl --user $@ $(SERVICE)

logs:
	journalctl --user -u $(SERVICE) -f
