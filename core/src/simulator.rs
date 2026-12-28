//! A charger without hardware, for tests and for trying things out.
//!
//! It answers the same packets as an X12. The battery is a simple model: its
//! voltage rises evenly with the charge, each cell has a fixed resistance.
//! Time only passes with [`SimulatedCharger::advance`].
//!
//! @relation(API-003, scope=file)

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::charger::Operation;
use crate::error::{Error, Result};
use crate::frame::{encode_answer, Area, Request};
use crate::model::Model;
use crate::program::{Chemistry, PowerSupplySettings, Program, ProgramData};
use crate::registers::{control, device, from_bytes, index, output, program, system};
use crate::transport::{Packet, Transport};

const ILLEGAL_ADDRESS: u8 = 2;
const DEVICE_ID: u16 = 164;
const MAX_CELLS: u8 = 12;
const INPUT_VOLTAGE: f64 = 24.0;
/// Resistance of a cell in Ω.
const CELL_RESISTANCE: f64 = 0.005;
/// Voltage between an empty and a full cell.
const CELL_SPAN: f64 = 1.2;
/// A program ends when the current falls to this share of the set one.
const END_CURRENT: f64 = 0.1;
/// Longest step of the calculation in s.
const STEP: f64 = 1.0;
/// Balancing takes this long in s, whatever the cells are like.
const BALANCE_TIME: f64 = 60.0;
/// In Ah. Keeps the time to charge a battery finite.
const MAX_CAPACITY: f64 = 1000.0;
/// End voltages for chemistries whose programs have no such setting.
const NICKEL_FULL: f64 = 1.45;
const NICKEL_EMPTY: f64 = 1.0;

const NO_BATTERY: u8 = 13;
const INTERNAL_ERROR: u8 = 16;
const WRONG_CELLS: u8 = 26;

/// Names, types and currents (10 mA) of the programs a new X12 has.
const PROGRAMS: [(&str, u16); 11] = [
    ("LiPo", 200),
    ("LiIo", 200),
    ("LiFe", 200),
    ("LiHV", 200),
    ("LTO", 200),
    ("NiMH", 200),
    ("NiCd", 200),
    ("NiZn", 150),
    ("Pb", 200),
    ("Power", 200),
    ("User", 200),
];

/// Settings of these programs: offset in bytes and value.
const SETTINGS: [(usize, u16); 25] = [
    (program::OPERATIONS, 0xFFFF),
    (80, 4200),
    (82, 4100),
    (84, 3600),
    (86, 3850),
    (88, 3750),
    (90, 3300),
    (92, 3500),
    (94, 3500),
    (96, 2500),
    (122, 2400),
    (161, 1900),
    (163, 1100),
    (166, 4350),
    (168, 3900),
    (170, 3600),
    (172, 2850),
    (174, 2400),
    (176, 1800),
    (178, 1000),
    (180, 1000),
    (182, 1000),
    (program::LEAD_CELLS, 6),
    (program::SUPPLY_VOLTAGE, 5000),
    (program::SUPPLY_CURRENT, 1500),
];

struct Battery {
    cells: u8,
    /// Voltage of a cell without current.
    cell_voltage: f64,
    /// In Ah.
    capacity: f64,
}

struct Run {
    /// What is still to be done, the current one first.
    phases: VecDeque<Operation>,
    program: Program,
    /// In s.
    balance_left: f64,
}

#[derive(Default)]
struct State {
    stored: Vec<Vec<u16>>,
    selected: usize,
    /// The selected program. Changes stay here until they are saved.
    working: Vec<u16>,
    control: [u16; 7],
    battery: Option<Battery>,
    load: Option<f64>,
    run: Option<Run>,
    error: u8,
    /// Output in A and V.
    current: f64,
    voltage: f64,
    moved: f64,
    seconds: f64,
    disconnected: bool,
    answers: VecDeque<Packet>,
    writes: Vec<(u16, Vec<u16>)>,
}

/// Clones share the same charger, so a test can keep one and give the other to
/// a [`Charger`](crate::Charger).
#[derive(Clone)]
pub struct SimulatedCharger {
    state: Arc<Mutex<State>>,
}

impl SimulatedCharger {
    /// An X12 with its usual programs, without a battery.
    pub fn x12() -> SimulatedCharger {
        let stored: Vec<Vec<u16>> = (0..)
            .zip(PROGRAMS)
            .map(|(kind, (name, current))| stored(kind, name, current))
            .collect();
        let working = stored[0].clone();
        SimulatedCharger {
            state: Arc::new(Mutex::new(State {
                stored,
                working,
                ..State::default()
            })),
        }
    }

    /// Voltage per cell in V, capacity in Ah.
    pub fn connect_battery(&self, cells: u8, cell_voltage: f64, capacity: f64) -> Result<()> {
        let possible = positive(cell_voltage) && positive(capacity) && capacity <= MAX_CAPACITY;
        if !(1..=MAX_CELLS).contains(&cells) || !possible {
            return Err(Error::Invalid(format!(
                "a battery needs 1 to {MAX_CELLS} cells, a voltage above 0 and a capacity up to {MAX_CAPACITY} Ah"
            )));
        }
        let mut state = self.lock();
        state.battery = Some(Battery {
            cells,
            cell_voltage,
            capacity,
        });
        state.update_output();
        Ok(())
    }

    pub fn disconnect_battery(&self) {
        let mut state = self.lock();
        state.battery = None;
        if state
            .run
            .as_ref()
            .is_some_and(|run| run.program.chemistry != Chemistry::PowerSupply)
        {
            state.fail(20);
        }
        state.update_output();
    }

    /// A resistor for the operation as a power supply, `None` for nothing.
    pub fn connect_load(&self, ohms: Option<f64>) -> Result<()> {
        if ohms.is_some_and(|ohms| !positive(ohms)) {
            return Err(Error::Invalid("a load needs a resistance above 0".into()));
        }
        let mut state = self.lock();
        state.load = ohms;
        state.update_output();
        Ok(())
    }

    /// Lets time pass.
    pub fn advance(&self, time: Duration) {
        let mut state = self.lock();
        let mut left = time.as_secs_f64();
        // Every program for a battery ends. A power supply does not, but its
        // output stays the same, so one step is enough.
        while left > 0.0 && state.run.is_some() {
            let step = if state.supply().is_some() { left } else { left.min(STEP) };
            state.step(step);
            left -= step;
        }
    }

    /// Ends the program with an error, by its number in the manual.
    pub fn fail(&self, number: u8) {
        self.lock().fail(number);
    }

    /// Pulls or plugs the USB cable. The program goes on without it.
    pub fn set_connected(&self, connected: bool) {
        let mut state = self.lock();
        state.disconnected = !connected;
        state.answers.clear();
    }

    /// Everything that was written, as first register and values.
    pub fn writes(&self) -> Vec<(u16, Vec<u16>)> {
        self.lock().writes.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic in a test must not hide behind a second one here.
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Transport for SimulatedCharger {
    fn send(&mut self, packet: &Packet) -> Result<()> {
        let mut state = self.lock();
        if state.disconnected {
            return Err(Error::Usb("the simulated charger is disconnected".into()));
        }
        if let Some(request) = Request::decode(packet) {
            let result = state.answer(&request);
            state.answers.push_back(encode_answer(&request, result));
        }
        Ok(())
    }

    fn receive(&mut self, _timeout: Duration) -> Result<Option<Packet>> {
        let mut state = self.lock();
        if state.disconnected {
            return Err(Error::Usb("the simulated charger is disconnected".into()));
        }
        Ok(state.answers.pop_front())
    }
}

impl State {
    fn answer(&mut self, request: &Request) -> std::result::Result<Vec<u16>, u8> {
        match request {
            Request::Read { area, address, count } => {
                let blocks: Vec<(u16, Vec<u16>)> = match area {
                    Area::Input => vec![(device::BASE, self.device()), (output::BASE, self.output())],
                    Area::Holding => vec![
                        (control::OPERATION, self.control.to_vec()),
                        (system::BASE, system_settings()),
                        (index::BASE, self.index()),
                        (program::BASE, self.working.clone()),
                    ],
                };
                blocks
                    .into_iter()
                    .find_map(|(base, block)| {
                        let first = usize::from(address.checked_sub(base)?);
                        block.get(first..first + usize::from(*count)).map(<[u16]>::to_vec)
                    })
                    .ok_or(ILLEGAL_ADDRESS)
            }
            Request::Write { address, values } => {
                self.write(*address, values)?;
                self.writes.push((*address, values.clone()));
                Ok(Vec::new())
            }
        }
    }

    fn write(&mut self, address: u16, values: &[u16]) -> std::result::Result<(), u8> {
        let place = |base: u16, length: usize| {
            let first = usize::from(address.checked_sub(base)?);
            (first + values.len() <= length).then_some(first..first + values.len())
        };
        if let Some(range) = place(program::BASE, self.working.len()) {
            self.working[range].copy_from_slice(values);
            return Ok(());
        }
        let range = place(control::OPERATION, self.control.len()).ok_or(ILLEGAL_ADDRESS)?;
        self.control[range.clone()].copy_from_slice(values);
        if range.contains(&1) {
            let slot = usize::from(self.control[1]);
            // Changes stay if the same program is selected again. Whether a real
            // charger does that is unknown, but this is the more dangerous case.
            let stored = self.stored.get(slot).ok_or(ILLEGAL_ADDRESS)?;
            if slot != self.selected {
                self.working = stored.clone();
            }
            self.selected = slot;
        }
        // An X12 stored nothing when the order also named the slot.
        let ignored = range.contains(&1) && self.control[4] == control::SAVE_PROGRAM;
        if range.contains(&4) && self.control[3] == control::UNLOCK && !ignored {
            self.order(self.control[4]);
        }
        Ok(())
    }

    fn order(&mut self, order: u16) {
        match order {
            control::STOP => self.finish(),
            control::RUN => self.start(),
            control::SAVE_PROGRAM => self.stored[self.selected] = self.working.clone(),
            _ => {}
        }
    }

    fn start(&mut self) {
        self.finish();
        let decoded = ProgramData::new(self.stored[self.selected].clone()).decode(self.selected as u8);
        let (Ok(program), Some(operation)) = (decoded, Operation::from_code(self.control[0])) else {
            return self.fail(INTERNAL_ERROR);
        };
        self.moved = 0.0;
        self.seconds = 0.0;
        if program.chemistry != Chemistry::PowerSupply {
            let Some(battery) = &self.battery else {
                return self.fail(NO_BATTERY);
            };
            if program.cells.is_some_and(|cells| cells != battery.cells) {
                return self.fail(WRONG_CELLS);
            }
        }
        let phases = match operation {
            Operation::Cycle => VecDeque::from([Operation::Charge, Operation::Discharge]),
            other => VecDeque::from([other]),
        };
        self.run = Some(Run {
            phases,
            program,
            balance_left: BALANCE_TIME,
        });
        self.update_output();
    }

    fn fail(&mut self, number: u8) {
        self.finish();
        self.error = number;
    }

    fn finish(&mut self) {
        self.run = None;
        self.update_output();
    }

    fn step(&mut self, seconds: f64) {
        self.update_output();
        if self.run.is_none() {
            return;
        }
        self.seconds += seconds;
        let moved = self.current * seconds / 3600.0;
        self.moved += moved;
        if let Some(battery) = &mut self.battery {
            battery.cell_voltage += moved / battery.capacity * CELL_SPAN;
        }
        if let Some(run) = self.run.as_mut().filter(|run| run.balances()) {
            run.balance_left -= seconds;
        }
        self.update_output();
        self.end_phase_if_done();
    }

    /// Ends the current phase once hardly any current flows.
    fn end_phase_if_done(&mut self) {
        let Some(run) = &mut self.run else { return };
        if run.program.chemistry == Chemistry::PowerSupply || (run.balances() && run.balance_left > 0.0) {
            return;
        }
        let set = if self.current < 0.0 {
            run.program.discharge_current
        } else {
            run.program.charge_current
        };
        if self.current.abs() > END_CURRENT * set {
            return;
        }
        run.phases.pop_front();
        if run.phases.is_empty() {
            self.finish();
        } else {
            self.update_output();
        }
    }

    /// Settings of the running power supply.
    fn supply(&self) -> Option<PowerSupplySettings> {
        let program = &self.run.as_ref()?.program;
        (program.chemistry == Chemistry::PowerSupply).then_some(program.power_supply)
    }

    fn update_output(&mut self) {
        if let Some(settings) = self.supply() {
            self.current = self
                .load
                .map_or(0.0, |ohms| (settings.voltage / ohms).min(settings.current));
            self.voltage = self.load.map_or(settings.voltage, |ohms| self.current * ohms);
            return;
        }
        let Some(battery) = &self.battery else {
            (self.current, self.voltage) = (0.0, 0.0);
            return;
        };
        self.current = self.run.as_ref().map_or(0.0, |run| battery.current(run));
        self.voltage = f64::from(battery.cells) * battery.loaded(self.current);
    }

    fn device(&self) -> Vec<u16> {
        let mut registers = vec![0; device::COUNT.into()];
        registers[device::ID] = DEVICE_ID;
        put_text(&mut registers[device::SERIAL], "SIMULATED");
        registers[device::SOFTWARE] = 2009;
        registers[device::HARDWARE] = 1000;
        registers[device::PROGRAM_LENGTH] = 2 * program::COUNT;
        registers[device::STATUS] =
            if self.run.is_some() { device::RUNNING } else { 0 } | if self.error != 0 { device::ERROR } else { 0 };
        registers
    }

    fn output(&self) -> Vec<u16> {
        let mut registers = vec![0; output::COUNT.into()];
        put_long(&mut registers[output::TIMESTAMP..], (self.seconds * 1000.0) as u32);
        registers[output::CURRENT] = (self.current * 100.0).round() as i16 as u16;
        registers[output::INPUT_VOLTAGE] = (INPUT_VOLTAGE * 1000.0) as u16;
        registers[output::OUTPUT_VOLTAGE] = (self.voltage * 1000.0).round() as u16;
        put_long(
            &mut registers[output::CAPACITY..],
            (self.moved * 1000.0).round() as i32 as u32,
        );
        registers[output::INTERNAL_TEMPERATURE] = 250;
        if let Some(battery) = &self.battery {
            for cell in 0..usize::from(battery.cells) {
                registers[output::CELL_VOLTAGES + cell] = (battery.loaded(self.current) * 1000.0).round() as u16;
                registers[output::CELL_RESISTANCES + cell] = (CELL_RESISTANCE * 10_000.0) as u16;
            }
        }
        registers[output::RUN_ERROR] = u16::from(self.error) << 8;
        registers
    }

    fn index(&self) -> Vec<u16> {
        let mut slots = [index::EMPTY; index::SLOTS];
        for (slot, entry) in slots.iter_mut().enumerate().take(self.stored.len()) {
            *entry = slot as u8;
        }
        let mut registers = vec![self.stored.len() as u16];
        registers.extend(from_bytes(&slots));
        registers
    }
}

impl Run {
    fn balances(&self) -> bool {
        self.phases.front() == Some(&Operation::Balance)
    }
}

impl Battery {
    /// Voltage of a cell while a current flows.
    fn loaded(&self, current: f64) -> f64 {
        self.cell_voltage + current * CELL_RESISTANCE
    }

    fn current(&self, run: &Run) -> f64 {
        let program = &run.program;
        // Current that brings the cells to this voltage at once.
        let towards = |voltage: f64| (voltage - self.cell_voltage) / CELL_RESISTANCE;
        let target = match run.phases.front() {
            Some(Operation::Charge) => program.charge_voltage.unwrap_or(NICKEL_FULL),
            Some(Operation::Discharge) => program.discharge_voltage.unwrap_or(NICKEL_EMPTY),
            Some(Operation::Storage) => program.storage_voltage.unwrap_or(self.cell_voltage),
            _ => return 0.0,
        };
        let ratings = Model::X12.ratings().expect("the X12 has ratings");
        let voltage = self.cell_voltage * f64::from(self.cells);
        let most = match run.phases.front() {
            Some(Operation::Charge) => (0.0, program.charge_current),
            Some(Operation::Discharge) => (-program.discharge_current, 0.0),
            _ => (-program.discharge_current, program.charge_current),
        };
        let (low, high) = (
            most.0.max(-ratings.discharge_power / voltage),
            most.1.min(ratings.charge_power / voltage),
        );
        towards(target).clamp(low, high)
    }
}

fn stored(kind: u8, name: &str, current: u16) -> Vec<u16> {
    let mut bytes = vec![0; 2 * usize::from(program::COUNT)];
    bytes[program::NAME][..name.len()].copy_from_slice(name.as_bytes());
    for (at, value) in SETTINGS {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    for at in [program::CHARGE_CURRENT, program::DISCHARGE_CURRENT] {
        bytes[at..at + 2].copy_from_slice(&current.to_le_bytes());
    }
    bytes[program::TYPE] = kind;
    from_bytes(&bytes)
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn system_settings() -> Vec<u16> {
    let mut registers = vec![0; system::COUNT.into()];
    registers[system::INPUT_LOW_VOLTAGE] = 110;
    registers[system::INPUT_CURRENT] = 300;
    registers[system::INPUT_POWER] = 1100;
    registers
}

fn put_long(registers: &mut [u16], value: u32) {
    registers[0] = value as u16;
    registers[1] = (value >> 16) as u16;
}

fn put_text(registers: &mut [u16], text: &str) {
    for (register, pair) in registers.iter_mut().zip(text.as_bytes().chunks(2)) {
        *register = u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)]);
    }
}
