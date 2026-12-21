//! Desktop notifications.

// -- STL IMPORTS

use std::collections::HashMap;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr};

use zbus::Connection;
use zbus::zvariant::Value;

/// Sends a desktop notification through `org.freedesktop.Notifications`.
///
/// `replaces_id` is the ID of the notification to replace (0 for a new one).
/// Returns the new notification ID on success.
pub async fn notify(replaces_id: u32, title: &str, body: &str, icon: &str) -> Result<u32> {
    let connection = Connection::session()
        .await
        .wrap_err("Failed to connect to the session bus")?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                env!("CARGO_PKG_NAME"),
                replaces_id,
                icon,
                title,
                body,
                Vec::<String>::new(),
                HashMap::<String, Value>::new(),
                -1_i32,
            ),
        )
        .await
        .wrap_err("Failed to send the notification")?;
    reply
        .body()
        .deserialize()
        .wrap_err("Failed to read the ID of the notification")
}
