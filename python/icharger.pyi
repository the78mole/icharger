"""Driver for Junsi iCharger X6 and X12 battery chargers over USB.

All values are in V, A, W, Ah, Ω, °C and s.
"""

from types import TracebackType
from typing import Literal, final

__all__ = [
    "Charger",
    "ChargerConnectionError",
    "ChargerError",
    "DeviceInfo",
    "InputLimits",
    "Measurement",
    "Program",
    "Ratings",
    "SimulatedCharger",
    "Status",
    "force_stop",
    "list_devices",
]

#: Each level includes the ones before.
#:
#: - ``read-only``: only reads registers
#: - ``browse``: also selects programs to read them
#: - ``control``: also changes, starts and stops programs
_Access = Literal["read-only", "browse", "control"]
_Operation = Literal["charge", "storage", "discharge", "cycle", "balance"]
#: ``User`` is a lithium battery with voltages of one's own.
_Chemistry = Literal["LiPo", "LiIon", "LiFe", "LiHV", "LTO", "NiMH", "NiCd", "NiZn", "Pb", "Power", "User"]

class ChargerError(Exception):
    """The charger or this library refused a request."""

class ChargerConnectionError(ChargerError):
    """The charger cannot be reached, is already in use or did not answer.

    If it did not answer, it may still have carried out the request.
    """

@final
class DeviceInfo:
    device_id: int
    model: str
    serial: str
    firmware: str
    hardware: int

@final
class Ratings:
    """What the manufacturer allows. Pairs are the lowest and highest value."""

    cells: int
    current: tuple[float, float]
    charge_power: float
    discharge_power: float
    supply_voltage: tuple[float, float]
    supply_current: tuple[float, float]

@final
class Status:
    running: bool
    #: The last error. It may be an old one, even while a program runs.
    error_code: int | None
    error: str | None
    #: The charger waits for an answer to a question on its display.
    dialog: bool
    #: Codes without a documented meaning.
    run_code: int
    control_code: int

@final
class Measurement:
    """Values read within a few milliseconds, not strictly at the same moment."""

    #: Time since the start in ms. An X12 counts in steps of 1000.
    timestamp: int
    input_voltage: float
    output_voltage: float
    #: Positive into the battery.
    current: float
    power: float
    #: Charge moved since the start.
    capacity: float
    internal_temperature: float
    #: ``None`` without a sensor. The X12 then reports 0, so exactly 0 is also
    #: taken for no sensor.
    external_temperature: float | None
    cell_voltages: list[float]
    cell_resistances: list[float]

@final
class InputLimits:
    """Limits for the source that feeds the charger, set on the charger itself."""

    min_voltage: float
    max_current: float
    max_power: float

@final
class Program:
    slot: int
    name: str
    #: A ``_Chemistry`` or "unknown".
    chemistry: str
    #: ``None`` if the charger detects the number.
    cells: int | None
    capacity: float | None
    #: What :meth:`Charger.start` accepts, empty for a power supply.
    operations: list[str]
    charge_current: float
    discharge_current: float
    #: Volts per cell, ``None`` if the chemistry has no such setting.
    charge_voltage: float | None
    storage_voltage: float | None
    discharge_voltage: float | None
    #: The rest is only used by programs with the chemistry "Power".
    supply_voltage: float
    supply_current: float
    supply_auto_start: bool

@final
class SimulatedCharger:
    """An X12 without hardware. Time only passes with :meth:`advance`."""

    def __new__(cls) -> SimulatedCharger: ...
    def connect_battery(self, cells: int, cell_voltage: float, capacity: float) -> None: ...
    def disconnect_battery(self) -> None: ...
    def connect_load(self, ohms: float | None) -> None: ...
    def advance(self, seconds: float) -> None: ...
    def fail(self, number: int) -> None:
        """Ends the program with an error, by its number in the manual."""

    def set_connected(self, connected: bool) -> None:
        """Pulls or plugs the USB cable. The program goes on without it."""

@final
class Charger:
    """An iCharger with one output.

    Closing the connection does not stop the charger. It goes on with what it
    does, so call :meth:`stop` first.

    Only one connection to a charger can be open at a time, see
    :func:`force_stop`.
    """

    @staticmethod
    def open(access: _Access = "read-only", path: str | None = None) -> Charger:
        """Opens the charger at a path from :func:`list_devices`, or the only one."""

    @staticmethod
    def simulated(simulated: SimulatedCharger, access: _Access = "read-only") -> Charger: ...
    def close(self) -> None: ...
    def __enter__(self) -> Charger: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_value: BaseException | None,
        traceback: TracebackType | None,
        /,
    ) -> None: ...
    @property
    def info(self) -> DeviceInfo: ...
    @property
    def ratings(self) -> Ratings | None:
        """``None`` for an unknown model."""

    def assume_model(self, model: Literal["X6", "X12"]) -> None:
        """Sets the model if the library does not know the device ID yet."""

    def status(self) -> Status: ...
    def measure(self) -> Measurement: ...
    def input_limits(self) -> InputLimits: ...
    def slots(self) -> list[int]:
        """Slots with a program, in the order of the display."""

    def program(self, slot: int) -> Program: ...
    def programs(self) -> list[Program]: ...
    def change_program(
        self,
        slot: int,
        *,
        charge_current: float | None = None,
        discharge_current: float | None = None,
        charge_voltage: float | None = None,
        storage_voltage: float | None = None,
        discharge_voltage: float | None = None,
        cells: int | None = None,
        supply_voltage: float | None = None,
        supply_current: float | None = None,
        supply_auto_start: bool | None = None,
    ) -> Program:
        """Changes a program and stores it in the charger for good."""

    def start(self, operation: _Operation, slot: int, chemistry: _Chemistry, cells: int | None = None) -> None:
        """Starts a program with a battery.

        Refuses a program for another chemistry or number of cells. The charger
        checks the battery itself, so ask :meth:`status` whether it runs. After
        a :class:`ChargerConnectionError` it may run, so look before starting
        again.
        """

    def start_power_supply(self, slot: int, voltage: float, current: float) -> None:
        """Starts a program with the chemistry "Power".

        Voltage and current must be those of the program.
        """

    def stop(self) -> None:
        """Stops whatever runs and waits until the charger reports that.

        Without a load, the voltage at the output then falls only slowly.
        """

def list_devices() -> list[str]:
    """Paths of all chargers on USB."""

def force_stop(path: str | None = None) -> None:
    """Stops a charger even if another program uses it.

    That program is not told, so it may start the charger again.
    """
