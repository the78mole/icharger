//! Models and their ratings.
//!
//! @relation(API-004, SAF-003, scope=file)

use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    X6,
    X12,
    /// Another device ID. Such a charger can only be read.
    Unknown(u16),
}

/// What the manufacturer allows, in V, A and W.
#[derive(Debug, Clone, PartialEq)]
pub struct Ratings {
    /// Cells of a lithium battery.
    pub cells: u8,
    /// Charge and discharge current.
    pub current: RangeInclusive<f64>,
    pub charge_power: f64,
    /// Without feeding back into the input.
    pub discharge_power: f64,
    pub supply_voltage: RangeInclusive<f64>,
    pub supply_current: RangeInclusive<f64>,
}

impl Model {
    /// The device ID of the X6 is not known yet, see
    /// [`Charger::assume_model`](crate::Charger::assume_model).
    pub fn from_device_id(id: u16) -> Model {
        match id {
            164 => Model::X12,
            _ => Model::Unknown(id),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::X6 => "iCharger X6",
            Model::X12 => "iCharger X12",
            Model::Unknown(_) => "unknown iCharger",
        }
    }

    pub fn ratings(self) -> Option<Ratings> {
        match self {
            Model::X6 => Some(Ratings {
                cells: 6,
                current: 0.05..=30.0,
                charge_power: 800.0,
                discharge_power: 30.0,
                supply_voltage: 2.0..=26.5,
                supply_current: 1.0..=30.0,
            }),
            Model::X12 => Some(Ratings {
                cells: 12,
                current: 0.05..=30.0,
                charge_power: 1100.0,
                discharge_power: 50.0,
                supply_voltage: 2.0..=50.0,
                supply_current: 1.0..=25.0,
            }),
            Model::Unknown(_) => None,
        }
    }
}
