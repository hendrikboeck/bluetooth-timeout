//! Tells when something changed in `BlueZ`.

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr};

use futures_util::StreamExt;

use tokio::sync::watch;

use zbus::fdo::{InterfacesAddedStream, ObjectManagerProxy, PropertiesChanged};
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream};

// -- PACKAGE IMPORTS

use crate::bluez::proxies::{ADAPTER, DEVICE, SERVICE};

/// The signals of `BlueZ`, from the moment of the subscription.
#[derive(Debug)]
pub struct Signals {
    /// Announces new objects: adapters and devices.
    interfaces: InterfacesAddedStream,
    /// Announces changes of properties, such as `Powered` and `Connected`.
    properties: MessageStream,
}

impl Signals {
    /// Subscribes to the signals.
    pub async fn subscribe(connection: &Connection) -> Result<Self> {
        let interfaces = ObjectManagerProxy::builder(connection)
            .destination(SERVICE)?
            .path("/")?
            .build()
            .await?
            .receive_interfaces_added()
            .await?;
        // One rule for all adapters and devices, those that come later included.
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .build();
        let properties = MessageStream::for_match_rule(rule, connection, None).await?;
        Ok(Self { interfaces, properties })
    }

    /// Marks `changed` after each signal that may change what an adapter does. Several at once
    /// are one change for a receiver. Ends only with an error, when D-Bus is gone.
    pub async fn forward(mut self, changed: watch::Sender<()>) -> Result<Infallible> {
        tracing::info!("Listening for changes of Bluetooth.");
        loop {
            let is_relevant = tokio::select! {
                signal = self.interfaces.next() => {
                    signal.ok_or_eyre("Lost the connection to D-Bus")?;
                    true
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

/// Whether a `PropertiesChanged` signal is about `Powered` of an adapter or `Connected` of a
/// device. One that cannot be read may be.
fn changes_activity(message: Message) -> bool {
    let Some(signal) = PropertiesChanged::from_message(message) else {
        return false;
    };
    let arguments = match signal.args() {
        Ok(arguments) => arguments,
        Err(error) => {
            tracing::warn!("Failed to read a signal of BlueZ: {error}");
            return true;
        }
    };
    let property = match arguments.interface_name.as_str() {
        ADAPTER => "Powered",
        DEVICE => "Connected",
        _ => return false,
    };
    arguments.changed_properties.contains_key(property)
}
