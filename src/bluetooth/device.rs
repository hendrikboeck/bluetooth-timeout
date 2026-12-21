//! Bluetooth devices as `BlueZ` describes them.

/// A Bluetooth device that an adapter knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    /// The D-Bus object path of the Bluetooth device.
    pub object_path: String,
    /// The name of the Bluetooth device.
    pub common_name: Option<String>,
    /// Whether the device is currently connected.
    pub connected: bool,
}
