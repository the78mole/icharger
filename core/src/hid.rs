//! Real chargers on USB.

use std::ffi::CString;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};

use crate::error::{Error, Result};
use crate::transport::{Packet, Transport, PACKET_SIZE};

const VENDOR: u16 = 0x0483;
const PRODUCT: u16 = 0x5751;
/// Vendor and product belong to the maker of the chip, so other instruments
/// may use them too. The name tells them apart.
const NAME: &str = "Junsi";

/// Access to one charger. On Linux, the user needs the right to use the
/// device, see the udev rule in the README.
pub struct HidTransport {
    device: HidDevice,
}

/// Paths of all chargers on USB.
pub fn list_devices() -> Result<Vec<String>> {
    let api = HidApi::new().map_err(usb)?;
    let mut paths: Vec<String> = api
        .device_list()
        .filter(|device| device.vendor_id() == VENDOR && device.product_id() == PRODUCT)
        .filter(|device| {
            [device.manufacturer_string(), device.product_string()]
                .iter()
                .flatten()
                .any(|text| text.contains(NAME))
        })
        .map(|device| device.path().to_string_lossy().into_owned())
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

impl HidTransport {
    /// Opens the only charger. Fails if there is none or more than one.
    pub fn open() -> Result<HidTransport> {
        let mut paths = list_devices()?;
        match paths.len() {
            0 => Err(Error::NotFound),
            1 => HidTransport::open_path(&paths.remove(0)),
            _ => Err(Error::SeveralFound(paths)),
        }
    }

    /// Opens a charger from [`list_devices`]. Refuses other devices.
    pub fn open_path(path: &str) -> Result<HidTransport> {
        if !list_devices()?.iter().any(|known| known == path) {
            return Err(Error::NotFound);
        }
        let api = HidApi::new().map_err(usb)?;
        let path = CString::new(path).map_err(|_| Error::NotFound)?;
        Ok(HidTransport {
            device: api.open_path(&path).map_err(usb)?,
        })
    }
}

impl Transport for HidTransport {
    fn send(&mut self, packet: &Packet) -> Result<()> {
        // The charger uses no report IDs, which hidapi expects as a leading 0.
        let mut report = [0; PACKET_SIZE + 1];
        report[1..].copy_from_slice(packet);
        let written = self.device.write(&report).map_err(usb)?;
        // Windows counts the report ID, others may not.
        if written < PACKET_SIZE {
            return Err(Error::Usb(format!("only {written} bytes were sent")));
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        let mut packet = [0; PACKET_SIZE];
        let timeout = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let length = self.device.read_timeout(&mut packet, timeout).map_err(usb)?;
        Ok((length > 0).then_some(packet))
    }
}

fn usb(error: hidapi::HidError) -> Error {
    Error::Usb(error.to_string())
}
