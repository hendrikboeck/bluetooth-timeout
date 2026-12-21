//! Turns the D-Bus signals of `BlueZ` into events.

// -- STL IMPORTS

use std::convert::Infallible;

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr};

use futures_util::StreamExt;

use tokio::sync::broadcast;

use zbus::fdo::{InterfacesAddedStream, ObjectManagerProxy, PropertiesChanged};
use zbus::message::Type;
use zbus::zvariant::Value;
use zbus::{Connection, MatchRule, Message, MessageStream};

// -- PACKAGE IMPORTS

use crate::bluetooth::constants::{BLUEZ_ADAPTER_IFACE, BLUEZ_DEVICE_IFACE, BLUEZ_SERVICE};

/// A change that `BlueZ` announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothEvent {
    /// An adapter was powered on.
    AdapterOn,
    /// An adapter was powered off.
    AdapterOff,
    /// A device connected, or a new adapter or device appeared.
    InterfaceAdded,
    /// A device disconnected.
    InterfaceRemoved,
}

/// Listens to `BlueZ`, from the moment it is created.
#[derive(Debug)]
pub struct BluetoothObserver {
    /// Announces new objects: adapters and devices.
    interfaces: InterfacesAddedStream,
    /// Announces changes of properties, such as `Powered` and `Connected`.
    properties: MessageStream,
}

impl BluetoothObserver {
    /// Connects to the system bus and subscribes to the signals.
    pub async fn try_new() -> Result<Self> {
        let connection = Connection::system()
            .await
            .wrap_err("Failed to connect to the system bus")?;
        let interfaces = ObjectManagerProxy::builder(&connection)
            .destination(BLUEZ_SERVICE)?
            .path("/")? // always root path for ObjectManager
            .build()
            .await?
            .receive_interfaces_added()
            .await
            .wrap_err("Failed to subscribe to InterfacesAdded")?;

        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BLUEZ_SERVICE)?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .build();
        let properties = MessageStream::for_match_rule(rule, &connection, None)
            .await
            .wrap_err("Failed to subscribe to PropertiesChanged")?;

        Ok(Self { interfaces, properties })
    }

    /// Sends an event for each signal that matters. Ends only with an error: when the connection
    /// to D-Bus is lost, or when nobody receives the events any more.
    pub async fn run(mut self, events: broadcast::Sender<BluetoothEvent>) -> Result<Infallible> {
        tracing::info!("Listening for Bluetooth events.");
        loop {
            let event = tokio::select! {
                signal = self.interfaces.next() => {
                    signal.ok_or_eyre("Lost the connection to D-Bus")?;
                    Some(BluetoothEvent::InterfaceAdded)
                }
                message = self.properties.next() => {
                    let message = message
                        .ok_or_eyre("Lost the connection to D-Bus")?
                        .wrap_err("Failed to receive from D-Bus")?;
                    changed_property(message)
                }
            };
            if let Some(event) = event {
                events.send(event).wrap_err("Nobody receives Bluetooth events")?;
            }
        }
    }
}

/// The event for a `PropertiesChanged` signal, if it is about `Powered` of an adapter or
/// `Connected` of a device.
fn changed_property(message: Message) -> Option<BluetoothEvent> {
    let signal = PropertiesChanged::from_message(message)?;
    let arguments = signal
        .args()
        .inspect_err(|error| tracing::warn!("Ignored a PropertiesChanged signal: {error}"))
        .ok()?;
    let (property, on, off) = match arguments.interface_name.as_str() {
        BLUEZ_ADAPTER_IFACE => ("Powered", BluetoothEvent::AdapterOn, BluetoothEvent::AdapterOff),
        BLUEZ_DEVICE_IFACE => (
            "Connected",
            BluetoothEvent::InterfaceAdded,
            BluetoothEvent::InterfaceRemoved,
        ),
        _ => return None,
    };
    match arguments.changed_properties.get(property)? {
        Value::Bool(true) => Some(on),
        Value::Bool(false) => Some(off),
        _ => None,
    }
}
