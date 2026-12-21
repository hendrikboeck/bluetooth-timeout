//! The settings of the daemon and their defaults.

// -- STL IMPORTS

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr};

use xdg::BaseDirectories;

use zbus::zvariant::{ObjectPath, OwnedObjectPath};

// -- PACKAGE IMPORTS

use crate::lua_config;
use crate::lua_config::LuaAdapter;

/// The path of the configuration file.
///
/// In debug builds this is `.local/config/config.lua`, in release builds a path like
/// `~/.config/bluetooth-timeout/config.lua`.
fn conf_filepath() -> Result<PathBuf> {
    if cfg!(debug_assertions) {
        return Ok(PathBuf::from(".local/config/config.lua"));
    }
    BaseDirectories::with_prefix(env!("CARGO_PKG_NAME"))
        .get_config_file("config.lua")
        .ok_or_eyre("Failed to find the configuration directory")
}

/// The adapter to manage if the configuration names none.
pub fn default_adapter_path() -> OwnedObjectPath {
    ObjectPath::from_static_str_unchecked("/org/bluez/hci0").into()
}

/// Application configuration.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Conf {
    /// How long an adapter may be idle before it is switched off.
    ///
    /// Default: `5m`.
    pub timeout: Duration,

    /// Notification configuration.
    pub notifications: NotificationConf,

    /// D-Bus object paths of the Bluetooth adapters to manage.
    ///
    /// Default: `["/org/bluez/hci0"]`.
    pub adapter_paths: Vec<OwnedObjectPath>,
}

/// Notification configuration.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct NotificationConf {
    /// Whether notifications are enabled.
    ///
    /// Default: `true`.
    pub enabled: bool,

    /// Notifications to be sent at specified durations before the timeout ends.
    ///
    /// Default: `[5m, 1m, 30s, 10s]`.
    pub at: Vec<Duration>,
}

impl Default for NotificationConf {
    fn default() -> Self {
        Self {
            enabled: true,
            at: vec![
                Duration::from_mins(5),
                Duration::from_mins(1),
                Duration::from_secs(30),
                Duration::from_secs(10),
            ],
        }
    }
}

impl Default for Conf {
    fn default() -> Self {
        Self {
            timeout: Duration::from_mins(5),
            notifications: NotificationConf::default(),
            adapter_paths: vec![default_adapter_path()],
        }
    }
}

impl Conf {
    /// Loads the configuration from the Lua config file, or falls back to [`Conf::default`] with
    /// a warning.
    ///
    /// It is an error if there is no Bluetooth adapter: right after boot or wake, `BlueZ` may not
    /// have found it yet.
    pub async fn load() -> Result<Self> {
        let adapters = lua_config::discover_adapters().await?;
        Ok(Self::read(adapters).unwrap_or_else(|error| {
            tracing::warn!("Using the default configuration: {error:#}");
            Self::default()
        }))
    }

    /// Reads and evaluates the config file.
    fn read(adapters: Vec<LuaAdapter>) -> Result<Self> {
        let path = conf_filepath()?;
        let source = fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        let conf = lua_config::load_config(&source, adapters)
            .wrap_err_with(|| format!("Failed to evaluate {}", path.display()))?;
        tracing::info!("Loaded the configuration from {}.", path.display());
        Ok(conf)
    }
}
