//! Tells when something changed in `BlueZ`.

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr};

use futures_util::StreamExt;

use tokio::sync::watch;

use zbus::fdo::{
    InterfacesAdded, InterfacesAddedStream, InterfacesRemoved, InterfacesRemovedStream, ObjectManagerProxy,
    PropertiesChanged,
};
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream};

// -- PACKAGE IMPORTS

use crate::bluez::proxies::{ADAPTER, DEVICE, SERVICE};

/// The signals of `BlueZ`, from the moment of the subscription.
#[derive(Debug)]
pub struct Signals {
    /// Announces new objects, such as adapters and devices.
    added: InterfacesAddedStream,
    /// Announces objects that are gone.
    removed: InterfacesRemovedStream,
    /// Announces changes of properties, such as `Powered` and `Connected`.
    properties: MessageStream,
}

impl Signals {
    /// Subscribes to the signals.
    pub async fn subscribe(connection: &Connection) -> Result<Self> {
        let objects = ObjectManagerProxy::builder(connection)
            .destination(SERVICE)
            .path("/")
            .build()
            .await?;
        let added = objects.receive_interfaces_added().await?;
        let removed = objects.receive_interfaces_removed().await?;
        // One rule for all adapters and devices, those that come later included.
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .build()?;
        let properties = MessageStream::for_match_rule(rule, connection, None).await?;
        Ok(Self {
            added,
            removed,
            properties,
        })
    }

    /// Marks `changed` after each signal that may change what an adapter does. Several at once
    /// are one change for a receiver. Ends only with an error, when D-Bus is gone.
    pub async fn forward(mut self, changed: watch::Sender<()>) -> Result<Infallible> {
        tracing::info!("Listening for changes of Bluetooth.");
        loop {
            let is_relevant = tokio::select! {
                signal = self.added.next() => {
                    adds_activity(&signal.ok_or_eyre("Lost the connection to D-Bus")?)
                }
                signal = self.removed.next() => {
                    removes_activity(&signal.ok_or_eyre("Lost the connection to D-Bus")?)
                }
                message = self.properties.next() => {
                    let message = message
                        .ok_or_eyre("Lost the connection to D-Bus")?
                        .wrap_err("Failed to receive from D-Bus")?;
                    changes_activity(message)
                }
            };
            if is_relevant {
                changed.send_replace(());
            }
        }
    }
}

/// Whether a new object is an adapter or a device. One that cannot be read may be.
fn adds_activity(signal: &InterfacesAdded) -> bool {
    signal.args().map_or_else(
        |error| may_matter(&error),
        |arguments| {
            arguments
                .interfaces_and_properties
                .keys()
                .any(|name| has_activity(name.as_str()))
        },
    )
}

/// Whether an object that is gone was an adapter or a device. One that cannot be read may be.
fn removes_activity(signal: &InterfacesRemoved) -> bool {
    signal.args().map_or_else(
        |error| may_matter(&error),
        |arguments| arguments.interfaces.iter().any(|name| has_activity(name.as_str())),
    )
}

/// Whether objects with this interface decide what an adapter does. Others come in dozens, such
/// as the services of a device.
fn has_activity(interface: &str) -> bool {
    matches!(interface, ADAPTER | DEVICE)
}

/// Reports a signal that cannot be read, which counts as a change.
fn may_matter(error: &zbus::Error) -> bool {
    tracing::warn!("Failed to read a signal of BlueZ: {error}");
    true
}

/// Whether a `PropertiesChanged` signal is about `Powered` of an adapter or `Connected` of a
/// device. One that cannot be read may be.
fn changes_activity(message: Message) -> bool {
    let Some(signal) = PropertiesChanged::from_message(message) else {
        return false;
    };
    let arguments = match signal.args() {
        Ok(arguments) => arguments,
        Err(error) => return may_matter(&error),
    };
    let property = match arguments.interface_name.as_str() {
        ADAPTER => "Powered",
        DEVICE => "Connected",
        _ => return false,
    };
    arguments.changed_properties.contains_key(property)
}
