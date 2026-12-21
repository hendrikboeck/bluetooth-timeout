//! Reads the configuration from Lua: a script that returns a table.
//!
//! Each type of the script is converted by its own `FromLua` or `IntoLua`.

// -- STL IMPORTS

use std::time::Duration;

// -- CRATE IMPORTS

use color_eyre::eyre::{Result, WrapErr};

use mlua::{ExternalError, FromLua, Function, IntoLua, Lua, Table, Value};

use zbus::zvariant::OwnedObjectPath;

// -- PACKAGE IMPORTS

use crate::bluez::adapter::AdapterInfo;
use crate::config::{Config, Notifications, Policy, WarningTimes};

/// Evaluates a config script, in which `find_adapters` offers `adapters`.
pub fn evaluate(source: &str, adapters: Vec<AdapterInfo>) -> Result<Config> {
    let lua = Lua::new();
    lua.globals().set("find_adapters", find_adapters(&lua, adapters)?)?;
    let table: Table = lua
        .load(source)
        .set_name("@config.lua")
        .eval()
        .wrap_err("The script failed")?;

    let Time(timeout) = table.get("timeout").wrap_err("Invalid `timeout`")?;
    let notifications: Option<Notifications> = table.get("notifications").wrap_err("Invalid `notifications`")?;
    Ok(Config {
        adapters: read_adapters(&table).wrap_err("Invalid `adapters`")?,
        policy: Policy {
            timeout,
            notifications: notifications.unwrap_or_default(),
        },
    })
}

/// Reads the field `adapters`.
fn read_adapters(table: &Table) -> mlua::Result<Vec<OwnedObjectPath>> {
    let Some(adapters) = table.get::<Option<Table>>("adapters")? else {
        tracing::warn!("No `adapters` in the configuration, using the default adapter.");
        return Ok(Config::default().adapters);
    };
    adapters
        .pairs::<Value, AdapterReference>()
        .map(|pair| pair.map(|(_, AdapterReference(path))| path))
        .collect()
}

/// Creates the Lua function `find_adapters(filter)`, which chooses from `adapters`.
fn find_adapters(lua: &Lua, adapters: Vec<AdapterInfo>) -> mlua::Result<Function> {
    lua.create_function(move |lua, filter: Option<AdapterFilter>| {
        let filter = filter.unwrap_or_default();
        let found = lua.create_table()?;
        for adapter in &adapters {
            if filter.matches(lua, adapter)? {
                found.push(adapter)?;
            }
        }
        Ok(found)
    })
}

/// A duration such as `1m30s`.
struct Time(Duration);

impl FromLua for Time {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let text = String::from_lua(value, lua)?;
        humantime::parse_duration(&text)
            .map(Self)
            .map_err(|error| format!("`{text}` is not a duration: {error}").into_lua_err())
    }
}

/// A table with the `path` of an adapter, such as one from `find_adapters`.
struct AdapterReference(OwnedObjectPath);

impl FromLua for AdapterReference {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let path: String = Table::from_lua(value, lua)?.get("path")?;
        OwnedObjectPath::try_from(path.as_str())
            .map(Self)
            .map_err(|error| format!("`{path}` is not the path of an adapter: {error}").into_lua_err())
    }
}

impl FromLua for Notifications {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let table = Table::from_lua(value, lua)?;
        let enabled: Option<bool> = table.get("enabled")?;
        let at: Option<Vec<Time>> = table.get("at")?;
        if enabled == Some(false) {
            return Ok(Self::Disabled);
        }
        let times: Vec<Duration> = at.unwrap_or_default().into_iter().map(|Time(time)| time).collect();
        Ok(Self::Enabled {
            warn_at: WarningTimes::from(times),
        })
    }
}

impl IntoLua for &AdapterInfo {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let AdapterInfo {
            path,
            address,
            name,
            powered,
            discoverable,
        } = self;
        let table = lua.create_table()?;
        table.set("path", path.as_str())?;
        table.set("address", address.as_str())?;
        table.set("name", name.as_str())?;
        table.set("powered", *powered)?;
        table.set("discoverable", *discoverable)?;
        Ok(Value::Table(table))
    }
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

impl FromLua for AdapterFilter {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let table = Table::from_lua(value, lua)?;
        Ok(Self {
            name: table.get("name")?,
            name_pattern: table.get("name_pattern")?,
            address: table.get("address")?,
            address_prefix: table.get("address_prefix")?,
            powered: table.get("powered")?,
            discoverable: table.get("discoverable")?,
        })
    }
}

impl AdapterFilter {
    /// Whether all fields that are set match the adapter.
    fn matches(&self, lua: &Lua, adapter: &AdapterInfo) -> mlua::Result<bool> {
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
            Some(pattern) if is_match => is_found(lua, &adapter.name, pattern),
            _ => Ok(is_match),
        }
    }
}

/// Whether `string.find` of Lua finds the pattern in the text.
fn is_found(lua: &Lua, text: &str, pattern: &str) -> mlua::Result<bool> {
    let find: Function = lua.globals().get::<Table>("string")?.get("find")?;
    let start: Option<usize> = find.call((text, pattern))?;
    Ok(start.is_some())
}

#[cfg(test)]
#[path = "../../tests/config/lua.rs"]
mod tests;
