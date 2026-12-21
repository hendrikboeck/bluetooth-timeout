//! Automatically powers off idle Bluetooth adapters after a configurable inactivity timeout.
//!
//! Monitors Bluetooth adapter state via D-Bus, sends desktop notifications at configurable
//! intervals before the timeout expires, and powers off the adapter when the timer elapses.

// -- MODULES

mod bluez;
mod config;
mod countdown;
mod log;
mod notification;
mod watcher;

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr, bail};

use tokio::signal;
use tokio::sync::watch;
use tokio::task::JoinSet;

use zbus::Connection;

// -- PACKAGE IMPORTS

use crate::bluez::adapter::Adapter;
use crate::bluez::signals::Signals;
use crate::config::Config;
use crate::watcher::Watcher;

/// Runs the daemon until Ctrl+C, or until something fails that it cannot recover from. Systemd
/// starts it again after an error (`Restart=on-failure`).
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    log::install()?;
    let mut tasks = start().await?;
    let ended = tokio::select! {
        interrupted = signal::ctrl_c() => return interrupted.wrap_err("Failed to listen for Ctrl+C"),
        ended = tasks.join_next() => ended,
    };
    let never = ended
        .ok_or_eyre("Nothing is running")?
        .wrap_err("A task was aborted")??;
    match never {}
}

/// Starts one watcher for each adapter, and the task that wakes them after a signal. None of
/// these tasks ends without an error.
async fn start() -> Result<JoinSet<Result<Infallible>>> {
    let connection = Connection::system()
        .await
        .wrap_err("Failed to connect to the system bus")?;
    let mut tasks = JoinSet::new();

    // Runs before anything else is read, so that no change in between is lost, and because a
    // stream of signals that nobody reads would block the connection.
    let signals = Signals::subscribe(&connection)
        .await
        .wrap_err("Failed to subscribe to the signals of BlueZ")?;
    let (sender, changes) = watch::channel(());
    tasks.spawn(signals.forward(sender));

    let config = Config::load(&connection)
        .await
        .wrap_err("Failed to load the configuration")?;
    tracing::debug!("Configuration:\n{config:#?}");
    if config.adapters.is_empty() {
        bail!("There is no Bluetooth adapter to manage");
    }
    for path in config.adapters {
        let adapter = Adapter::new(connection.clone(), path);
        tasks.spawn(Watcher::new(adapter, config.policy.clone()).run(changes.clone()));
    }
    Ok(tasks)
}
