//! The time an idle adapter has left.

// -- CRATE IMPORTS

use tokio::task::JoinHandle;
use tokio::time;

// -- PACKAGE IMPORTS

use crate::bluez::adapter::{Activity, Adapter};
use crate::config::{Notifications, Policy};
use crate::notification::{Notification, Notifier};

/// A countdown that is running, or has ended. Dropping it cancels it.
#[derive(Debug)]
pub struct Countdown(JoinHandle<()>);

impl Countdown {
    /// Starts to count down. At the end, the adapter is switched off.
    pub fn start(adapter: Adapter, policy: Policy) -> Self {
        Self(tokio::spawn(async move {
            wait(&adapter, &policy).await;
            // A task of its own, as the adapter going off cancels the countdown, and with it
            // the notification.
            tokio::spawn(finish(adapter, policy));
        }))
    }

    /// Whether there is time left.
    pub fn is_running(&self) -> bool {
        !self.0.is_finished()
    }
}

impl Drop for Countdown {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Waits for the timeout, and warns on the way.
async fn wait(adapter: &Adapter, policy: &Policy) {
    let mut remaining = policy.timeout;
    tracing::info!(
        "{adapter}: idle, switching it off in {}.",
        humantime::format_duration(remaining)
    );
    if let Notifications::Enabled { warn_at } = &policy.notifications {
        let mut notifier = Notifier::default();
        for warning in warn_at.within(policy.timeout) {
            time::sleep(remaining.saturating_sub(warning)).await;
            remaining = warning;
            notifier.show(&Notification::Warning { remaining }).await;
        }
    }
    time::sleep(remaining).await;
}

/// Switches the adapter off if it is still idle, and tells the user if that worked.
async fn finish(adapter: Adapter, policy: Policy) {
    // The signal of a device that connected just now may still be on its way.
    match adapter.activity().await {
        Ok(Activity::Idle) => {}
        Ok(activity @ (Activity::InUse | Activity::Off)) => {
            tracing::info!("{adapter}: not switched off, as it is not idle any more but {activity:?}.");
            return;
        }
        Err(error) => {
            tracing::warn!("{adapter}: not switched off, as its state is not known: {error:#}");
            return;
        }
    }
    if let Err(error) = adapter.switch_off().await {
        tracing::error!("{adapter}: failed to switch it off: {error:#}");
        return;
    }
    tracing::info!("{adapter}: switched off.");
    if let Notifications::Enabled { .. } = policy.notifications {
        Notifier::default().show(&Notification::SwitchedOff).await;
    }
}
