//! The charger as its user sees it.
//!
//! @relation(CHG-001, CHG-002, SAF-001, SAF-002, SAF-004, SAF-005, SAF-006, PSU-001, scope=file)

use std::fmt;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::error::{Error, Result, RunError};
use crate::frame::{Area, Request, MAX_READ, MAX_WRITE};
use crate::model::{Model, Ratings};
use crate::program::{Chemistry, Program, ProgramChange, ProgramData};
use crate::registers::{control, device, index, output, program, system, to_bytes, to_text};
use crate::transport::Transport;

/// The charger answers within about 3 ms.
const TIMEOUT: Duration = Duration::from_secs(1);
/// How often the order to stop is sent, and how long the charger has each time.
const STOP_ATTEMPTS: usize = 4;
const STOP_TIME: Duration = Duration::from_millis(500);
const STOP_POLL: Duration = Duration::from_millis(20);
/// The X series has one output, the DUO models have two.
const CHANNEL: u16 = 0;

/// What a [`Charger`] may do. Each level includes the ones before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    /// Only read registers. Nothing is written.
    ReadOnly,
    /// Also select a program to read it.
    Browse,
    /// Also change, start and stop programs.
    Control,
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Access::ReadOnly => "read-only",
            Access::Browse => "browse",
            Access::Control => "control",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Charge,
    Storage,
    Discharge,
    Cycle,
    Balance,
}

impl Operation {
    pub(crate) fn code(self) -> u16 {
        match self {
            Operation::Charge => 0,
            Operation::Storage => 1,
            Operation::Discharge => 2,
            Operation::Cycle => 3,
            Operation::Balance => 4,
        }
    }

    pub(crate) fn from_code(code: u16) -> Option<Operation> {
        [
            Operation::Charge,
            Operation::Storage,
            Operation::Discharge,
            Operation::Cycle,
            Operation::Balance,
        ]
        .into_iter()
        .find(|operation| operation.code() == code)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Operation::Charge => "charge",
            Operation::Storage => "storage",
            Operation::Discharge => "discharge",
            Operation::Cycle => "cycle",
            Operation::Balance => "balance",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub device_id: u16,
    pub model: Model,
    pub serial: String,
    /// Such as "2.0.9".
    pub firmware: String,
    pub hardware: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    /// The last error. It says nothing about the present: the X12 also reports
    /// an old one while a power supply runs without any trouble.
    pub error: Option<RunError>,
    /// The charger waits for an answer to a question on its display.
    pub dialog: bool,
    /// Codes without a documented meaning.
    pub run_code: u16,
    pub control_code: u16,
}

/// Values in V, A, Ah, °C and Ω.
///
/// They come in several packets within a few milliseconds. The charger may
/// update them in between, so they are not strictly from the same moment.
///
/// The scales of voltage and temperature are checked on an X12. Those of
/// current, charge and resistance come from the registers of programs and
/// other models, see docs/protocol.md.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// Time since the start in ms. An X12 counts in steps of 1000.
    pub timestamp: u32,
    pub input_voltage: f64,
    pub output_voltage: f64,
    /// Positive into the battery.
    pub current: f64,
    /// Charge moved since the start.
    pub capacity: f64,
    pub internal_temperature: f64,
    /// `None` without a sensor. The X12 then reports 0, so exactly 0 °C (or
    /// 0 °F, if set) is also taken for no sensor.
    pub external_temperature: Option<f64>,
    /// One value per cell the model can balance, 0 if nothing is connected.
    pub cell_voltages: Vec<f64>,
    pub cell_resistances: Vec<f64>,
}

impl Measurement {
    pub fn power(&self) -> f64 {
        self.output_voltage * self.current
    }
}

/// Limits for the source that feeds the charger, set on the charger itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputLimits {
    pub min_voltage: f64,
    pub max_current: f64,
    pub max_power: f64,
}

/// Which program to start. The chemistry must match the stored program,
/// because the wrong one can set a battery on fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartRequest {
    pub operation: Operation,
    pub slot: u8,
    pub chemistry: Chemistry,
    /// Refuses a program that is set to another number of cells. Programs that
    /// detect the number themselves are accepted.
    pub cells: Option<u8>,
}

impl StartRequest {
    pub fn new(operation: Operation, slot: u8, chemistry: Chemistry) -> StartRequest {
        StartRequest {
            operation,
            slot,
            chemistry,
            cells: None,
        }
    }

    pub fn cells(self, cells: u8) -> StartRequest {
        StartRequest {
            cells: Some(cells),
            ..self
        }
    }
}

/// Stops a charger even if another program uses it. `None` takes the only
/// charger on USB.
///
/// Everything else needs the charger for itself, see [`Error::InUse`]. The
/// other program is not told, so it may start the charger again.
#[cfg(feature = "hid")]
pub fn force_stop(path: Option<&str>) -> Result<()> {
    Charger::new(crate::hid::HidTransport::open_shared(path)?, Access::Control)?.stop()
}

/// An iCharger with one output.
///
/// If the connection is lost or the program ends, the charger goes on with
/// what it does. Call [`Charger::stop`] first.
pub struct Charger {
    transport: Box<dyn Transport>,
    access: Access,
    info: DeviceInfo,
}

impl Charger {
    /// Opens the only charger on USB.
    #[cfg(feature = "hid")]
    pub fn open(access: Access) -> Result<Charger> {
        Charger::new(crate::hid::HidTransport::open()?, access)
    }

    /// Opens a charger from [`list_devices`](crate::list_devices).
    #[cfg(feature = "hid")]
    pub fn open_path(path: &str, access: Access) -> Result<Charger> {
        Charger::new(crate::hid::HidTransport::open_path(path)?, access)
    }

    pub fn new(transport: impl Transport + 'static, access: Access) -> Result<Charger> {
        let mut transport: Box<dyn Transport> = Box::new(transport);
        let registers = read(transport.as_mut(), Area::Input, device::BASE, device::COUNT)?;
        if registers[device::PROGRAM_LENGTH] != 2 * program::COUNT {
            return Err(Error::Protocol(format!(
                "programs have {} bytes, this library knows those with {}",
                registers[device::PROGRAM_LENGTH],
                2 * program::COUNT
            )));
        }
        let device_id = registers[device::ID];
        let info = DeviceInfo {
            device_id,
            model: Model::from_device_id(device_id),
            serial: to_text(&to_bytes(&registers[device::SERIAL])),
            firmware: firmware(registers[device::SOFTWARE]),
            hardware: registers[device::HARDWARE],
        };
        Ok(Charger {
            transport,
            access,
            info,
        })
    }

    pub fn info(&self) -> &DeviceInfo {
        &self.info
    }

    pub fn ratings(&self) -> Option<Ratings> {
        self.info.model.ratings()
    }

    /// Sets the model if the library does not know the device ID yet. A wrong
    /// model allows wrong limits.
    pub fn assume_model(&mut self, model: Model) -> Result<()> {
        if !matches!(self.info.model, Model::Unknown(_)) {
            return Err(Error::Invalid(format!(
                "the model is known: {}",
                self.info.model.name()
            )));
        }
        self.info.model = model;
        Ok(())
    }

    /// The state and its codes are read one after the other, so an error may
    /// already belong to a later moment than [`Status::running`].
    pub fn status(&mut self) -> Result<Status> {
        let word = self.status_word()?;
        let first = output::CONTROL_STATUS;
        let count = (output::RUN_ERROR - first + 1) as u16;
        let codes = self.read(Area::Input, output::BASE + first as u16, count)?;
        let error = RunError {
            code: codes[output::RUN_ERROR - first],
        };
        Ok(Status {
            running: word & device::RUNNING != 0,
            error: (word & device::ERROR != 0).then_some(error),
            dialog: word & device::DIALOG != 0,
            run_code: codes[output::RUN_STATUS - first],
            control_code: codes[0],
        })
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let registers = self.read(Area::Input, output::BASE, output::COUNT)?;
        let unit = self.read(Area::Holding, system::BASE + system::TEMPERATURE_UNIT as u16, 1)?[0];
        let celsius = |shown: f64| {
            if unit == system::FAHRENHEIT {
                (shown - 32.0) / 1.8
            } else {
                shown
            }
        };
        let signed = |at: usize| f64::from(registers[at] as i16);
        let volts = |at: usize| f64::from(registers[at]) / 1000.0;
        // The X12 fills the places after its 12 cells with a fixed value.
        let cells = self.ratings().map_or(0, |ratings| usize::from(ratings.cells));
        Ok(Measurement {
            timestamp: long(&registers[output::TIMESTAMP..]),
            input_voltage: volts(output::INPUT_VOLTAGE),
            output_voltage: volts(output::OUTPUT_VOLTAGE),
            current: signed(output::CURRENT) / 100.0,
            capacity: f64::from(long(&registers[output::CAPACITY..]) as i32) / 1000.0,
            internal_temperature: celsius(signed(output::INTERNAL_TEMPERATURE) / 10.0),
            external_temperature: Some(signed(output::EXTERNAL_TEMPERATURE) / 10.0)
                .filter(|shown| *shown != 0.0)
                .map(celsius),
            cell_voltages: (0..cells).map(|cell| volts(output::CELL_VOLTAGES + cell)).collect(),
            cell_resistances: (0..cells)
                .map(|cell| f64::from(registers[output::CELL_RESISTANCES + cell]) / 10_000.0)
                .collect(),
        })
    }

    pub fn input_limits(&mut self) -> Result<InputLimits> {
        let registers = self.read(Area::Holding, system::BASE, system::COUNT)?;
        Ok(InputLimits {
            min_voltage: f64::from(registers[system::INPUT_LOW_VOLTAGE]) / 10.0,
            max_current: f64::from(registers[system::INPUT_CURRENT]) / 10.0,
            max_power: f64::from(registers[system::INPUT_POWER]),
        })
    }

    /// Slots with a program, in the order of the display.
    pub fn slots(&mut self) -> Result<Vec<u8>> {
        let registers = self.read(Area::Holding, index::BASE, index::COUNT)?;
        let count = usize::from(registers[0]).min(index::SLOTS);
        let slots = to_bytes(&registers[1..]).into_iter().take(count);
        Ok(slots
            .filter(|slot| !matches!(*slot, index::EMPTY | index::HIDDEN))
            .collect())
    }

    /// Reads the program in a slot. Needs [`Access::Browse`], because the
    /// charger must select it first, and works only while nothing runs.
    pub fn program(&mut self, slot: u8) -> Result<Program> {
        self.require(Access::Browse)?;
        self.require_idle()?;
        self.read_slot(slot)?.decode(slot)
    }

    /// All programs, in the order of the display.
    pub fn programs(&mut self) -> Result<Vec<Program>> {
        self.slots()?.into_iter().map(|slot| self.program(slot)).collect()
    }

    /// Changes a program and stores it in the charger for good. Nothing is
    /// written if the program already has these values.
    ///
    /// Current and voltage are checked one by one. Together they may exceed
    /// the power of the charger, which then lowers the current itself.
    ///
    /// After an error, the program is either unchanged or completely changed.
    /// Read it again to see which, if the connection was lost.
    pub fn change_program(&mut self, slot: u8, change: &ProgramChange) -> Result<Program> {
        self.require(Access::Control)?;
        let ratings = self.known_ratings()?;
        self.require_idle()?;
        let before = self.read_slot(slot)?;
        let after = before.changed(slot, change, &ratings)?;
        if after != before {
            let stored = self.store(&after);
            // Loading it again shows what is really stored. After an error, it
            // also drops changes that were not stored.
            let found = self.read_slot(slot);
            if !matches!(&found, Ok(found) if *found == after) {
                stored?;
                found?;
                return Err(Error::Protocol(format!(
                    "the charger did not store the change of slot {slot}"
                )));
            }
        }
        after.decode(slot)
    }

    /// Stores into the slot that was read last. The order does not name the
    /// slot again: an X12 confirmed such an order, but stored nothing.
    fn store(&mut self, program: &ProgramData) -> Result<()> {
        for (first, values) in program.pieces() {
            self.write(program::BASE + first, values)?;
        }
        self.order(control::LOCK, vec![control::UNLOCK, control::SAVE_PROGRAM])
    }

    /// Sends an order in one write, so that nothing can come in between, and
    /// locks again. The charger does not do that itself.
    fn order(&mut self, address: u16, values: Vec<u16>) -> Result<()> {
        self.write(address, values)?;
        // The order was carried out, whether this succeeds or not.
        let _ = self.write(control::LOCK, vec![control::LOCKED]);
        Ok(())
    }

    /// Starts a program with a battery. The charger then checks the battery
    /// itself, so ask [`Charger::status`] whether it runs.
    ///
    /// After [`Error::Timeout`], the program may run or may even have ended
    /// already. Look at the charger before starting again.
    pub fn start(&mut self, request: &StartRequest) -> Result<()> {
        if request.chemistry == Chemistry::PowerSupply {
            return Err(Error::Invalid(
                "a power supply is started with start_power_supply".into(),
            ));
        }
        let program = self.startable(request.slot, request.chemistry)?;
        program.check(&self.known_ratings()?)?;
        if !program.operations.contains(&request.operation) {
            return Err(Error::Invalid(format!(
                "the program does not allow the operation {}",
                request.operation
            )));
        }
        if let (Some(expected), Some(set)) = (request.cells, program.cells) {
            if expected != set {
                return Err(Error::Invalid(format!(
                    "the program is set to {set} cells, not to {expected}"
                )));
            }
        }
        self.run(request.operation, request.slot)
    }

    /// Starts a program that works as a power supply. Voltage and current are
    /// those of the program, see [`Charger::change_program`]. They are asked
    /// for here so that a wrong voltage never reaches the output. For
    /// [`Error::Timeout`], see [`Charger::start`].
    pub fn start_power_supply(&mut self, slot: u8, voltage: f64, current: f64) -> Result<()> {
        let ratings = self.known_ratings()?;
        let program = self.startable(slot, Chemistry::PowerSupply)?;
        let supply = program.power_supply;
        let same = |a: f64, b: f64, step: f64| (a - b).abs() < step / 2.0;
        if !same(supply.voltage, voltage, 0.001) || !same(supply.current, current, 0.01) {
            return Err(Error::Invalid(format!(
                "the program is set to {:.3} V and {:.2} A, not to {voltage:.3} V and {current:.2} A",
                supply.voltage, supply.current
            )));
        }
        supply.check(&ratings)?;
        if supply.auto_start {
            return Err(Error::Invalid(
                "the program has \"Auto start\": the output would switch on by itself after a power failure".into(),
            ));
        }
        self.run(Operation::Charge, slot)
    }

    /// Stops whatever runs and waits until the charger reports that it has
    /// stopped. Fails with [`Error::StillRunning`] if it does not.
    ///
    /// The output may still have a voltage: without a load, that of an X12 fell
    /// from 5 V to 3.4 V in 5 s. [`Charger::measure`] shows it.
    pub fn stop(&mut self) -> Result<()> {
        self.require(Access::Control)?;
        let mut result = Err(Error::StillRunning);
        for _ in 0..STOP_ATTEMPTS {
            result = self.try_to_stop();
            // Unlike a start, a stop may be repeated without harm.
            if !matches!(result, Err(Error::StillRunning | Error::Timeout)) {
                break;
            }
        }
        result
    }

    fn try_to_stop(&mut self) -> Result<()> {
        self.order(control::CHANNEL, vec![CHANNEL, control::UNLOCK, control::STOP])?;
        let deadline = Instant::now() + STOP_TIME;
        while self.status_word()? & device::RUNNING != 0 {
            if Instant::now() >= deadline {
                return Err(Error::StillRunning);
            }
            sleep(STOP_POLL);
        }
        Ok(())
    }

    fn startable(&mut self, slot: u8, expected: Chemistry) -> Result<Program> {
        self.require(Access::Control)?;
        self.known_ratings()?;
        let program = self.program(slot)?;
        if program.chemistry != expected {
            return Err(Error::WrongProgram {
                slot,
                expected,
                found: program.chemistry,
            });
        }
        Ok(program)
    }

    fn run(&mut self, operation: Operation, slot: u8) -> Result<()> {
        self.order(
            control::OPERATION,
            vec![operation.code(), slot.into(), CHANNEL, control::UNLOCK, control::RUN],
        )
    }

    /// The program as it is stored.
    fn read_slot(&mut self, slot: u8) -> Result<ProgramData> {
        let slots = self.slots()?;
        if !slots.contains(&slot) {
            return Err(Error::EmptySlot(slot));
        }
        // The charger might keep changes that were not stored if the same
        // program is selected again. So select another one in between.
        if self.selected()? == slot.into() {
            if let Some(other) = slots.into_iter().find(|other| *other != slot) {
                self.write(control::SLOT, vec![other.into()])?;
            }
        }
        self.write(control::SLOT, vec![slot.into()])?;
        let registers = self.read(Area::Holding, program::BASE, program::COUNT)?;
        // Somebody else may have selected another program while this one was
        // read, for example a program that ignores the lock.
        let selected = self.selected()?;
        if selected != slot.into() {
            return Err(Error::Protocol(format!(
                "the charger switched from slot {slot} to {selected} while it was read"
            )));
        }
        Ok(ProgramData::new(registers))
    }

    fn selected(&mut self) -> Result<u16> {
        Ok(self.read(Area::Holding, control::SLOT, 1)?[0])
    }

    fn known_ratings(&self) -> Result<Ratings> {
        self.ratings().ok_or(Error::UnknownModel(self.info.device_id))
    }

    fn require(&self, needed: Access) -> Result<()> {
        if self.access < needed {
            return Err(Error::AccessDenied {
                needed,
                granted: self.access,
            });
        }
        Ok(())
    }

    fn require_idle(&mut self) -> Result<()> {
        if self.status_word()? & device::RUNNING != 0 {
            return Err(Error::Running);
        }
        Ok(())
    }

    fn status_word(&mut self) -> Result<u16> {
        Ok(self.read(Area::Input, device::BASE + device::STATUS as u16, 1)?[0])
    }

    fn read(&mut self, area: Area, address: u16, count: u16) -> Result<Vec<u16>> {
        read(self.transport.as_mut(), area, address, count)
    }

    fn write(&mut self, address: u16, values: Vec<u16>) -> Result<()> {
        debug_assert!(values.len() <= MAX_WRITE);
        exchange(self.transport.as_mut(), &Request::Write { address, values }).map(|_| ())
    }
}

/// Reads any number of registers, in several requests if needed.
fn read(transport: &mut dyn Transport, area: Area, address: u16, count: u16) -> Result<Vec<u16>> {
    let mut registers = Vec::with_capacity(count.into());
    while registers.len() < count.into() {
        let done = registers.len() as u16;
        let request = Request::Read {
            area,
            address: address + done,
            count: (count - done).min(MAX_READ),
        };
        registers.extend(exchange(transport, &request)?);
    }
    Ok(registers)
}

/// Sends a request once. After a timeout, nobody knows whether the charger
/// carried it out, so repeating it is up to the caller.
fn exchange(transport: &mut dyn Transport, request: &Request) -> Result<Vec<u16>> {
    // Late answers to earlier requests must not be taken for this one.
    while transport.receive(Duration::ZERO)?.is_some() {}
    transport.send(&request.encode())?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let packet = transport.receive(left)?.ok_or(Error::Timeout)?;
        if let Some(answer) = request.answer(&packet) {
            return answer;
        }
        if left.is_zero() {
            return Err(Error::Timeout);
        }
    }
}

fn long(registers: &[u16]) -> u32 {
    u32::from(registers[0]) | u32::from(registers[1]) << 16
}

/// 2009 is shown as 2.0.9 by the manufacturer.
fn firmware(number: u16) -> String {
    format!("{}.{}.{}", number / 1000, number / 100 % 10, number % 100)
}
