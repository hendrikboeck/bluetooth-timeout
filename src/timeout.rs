//! The timer that switches an idle adapter off.

// -- STL IMPORTS

use std::mem;
use std::time::Duration;

// -- CRATE IMPORTS

use tokio::task::JoinHandle;
use tokio::time;

// -- PACKAGE IMPORTS

use crate::bluetooth::service_proxy::BluetoothServiceProxy;
use crate::configuration::NotificationConf;
use crate::notification;

/// A task that monitors inactivity and turns off the Bluetooth adapter after a specified duration.
///
/// It sends warning notifications at the configured times before the timeout occurs.
#[derive(Debug, Clone)]
pub struct TimeoutTask {
    /// The total duration to wait before turning off the adapter.
    pub timeout: Duration,
    /// The proxy to communicate with the Bluetooth service.
    pub service_proxy: BluetoothServiceProxy,
    /// Notification configuration used during this timeout cycle.
    notification_conf: NotificationConf,
    /// ID of the last notification sent, for use by future notification replacement.
    last_notification_id: u32,
}

impl TimeoutTask {
    /// Creates a new `TimeoutTask`.
    pub const fn new(
        timeout: Duration,
        service_proxy: BluetoothServiceProxy,
        notification_conf: NotificationConf,
    ) -> Self {
        Self {
            timeout,
            service_proxy,
            notification_conf,
            last_notification_id: 0,
        }
    }

    /// Runs the timeout logic.
    ///
    /// This method sleeps for calculated intervals to send the notifications of
    /// the configuration.
    /// Finally, it turns off the adapter and sends a final notification.
    async fn run(mut self) {
        tracing::info!(
            "Starting timeout task: will turn off adapter after {} of inactivity.",
            humantime::format_duration(self.timeout)
        );

        if self.notification_conf.enabled {
            for remaining in mem::take(&mut self.notification_conf.at) {
                self.notification_at(remaining).await;
            }
        }

        time::sleep(self.timeout).await;
        match self.service_proxy.turn_off().await {
            Ok(()) => tracing::info!("Adapter turned off."),
            Err(error) => tracing::warn!("Failed to turn off the adapter: {error:#}"),
        }

        if self.notification_conf.enabled {
            let _ = notification::notify(
                0,
                "Bluetooth Adapter Turned Off",
                "Bluetooth adapter has been turned off due to inactivity.",
                "bluetooth-disabled-symbolic",
            )
            .await
            .inspect_err(|error| tracing::error!("Failed to show a notification: {error:#}"));
        }
        tracing::info!("Timeout task completed.");
    }

    /// Waits until the remaining time matches the `remaining` time, then sends a warning
    /// notification.
    ///
    /// If the current timeout duration is already less than or equal to `remaining`, this method returns
    /// immediately without sleeping or sending a notification.
    async fn notification_at(&mut self, remaining: Duration) {
        if self.timeout < remaining {
            return;
        }

        if self.timeout != remaining {
            time::sleep(self.timeout.saturating_sub(remaining)).await;
            self.timeout = remaining;
        }

        self.send_notification(remaining).await;
    }

    /// Sends a warning notification about the impending adapter shutdown.
    ///
    /// Replaces the previous warning notification via `last_notification_id`.
    async fn send_notification(&mut self, remaining: Duration) {
        let replaces_id = self.last_notification_id;
        self.last_notification_id = notification::notify(
            replaces_id,
            "Bluetooth Timeout Warning",
            &format!(
                "Bluetooth adapter will turn off in {} due to inactivity.",
                humantime::format_duration(remaining)
            ),
            "bluetooth-symbolic",
        )
        .await
        .inspect_err(|error| tracing::error!("Failed to show a notification: {error:#}"))
        .unwrap_or(0);
    }

    /// Spawns the `TimeoutTask` onto the Tokio runtime.
    ///
    /// Returns a `JoinHandle` that can be used to await the task's completion or abort it.
    pub fn spawn(self) -> JoinHandle<()> {
        tokio::spawn(self.run())
    }
}
