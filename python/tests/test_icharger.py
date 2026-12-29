"""Tests of the Python bindings with the simulated charger.

The behaviour itself is tested in core/tests.

@relation(API-001, scope=file)
"""

import threading

import icharger
import pytest


@pytest.fixture
def simulated() -> icharger.SimulatedCharger:
    return icharger.SimulatedCharger()


def test_charges_a_battery(simulated):
    simulated.connect_battery(6, 3.7, 5.0)
    with icharger.Charger.simulated(simulated, "control") as charger:
        assert charger.info.model == "iCharger X12"
        assert charger.ratings.supply_voltage == (2.0, 50.0)
        charger.start("charge", slot=0, chemistry="LiPo", cells=6)
        assert charger.status().running
        values = charger.measure()
        assert values.current == pytest.approx(2.0)
        assert values.power == pytest.approx(values.output_voltage * 2.0)
        simulated.advance(3 * 3600)
        assert not charger.status().running
        assert charger.measure().cell_voltages[0] == pytest.approx(4.2, abs=0.02)


def test_changes_a_program_and_works_as_a_power_supply(simulated):
    charger = icharger.Charger.simulated(simulated, "control")
    program = charger.change_program(9, supply_voltage=12.0, supply_current=2.0)
    assert (program.chemistry, program.supply_voltage) == ("Power", 12.0)
    charger.start_power_supply(9, 12.0, 2.0)
    assert charger.measure().output_voltage == pytest.approx(12.0)
    charger.stop()
    assert not charger.status().running


def test_lists_slots_and_programs(simulated):
    charger = icharger.Charger.simulated(simulated, "browse")
    assert charger.slots() == list(range(11))
    assert [program.name for program in charger.programs()][:2] == ["LiPo", "LiIo"]
    assert "chemistry=" in repr(charger.program(0))


def test_only_reads_by_default(simulated):
    charger = icharger.Charger.simulated(simulated)
    charger.measure()
    with pytest.raises(icharger.ChargerError, match="control access"):
        charger.stop()


def test_errors(simulated):
    charger = icharger.Charger.simulated(simulated, "control")
    with pytest.raises(icharger.ChargerError, match="for LiPo, not for LiFe"):
        charger.start("charge", 0, "LiFe")
    charger.start("charge", 0, "LiPo")
    assert charger.status().error == "battery connection check failed (1300)"
    for call in (
        lambda: charger.start("explode", 0, "LiPo"),
        lambda: charger.start("charge", 0, "Water"),
        lambda: charger.assume_model("X99"),
        lambda: icharger.Charger.simulated(simulated, "everything"),
        lambda: simulated.advance(-1),
    ):
        with pytest.raises(ValueError):
            call()
    simulated.set_connected(False)
    with pytest.raises(icharger.ChargerConnectionError):
        charger.status()


def test_closed_connection(simulated):
    with icharger.Charger.simulated(simulated) as charger:
        pass
    with pytest.raises(icharger.ChargerConnectionError, match="closed"):
        charger.measure()


def test_several_threads_share_a_charger(simulated):
    charger = icharger.Charger.simulated(simulated, "browse")
    names = []

    def read(slot: int) -> None:
        names.extend(charger.program(slot).name for _ in range(20))

    threads = [threading.Thread(target=read, args=(slot,)) for slot in (0, 2)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    assert sorted(names) == ["LiFe"] * 20 + ["LiPo"] * 20


def test_no_charger_connected():
    if icharger.list_devices():
        pytest.skip("a charger is connected")
    with pytest.raises(icharger.ChargerConnectionError, match="no iCharger found"):
        icharger.Charger.open()
    with pytest.raises(icharger.ChargerConnectionError, match="no iCharger found"):
        icharger.force_stop()
