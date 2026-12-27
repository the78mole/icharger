//! How packets reach the charger.

use std::time::Duration;

use crate::error::Result;

pub const PACKET_SIZE: usize = 64;

/// One HID report without a report ID.
pub type Packet = [u8; PACKET_SIZE];

pub trait Transport: Send {
    fn send(&mut self, packet: &Packet) -> Result<()>;

    /// Next packet from the charger, `None` if none arrives in time.
    fn receive(&mut self, timeout: Duration) -> Result<Option<Packet>>;
}
