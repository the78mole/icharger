//! Addresses and fields of the registers.
//!
//! Sources: "iCharger MODBUS Protocol (V2.1)" by Junsi for the 4010 DUO, and
//! a readout of an X12 with the firmware 2.0.9, which has the same layout plus
//! further fields at the end of a program. See docs/protocol.md.

/// Device, input registers.
pub mod device {
    pub const BASE: u16 = 0x0000;
    pub const COUNT: u16 = 12;
    pub const ID: usize = 0;
    /// Six registers with text.
    pub const SERIAL: std::ops::Range<usize> = 1..7;
    pub const SOFTWARE: usize = 7;
    pub const HARDWARE: usize = 8;
    pub const PROGRAM_LENGTH: usize = 10;
    pub const STATUS: usize = 11;

    pub const RUNNING: u16 = 1 << 0;
    pub const ERROR: u16 = 1 << 1;
    pub const DIALOG: u16 = 1 << 4;
}

/// Output, input registers.
pub mod output {
    pub const BASE: u16 = 0x0100;
    pub const COUNT: u16 = 58;
    pub const TIMESTAMP: usize = 0;
    pub const CURRENT: usize = 4;
    pub const INPUT_VOLTAGE: usize = 5;
    pub const OUTPUT_VOLTAGE: usize = 6;
    pub const CAPACITY: usize = 7;
    pub const INTERNAL_TEMPERATURE: usize = 9;
    pub const EXTERNAL_TEMPERATURE: usize = 10;
    pub const CELL_VOLTAGES: usize = 11;
    pub const CELL_RESISTANCES: usize = 35;
    pub const CONTROL_STATUS: usize = 54;
    pub const RUN_STATUS: usize = 55;
    pub const RUN_ERROR: usize = 56;
}

/// Orders, holding registers.
pub mod control {
    pub const OPERATION: u16 = 0x8000;
    pub const SLOT: u16 = 0x8001;
    pub const CHANNEL: u16 = 0x8002;
    pub const LOCK: u16 = 0x8003;

    pub const UNLOCK: u16 = 0x55AA;
    /// Every other value locks.
    pub const LOCKED: u16 = 0;

    pub const STOP: u16 = 0;
    pub const RUN: u16 = 1;
    pub const SAVE_PROGRAM: u16 = 5;
}

/// System settings, holding registers. Never write them: an X6 is reported to
/// have ended in a restart loop after that.
pub mod system {
    pub const BASE: u16 = 0x8400;
    pub const COUNT: u16 = 26;
    pub const TEMPERATURE_UNIT: usize = 0;
    pub const FAHRENHEIT: u16 = 1;
    pub const INPUT_LOW_VOLTAGE: usize = 23;
    pub const INPUT_CURRENT: usize = 24;
    pub const INPUT_POWER: usize = 25;
}

/// List of the programs, holding registers.
pub mod index {
    pub const BASE: u16 = 0x8800;
    pub const COUNT: u16 = 17;
    pub const SLOTS: usize = 32;
    pub const EMPTY: u8 = 0xFF;
    pub const HIDDEN: u8 = 0xFE;
}

/// The selected program, holding registers. The fields are offsets in bytes:
/// the charger packs them without gaps, least significant byte first.
pub mod program {
    pub const BASE: u16 = 0x8C00;
    pub const COUNT: u16 = 96;

    pub const USE: usize = 0;
    pub const EMPTY: u16 = 0xFFFF;
    pub const NAME: std::ops::Range<usize> = 2..40;
    pub const CAPACITY: usize = 40;
    pub const OPERATIONS: usize = 53;
    pub const TYPE: usize = 61;
    pub const LITHIUM_CELLS: usize = 62;
    pub const NICKEL_CELLS: usize = 63;
    pub const LEAD_CELLS: usize = 64;
    pub const CHARGE_CURRENT: usize = 98;
    pub const DISCHARGE_CURRENT: usize = 100;
    pub const NIZN_CELLS: usize = 165;
    pub const SUPPLY_VOLTAGE: usize = 185;
    pub const SUPPLY_CURRENT: usize = 187;
    pub const SUPPLY_OPTIONS: usize = 189;

    pub const OPTION_LOCK: u8 = 1 << 0;
    pub const OPTION_AUTO_START: u8 = 1 << 1;
    pub const OPTION_LIVE_UPDATE: u8 = 1 << 2;
}

/// Bytes of registers in the order of the charger: least significant first.
pub fn to_bytes(registers: &[u16]) -> Vec<u8> {
    registers.iter().flat_map(|register| register.to_le_bytes()).collect()
}

pub fn from_bytes(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect()
}

/// Text ends at the first 0.
pub fn to_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}
