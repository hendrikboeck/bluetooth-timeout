//! Desktop notifications.

// -- STL IMPORTS

use std::collections::HashMap;
use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr};

use tokio::time;

use zbus::Connection;
use zbus::zvariant::Value;

/// How long a desktop may take to show a notification. The countdown waits for it.
const PATIENCE: Duration = Duration::from_secs(5);

/// The service of the desktop that shows notifications.
#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications",
    gen_blocking = false
)]
trait Notifications {
    /// Shows a notification, in place of the one with the ID `replaces_id` unless that is 0.
    /// Returns its ID.
    #[expect(
        clippy::too_many_arguments,
        reason = "the interface is a standard of freedesktop.org"
    )]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
}

/// What the user is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notification {
    /// The adapter will be switched off.
    Warning {
        /// The time until then.
        remaining: Duration,
    },
    /// The adapter was switched off.
    SwitchedOff,
}

impl Notification {
    /// The first line.
    const fn title(&self) -> &'static str {
        match self {
            Self::Warning { .. } => "Bluetooth Timeout Warning",
            Self::SwitchedOff => "Bluetooth Adapter Turned Off",
        }
    }

    /// The text below the title.
    fn body(&self) -> String {
        match self {
            Self::Warning { remaining } => format!(
                "Bluetooth adapter will turn off in {} due to inactivity.",
                humantime::format_duration(*remaining)
            ),
            Self::SwitchedOff => "Bluetooth adapter has been turned off due to inactivity.".to_owned(),
        }
    }

    /// The name of the icon in the theme of the desktop.
    const fn icon(&self) -> &'static str {
        match self {
            Self::Warning { .. } => "bluetooth-symbolic",
            Self::SwitchedOff => "bluetooth-disabled-symbolic",
        }
    }
}

/// Shows notifications, each in place of the one before.
#[derive(Debug, Default)]
pub struct Notifier {
    /// The ID of the notification that was shown last.
    last: Option<u32>,
}

impl Notifier {
    /// Shows a notification. One that fails is only logged.
    pub async fn show(&mut self, notification: &Notification) {
        let shown = time::timeout(PATIENCE, self.send(notification))
            .await
            .wrap_err("The desktop does not answer")
            .flatten();
        match shown {
            Ok(id) => self.last = Some(id),
            Err(error) => tracing::error!("Failed to show a notification: {error:#}"),
        }
    }

    /// Sends a notification to the desktop, and returns its ID.
    async fn send(&self, notification: &Notification) -> Result<u32> {
        let connection = Connection::session()
            .await
            .wrap_err("Failed to connect to the session bus")?;
        NotificationsProxy::new(&connection)
            .await?
            .notify(
                env!("CARGO_PKG_NAME"),
                self.last.unwrap_or(0),
                notification.icon(),
                notification.title(),
                &notification.body(),
                &[],
                HashMap::new(),
                -1,
            )
            .await
            .wrap_err("Failed to send it")
    }
}
