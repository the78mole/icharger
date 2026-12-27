//! Programs stored in the charger.
//!
//! @relation(CHG-003, SAF-003, scope=file)

use std::fmt;
use std::ops::RangeInclusive;

use crate::charger::Operation;
use crate::error::{Error, Result};
use crate::frame::MAX_WRITE;
use crate::model::Ratings;
use crate::registers::{from_bytes, program as at, to_bytes, to_text};

/// Voltages of programs are in mV, currents in 10 mA.
const MILLI: f64 = 1000.0;
const CENTI: f64 = 100.0;

/// What a program is made for. The numbers were read from the programs that
/// an X12 brings along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chemistry {
    LiPo,
    LiIon,
    LiFe,
    LiHv,
    Lto,
    NiMh,
    NiCd,
    NiZn,
    Lead,
    /// No battery: the charger works as a power supply.
    PowerSupply,
    /// A lithium battery with voltages the user has chosen.
    User,
    Unknown(u8),
}

const CHEMISTRIES: [(Chemistry, &str); 11] = [
    (Chemistry::LiPo, "LiPo"),
    (Chemistry::LiIon, "LiIon"),
    (Chemistry::LiFe, "LiFe"),
    (Chemistry::LiHv, "LiHV"),
    (Chemistry::Lto, "LTO"),
    (Chemistry::NiMh, "NiMH"),
    (Chemistry::NiCd, "NiCd"),
    (Chemistry::NiZn, "NiZn"),
    (Chemistry::Lead, "Pb"),
    (Chemistry::PowerSupply, "Power"),
    (Chemistry::User, "User"),
];

impl Chemistry {
    pub(crate) fn from_code(code: u8) -> Chemistry {
        CHEMISTRIES
            .get(usize::from(code))
            .map_or(Chemistry::Unknown(code), |(chemistry, _)| *chemistry)
    }

    /// Such as "LiPo", ignoring case.
    pub fn from_name(name: &str) -> Option<Chemistry> {
        CHEMISTRIES
            .iter()
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(chemistry, _)| *chemistry)
    }

    pub fn name(self) -> &'static str {
        CHEMISTRIES
            .iter()
            .find(|(chemistry, _)| *chemistry == self)
            .map_or("unknown", |(_, name)| name)
    }

    fn cells_field(self) -> Option<usize> {
        match self {
            Chemistry::NiMh | Chemistry::NiCd => Some(at::NICKEL_CELLS),
            Chemistry::Lead => Some(at::LEAD_CELLS),
            Chemistry::NiZn => Some(at::NIZN_CELLS),
            Chemistry::PowerSupply | Chemistry::Unknown(_) => None,
            _ => Some(at::LITHIUM_CELLS),
        }
    }

    /// What the display offers for this chemistry. The stored programs do not
    /// tell: those of the X12 have all bits set.
    fn operations(self) -> &'static [Operation] {
        use Operation::*;
        match self {
            Chemistry::NiZn => &[Charge, Discharge, Cycle, Balance],
            Chemistry::NiMh | Chemistry::NiCd => &[Charge, Discharge, Cycle],
            Chemistry::Lead => &[Charge, Discharge],
            Chemistry::PowerSupply | Chemistry::Unknown(_) => &[],
            _ => &[Charge, Storage, Discharge, Cycle, Balance],
        }
    }

    fn voltages(self) -> VoltageFields {
        // Offsets and ranges in V. The ranges are those of the X6 manual.
        let (charge, storage, discharge) = match self {
            Chemistry::LiPo => (
                Some((80, 3.85..=4.35)),
                Some((86, 3.70..=3.90)),
                Some((92, 3.00..=4.10)),
            ),
            Chemistry::LiIon => (
                Some((82, 3.75..=4.35)),
                Some((88, 3.60..=3.80)),
                Some((94, 2.50..=4.00)),
            ),
            Chemistry::LiFe => (
                Some((84, 3.30..=3.80)),
                Some((90, 3.10..=3.40)),
                Some((96, 2.00..=3.50)),
            ),
            Chemistry::LiHv => (
                Some((166, 3.90..=4.40)),
                Some((168, 3.75..=4.10)),
                Some((170, 3.00..=4.25)),
            ),
            Chemistry::Lto => (
                Some((172, 2.50..=3.10)),
                Some((174, 2.40..=2.60)),
                Some((176, 1.50..=2.90)),
            ),
            Chemistry::User => (
                Some((178, 1.00..=4.80)),
                Some((180, 1.00..=4.50)),
                Some((182, 0.50..=4.50)),
            ),
            Chemistry::NiZn => (Some((161, 1.20..=2.00)), None, Some((163, 0.90..=1.60))),
            Chemistry::Lead => (Some((122, 2.00..=2.60)), None, None),
            Chemistry::NiMh | Chemistry::NiCd | Chemistry::PowerSupply | Chemistry::Unknown(_) => (None, None, None),
        };
        VoltageFields {
            charge,
            storage,
            discharge,
        }
    }
}

impl fmt::Display for Chemistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Chemistry::Unknown(code) => write!(f, "unknown type {code}"),
            known => f.write_str(known.name()),
        }
    }
}

type VoltageField = Option<(usize, RangeInclusive<f64>)>;

struct VoltageFields {
    charge: VoltageField,
    storage: VoltageField,
    discharge: VoltageField,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub slot: u8,
    pub name: String,
    pub chemistry: Chemistry,
    /// `None` if the charger detects the number.
    pub cells: Option<u8>,
    /// Nominal capacity in Ah, `None` if not set.
    pub capacity: Option<f64>,
    /// What [`Charger::start`](crate::Charger::start) accepts. Empty for a
    /// power supply.
    pub operations: Vec<Operation>,
    /// In A.
    pub charge_current: f64,
    pub discharge_current: f64,
    /// Volts per cell. `None` if the chemistry has no such setting or it is
    /// not known where the charger keeps it.
    pub charge_voltage: Option<f64>,
    pub storage_voltage: Option<f64>,
    pub discharge_voltage: Option<f64>,
    /// Only used by programs with [`Chemistry::PowerSupply`].
    pub power_supply: PowerSupplySettings,
}

impl Program {
    /// Whether a program for a battery may be started as it is stored. It may
    /// have been changed on the charger or by another program.
    pub(crate) fn check(&self, ratings: &Ratings) -> Result<()> {
        if let Chemistry::Unknown(_) = self.chemistry {
            return Err(Error::Invalid(format!(
                "a program for {} is not started",
                self.chemistry
            )));
        }
        in_range("the charge current", self.charge_current, &ratings.current, "A")?;
        in_range("the discharge current", self.discharge_current, &ratings.current, "A")?;
        let fields = self.chemistry.voltages();
        for (what, value, field) in [
            ("the charge voltage", self.charge_voltage, fields.charge),
            ("the storage voltage", self.storage_voltage, fields.storage),
            ("the discharge voltage", self.discharge_voltage, fields.discharge),
        ] {
            if let (Some(value), Some((_, range))) = (value, field) {
                in_range(what, value, &range, "V")?;
            }
        }
        let lithium = self.chemistry.cells_field() == Some(at::LITHIUM_CELLS);
        if lithium && self.cells.is_some_and(|cells| cells > ratings.cells) {
            return Err(too_many_cells(ratings));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerSupplySettings {
    pub voltage: f64,
    pub current: f64,
    /// Settings are locked on the display.
    pub lock: bool,
    /// The output switches on by itself when the charger gets power.
    pub auto_start: bool,
    /// Changes on the display take effect while the output is on.
    pub live_update: bool,
}

impl PowerSupplySettings {
    pub(crate) fn check(&self, ratings: &Ratings) -> Result<()> {
        in_range("the voltage", self.voltage, &ratings.supply_voltage, "V")?;
        in_range("the current", self.current, &ratings.supply_current, "A")
    }
}

/// New values for a stored program. `None` leaves a value as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgramChange {
    pub charge_current: Option<f64>,
    pub discharge_current: Option<f64>,
    /// Volts per cell.
    pub charge_voltage: Option<f64>,
    pub storage_voltage: Option<f64>,
    pub discharge_voltage: Option<f64>,
    /// 0 lets the charger detect the number.
    pub cells: Option<u8>,
    pub supply_voltage: Option<f64>,
    pub supply_current: Option<f64>,
    pub supply_auto_start: Option<bool>,
}

/// A program as the charger stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgramData {
    /// In the order of the charger: least significant byte first.
    bytes: Vec<u8>,
}

impl ProgramData {
    pub fn new(registers: Vec<u16>) -> ProgramData {
        ProgramData {
            bytes: to_bytes(&registers),
        }
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    fn set_word(&mut self, at: usize, value: f64) {
        let value = value.round() as u16;
        self.bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    pub fn chemistry(&self) -> Chemistry {
        Chemistry::from_code(self.bytes[at::TYPE])
    }

    pub fn decode(&self, slot: u8) -> Result<Program> {
        if self.word(at::USE) == at::EMPTY {
            return Err(Error::EmptySlot(slot));
        }
        let chemistry = self.chemistry();
        let voltages = chemistry.voltages();
        let volts = |field: VoltageField| field.map(|(at, _)| f64::from(self.word(at)) / MILLI);
        let capacity = u32::from(self.word(at::CAPACITY)) | u32::from(self.word(at::CAPACITY + 2)) << 16;
        let options = self.bytes[at::SUPPLY_OPTIONS];
        // Bit 1 has no meaning.
        let operations = [
            (0, Operation::Charge),
            (2, Operation::Storage),
            (3, Operation::Discharge),
            (4, Operation::Cycle),
            (5, Operation::Balance),
        ];
        Ok(Program {
            slot,
            name: to_text(&self.bytes[at::NAME]),
            chemistry,
            cells: chemistry
                .cells_field()
                .map(|at| self.bytes[at])
                .filter(|cells| *cells != 0),
            capacity: (capacity != 0).then(|| f64::from(capacity) / MILLI),
            operations: operations
                .into_iter()
                .filter(|(bit, _)| self.word(at::OPERATIONS) & (1 << bit) != 0)
                .map(|(_, operation)| operation)
                .filter(|operation| chemistry.operations().contains(operation))
                .collect(),
            charge_current: f64::from(self.word(at::CHARGE_CURRENT)) / CENTI,
            discharge_current: f64::from(self.word(at::DISCHARGE_CURRENT)) / CENTI,
            charge_voltage: volts(voltages.charge),
            storage_voltage: volts(voltages.storage),
            discharge_voltage: volts(voltages.discharge),
            power_supply: PowerSupplySettings {
                voltage: f64::from(self.word(at::SUPPLY_VOLTAGE)) / MILLI,
                current: f64::from(self.word(at::SUPPLY_CURRENT)) / CENTI,
                lock: options & at::OPTION_LOCK != 0,
                auto_start: options & at::OPTION_AUTO_START != 0,
                live_update: options & at::OPTION_LIVE_UPDATE != 0,
            },
        })
    }

    /// A copy with the new values. Refuses values outside the ratings and
    /// values the chemistry does not have.
    pub fn changed(&self, slot: u8, change: &ProgramChange, ratings: &Ratings) -> Result<ProgramData> {
        let chemistry = self.decode(slot)?.chemistry;
        let mut data = self.clone();
        for (what, value, field) in [
            ("the charge current", change.charge_current, at::CHARGE_CURRENT),
            ("the discharge current", change.discharge_current, at::DISCHARGE_CURRENT),
        ] {
            if let Some(value) = value {
                if chemistry == Chemistry::PowerSupply {
                    return Err(missing(what, chemistry));
                }
                in_range(what, value, &ratings.current, "A")?;
                data.set_word(field, value * CENTI);
            }
        }
        let fields = chemistry.voltages();
        for (what, value, field) in [
            ("the charge voltage", change.charge_voltage, fields.charge),
            ("the storage voltage", change.storage_voltage, fields.storage),
            ("the discharge voltage", change.discharge_voltage, fields.discharge),
        ] {
            if let Some(value) = value {
                let (at, range) = field.ok_or_else(|| missing(what, chemistry))?;
                in_range(what, value, &range, "V")?;
                data.set_word(at, value * MILLI);
            }
        }
        if let Some(cells) = change.cells {
            let lithium = chemistry.cells_field() == Some(at::LITHIUM_CELLS);
            if !lithium {
                return Err(missing("the number of cells", chemistry));
            }
            if cells > ratings.cells {
                return Err(too_many_cells(ratings));
            }
            data.bytes[at::LITHIUM_CELLS] = cells;
        }
        data.change_supply(chemistry, change, ratings)?;
        Ok(data)
    }

    fn change_supply(&mut self, chemistry: Chemistry, change: &ProgramChange, ratings: &Ratings) -> Result<()> {
        let wanted = (change.supply_voltage, change.supply_current, change.supply_auto_start);
        if wanted != (None, None, None) && chemistry != Chemistry::PowerSupply {
            return Err(missing("an output as a power supply", chemistry));
        }
        if let Some(voltage) = change.supply_voltage {
            in_range("the voltage", voltage, &ratings.supply_voltage, "V")?;
            self.set_word(at::SUPPLY_VOLTAGE, voltage * MILLI);
        }
        if let Some(current) = change.supply_current {
            in_range("the current", current, &ratings.supply_current, "A")?;
            self.set_word(at::SUPPLY_CURRENT, current * CENTI);
        }
        if let Some(auto_start) = change.supply_auto_start {
            let options = &mut self.bytes[at::SUPPLY_OPTIONS];
            *options = *options & !at::OPTION_AUTO_START | if auto_start { at::OPTION_AUTO_START } else { 0 };
        }
        Ok(())
    }

    /// Registers that differ, as first register and values, in pieces that
    /// fit into one write.
    pub fn differences(&self, other: &ProgramData) -> Vec<(u16, Vec<u16>)> {
        let mut pieces: Vec<(u16, Vec<u16>)> = Vec::new();
        for (at, (new, old)) in from_bytes(&self.bytes)
            .into_iter()
            .zip(from_bytes(&other.bytes))
            .enumerate()
        {
            if new == old {
                continue;
            }
            match pieces.last_mut() {
                Some((first, values)) if usize::from(*first) + values.len() == at && values.len() < MAX_WRITE => {
                    values.push(new);
                }
                _ => pieces.push((at as u16, vec![new])),
            }
        }
        pieces
    }
}

fn in_range(what: &str, value: f64, range: &RangeInclusive<f64>, unit: &str) -> Result<()> {
    // Not a number is in no range.
    if range.contains(&value) {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "{what} must be from {} to {} {unit}, not {value}",
        range.start(),
        range.end()
    )))
}

fn too_many_cells(ratings: &Ratings) -> Error {
    Error::Invalid(format!("the number of cells must be at most {}", ratings.cells))
}

fn missing(what: &str, chemistry: Chemistry) -> Error {
    Error::Invalid(format!("a program for {chemistry} has no setting for {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    /// Programs as an X12 with the firmware 2.0.9 sent them, as hex.
    const LIPO: &str = "0000 694c 6f50 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 bb80 0000 0001 ffff ffff ffff ffff 00ff 1403 7d00 0000 0000 0006 0003 0000 0200 ac02 050d 0500 0001 0fd2 1004 0e10 0e74 0ea6 0ce4 0bb8 0dac 09c4 00c8 0320 000a 000a 0001 0003 0003 0000 0005 0005 0001 0320 0960 0708 0000 08fc 05dc 001e 0032 0001 0005 0002 7800 c200 0001 6400 c200 0001 2ee0 0064 0a00 6c00 4c07 0004 10fe 0f3c 0e10 0b22 0960 0708 03e8 03e8 03e8 8800 dc13 0005 ff00";
    const LEAD: &str = "0000 6250 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0001 ffff ffff ffff ffff 00ff 0a01 0000 0800 0000 0006 0000 0000 0100 ac02 050d 0500 0001 1068 1004 0e10 0f0a 0ea6 0ce4 0dac 0dac 09c4 00c8 00c8 000a 0032 0000 0003 0003 0000 0005 0005 0001 0320 0960 0708 0000 08fc 03e8 0003 000a 0003 0003 0000 7800 c200 0001 5a00 c200 0001 2ee0 0064 0a01 6c00 4c07 0004 10fe 0f3c 0e10 0b22 0960 0708 03e8 03e8 03e8 8800 dc13 0005 ff00";
    const POWER: &str = "0000 6f50 6577 0072 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0000 0001 ffff ffff ffff ffff 00ff 0a01 0000 0900 0000 0006 0000 0000 0100 ac02 050d 0500 0001 1068 1004 0e10 0f0a 0ea6 0ce4 0dac 0dac 09c4 00c8 00c8 000a 0032 0000 0003 0003 0000 0005 0005 0001 0320 0960 0708 0000 08fc 03e8 0003 000a 0003 0003 0000 7800 c200 0001 5a00 c200 0001 2ee0 0064 0a01 6c00 4c07 0004 10fe 0f3c 0e10 0b22 0960 0708 03e8 03e8 03e8 7000 6494 0000 ff00";

    fn data(text: &str) -> ProgramData {
        ProgramData::new(
            text.split(' ')
                .map(|word| u16::from_str_radix(word, 16).unwrap())
                .collect(),
        )
    }

    #[test]
    fn program_for_lipo() {
        let program = data(LIPO).decode(0).unwrap();
        assert_eq!((program.name.as_str(), program.chemistry), ("LiPo", Chemistry::LiPo));
        assert_eq!(program.capacity, Some(48.0));
        assert_eq!((program.charge_current, program.discharge_current), (2.0, 8.0));
        assert_eq!(program.charge_voltage, Some(4.05));
        assert_eq!(program.storage_voltage, Some(3.7));
        assert_eq!(program.discharge_voltage, Some(3.0));
        assert_eq!(program.cells, None);
        assert_eq!(program.operations.len(), 5);
        program.check(&Model::X12.ratings().unwrap()).unwrap();
    }

    #[test]
    fn program_for_lead() {
        let program = data(LEAD).decode(8).unwrap();
        assert_eq!((program.chemistry, program.cells), (Chemistry::Lead, Some(6)));
        assert_eq!((program.charge_voltage, program.storage_voltage), (Some(2.4), None));
        assert_eq!(program.capacity, None);
        assert_eq!(program.operations, [Operation::Charge, Operation::Discharge]);
    }

    #[test]
    fn program_for_the_power_supply() {
        let program = data(POWER).decode(9).unwrap();
        assert_eq!(program.chemistry, Chemistry::PowerSupply);
        let expected = PowerSupplySettings {
            voltage: 38.0,
            current: 1.0,
            lock: false,
            auto_start: false,
            live_update: false,
        };
        assert_eq!(program.power_supply, expected);
        assert_eq!(program.operations, []);
    }

    /// The fields of the power supply start in the middle of a register.
    #[test]
    fn a_change_leaves_the_other_bytes_alone() {
        let before = data(POWER);
        let change = ProgramChange {
            supply_voltage: Some(12.0),
            ..ProgramChange::default()
        };
        let after = before.changed(9, &change, &Model::X12.ratings().unwrap()).unwrap();
        let changed: Vec<usize> = (0..192).filter(|at| before.bytes[*at] != after.bytes[*at]).collect();
        assert_eq!(changed, [185, 186]);
        // 12000 is 0x2EE0.
        assert_eq!(after.differences(&before), [(92, vec![0xE000, 0x642E])]);
    }

    #[test]
    fn long_changes_are_split() {
        let before = ProgramData::new(vec![0; 96]);
        let pieces = ProgramData::new(vec![1; 96]).differences(&before);
        assert_eq!(
            pieces
                .iter()
                .map(|(first, values)| (*first, values.len()))
                .collect::<Vec<_>>(),
            [(0, 28), (28, 28), (56, 28), (84, 12)]
        );
    }

    #[test]
    fn names_of_chemistries() {
        assert_eq!(Chemistry::from_name("lipo"), Some(Chemistry::LiPo));
        assert_eq!(Chemistry::from_name("Pb"), Some(Chemistry::Lead));
        assert_eq!(Chemistry::from_name("unknown"), None);
        assert_eq!(Chemistry::from_code(11).to_string(), "unknown type 11");
    }
}
