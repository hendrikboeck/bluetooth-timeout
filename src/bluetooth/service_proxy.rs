//! The calls to one adapter over D-Bus.

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr};

use zbus::Connection;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::names::InterfaceName;
use zbus::zvariant::{OwnedObjectPath, Value};

// -- PACKAGE IMPORTS

use crate::bluetooth::constants::{BLUEZ_ADAPTER_IFACE, BLUEZ_DEVICE_IFACE, BLUEZ_SERVICE};
use crate::bluetooth::device::BluetoothDevice;

/// One Bluetooth adapter on the system bus.
#[derive(Debug, Clone)]
pub struct BluetoothServiceProxy {
    /// The object path of the adapter, such as `/org/bluez/hci0`.
    pub path: OwnedObjectPath,
    /// The connection to the system bus.
    connection: Connection,
}

impl BluetoothServiceProxy {
    /// Connects to the system bus. Does not check that the adapter exists.
    pub async fn try_new(path: OwnedObjectPath) -> Result<Self> {
        let connection = Connection::system()
            .await
            .wrap_err("Failed to connect to the system bus")?;
        Ok(Self { path, connection })
    }

    /// Whether the adapter is powered on.
    pub async fn is_powered(&self) -> Result<bool> {
        self.properties()
            .await?
            .get(InterfaceName::from_static_str(BLUEZ_ADAPTER_IFACE)?, "Powered")
            .await
            .wrap_err("Failed to read Powered")?
            .downcast_ref::<bool>()
            .wrap_err("Powered is not a boolean")
    }

    /// The devices the adapter knows, connected or not.
    pub async fn devices(&self) -> Result<Vec<BluetoothDevice>> {
        let objects = ObjectManagerProxy::builder(&self.connection)
            .destination(BLUEZ_SERVICE)?
            .path("/")?
            .build()
            .await?
            .get_managed_objects()
            .await
            .wrap_err("Failed to list the devices")?;

        let prefix = format!("{}/dev_", self.path);
        let mut devices = vec![];
        for (path, interfaces) in objects {
            let Some(properties) = interfaces.get(BLUEZ_DEVICE_IFACE) else {
                continue;
            };
            if !path.as_str().starts_with(&prefix) {
                continue;
            }
            devices.push(BluetoothDevice {
                object_path: path.to_string(),
                common_name: properties.get("Name").map(|name| name.to_string()),
                connected: properties
                    .get("Connected")
                    .and_then(|value| value.downcast_ref::<bool>().ok())
                    .unwrap_or(false),
            });
        }
        Ok(devices)
    }

    /// Powers the adapter off.
    pub async fn turn_off(&self) -> Result<()> {
        self.properties()
            .await?
            .set(
                InterfaceName::from_static_str(BLUEZ_ADAPTER_IFACE)?,
                "Powered",
                Value::Bool(false),
            )
            .await
            .wrap_err("Failed to set Powered")
    }

    /// The properties of the adapter.
    async fn properties(&self) -> Result<PropertiesProxy<'_>> {
        PropertiesProxy::builder(&self.connection)
            .destination(BLUEZ_SERVICE)?
            .path(self.path.as_str())?
            .build()
            .await
            .wrap_err("Failed to reach the adapter")
    }
}
