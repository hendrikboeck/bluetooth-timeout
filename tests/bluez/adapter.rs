//! Tests of what an adapter does.

// -- STL IMPORTS

use std::collections::HashMap;

// -- CRATE IMPORTS

use zbus::names::OwnedInterfaceName;
use zbus::zvariant::OwnedValue;

// -- LOCAL IMPORTS

use super::*;

/// Objects that are devices with these paths and properties.
fn devices(devices: &[(&str, &str, bool)]) -> ManagedObjects {
    devices
        .iter()
        .map(|(path, property, value)| {
            let properties = HashMap::from([((*property).to_owned(), OwnedValue::from(*value))]);
            let interface = OwnedInterfaceName::try_from(DEVICE).unwrap();
            (path_of(path), HashMap::from([(interface, properties)]))
        })
        .collect()
}

/// An object path.
fn path_of(path: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(path).unwrap()
}

#[test]
fn a_connected_device_uses_its_adapter_only() {
    let objects = devices(&[
        ("/org/bluez/hci0/dev_1", "Connected", false),
        ("/org/bluez/hci1/dev_2", "Connected", true),
        ("/org/bluez/hci10/dev_3", "Connected", true),
    ]);
    assert!(!has_connected_device(&objects, &path_of("/org/bluez/hci0")).unwrap());
    assert!(has_connected_device(&objects, &path_of("/org/bluez/hci1")).unwrap());
    assert!(has_connected_device(&objects, &path_of("/org/bluez/hci10")).unwrap());
}

#[test]
fn a_longer_path_is_another_adapter() {
    let objects = devices(&[("/org/bluez/hci10/dev_3", "Connected", true)]);
    assert!(!has_connected_device(&objects, &path_of("/org/bluez/hci1")).unwrap());
}

#[test]
fn a_device_that_does_not_tell_is_an_error() {
    let objects = devices(&[("/org/bluez/hci0/dev_1", "Paired", true)]);
    assert!(has_connected_device(&objects, &path_of("/org/bluez/hci0")).is_err());
}
