<br />
<div align="center">
<a href="https://github.com/hendrikboeck/bluetooth-timeout">
    <img src="https://raw.githubusercontent.com/hendrikboeck/bluetooth-timeout/main/.github/md/icon_x1024.png" alt="Logo" width="128" height="128">
</a>

<h1 align="center">bluetooth-timeout <code>v0.3.1</code></h1>

<p align="center">
    Bluetooth Timeout Daemon for Linux <i>(written in Rust, btw.)</i>
</p>
</div>

## Table of Contents

- [Description](#description)
- [Prerequisites](#prerequisites)
- [Installation](#installation)
- [Configuration](#configuration)
- [Usage](#usage)
- [Logging](#logging)
- [Development](#development)

## Description

`bluetooth-timeout` is a lightweight Rust daemon for Linux that automatically turns off your Bluetooth adapter after a configurable period of inactivity (i.e., when the adapter is powered on but no devices are connected).

It integrates with the system D-Bus to monitor Bluetooth state (adapter on/off, device connect/disconnect) and uses that signal stream to reset or cancel the shutdown timer immediately. Before disabling the adapter, it sends desktop notifications (5m, 1m, 30s, etc.). The timer pauses while the computer sleeps.

Internally, the service is built on `tokio`'s async runtime: when there are no relevant Bluetooth D-Bus events coming in, the async tasks simply park. Under the hood this means the threads are suspended by the OS event loop (`epoll`) until a matching D-Bus signal arrives, so the daemon is effectively idle, basically near-zero CPU/power usage, with only a small, steady RAM footprint (~4M).

It manages all Bluetooth adapters by default (filters can be applied in config). Designed as a user-level `systemd` service, configured via a Lua script.

## Prerequisites

- **Linux** with **BlueZ** (standard Bluetooth stack).
- **Rust** (latest stable) and Cargo.
- **Make** - for building and installing.
- A notification daemon (e.g., `dunst`, `mako`, `swaync` or GNOME/KDE built-in) to see the warnings.

## Installation

The project uses a [Makefile](Makefile) to automate building and installation.

1.  **Clone the repository:**

    ```sh
    git clone https://github.com/hendrikboeck/bluetooth-timeout.git
    cd bluetooth-timeout
    ```

2.  **Install using Make:**
    This command builds the release binary, installs it to `~/.local/bin`, adds the example config unless there is a config already, and enables and starts the systemd service.

    ```sh
    make install
    ```

### Other init systems

The daemon is a service of the user, not of the system: it needs your session for notifications. These goals install the binary, the config and the service, and print how to start it:

| Init system | Command                                       | Needs                                              |
| :---------- | :-------------------------------------------- | :------------------------------------------------- |
| **OpenRC**  | `make install-openrc`                         | OpenRC 0.62 or later, with user services           |
| **dinit**   | `make install-dinit`                          | a `dinit` that runs as your user                   |
| **runit**   | `make install-runit RUNIT_DIR=~/.config/service` | a `runsvdir` that runs as your user, e.g. by Turnstile |
| **s6**      | `make install-s6 S6_DIR=<scan directory>`     | an `s6-svscan` that runs as your user              |

The supervisor must know the session bus (`DBUS_SESSION_BUS_ADDRESS` or `XDG_RUNTIME_DIR`), or there are no notifications. The adapter is switched off either way.

## Configuration

Configuration is written in **Lua** at `~/.config/bluetooth-timeout/config.lua`. LSP type annotations are provided alongside (`types.lua`, `.luarc.json`). Copy the [example config](contrib/config/config.example.lua) to get started.

### Example

```lua
---@type BluetoothTimeoutConfig
local M = {}

M.timeout = "5m"

-- Auto-discover all Bluetooth adapters
M.adapters = find_adapters()

-- Or filter: only powered adapters
-- M.adapters = find_adapters { powered = true }

-- Or hardcode specific adapters
-- M.adapters = { { path = "/org/bluez/hci0" } }

M.notifications = {
  enabled = true,
  at = { "5m", "1m", "30s", "10s" },
}

return M
```

### Adapter Discovery

The `find_adapters()` function discovers Bluetooth adapters via D-Bus at config-load time. It returns an array of adapter objects with the following fields:

| Field          | Type    | Description                             |
| :------------- | :------ | :-------------------------------------- |
| `path`         | string  | D-Bus object path (`/org/bluez/hci0`)   |
| `address`      | string  | MAC address (`00:1A:7D:DA:71:13`)       |
| `name`         | string  | Adapter alias / display name            |
| `powered`      | boolean | Whether the adapter is currently on     |
| `discoverable` | boolean | Whether the adapter is discoverable     |

An optional filter table can be passed to narrow results:

| Filter             | Type    | Description                     |
| :----------------- | :------ | :------------------------------ |
| `name`             | string  | Exact match on adapter name     |
| `name_pattern`     | string  | Lua pattern match on name       |
| `address`          | string  | Exact MAC address match         |
| `address_prefix`   | string  | MAC address prefix match        |
| `powered`          | boolean | Filter by powered state         |
| `discoverable`     | boolean | Filter by discoverable state    |

At startup (and after system wake) the adapter may not be enumerated by BlueZ yet. If no adapter is discovered, the daemon exits with an error and the service manager restarts it until an adapter appears, rather than starting with an empty adapter list and missing Bluetooth state changes. With systemd 254 or later, the time between restarts grows from 5 seconds to a minute.

An adapter that is plugged in while the daemon manages others is only found after a restart (`make restart`).

See [`contrib/config/config.example.lua`](contrib/config/config.example.lua) for the full example and [`src/config/mod.rs`](src/config/mod.rs) for implementation details.

## Usage

Once installed, the service runs automatically in the background. You can manage it using `make` commands or standard `systemctl` commands. The `make` commands other than install and uninstall are for systemd.

| Action           | Make Command     | Systemd Command                                      |
| :--------------- | :--------------- | :--------------------------------------------------- |
| **Install**      | `make install`   | _(See Installation steps above)_                     |
| **Check Status** | `make status`    | `systemctl --user status bluetooth-timeout.service`  |
| **View Logs**    | `make logs`      | `journalctl --user -u bluetooth-timeout.service -f`  |
| **Restart**      | `make restart`   | `systemctl --user restart bluetooth-timeout.service` |
| **Stop**         | `make stop`      | `systemctl --user stop bluetooth-timeout.service`    |
| **Uninstall**    | `make uninstall` | _(Keeps the config)_                                 |

## Logging

Logs are written to standard error, which `systemd` keeps in the journal. View them with `make logs`. OpenRC sends them to syslog; with dinit, runit and s6 they are in `~/.local/state/bluetooth-timeout/`.

The level is set with the environment variable `RUST_LOG`, which is `info` in the systemd service. Several parts can have levels of their own, as in `RUST_LOG=warn,bluetooth_timeout=info`. Release builds contain no messages below `info`.

## Development

To run the project locally in debug mode:

```sh
cargo run
```

In debug mode, configuration is read from `.local/config/config.lua`. For more messages, set the log level:

```sh
RUST_LOG=bluetooth_timeout=debug cargo run
```

Every change must pass `make check`, which needs a nightly toolchain with `rustfmt`, and [`cargo-nextest`](https://nexte.st). `make format` formats the code.

### tokio-console

The optional `tokio-console` feature integrates [`console-subscriber`](https://crates.io/crates/console-subscriber) to inspect the async runtime. It is only active in **debug builds** and relies on Tokio's unstable internals, so it must be built with the `tokio_unstable` cfg flag via `RUSTFLAGS`:

```sh
RUSTFLAGS="--cfg tokio_unstable" cargo run --features tokio-console
```

Then attach `tokio-console` in a separate terminal:

```sh
cargo install tokio-console
tokio-console
```
