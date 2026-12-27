//! Real chargers on USB.
//!
//! @relation(SAF-006, scope=file)

use std::ffi::CString;
use std::fs::{File, TryLockError};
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
///
/// Every program that has opened the charger gets all its answers, and all
/// share the selected program. So only one connection may be open at a time.
/// Only programs that use this library respect that.
pub struct HidTransport {
    device: HidDevice,
    /// Closing the file ends the lock, also after a crash.
    _lock: Option<File>,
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
        HidTransport::open_locked(&find(None)?)
    }

    /// Opens a charger from [`list_devices`]. Refuses other devices.
    pub fn open_path(path: &str) -> Result<HidTransport> {
        HidTransport::open_locked(&find(Some(path))?)
    }

    fn open_locked(path: &str) -> Result<HidTransport> {
        let lock = lock(path)?;
        HidTransport::connect(path, Some(lock))
    }

    /// Opens a charger that may be in use. Only good for stopping it.
    pub(crate) fn open_shared(path: Option<&str>) -> Result<HidTransport> {
        HidTransport::connect(&find(path)?, None)
    }

    fn connect(path: &str, lock: Option<File>) -> Result<HidTransport> {
        let api = HidApi::new().map_err(usb)?;
        let path = CString::new(path).map_err(|_| Error::NotFound)?;
        Ok(HidTransport {
            device: api.open_path(&path).map_err(usb)?,
            _lock: lock,
        })
    }
}

/// The path if it belongs to a charger, or that of the only charger.
fn find(path: Option<&str>) -> Result<String> {
    let mut paths = list_devices()?;
    if let Some(path) = path {
        paths.retain(|known| known == path);
    }
    match paths.len() {
        0 => Err(Error::NotFound),
        1 => Ok(paths.remove(0)),
        _ => Err(Error::SeveralFound(paths)),
    }
}

fn lock(path: &str) -> Result<File> {
    let file = lock_file(path).map_err(|error| Error::Usb(format!("{path}: {error}")))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::InUse(path.into())),
        Err(TryLockError::Error(error)) => Err(Error::Usb(format!("{path}: {error}"))),
    }
}

/// On Linux, the device is a file that can be locked itself.
#[cfg(target_os = "linux")]
fn lock_file(path: &str) -> std::io::Result<File> {
    File::open(path)
}

/// Elsewhere, a file in the folder for temporary files stands for the device.
#[cfg(not(target_os = "linux"))]
fn lock_file(path: &str) -> std::io::Result<File> {
    let name: String = path
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(std::env::temp_dir().join(format!("icharger{name}.lock")))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_charger_cannot_be_opened_again() {
        let path = std::env::temp_dir().join(format!("icharger-test-{}", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let name = path.to_str().unwrap();
        let first = lock(name).unwrap();
        assert!(matches!(lock(name), Err(Error::InUse(_))));
        drop(first);
        lock(name).unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}
