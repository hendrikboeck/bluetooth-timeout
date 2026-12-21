//! Tests of the state of an adapter.

// -- LOCAL IMPORTS

use super::*;

#[test]
fn an_adapter_that_is_off_ignores_its_devices() {
    assert_eq!(
        BluetoothServiceState::from_adapter(false, 0),
        BluetoothServiceState::Off
    );
    assert_eq!(
        BluetoothServiceState::from_adapter(false, 2),
        BluetoothServiceState::Off
    );
}

#[test]
fn an_adapter_that_is_on_is_idle_without_connected_devices() {
    assert_eq!(
        BluetoothServiceState::from_adapter(true, 0),
        BluetoothServiceState::Idle
    );
    assert_eq!(
        BluetoothServiceState::from_adapter(true, 1),
        BluetoothServiceState::Running
    );
}
