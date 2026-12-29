//! Tests of the whole library with the simulated charger.
//!
//! @relation(API-003, scope=file)

use std::time::Duration;

use icharger::{
    Access, Charger, Chemistry, Error, Model, Operation, Packet, ProgramChange, Result, SimulatedCharger, StartRequest,
    Transport,
};

const POWER_SLOT: u8 = 9;

fn charger(access: Access) -> (SimulatedCharger, Charger) {
    let simulated = SimulatedCharger::x12();
    let charger = Charger::new(simulated.clone(), access).unwrap();
    (simulated, charger)
}

/// Nothing was written except the slots of programs to read.
fn only_selected(simulated: &SimulatedCharger) -> bool {
    simulated
        .writes()
        .iter()
        .all(|(address, values)| *address == 0x8001 && values.len() == 1)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.02
}

#[test]
fn info_and_limits() {
    let (_, mut charger) = charger(Access::ReadOnly);
    assert_eq!(charger.info().model, Model::X12);
    assert_eq!(charger.info().firmware, "2.0.9");
    assert_eq!(charger.info().serial, "SIMULATED");
    assert_eq!(charger.input_limits().unwrap().min_voltage, 11.0);
}

/// @relation(SAF-001, scope=function)
#[test]
fn read_only_access_never_writes() {
    let (simulated, mut charger) = charger(Access::ReadOnly);
    charger.status().unwrap();
    charger.measure().unwrap();
    charger.slots().unwrap();
    assert!(matches!(
        charger.program(0),
        Err(Error::AccessDenied {
            needed: Access::Browse,
            ..
        })
    ));
    let request = StartRequest::new(Operation::Charge, 0, Chemistry::LiPo);
    for result in [
        charger.start(&request),
        charger.stop(),
        charger.start_power_supply(POWER_SLOT, 5.0, 15.0),
    ] {
        assert!(matches!(
            result,
            Err(Error::AccessDenied {
                needed: Access::Control,
                ..
            })
        ));
    }
    assert!(simulated.writes().is_empty());
}

/// @relation(SAF-001, scope=function)
#[test]
fn browse_access_only_selects_programs() {
    let (simulated, mut charger) = charger(Access::Browse);
    assert_eq!(charger.programs().unwrap().len(), 11);
    assert!(charger.stop().is_err());
    assert!(charger.change_program(0, &ProgramChange::default()).is_err());
    assert!(only_selected(&simulated));
}

#[test]
fn programs_of_all_chemistries() {
    let (_, mut charger) = charger(Access::Browse);
    let programs = charger.programs().unwrap();
    assert_eq!(programs[3].chemistry, Chemistry::LiHv);
    assert_eq!(programs[3].charge_voltage, Some(4.35));
    assert_eq!(programs[5].charge_voltage, None);
    assert_eq!(programs[8].cells, Some(6));
    assert_eq!(programs[0].cells, None);
    assert_eq!(programs[9].power_supply.voltage, 5.0);
}

/// @relation(CHG-001, CHG-002, scope=function)
#[test]
fn charges_until_the_battery_is_full() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(6, 3.7, 5.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo).cells(6))
        .unwrap();
    let values = charger.measure().unwrap();
    assert!(charger.status().unwrap().running);
    assert!(close(values.current, 2.0));
    assert!(close(values.power(), values.output_voltage * 2.0));
    assert_eq!(values.cell_voltages.len(), 12);
    assert!(close(values.cell_voltages[5], 3.71));
    assert_eq!(values.cell_voltages[6], 0.0);
    simulated.advance(Duration::from_secs(3 * 3600));
    let values = charger.measure().unwrap();
    assert!(!charger.status().unwrap().running);
    assert!(close(values.cell_voltages[0], 4.2), "{values:?}");
    assert!(close(values.capacity, 2.08), "{values:?}");
}

/// @relation(CHG-001, scope=function)
#[test]
fn discharging_reports_a_negative_current_and_keeps_to_the_power() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(12, 4.2, 5.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Discharge, 0, Chemistry::LiPo))
        .unwrap();
    let values = charger.measure().unwrap();
    assert!(values.current < 0.0);
    assert!(values.power() > -50.5);
    simulated.advance(Duration::from_secs(60));
    assert!(charger.measure().unwrap().capacity < 0.0);
}

/// @relation(CHG-001, scope=function)
#[test]
fn storage_works_in_both_directions() {
    for (voltage, direction) in [(3.5, 1.0), (4.2, -1.0)] {
        let (simulated, mut charger) = charger(Access::Control);
        simulated.connect_battery(4, voltage, 2.0).unwrap();
        charger
            .start(&StartRequest::new(Operation::Storage, 0, Chemistry::LiPo))
            .unwrap();
        assert!(charger.measure().unwrap().current * direction > 0.0);
        simulated.advance(Duration::from_secs(4 * 3600));
        assert!(!charger.status().unwrap().running);
        assert!(close(charger.measure().unwrap().cell_voltages[0], 3.85));
    }
}

/// @relation(CHG-001, scope=function)
#[test]
fn cycle_charges_and_then_discharges() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(1, 4.1, 1.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Cycle, 0, Chemistry::LiPo))
        .unwrap();
    assert!(charger.measure().unwrap().current > 0.0);
    simulated.advance(Duration::from_secs(600));
    assert!(charger.measure().unwrap().current < 0.0);
}

/// @relation(SAF-002, scope=function)
#[test]
fn refuses_a_program_for_another_battery() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(4, 3.3, 2.0).unwrap();
    let error = charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiFe))
        .unwrap_err();
    assert_eq!(error.to_string(), "the program in slot 0 is for LiPo, not for LiFe");
    // The danger the other way round: this would charge with the program for
    // a power supply.
    let request = StartRequest::new(Operation::Charge, POWER_SLOT, Chemistry::LiPo);
    assert!(matches!(charger.start(&request), Err(Error::WrongProgram { .. })));
    assert!(matches!(
        charger.start_power_supply(0, 5.0, 15.0),
        Err(Error::WrongProgram { .. })
    ));
    let request = StartRequest::new(Operation::Charge, POWER_SLOT, Chemistry::PowerSupply);
    assert!(charger.start(&request).is_err());
    assert!(!charger.status().unwrap().running);
    assert!(only_selected(&simulated));
}

/// @relation(SAF-002, scope=function)
#[test]
fn refuses_another_number_of_cells() {
    let (_, mut charger) = charger(Access::Control);
    let change = ProgramChange {
        cells: Some(4),
        ..ProgramChange::default()
    };
    charger.change_program(0, &change).unwrap();
    let request = StartRequest::new(Operation::Charge, 0, Chemistry::LiPo);
    let error = charger.start(&request.cells(6)).unwrap_err();
    assert_eq!(error.to_string(), "the program is set to 4 cells, not to 6");
}

#[test]
fn reports_errors_of_the_charger() {
    let (simulated, mut charger) = charger(Access::Control);
    charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap();
    let status = charger.status().unwrap();
    assert!(!status.running);
    assert_eq!(status.error.unwrap().text(), "battery connection check failed");
    simulated.connect_battery(2, 3.7, 1.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap();
    // Like an X12, it still reports the old error.
    let status = charger.status().unwrap();
    assert!(status.running);
    assert_eq!(status.error.unwrap().number(), 13);
    simulated.disconnect_battery();
    assert_eq!(charger.status().unwrap().error.unwrap().number(), 20);
}

/// @relation(CHG-003, SAF-003, scope=function)
#[test]
fn changes_are_stored_and_checked() {
    let (simulated, mut charger) = charger(Access::Control);
    let change = ProgramChange {
        charge_current: Some(5.0),
        charge_voltage: Some(4.1),
        ..ProgramChange::default()
    };
    let program = charger.change_program(0, &change).unwrap();
    assert_eq!((program.charge_current, program.charge_voltage), (5.0, Some(4.1)));
    assert_eq!(charger.program(0).unwrap(), program);
    // The other programs stay as they are.
    assert_eq!(charger.program(1).unwrap().charge_current, 2.0);

    let saved = |simulated: &SimulatedCharger| {
        simulated
            .writes()
            .iter()
            .filter(|(address, values)| *address == 0x8003 && values[..] == [0x55AA, 5])
            .count()
    };
    assert_eq!(saved(&simulated), 1);
    charger.change_program(0, &change).unwrap();
    assert_eq!(saved(&simulated), 1, "the same values are not stored again");
}

/// @relation(SAF-003, scope=function)
#[test]
fn values_outside_the_limits_are_refused() {
    let (simulated, mut charger) = charger(Access::Control);
    let none = ProgramChange::default;
    for (slot, change) in [
        (
            0,
            ProgramChange {
                charge_voltage: Some(4.5),
                ..none()
            },
        ),
        (
            0,
            ProgramChange {
                charge_voltage: Some(f64::NAN),
                ..none()
            },
        ),
        (
            2,
            ProgramChange {
                charge_voltage: Some(4.2),
                ..none()
            },
        ),
        (
            5,
            ProgramChange {
                charge_voltage: Some(1.4),
                ..none()
            },
        ),
        (
            0,
            ProgramChange {
                charge_current: Some(31.0),
                ..none()
            },
        ),
        (
            0,
            ProgramChange {
                charge_current: Some(-1.0),
                ..none()
            },
        ),
        (
            0,
            ProgramChange {
                cells: Some(13),
                ..none()
            },
        ),
        (
            0,
            ProgramChange {
                supply_voltage: Some(12.0),
                ..none()
            },
        ),
        (
            POWER_SLOT,
            ProgramChange {
                supply_voltage: Some(51.0),
                ..none()
            },
        ),
        (
            POWER_SLOT,
            ProgramChange {
                supply_current: Some(0.5),
                ..none()
            },
        ),
        (
            POWER_SLOT,
            ProgramChange {
                charge_current: Some(2.0),
                ..none()
            },
        ),
    ] {
        assert!(
            matches!(charger.change_program(slot, &change), Err(Error::Invalid(_))),
            "{slot}: {change:?}"
        );
    }
    assert!(matches!(charger.change_program(20, &none()), Err(Error::EmptySlot(20))));
    assert!(only_selected(&simulated));
}

/// @relation(PSU-001, scope=function)
#[test]
fn works_as_a_power_supply() {
    let (simulated, mut charger) = charger(Access::Control);
    let change = ProgramChange {
        supply_voltage: Some(12.0),
        supply_current: Some(2.0),
        ..ProgramChange::default()
    };
    charger.change_program(POWER_SLOT, &change).unwrap();
    simulated.connect_load(Some(10.0)).unwrap();
    charger.start_power_supply(POWER_SLOT, 12.0, 2.0).unwrap();
    let values = charger.measure().unwrap();
    assert!(close(values.output_voltage, 12.0) && close(values.current, 1.2));
    // Too much load: the current is limited, and the voltage falls.
    simulated.connect_load(Some(3.0)).unwrap();
    let values = charger.measure().unwrap();
    assert!(close(values.output_voltage, 6.0) && close(values.current, 2.0));
    charger.stop().unwrap();
    assert_eq!(charger.measure().unwrap().output_voltage, 0.0);
}

/// @relation(SAF-004, scope=function)
#[test]
fn power_supply_needs_the_expected_values_and_no_auto_start() {
    let (simulated, mut charger) = charger(Access::Control);
    let error = charger.start_power_supply(POWER_SLOT, 12.0, 15.0).unwrap_err();
    assert!(only_selected(&simulated));
    assert_eq!(
        error.to_string(),
        "the program is set to 5.000 V and 15.00 A, not to 12.000 V and 15.00 A"
    );
    let change = ProgramChange {
        supply_auto_start: Some(true),
        ..ProgramChange::default()
    };
    assert!(
        charger
            .change_program(POWER_SLOT, &change)
            .unwrap()
            .power_supply
            .auto_start
    );
    assert!(charger
        .start_power_supply(POWER_SLOT, 5.0, 15.0)
        .unwrap_err()
        .to_string()
        .contains("Auto start"));
    assert!(!charger.status().unwrap().running);
}

#[test]
fn nothing_is_changed_or_started_while_a_program_runs() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(3, 3.7, 5.0).unwrap();
    let request = StartRequest::new(Operation::Charge, 0, Chemistry::LiPo);
    charger.start(&request).unwrap();
    assert!(matches!(charger.start(&request), Err(Error::Running)));
    assert!(matches!(charger.program(1), Err(Error::Running)));
    assert!(matches!(
        charger.change_program(1, &ProgramChange::default()),
        Err(Error::Running)
    ));
    assert!(charger.status().unwrap().running);
}

/// The charger goes on without USB, so a new connection must be able to stop
/// it at once.
///
/// @relation(SAF-005, scope=function)
#[test]
fn stops_after_a_lost_connection() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(3, 3.7, 5.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap();
    simulated.set_connected(false);
    assert!(matches!(charger.stop(), Err(Error::Usb(_))));
    simulated.set_connected(true);
    let mut again = Charger::new(simulated.clone(), Access::Control).unwrap();
    assert!(again.status().unwrap().running);
    again.stop().unwrap();
    assert!(!again.status().unwrap().running);
}

/// Puts other packets before each answer, and changes the device ID.
struct Disturbed {
    inner: SimulatedCharger,
    device_id: Option<u8>,
    noise: Option<Packet>,
}

impl Transport for Disturbed {
    fn send(&mut self, packet: &Packet) -> Result<()> {
        let mut log = [0; 64];
        log[..2].copy_from_slice(&[0x40, 0x10]);
        self.noise = Some(log);
        self.inner.send(packet)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        if let Some(noise) = self.noise.take() {
            return Ok(Some(noise));
        }
        let mut packet = self.inner.receive(timeout)?;
        if let (Some(packet), Some(id)) = (&mut packet, self.device_id) {
            // Answer to the read of the device registers.
            if packet[3] == 24 {
                packet[5] = id;
            }
        }
        Ok(packet)
    }
}

#[test]
fn log_packets_in_between_are_skipped() {
    let simulated = SimulatedCharger::x12();
    let mut charger = Charger::new(
        Disturbed {
            inner: simulated,
            device_id: None,
            noise: None,
        },
        Access::Browse,
    )
    .unwrap();
    assert_eq!(charger.programs().unwrap().len(), 11);
}

/// @relation(SAF-003, scope=function)
#[test]
fn unknown_models_can_only_be_read() {
    let disturbed = Disturbed {
        inner: SimulatedCharger::x12(),
        device_id: Some(99),
        noise: None,
    };
    let mut charger = Charger::new(disturbed, Access::Control).unwrap();
    let request = StartRequest::new(Operation::Charge, 0, Chemistry::LiPo);
    charger.measure().unwrap();
    assert!(matches!(charger.start(&request), Err(Error::UnknownModel(99))));
    charger.assume_model(Model::X6).unwrap();
    assert_eq!(charger.ratings().unwrap().cells, 6);
    charger.start(&request).unwrap();
    assert!(charger.assume_model(Model::X12).is_err());
}

#[test]
fn simulated_batteries_must_be_possible() {
    let simulated = SimulatedCharger::x12();
    for (cells, voltage, capacity) in [
        (0, 3.7, 1.0),
        (13, 3.7, 1.0),
        (1, f64::NAN, 1.0),
        (1, 3.7, 0.0),
        (1, 3.7, 1e300),
    ] {
        assert!(simulated.connect_battery(cells, voltage, capacity).is_err());
    }
    assert!(simulated.connect_load(Some(0.0)).is_err());
}

#[test]
fn silence_is_a_timeout() {
    struct Silent(SimulatedCharger, bool);
    impl Transport for Silent {
        fn send(&mut self, packet: &Packet) -> Result<()> {
            if self.1 {
                Ok(())
            } else {
                self.0.send(packet)
            }
        }
        fn receive(&mut self, timeout: Duration) -> Result<Option<Packet>> {
            self.0.receive(timeout)
        }
    }
    assert!(matches!(
        Charger::new(Silent(SimulatedCharger::x12(), true), Access::ReadOnly),
        Err(Error::Timeout)
    ));
}

/// @relation(CHG-001, scope=function)
#[test]
fn balancing_takes_a_while_and_ends() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(4, 3.7, 2.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Balance, 0, Chemistry::LiPo))
        .unwrap();
    simulated.advance(Duration::from_secs(10));
    assert!(charger.status().unwrap().running);
    simulated.advance(Duration::from_secs(100));
    assert!(!charger.status().unwrap().running);
}

#[test]
fn any_time_can_pass_in_the_simulation() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.advance(Duration::MAX);
    charger.start_power_supply(POWER_SLOT, 5.0, 15.0).unwrap();
    simulated.advance(Duration::MAX);
    assert!(charger.status().unwrap().running);
}

/// The programs of an X12 allow everything, whatever the chemistry.
///
/// @relation(SAF-002, scope=function)
#[test]
fn refuses_operations_the_chemistry_does_not_have() {
    let (simulated, mut charger) = charger(Access::Control);
    simulated.connect_battery(6, 2.0, 5.0).unwrap();
    for (operation, slot, chemistry) in [
        (Operation::Storage, 8, Chemistry::Lead),
        (Operation::Balance, 8, Chemistry::Lead),
        (Operation::Balance, 5, Chemistry::NiMh),
        (Operation::Storage, 7, Chemistry::NiZn),
    ] {
        let error = charger
            .start(&StartRequest::new(operation, slot, chemistry))
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("the program does not allow the operation {operation}")
        );
    }
    assert!(only_selected(&simulated));
}

/// A connection on which something goes wrong: the function gets each packet
/// and returns what really reaches the charger.
struct Faulty<F> {
    inner: SimulatedCharger,
    pass: F,
}

impl<F: FnMut(&mut SimulatedCharger, Packet) -> Option<Packet> + Send> Transport for Faulty<F> {
    fn send(&mut self, packet: &Packet) -> Result<()> {
        match (self.pass)(&mut self.inner, *packet) {
            Some(packet) => self.inner.send(&packet),
            None => Ok(()),
        }
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        self.inner.receive(timeout)
    }
}

fn faulty(
    pass: impl FnMut(&mut SimulatedCharger, Packet) -> Option<Packet> + Send + 'static,
) -> (SimulatedCharger, Charger) {
    let simulated = SimulatedCharger::x12();
    let inner = simulated.clone();
    let charger = Charger::new(Faulty { inner, pass }, Access::Control).unwrap();
    (simulated, charger)
}

/// Function, first register and number of registers.
fn request(packet: &Packet) -> (u8, u16, u16) {
    let word = |at: usize| u16::from_be_bytes([packet[at], packet[at + 1]]);
    (packet[2], word(3), word(5))
}

const ORDER_TO_STOP: (u8, u16, u16) = (0x10, 0x8002, 3);
const ORDER_TO_SAVE: (u8, u16, u16) = (0x10, 0x8003, 2);

fn start_with_battery(simulated: &SimulatedCharger, charger: &mut Charger) {
    simulated.connect_battery(3, 3.7, 5.0).unwrap();
    charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap();
}

/// @relation(SAF-005, scope=function)
#[test]
fn an_ignored_stop_is_an_error() {
    let (simulated, mut charger) = faulty(|_, mut packet| {
        if request(&packet) == ORDER_TO_STOP {
            // The charger confirms the write, but the order is not unlocked.
            packet[10..12].fill(0);
        }
        Some(packet)
    });
    start_with_battery(&simulated, &mut charger);
    assert!(matches!(charger.stop(), Err(Error::StillRunning)));
}

/// @relation(SAF-005, scope=function)
#[test]
fn a_lost_stop_is_sent_again() {
    let mut lost = false;
    let (simulated, mut charger) = faulty(move |_, packet| {
        let lose = request(&packet) == ORDER_TO_STOP && !lost;
        lost |= lose;
        (!lose).then_some(packet)
    });
    start_with_battery(&simulated, &mut charger);
    charger.stop().unwrap();
    assert!(!charger.status().unwrap().running);
}

/// Another program selects the power supply while the program for LiPo is
/// read. Without a check, its values would count as those of slot 0.
///
/// @relation(SAF-002, SAF-006, scope=function)
#[test]
fn notices_when_somebody_else_selects_a_program() {
    let (simulated, mut charger) = faulty(|charger, packet| {
        if request(&packet).1 == 0x8C00 {
            let mut other = [0; 64];
            other[..11].copy_from_slice(&[11, 0x30, 0x10, 0x80, 0x01, 0, 1, 2, 0, POWER_SLOT, 0]);
            charger.send(&other).unwrap();
            charger.receive(Duration::ZERO).unwrap();
        }
        Some(packet)
    });
    let error = charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "unexpected answer from the charger: the charger switched from slot 0 to 9 while it was read"
    );
    assert!(only_selected(&simulated));
}

/// @relation(CHG-003, scope=function)
#[test]
fn a_change_that_was_not_stored_is_dropped() {
    let (_, mut charger) = faulty(|_, packet| (request(&packet) != ORDER_TO_SAVE).then_some(packet));
    let change = ProgramChange {
        charge_current: Some(5.0),
        ..ProgramChange::default()
    };
    assert!(matches!(charger.change_program(0, &change), Err(Error::Timeout)));
    assert_eq!(charger.program(0).unwrap().charge_current, 2.0);
}

/// The connection is lost between the change and the order to store it.
///
/// @relation(CHG-003, SAF-002, scope=function)
#[test]
fn a_new_connection_does_not_see_changes_that_were_not_stored() {
    let (simulated, mut charger) = faulty(|charger, packet| {
        if request(&packet) == ORDER_TO_SAVE {
            charger.set_connected(false);
        }
        Some(packet)
    });
    let change = ProgramChange {
        charge_current: Some(5.0),
        ..ProgramChange::default()
    };
    assert!(matches!(charger.change_program(0, &change), Err(Error::Usb(_))));
    simulated.set_connected(true);
    let mut again = Charger::new(simulated.clone(), Access::Control).unwrap();
    assert_eq!(again.program(0).unwrap().charge_current, 2.0);
}

/// @relation(CHG-003, scope=function)
#[test]
fn a_change_counts_if_only_the_answer_was_lost() {
    let (_, mut charger) = faulty(|charger, packet| {
        if request(&packet) != ORDER_TO_SAVE {
            return Some(packet);
        }
        charger.send(&packet).unwrap();
        charger.receive(Duration::ZERO).unwrap();
        None
    });
    let change = ProgramChange {
        charge_current: Some(5.0),
        ..ProgramChange::default()
    };
    assert_eq!(charger.change_program(0, &change).unwrap().charge_current, 5.0);
}

/// The values may have been set on the charger itself.
///
/// @relation(SAF-003, scope=function)
#[test]
fn a_stored_program_outside_the_limits_does_not_start() {
    let (simulated, mut charger) = charger(Access::Control);
    let write = |packet: &[u8]| {
        let mut padded = [0; 64];
        padded[..packet.len()].copy_from_slice(packet);
        let mut simulated = simulated.clone();
        simulated.send(&padded).unwrap();
        simulated.receive(Duration::ZERO).unwrap();
    };
    // 4.5 V per cell (0x1194) at byte 80 of the first program, then save it.
    write(&[10, 0x30, 0x10, 0x8C, 40, 0, 1, 2, 0x11, 0x94]);
    write(&[12, 0x30, 0x10, 0x80, 0x03, 0, 2, 4, 0x55, 0xAA, 0, 5]);
    let error = charger
        .start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the charge voltage must be from 3.85 to 4.35 V, not 4.5"
    );
    assert!(!charger.status().unwrap().running);
}
