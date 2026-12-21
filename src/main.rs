//! Automatically powers off idle Bluetooth adapters after a configurable inactivity timeout.
//!
//! Monitors Bluetooth adapter state via D-Bus, sends desktop notifications at configurable
//! intervals before the timeout expires, and powers off the adapter when the timer elapses.

// -- MODULES

mod bluetooth;
mod configuration;
mod log;
mod lua_config;
mod notification;
mod timeout;

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr, bail};

use tokio::signal;
use tokio::sync::broadcast;
use tokio::task::JoinSet;

// -- PACKAGE IMPORTS

use crate::bluetooth::observer::BluetoothObserver;
use crate::bluetooth::service::BluetoothService;
use crate::configuration::Conf;

/// How many events a service may fall behind before it misses some.
const EVENT_CAPACITY: usize = 16;

/// Runs the daemon until Ctrl+C, or until something fails that it cannot recover from. Systemd
/// starts it again after an error (`Restart=on-failure`).
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    log::install()?;
    let conf = Conf::load().await.wrap_err("Failed to load the configuration")?;
    tracing::debug!("Configuration:\n{conf:#?}");

    let mut tasks = start(conf).await?;
    let ended = tokio::select! {
        interrupted = signal::ctrl_c() => return interrupted.wrap_err("Failed to listen for Ctrl+C"),
        ended = tasks.join_next() => ended,
    };
    let never = ended
        .ok_or_eyre("Nothing is running")?
        .wrap_err("A task was aborted")??;
    match never {}
}

/// Starts one service for each adapter, and the observer that tells them about changes. None of
/// these tasks ends without an error.
async fn start(conf: Conf) -> Result<JoinSet<Result<Infallible>>> {
    // Listens before the services read their first state, so that no change in between is lost.
    let observer = BluetoothObserver::try_new()
        .await
        .wrap_err("Failed to observe Bluetooth")?;
    let (events, _) = broadcast::channel(EVENT_CAPACITY);

    let mut tasks = JoinSet::new();
    for path in conf.adapter_paths {
        let receiver = events.subscribe();
        match BluetoothService::try_new(path.clone(), conf.timeout, conf.notifications.clone()).await {
            Ok(service) => {
                tasks.spawn(service.run(receiver));
            }
            Err(error) => tracing::error!("Failed to start the service for {path}: {error:#}"),
        }
    }
    if tasks.is_empty() {
        bail!("There is no Bluetooth adapter to manage");
    }
    tasks.spawn(observer.run(events));
    Ok(tasks)
}
