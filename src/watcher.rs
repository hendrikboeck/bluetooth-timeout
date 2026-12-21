//! Watches one adapter, and counts down while it is idle.

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr};

use tokio::sync::watch;

// -- PACKAGE IMPORTS

use crate::bluez::adapter::{Activity, Adapter};
use crate::config::Policy;
use crate::countdown::Countdown;

/// Watches one adapter.
#[derive(Debug)]
pub struct Watcher {
    /// The adapter to watch.
    adapter: Adapter,
    /// What to do when it is idle.
    policy: Policy,
    /// The countdown, only while the adapter is idle.
    countdown: Option<Countdown>,
}

impl Watcher {
    /// A watcher that does nothing before it runs.
    pub const fn new(adapter: Adapter, policy: Policy) -> Self {
        Self {
            adapter,
            policy,
            countdown: None,
        }
    }

    /// Follows the adapter. Ends only with an error, when there will be no more changes.
    pub async fn run(mut self, mut changes: watch::Receiver<()>) -> Result<Infallible> {
        tracing::info!("{}: watching it.", self.adapter);
        loop {
            // Marks the changes as seen first: one that comes while reading is not lost.
            changes.borrow_and_update();
            self.synchronize().await;
            changes
                .changed()
                .await
                .wrap_err("Nobody tells about changes of Bluetooth any more")?;
        }
    }

    /// Reads what the adapter does, and starts or cancels the countdown to match it.
    ///
    /// Without an answer from `BlueZ` there is no countdown: the adapter could be in use.
    async fn synchronize(&mut self) {
        let activity = self
            .adapter
            .activity()
            .await
            .inspect_err(|error| tracing::warn!("Failed to read the state of {}: {error:#}", self.adapter))
            .ok();
        tracing::debug!("{}: {activity:?}", self.adapter);

        let running = self.countdown.take().filter(Countdown::is_running);
        self.countdown = match (activity, running) {
            (Some(Activity::Idle), Some(countdown)) => Some(countdown),
            (Some(Activity::Idle), None) => Some(Countdown::start(self.adapter.clone(), self.policy.clone())),
            (Some(Activity::Off | Activity::InUse) | None, Some(_cancelled)) => {
                tracing::info!("{}: cancelled the countdown.", self.adapter);
                None
            }
            (Some(Activity::Off | Activity::InUse) | None, None) => None,
        };
    }
}
