//! Errors of the library and error codes of the charger.

use std::fmt;

use crate::charger::Access;
use crate::program::Chemistry;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no iCharger found on USB")]
    NotFound,
    #[error("several iChargers found, choose one by its path: {}", .0.join(", "))]
    SeveralFound(Vec<String>),
    #[error("USB: {0}")]
    Usb(String),
    /// The path of a charger that another program or connection uses.
    #[error("the charger is already in use: {0}")]
    InUse(String),
    /// Nobody knows whether the charger carried out the request.
    #[error("the charger did not answer in time")]
    Timeout,
    #[error("unexpected answer from the charger: {0}")]
    Protocol(String),
    #[error("the charger refused the request (Modbus exception {code})")]
    Refused { code: u8 },
    #[error("this needs {needed} access, the charger was opened with {granted} access")]
    AccessDenied { needed: Access, granted: Access },
    #[error("unknown model with the device ID {0}: only reading is possible")]
    UnknownModel(u16),
    #[error("a program is running")]
    Running,
    #[error("the charger still runs after the order to stop")]
    StillRunning,
    #[error("slot {0} contains no program")]
    EmptySlot(u8),
    #[error("the program in slot {slot} is for {found}, not for {expected}")]
    WrongProgram {
        slot: u8,
        expected: Chemistry,
        found: Chemistry,
    },
    #[error("{0}")]
    Invalid(String),
}

/// Error a program ended with. The number is the one in the manual: "03XX" is
/// number 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunError {
    /// Value as the charger reports it.
    pub code: u16,
}

impl RunError {
    pub fn number(self) -> u8 {
        (self.code >> 8) as u8
    }

    /// Lower part. Its meaning is not documented.
    pub fn detail(self) -> u8 {
        (self.code & 0xFF) as u8
    }

    pub fn text(self) -> &'static str {
        match self.number() {
            2 => "input voltage too high",
            3 => "input voltage too low",
            4 => "output voltage too high",
            5 => "battery voltage too low",
            6 => "battery voltage too high",
            7 => "output current too high",
            8 => "output current too high (discharging)",
            9 => "input current too high",
            10 => "input current too high (regenerating)",
            11 => "internal temperature too high",
            12 => "internal temperature too low",
            13 => "battery connection check failed",
            14 => "the outputs share the negative connection",
            15 => "battery polarity reversed",
            16 => "internal control error",
            17 => "safety time limit exceeded",
            18 => "safety capacity limit exceeded",
            19 => "battery temperature outside the safe range",
            20 => "output connection interrupted",
            21 => "balance port wrongly connected",
            22 => "cell voltage too low",
            23 => "cell voltage too high",
            24 => "sum of the cell voltages below the output voltage",
            25 => "sum of the cell voltages above the output voltage",
            26 => "number of cells does not match the program",
            27 => "number of cells in the program seems too low",
            28 => "number of cells in the program seems too high",
            29 => "balance port connected although not needed",
            30 => "balance port not connected",
            31 => "number of cells could not be detected",
            32 => "measurement watchdog",
            33 => "outputs unbalanced in synchronous mode",
            34 => "regeneration needs a resistor or bulb",
            35 => "the other channel is in use",
            _ => "unknown error",
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:02}{:02X})", self.text(), self.number(), self.detail())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_of_the_x12_with_a_weak_supply() {
        let error = RunError { code: 0x0303 };
        assert_eq!(error.to_string(), "input voltage too low (0303)");
    }

    #[test]
    fn numbers_above_nine_are_decimal_in_the_manual() {
        assert_eq!(RunError { code: 0x0B00 }.text(), "internal temperature too high");
    }
}
