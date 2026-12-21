//! Reads the configuration, which is a Lua script that returns a table.

// -- STL IMPORTS

use std::collections::HashMap;
use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr, bail};

use mlua::{Function, Lua, Table, Value};

use zbus::Connection;
use zbus::fdo::ObjectManagerProxy;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Str};

// -- PACKAGE IMPORTS

use crate::bluetooth::constants::{BLUEZ_ADAPTER_IFACE, BLUEZ_SERVICE};
use crate::configuration;
use crate::configuration::{Conf, NotificationConf};

/// Represents a Bluetooth adapter discovered via D-Bus.
#[derive(Debug, Clone)]
pub struct LuaAdapter {
    /// D-Bus object path of the adapter (e.g., `/org/bluez/hci0`).
    pub path: OwnedObjectPath,
    /// Hardware (MAC) address of the adapter.
    pub address: String,
    /// Human-readable name (alias) of the adapter.
    pub name: String,
    /// Whether the adapter is currently powered on.
    pub powered: bool,
    /// Whether the adapter is currently discoverable.
    pub discoverable: bool,
}

/// Discovers all Bluetooth adapters via D-Bus. It is an error if there are none.
pub async fn discover_adapters() -> Result<Vec<LuaAdapter>> {
    let connection = Connection::system()
        .await
        .wrap_err("Failed to connect to the system bus")?;
    let objects = ObjectManagerProxy::builder(&connection)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?
        .get_managed_objects()
        .await
        .wrap_err("Failed to list the Bluetooth adapters")?;

    let mut adapters = vec![];
    for (path, interfaces) in objects {
        if let Some(properties) = interfaces.get(BLUEZ_ADAPTER_IFACE) {
            adapters.push(LuaAdapter {
                path,
                address: text(properties, "Address"),
                name: text(properties, "Alias"),
                powered: flag(properties, "Powered"),
                discoverable: flag(properties, "Discoverable"),
            });
        }
    }
    if adapters.is_empty() {
        bail!("There are no Bluetooth adapters");
    }
    Ok(adapters)
}

/// A property that is a text, or an empty one if it is missing.
fn text(properties: &HashMap<String, OwnedValue>, name: &str) -> String {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<Str>().ok())
        .map(|value| value.to_string())
        .unwrap_or_default()
}

/// A property that is a boolean, or `false` if it is missing.
fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// What `find_adapters` looks for. A field that is not set matches every adapter.
#[derive(Debug, Default)]
struct AdapterFilter {
    /// The exact name.
    name: Option<String>,
    /// A Lua pattern that is somewhere in the name.
    name_pattern: Option<String>,
    /// The exact MAC address.
    address: Option<String>,
    /// The start of the MAC address.
    address_prefix: Option<String>,
    /// Whether the adapter is on.
    powered: Option<bool>,
    /// Whether the adapter is discoverable.
    discoverable: Option<bool>,
}

impl AdapterFilter {
    /// Reads the argument of `find_adapters`. A field of the wrong type is an error.
    fn from_table(table: &Table) -> mlua::Result<Self> {
        Ok(Self {
            name: table.get("name")?,
            name_pattern: table.get("name_pattern")?,
            address: table.get("address")?,
            address_prefix: table.get("address_prefix")?,
            powered: table.get("powered")?,
            discoverable: table.get("discoverable")?,
        })
    }

    /// Whether all fields that are set match the adapter.
    fn matches(&self, lua: &Lua, adapter: &LuaAdapter) -> mlua::Result<bool> {
        let is_match = self.name.as_ref().is_none_or(|name| *name == adapter.name)
            && self.address.as_ref().is_none_or(|address| *address == adapter.address)
            && self
                .address_prefix
                .as_ref()
                .is_none_or(|prefix| adapter.address.starts_with(prefix))
            && self.powered.is_none_or(|powered| powered == adapter.powered)
            && self
                .discoverable
                .is_none_or(|discoverable| discoverable == adapter.discoverable);
        match &self.name_pattern {
            Some(pattern) if is_match => lua_match(lua, &adapter.name, pattern),
            _ => Ok(is_match),
        }
    }
}

/// Calls Lua's `string.find` to test whether `text` matches `pattern`.
fn lua_match(lua: &Lua, text: &str, pattern: &str) -> mlua::Result<bool> {
    let string_find: Function = lua.globals().get::<Table>("string")?.get("find")?;
    let result: Value = string_find.call((text, pattern))?;
    Ok(!result.is_nil())
}

/// Converts an adapter into the table that scripts see.
fn adapter_to_lua_table(lua: &Lua, adapter: &LuaAdapter) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.set("path", adapter.path.as_str())?;
    table.set("address", adapter.address.as_str())?;
    table.set("name", adapter.name.as_str())?;
    table.set("powered", adapter.powered)?;
    table.set("discoverable", adapter.discoverable)?;
    Ok(table)
}

/// Creates the Lua function `find_adapters(filter)`, which chooses from `adapters`.
fn create_find_adapters(lua: &Lua, adapters: Vec<LuaAdapter>) -> mlua::Result<Function> {
    lua.create_function(move |lua, filter: Option<Table>| {
        let filter = filter
            .as_ref()
            .map(AdapterFilter::from_table)
            .transpose()?
            .unwrap_or_default();
        let found = lua.create_table()?;
        for adapter in &adapters {
            if filter.matches(lua, adapter)? {
                found.push(adapter_to_lua_table(lua, adapter)?)?;
            }
        }
        Ok(found)
    })
}

/// Evaluates a config script, in which `find_adapters` offers `adapters`.
pub fn load_config(source: &str, adapters: Vec<LuaAdapter>) -> Result<Conf> {
    let lua = Lua::new();
    let find_adapters = create_find_adapters(&lua, adapters)?;
    lua.globals().set("find_adapters", find_adapters)?;
    let table: Table = lua
        .load(source)
        .set_name("@config.lua")
        .eval()
        .wrap_err("The script failed")?;

    let timeout: String = table.get("timeout").wrap_err("Invalid `timeout`")?;
    let notifications: Option<Table> = table.get("notifications").wrap_err("Invalid `notifications`")?;
    Ok(Conf {
        timeout: humantime::parse_duration(&timeout).wrap_err("Invalid `timeout`")?,
        notifications: notifications
            .as_ref()
            .map(read_notifications)
            .transpose()?
            .unwrap_or_default(),
        adapter_paths: read_adapter_paths(&table)?,
    })
}

/// Reads the field `adapters`: the `path` of each entry.
fn read_adapter_paths(table: &Table) -> Result<Vec<OwnedObjectPath>> {
    let adapters: Option<Table> = table.get("adapters").wrap_err("Invalid `adapters`")?;
    let Some(adapters) = adapters else {
        tracing::warn!("No `adapters` in the configuration, using the default adapter.");
        return Ok(vec![configuration::default_adapter_path()]);
    };
    let mut paths = vec![];
    for pair in adapters.pairs::<Value, Table>() {
        let (_, adapter) = pair.wrap_err("Invalid `adapters`")?;
        let path: String = adapter.get("path").wrap_err("An adapter has no `path`")?;
        let path =
            OwnedObjectPath::try_from(path.as_str()).wrap_err_with(|| format!("Invalid path of an adapter: {path}"))?;
        paths.push(path);
    }
    Ok(paths)
}

/// Reads the table `notifications`.
fn read_notifications(table: &Table) -> Result<NotificationConf> {
    let enabled: Option<bool> = table.get("enabled").wrap_err("Invalid `notifications.enabled`")?;
    let at: Option<Vec<String>> = table.get("at").wrap_err("Invalid `notifications.at`")?;
    let at = at
        .unwrap_or_default()
        .iter()
        .map(|time| {
            humantime::parse_duration(time).wrap_err_with(|| format!("Invalid duration in `notifications.at`: {time}"))
        })
        .collect::<Result<Vec<Duration>>>()?;
    Ok(NotificationConf {
        enabled: enabled.unwrap_or(true),
        at,
    })
}

#[cfg(test)]
#[path = "../tests/lua_config.rs"]
mod tests;
