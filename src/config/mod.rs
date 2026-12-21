//! The settings of the daemon and their defaults.

// -- MODULES

mod lua;

// -- STL IMPORTS

use std::cmp::Reverse;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr, bail};

use xdg::BaseDirectories;

use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

// -- PACKAGE IMPORTS

use crate::bluez::adapter::{Adapter, AdapterInfo};

/// All settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The adapters to manage. By default `/org/bluez/hci0`.
    pub adapters: Vec<OwnedObjectPath>,
    /// What to do with each of them.
    pub policy: Policy,
}

/// What to do with an adapter that is idle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// How long it may be idle before it is switched off. By default 5 minutes.
    pub timeout: Duration,
    /// What the user is told.
    pub notifications: Notifications,
}

/// Whether the user is told that an adapter is switched off. By default, they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notifications {
    /// Nothing is shown.
    Disabled,
    /// There are warnings before, and a notification afterwards.
    Enabled {
        /// When to warn.
        warn_at: WarningTimes,
    },
}

/// Times before the end of the timeout. Each is there once, and the longest comes first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarningTimes(Vec<Duration>);

impl WarningTimes {
    /// The times that are not longer than the timeout, in the order in which they come.
    pub fn within(&self, timeout: Duration) -> impl Iterator<Item = Duration> {
        self.0.iter().copied().filter(move |time| *time <= timeout)
    }
}

impl From<Vec<Duration>> for WarningTimes {
    fn from(mut times: Vec<Duration>) -> Self {
        times.sort_unstable_by_key(|time| Reverse(*time));
        times.dedup();
        Self(times)
    }
}

/// 5 minutes, 1 minute, 30 seconds and 10 seconds.
impl Default for WarningTimes {
    fn default() -> Self {
        Self::from([300, 60, 30, 10].map(Duration::from_secs).to_vec())
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self::Enabled {
            warn_at: WarningTimes::default(),
        }
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            timeout: Duration::from_mins(5),
            notifications: Notifications::default(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            adapters: vec![ObjectPath::from_static_str_unchecked("/org/bluez/hci0").into()],
            policy: Policy::default(),
        }
    }
}

impl Config {
    /// Loads the config file, or falls back to the defaults with a warning.
    ///
    /// It is an error if there is no Bluetooth adapter: right after boot or wake, `BlueZ` may not
    /// have found it yet.
    pub async fn load(connection: &Connection) -> Result<Self> {
        let mut adapters = vec![];
        for adapter in Adapter::discover(connection).await? {
            let info = adapter.info().await;
            adapters.push(info.wrap_err_with(|| format!("Failed to read {adapter}"))?);
        }
        if adapters.is_empty() {
            bail!("There are no Bluetooth adapters");
        }
        Ok(Self::read(adapters).unwrap_or_else(|error| {
            tracing::warn!("Using the default configuration: {error:#}");
            Self::default()
        }))
    }

    /// Reads and evaluates the config file.
    fn read(adapters: Vec<AdapterInfo>) -> Result<Self> {
        let path = file_path()?;
        let source = fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        let config =
            lua::evaluate(&source, adapters).wrap_err_with(|| format!("Failed to evaluate {}", path.display()))?;
        tracing::info!("Loaded the configuration from {}.", path.display());
        Ok(config)
    }
}

/// The path of the config file.
///
/// In debug builds this is `.local/config/config.lua`, in release builds a path like
/// `~/.config/bluetooth-timeout/config.lua`.
fn file_path() -> Result<PathBuf> {
    if cfg!(debug_assertions) {
        return Ok(PathBuf::from(".local/config/config.lua"));
    }
    BaseDirectories::with_prefix(env!("CARGO_PKG_NAME"))
        .get_config_file("config.lua")
        .ok_or_eyre("Failed to find the configuration directory")
}

#[cfg(test)]
#[path = "../../tests/config/mod.rs"]
mod tests;
