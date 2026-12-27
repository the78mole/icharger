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
    assert_eq!(charger.programs().unwrap().len(), 10);
    assert!(charger.stop().is_err());
    assert!(charger.change_program(0, &ProgramChange::default()).is_err());
    assert!(simulated
        .writes()
        .iter()
        .all(|(address, values)| *address == 0x8001 && values.len() == 1));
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
    assert!(simulated.writes().iter().all(|(address, _)| *address == 0x8001));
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
    assert_eq!(charger.status().unwrap().error, None);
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
            .filter(|(_, values)| values.last() == Some(&5) && values.len() == 4)
            .count()
    };
    assert_eq!(saved(&simulated), 1);
    charger.change_program(0, &change).unwrap();
    assert_eq!(saved(&simulated), 1, "the same values are not stored again");
}

/// @relation(SAF-003, scope=function)
#[test]
fn values_outside_the_limits_are_refused() {
    let (_, mut charger) = charger(Access::Control);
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
    charger.modify_running(24.0, 2.0).unwrap();
    let values = charger.measure().unwrap();
    assert!(close(values.output_voltage, 20.0) && close(values.current, 2.0));
    assert!(charger.modify_running(60.0, 2.0).is_err());
    charger.stop().unwrap();
    assert_eq!(charger.measure().unwrap().output_voltage, 0.0);
    assert!(charger.modify_running(12.0, 2.0).is_err());
}

/// @relation(SAF-004, scope=function)
#[test]
fn power_supply_needs_the_expected_values_and_no_auto_start() {
    let (_, mut charger) = charger(Access::Control);
    let error = charger.start_power_supply(POWER_SLOT, 12.0, 15.0).unwrap_err();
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
    assert_eq!(charger.programs().unwrap().len(), 10);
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
    for (cells, voltage, capacity) in [(0, 3.7, 1.0), (13, 3.7, 1.0), (1, f64::NAN, 1.0), (1, 3.7, 0.0)] {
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
