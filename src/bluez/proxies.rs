//! The interfaces of `BlueZ`, as far as they are used. The types of the calls are checked here.

/// The name of `BlueZ` on the system bus.
pub const SERVICE: &str = "org.bluez";

/// The interface of adapters.
pub const ADAPTER: &str = "org.bluez.Adapter1";

/// The interface of devices.
pub const DEVICE: &str = "org.bluez.Device1";

/// A Bluetooth adapter.
#[zbus::proxy(
    interface = "org.bluez.Adapter1",
    default_service = "org.bluez",
    gen_blocking = false
)]
pub trait Adapter {
    /// The MAC address.
    #[zbus(property)]
    fn address(&self) -> zbus::Result<String>;

    /// The name, which the user can change.
    #[zbus(property)]
    fn alias(&self) -> zbus::Result<String>;

    /// Whether other devices can find the adapter.
    #[zbus(property)]
    fn discoverable(&self) -> zbus::Result<bool>;

    /// Whether the adapter is on.
    #[zbus(property)]
    fn powered(&self) -> zbus::Result<bool>;

    /// Switches the adapter on or off.
    #[zbus(property)]
    fn set_powered(&self, powered: bool) -> zbus::Result<()>;
}
