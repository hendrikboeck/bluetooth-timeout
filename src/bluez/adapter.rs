//! One Bluetooth adapter: what it is, what it does, and how to switch it off.

// -- STL IMPORTS

use std::fmt;
use std::fmt::{Display, Formatter};

// -- CRATE IMPORTS

use color_eyre::eyre::{OptionExt, Result, WrapErr};

use zbus::Connection;
use zbus::fdo::{ManagedObjects, ObjectManagerProxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;

// -- PACKAGE IMPORTS

use crate::bluez::proxies::{ADAPTER, AdapterProxy, DEVICE, SERVICE};

/// What an adapter does at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// It is off. Right after boot or wake, devices may still be listed as connected.
    Off,
    /// It is on, and nothing is connected.
    Idle,
    /// It is on, and at least one device is connected.
    InUse,
}

/// What tells adapters apart in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    /// The object path, such as `/org/bluez/hci0`.
    pub path: OwnedObjectPath,
    /// The MAC address.
    pub address: String,
    /// The name, which the user can change.
    pub name: String,
    /// Whether the adapter is on.
    pub powered: bool,
    /// Whether other devices can find the adapter.
    pub discoverable: bool,
}

/// A Bluetooth adapter on the system bus, which may be gone: every call can fail.
#[derive(Debug, Clone)]
pub struct Adapter {
    /// The connection to the system bus.
    connection: Connection,
    /// The object path, such as `/org/bluez/hci0`.
    path: OwnedObjectPath,
}

impl Adapter {
    /// The adapter with this path. Does not check that it exists.
    pub const fn new(connection: Connection, path: OwnedObjectPath) -> Self {
        Self { connection, path }
    }

    /// All adapters that `BlueZ` knows now.
    pub async fn discover(connection: &Connection) -> Result<Vec<Self>> {
        let objects = objects(connection).await?;
        Ok(objects
            .into_iter()
            .filter(|(_, interfaces)| interfaces.contains_key(ADAPTER))
            .map(|(path, _)| Self::new(connection.clone(), path))
            .collect())
    }

    /// Reads what tells this adapter apart.
    pub async fn info(&self) -> Result<AdapterInfo> {
        let proxy = self.proxy().await?;
        Ok(AdapterInfo {
            path: self.path.clone(),
            address: proxy.address().await.wrap_err("Failed to read the address")?,
            name: proxy.alias().await.wrap_err("Failed to read the name")?,
            powered: proxy.powered().await.wrap_err("Failed to read Powered")?,
            discoverable: proxy.discoverable().await.wrap_err("Failed to read Discoverable")?,
        })
    }

    /// Reads what the adapter does. An error means that it could be in use.
    pub async fn activity(&self) -> Result<Activity> {
        let powered = self.proxy().await?.powered().await.wrap_err("Failed to read Powered")?;
        if !powered {
            return Ok(Activity::Off);
        }
        let in_use = has_connected_device(&objects(&self.connection).await?, &self.path)?;
        Ok(if in_use { Activity::InUse } else { Activity::Idle })
    }

    /// Switches the adapter off.
    pub async fn switch_off(&self) -> Result<()> {
        self.proxy()
            .await?
            .set_powered(false)
            .await
            .wrap_err("Failed to set Powered")
    }

    /// The interface of the adapter. Values are never cached, as decisions depend on them.
    async fn proxy(&self) -> Result<AdapterProxy<'_>> {
        AdapterProxy::builder(&self.connection)
            .path(&self.path)?
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .wrap_err("Failed to reach the adapter")
    }
}

impl Display for Adapter {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.path.as_str())
    }
}

/// Everything that `BlueZ` knows: adapters, devices and more.
async fn objects(connection: &Connection) -> Result<ManagedObjects> {
    ObjectManagerProxy::builder(connection)
        .destination(SERVICE)?
        .path("/")?
        .build()
        .await?
        .get_managed_objects()
        .await
        .wrap_err("Failed to list the objects of BlueZ")
}

/// Whether a device below the path of the adapter is connected. A device that does not tell is
/// an error rather than a guess.
fn has_connected_device(objects: &ManagedObjects, adapter: &OwnedObjectPath) -> Result<bool> {
    for (path, interfaces) in objects {
        let is_below = path
            .as_str()
            .strip_prefix(adapter.as_str())
            .is_some_and(|rest| rest.starts_with('/'));
        let Some(device) = interfaces.get(DEVICE).filter(|_| is_below) else {
            continue;
        };
        let connected = device
            .get("Connected")
            .ok_or_eyre("A device has no property Connected")?
            .downcast_ref::<bool>()
            .wrap_err("Connected is not a boolean")?;
        if connected {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "../../tests/bluez/adapter.rs"]
mod tests;
