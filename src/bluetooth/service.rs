//! The state of one adapter, and the timer that switches it off.

// -- STL IMPORTS

use std::convert::Infallible;
use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, bail};

use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;

use zbus::zvariant::OwnedObjectPath;

// -- PACKAGE IMPORTS

use crate::bluetooth::observer::BluetoothEvent;
use crate::bluetooth::service_proxy::BluetoothServiceProxy;
use crate::configuration::NotificationConf;
use crate::timeout::TimeoutTask;

/// Represents the state of the Bluetooth service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BluetoothServiceState {
    /// `BlueZ` did not tell, for example because there is no such adapter now.
    Unknown,
    /// The Bluetooth adapter is powered off.
    Off,
    /// The Bluetooth adapter is on, but no devices are connected.
    Idle,
    /// The Bluetooth adapter is on and at least one device is connected.
    Running,
}

impl BluetoothServiceState {
    /// The state of an adapter with this many connected devices.
    ///
    /// The devices of an adapter that is off do not count: right after boot or wake they may
    /// still be listed as connected.
    const fn from_adapter(powered: bool, connected_devices: usize) -> Self {
        match (powered, connected_devices) {
            (false, _) => Self::Off,
            (true, 0) => Self::Idle,
            (true, _) => Self::Running,
        }
    }
}

/// Watches one adapter, and switches it off when it was idle for too long.
#[derive(Debug)]
pub struct BluetoothService {
    /// The adapter on D-Bus.
    proxy: BluetoothServiceProxy,
    /// The state when it was last read.
    state: BluetoothServiceState,
    /// The timer, which runs only in the state `Idle`.
    timer: Option<JoinHandle<()>>,
    /// How long the adapter may be idle.
    timeout: Duration,
    /// The notifications of the timer.
    notifications: NotificationConf,
}

impl BluetoothService {
    /// Connects to the adapter and reads its state. Starts the timer if the adapter is idle.
    pub async fn try_new(path: OwnedObjectPath, timeout: Duration, notifications: NotificationConf) -> Result<Self> {
        let mut service = Self {
            proxy: BluetoothServiceProxy::try_new(path).await?,
            state: BluetoothServiceState::Unknown,
            timer: None,
            timeout,
            notifications,
        };
        service.synchronize().await;
        tracing::info!("Managing {}, which is {:?}.", service.proxy.path, service.state);
        Ok(service)
    }

    /// Follows the events. Ends only with an error: when there will be no more events.
    pub async fn run(mut self, mut events: broadcast::Receiver<BluetoothEvent>) -> Result<Infallible> {
        loop {
            match events.recv().await {
                Ok(event) => tracing::info!("{} received the event {event:?}.", self.proxy.path),
                Err(RecvError::Lagged(skipped)) => tracing::warn!("Missed {skipped} Bluetooth events."),
                Err(RecvError::Closed) => bail!("There are no more Bluetooth events"),
            }
            self.synchronize().await;
        }
    }

    /// Reads the state of the adapter, and starts or cancels the timer to match it.
    ///
    /// Without an answer from `BlueZ` there is no timer: the adapter could be in use.
    async fn synchronize(&mut self) {
        self.state = self.read_state().await.unwrap_or_else(|error| {
            tracing::warn!("Failed to read the state of {}: {error:#}", self.proxy.path);
            BluetoothServiceState::Unknown
        });
        tracing::debug!("{} is {:?}.", self.proxy.path, self.state);

        let running = self.timer.take().filter(|timer| !timer.is_finished());
        self.timer = match (self.state, running) {
            (BluetoothServiceState::Idle, Some(timer)) => Some(timer),
            (BluetoothServiceState::Idle, None) => {
                Some(TimeoutTask::new(self.timeout, self.proxy.clone(), self.notifications.clone()).spawn())
            }
            (_, Some(timer)) => {
                timer.abort();
                tracing::info!("Cancelled the timeout of {}.", self.proxy.path);
                None
            }
            (_, None) => None,
        };
    }

    /// Asks `BlueZ` for the state of the adapter.
    async fn read_state(&self) -> Result<BluetoothServiceState> {
        let powered = self.proxy.is_powered().await?;
        let devices = self.proxy.devices().await?;
        let connected = devices.iter().filter(|device| device.connected).count();
        Ok(BluetoothServiceState::from_adapter(powered, connected))
    }
}

#[cfg(test)]
#[path = "../../tests/bluetooth/service.rs"]
mod tests;
