//! Tests of the configuration in Lua.

// -- LOCAL IMPORTS

use super::*;

/// Two adapters that differ in everything.
fn adapters() -> Vec<AdapterInfo> {
    vec![
        AdapterInfo {
            path: OwnedObjectPath::try_from("/org/bluez/hci0").unwrap(),
            address: "00:1A:7D:DA:71:13".to_owned(),
            name: "Laptop".to_owned(),
            powered: true,
            discoverable: false,
        },
        AdapterInfo {
            path: OwnedObjectPath::try_from("/org/bluez/hci1").unwrap(),
            address: "5C:F3:70:00:00:01".to_owned(),
            name: "USB Dongle 2".to_owned(),
            powered: false,
            discoverable: true,
        },
    ]
}

/// The paths that a config with these `adapters` manages.
fn paths(expression: &str) -> Vec<String> {
    let source = format!("return {{ timeout = '5m', adapters = {expression} }}");
    let config = evaluate(&source, adapters()).unwrap();
    config.adapters.iter().map(ToString::to_string).collect()
}

/// The error of a config, with its causes.
fn error(source: &str) -> String {
    format!("{:#}", evaluate(source, adapters()).unwrap_err())
}

#[test]
fn the_example_is_valid() {
    let config = evaluate(include_str!("../../contrib/config/config.example.lua"), adapters()).unwrap();
    assert_eq!(config.policy.timeout, Duration::from_mins(5));
    assert_eq!(config.policy.notifications, Notifications::default());
    assert_eq!(config.adapters.len(), 2);
}

#[test]
fn filters_choose_adapters() {
    assert_eq!(paths("find_adapters()"), ["/org/bluez/hci0", "/org/bluez/hci1"]);
    assert_eq!(paths("find_adapters {}").len(), 2);
    assert_eq!(paths("find_adapters { name = 'Laptop' }"), ["/org/bluez/hci0"]);
    assert_eq!(
        paths("find_adapters { name_pattern = 'Dongle %d' }"),
        ["/org/bluez/hci1"]
    );
    assert_eq!(
        paths("find_adapters { address = '5C:F3:70:00:00:01' }"),
        ["/org/bluez/hci1"]
    );
    assert_eq!(paths("find_adapters { address_prefix = '00:1A' }"), ["/org/bluez/hci0"]);
    assert_eq!(paths("find_adapters { powered = false }"), ["/org/bluez/hci1"]);
    assert_eq!(paths("find_adapters { discoverable = false }"), ["/org/bluez/hci0"]);
}

#[test]
fn all_fields_of_a_filter_must_match() {
    let none: [&str; 0] = [];
    assert_eq!(paths("find_adapters { powered = true, name_pattern = 'Dongle' }"), none);
}

#[test]
fn adapters_can_be_named_by_path() {
    assert_eq!(paths("{ { path = '/org/bluez/hci7' } }"), ["/org/bluez/hci7"]);
}

#[test]
fn what_is_missing_has_a_default() {
    let config = evaluate("return { timeout = '1m 30s' }", adapters()).unwrap();
    assert_eq!(config.policy.timeout, Duration::from_secs(90));
    assert_eq!(config.policy.notifications, Notifications::default());
    assert_eq!(config.adapters, Config::default().adapters);
}

#[test]
fn mistakes_are_errors() {
    assert!(error("return {").contains("The script failed"));
    assert!(error("\nreturn oops()").contains("config.lua:2:"));
    assert!(error("return {}").contains("Invalid `timeout`"));
    assert!(error("return { timeout = 'soon' }").contains("Invalid `timeout`"));
    assert!(error("return { timeout = '5m', adapters = { {} } }").contains("Invalid `adapters`"));
    assert!(error("return { timeout = '5m', adapters = { { path = 'hci0' } } }").contains("hci0"));
    assert!(error("return { timeout = '5m', notifications = { at = { 'soon' } } }").contains("soon"));
    assert!(error("return { timeout = '5m', adapters = find_adapters { name = {} } }").contains("The script failed"));
}

#[test]
fn notifications_can_be_disabled() {
    let config = evaluate(
        "return { timeout = '5m', notifications = { enabled = false, at = { '1m' } } }",
        adapters(),
    );
    assert_eq!(config.unwrap().policy.notifications, Notifications::Disabled);
}
