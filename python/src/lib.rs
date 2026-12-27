//! Python bindings of the crate `icharger`. The types are described in
//! `icharger.pyi`.
//!
//! @relation(API-001, scope=file)

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use ::icharger as core;
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;

create_exception!(
    icharger,
    ChargerError,
    PyException,
    "The charger or this library refused a request."
);
create_exception!(
    icharger,
    ChargerConnectionError,
    ChargerError,
    "The charger cannot be reached."
);

fn error(error: core::Error) -> PyErr {
    let text = error.to_string();
    match error {
        core::Error::NotFound
        | core::Error::SeveralFound(_)
        | core::Error::InUse(_)
        | core::Error::Usb(_)
        | core::Error::Timeout => ChargerConnectionError::new_err(text),
        _ => ChargerError::new_err(text),
    }
}

fn access(name: &str) -> PyResult<core::Access> {
    [core::Access::ReadOnly, core::Access::Browse, core::Access::Control]
        .into_iter()
        .find(|access| access.to_string() == name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown access: {name}")))
}

fn operation(name: &str) -> PyResult<core::Operation> {
    use core::Operation::*;
    [Charge, Storage, Discharge, Cycle, Balance]
        .into_iter()
        .find(|operation| operation.to_string() == name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown operation: {name}")))
}

fn chemistry(name: &str) -> PyResult<core::Chemistry> {
    core::Chemistry::from_name(name).ok_or_else(|| PyValueError::new_err(format!("unknown chemistry: {name}")))
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct DeviceInfo {
    device_id: u16,
    model: String,
    serial: String,
    firmware: String,
    hardware: u16,
}

impl From<&core::DeviceInfo> for DeviceInfo {
    fn from(info: &core::DeviceInfo) -> DeviceInfo {
        DeviceInfo {
            device_id: info.device_id,
            model: info.model.name().into(),
            serial: info.serial.clone(),
            firmware: info.firmware.clone(),
            hardware: info.hardware,
        }
    }
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct Ratings {
    cells: u8,
    current: (f64, f64),
    charge_power: f64,
    discharge_power: f64,
    supply_voltage: (f64, f64),
    supply_current: (f64, f64),
}

impl From<core::Ratings> for Ratings {
    fn from(ratings: core::Ratings) -> Ratings {
        Ratings {
            cells: ratings.cells,
            current: ratings.current.into_inner(),
            charge_power: ratings.charge_power,
            discharge_power: ratings.discharge_power,
            supply_voltage: ratings.supply_voltage.into_inner(),
            supply_current: ratings.supply_current.into_inner(),
        }
    }
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct Status {
    running: bool,
    error_code: Option<u16>,
    error: Option<String>,
    dialog: bool,
    run_code: u16,
    control_code: u16,
}

impl From<core::Status> for Status {
    fn from(status: core::Status) -> Status {
        Status {
            running: status.running,
            error_code: status.error.map(|error| error.code),
            error: status.error.map(|error| error.to_string()),
            dialog: status.dialog,
            run_code: status.run_code,
            control_code: status.control_code,
        }
    }
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct Measurement {
    timestamp: u32,
    input_voltage: f64,
    output_voltage: f64,
    current: f64,
    power: f64,
    capacity: f64,
    internal_temperature: f64,
    external_temperature: Option<f64>,
    cell_voltages: Vec<f64>,
    cell_resistances: Vec<f64>,
}

impl From<core::Measurement> for Measurement {
    fn from(values: core::Measurement) -> Measurement {
        Measurement {
            power: values.power(),
            timestamp: values.timestamp,
            input_voltage: values.input_voltage,
            output_voltage: values.output_voltage,
            current: values.current,
            capacity: values.capacity,
            internal_temperature: values.internal_temperature,
            external_temperature: values.external_temperature,
            cell_voltages: values.cell_voltages,
            cell_resistances: values.cell_resistances,
        }
    }
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct InputLimits {
    min_voltage: f64,
    max_current: f64,
    max_power: f64,
}

impl From<core::InputLimits> for InputLimits {
    fn from(limits: core::InputLimits) -> InputLimits {
        InputLimits {
            min_voltage: limits.min_voltage,
            max_current: limits.max_current,
            max_power: limits.max_power,
        }
    }
}

#[pyclass(frozen, get_all, module = "icharger")]
#[derive(Clone)]
struct Program {
    slot: u8,
    name: String,
    chemistry: String,
    cells: Option<u8>,
    capacity: Option<f64>,
    operations: Vec<String>,
    charge_current: f64,
    discharge_current: f64,
    charge_voltage: Option<f64>,
    storage_voltage: Option<f64>,
    discharge_voltage: Option<f64>,
    supply_voltage: f64,
    supply_current: f64,
    supply_auto_start: bool,
}

impl From<core::Program> for Program {
    fn from(program: core::Program) -> Program {
        Program {
            slot: program.slot,
            name: program.name,
            chemistry: program.chemistry.name().into(),
            cells: program.cells,
            capacity: program.capacity,
            operations: program.operations.iter().map(ToString::to_string).collect(),
            charge_current: program.charge_current,
            discharge_current: program.discharge_current,
            charge_voltage: program.charge_voltage,
            storage_voltage: program.storage_voltage,
            discharge_voltage: program.discharge_voltage,
            supply_voltage: program.power_supply.voltage,
            supply_current: program.power_supply.current,
            supply_auto_start: program.power_supply.auto_start,
        }
    }
}

/// `print(charger.measure())` shows the fields.
macro_rules! readable {
    ($($class:ident { $($field:ident),+ })+) => {$(
        #[pymethods]
        impl $class {
            fn __repr__(&self) -> String {
                let fields = [$(format!(concat!(stringify!($field), "={:?}"), self.$field)),+];
                format!(concat!(stringify!($class), "({})"), fields.join(", "))
            }
        }
    )+};
}

readable! {
    DeviceInfo { device_id, model, serial, firmware, hardware }
    Ratings { cells, current, charge_power, discharge_power, supply_voltage, supply_current }
    Status { running, error_code, error, dialog, run_code, control_code }
    Measurement {
        timestamp, input_voltage, output_voltage, current, power, capacity, internal_temperature,
        external_temperature, cell_voltages, cell_resistances
    }
    InputLimits { min_voltage, max_current, max_power }
    Program {
        slot, name, chemistry, cells, capacity, operations, charge_current, discharge_current, charge_voltage,
        storage_voltage, discharge_voltage, supply_voltage, supply_current, supply_auto_start
    }
}

#[pyclass(frozen, module = "icharger")]
struct Charger {
    /// `None` after closing.
    inner: Mutex<Option<core::Charger>>,
}

impl Charger {
    /// Other threads in Python go on while the charger answers.
    fn call<T: Send>(
        &self,
        py: Python<'_>,
        action: impl FnOnce(&mut core::Charger) -> core::Result<T> + Send,
    ) -> PyResult<T> {
        py.detach(|| {
            let mut inner = locked(&self.inner);
            let charger = inner
                .as_mut()
                .ok_or_else(|| ChargerConnectionError::new_err("the connection is closed"))?;
            action(charger).map_err(error)
        })
    }
}

#[pymethods]
impl Charger {
    #[staticmethod]
    #[pyo3(signature = (access = "read-only", path = None))]
    fn open(py: Python<'_>, access: &str, path: Option<&str>) -> PyResult<Charger> {
        let access = self::access(access)?;
        let charger = py.detach(|| match path {
            Some(path) => core::Charger::open_path(path, access),
            None => core::Charger::open(access),
        });
        Ok(Charger {
            inner: Mutex::new(Some(charger.map_err(error)?)),
        })
    }

    #[staticmethod]
    #[pyo3(signature = (simulated, access = "read-only"))]
    fn simulated(simulated: &SimulatedCharger, access: &str) -> PyResult<Charger> {
        let charger = core::Charger::new(simulated.inner.clone(), self::access(access)?).map_err(error)?;
        Ok(Charger {
            inner: Mutex::new(Some(charger)),
        })
    }

    fn close(&self, py: Python<'_>) {
        py.detach(|| *locked(&self.inner) = None);
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (*_exception))]
    fn __exit__(&self, py: Python<'_>, _exception: &Bound<'_, pyo3::types::PyTuple>) {
        self.close(py);
    }

    #[getter]
    fn info(&self, py: Python<'_>) -> PyResult<DeviceInfo> {
        self.call(py, |charger| Ok(charger.info().into()))
    }

    #[getter]
    fn ratings(&self, py: Python<'_>) -> PyResult<Option<Ratings>> {
        self.call(py, |charger| Ok(charger.ratings().map(Into::into)))
    }

    fn assume_model(&self, py: Python<'_>, model: &str) -> PyResult<()> {
        let model = match model {
            "X6" => core::Model::X6,
            "X12" => core::Model::X12,
            _ => return Err(PyValueError::new_err(format!("unknown model: {model}"))),
        };
        self.call(py, |charger| charger.assume_model(model))
    }

    fn status(&self, py: Python<'_>) -> PyResult<Status> {
        self.call(py, |charger| charger.status().map(Into::into))
    }

    fn measure(&self, py: Python<'_>) -> PyResult<Measurement> {
        self.call(py, |charger| charger.measure().map(Into::into))
    }

    fn input_limits(&self, py: Python<'_>) -> PyResult<InputLimits> {
        self.call(py, |charger| charger.input_limits().map(Into::into))
    }

    fn slots(&self, py: Python<'_>) -> PyResult<Vec<u32>> {
        // A list of u8 would become bytes in Python.
        self.call(py, |charger| Ok(charger.slots()?.into_iter().map(u32::from).collect()))
    }

    fn program(&self, py: Python<'_>, slot: u8) -> PyResult<Program> {
        self.call(py, |charger| charger.program(slot).map(Into::into))
    }

    fn programs(&self, py: Python<'_>) -> PyResult<Vec<Program>> {
        self.call(py, |charger| {
            Ok(charger.programs()?.into_iter().map(Into::into).collect())
        })
    }

    #[pyo3(signature = (slot, *, charge_current=None, discharge_current=None, charge_voltage=None,
        storage_voltage=None, discharge_voltage=None, cells=None, supply_voltage=None, supply_current=None,
        supply_auto_start=None))]
    #[allow(clippy::too_many_arguments)]
    fn change_program(
        &self,
        py: Python<'_>,
        slot: u8,
        charge_current: Option<f64>,
        discharge_current: Option<f64>,
        charge_voltage: Option<f64>,
        storage_voltage: Option<f64>,
        discharge_voltage: Option<f64>,
        cells: Option<u8>,
        supply_voltage: Option<f64>,
        supply_current: Option<f64>,
        supply_auto_start: Option<bool>,
    ) -> PyResult<Program> {
        let change = core::ProgramChange {
            charge_current,
            discharge_current,
            charge_voltage,
            storage_voltage,
            discharge_voltage,
            cells,
            supply_voltage,
            supply_current,
            supply_auto_start,
        };
        self.call(py, |charger| charger.change_program(slot, &change).map(Into::into))
    }

    #[pyo3(signature = (operation, slot, chemistry, cells = None))]
    fn start(&self, py: Python<'_>, operation: &str, slot: u8, chemistry: &str, cells: Option<u8>) -> PyResult<()> {
        let request = core::StartRequest {
            operation: self::operation(operation)?,
            slot,
            chemistry: self::chemistry(chemistry)?,
            cells,
        };
        self.call(py, |charger| charger.start(&request))
    }

    fn start_power_supply(&self, py: Python<'_>, slot: u8, voltage: f64, current: f64) -> PyResult<()> {
        self.call(py, |charger| charger.start_power_supply(slot, voltage, current))
    }

    fn stop(&self, py: Python<'_>) -> PyResult<()> {
        self.call(py, core::Charger::stop)
    }
}

/// A panic in one call must not block all later ones.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[pyclass(frozen, module = "icharger")]
struct SimulatedCharger {
    inner: core::SimulatedCharger,
}

#[pymethods]
impl SimulatedCharger {
    #[new]
    fn new() -> SimulatedCharger {
        SimulatedCharger {
            inner: core::SimulatedCharger::x12(),
        }
    }

    fn connect_battery(&self, cells: u8, cell_voltage: f64, capacity: f64) -> PyResult<()> {
        self.inner.connect_battery(cells, cell_voltage, capacity).map_err(error)
    }

    fn disconnect_battery(&self) {
        self.inner.disconnect_battery();
    }

    #[pyo3(signature = (ohms))]
    fn connect_load(&self, ohms: Option<f64>) -> PyResult<()> {
        self.inner.connect_load(ohms).map_err(error)
    }

    fn advance(&self, py: Python<'_>, seconds: f64) -> PyResult<()> {
        let time = Duration::try_from_secs_f64(seconds).map_err(|error| PyValueError::new_err(error.to_string()))?;
        py.detach(|| self.inner.advance(time));
        Ok(())
    }

    fn fail(&self, number: u8) {
        self.inner.fail(number);
    }

    fn set_connected(&self, connected: bool) {
        self.inner.set_connected(connected);
    }
}

#[pyfunction]
fn list_devices(py: Python<'_>) -> PyResult<Vec<String>> {
    py.detach(core::list_devices).map_err(error)
}

#[pyfunction]
#[pyo3(signature = (path = None))]
fn force_stop(py: Python<'_>, path: Option<&str>) -> PyResult<()> {
    py.detach(|| core::force_stop(path)).map_err(error)
}

#[pymodule]
fn icharger(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add("ChargerError", py.get_type::<ChargerError>())?;
    module.add("ChargerConnectionError", py.get_type::<ChargerConnectionError>())?;
    module.add_class::<Charger>()?;
    module.add_class::<SimulatedCharger>()?;
    module.add_class::<DeviceInfo>()?;
    module.add_class::<Ratings>()?;
    module.add_class::<Status>()?;
    module.add_class::<Measurement>()?;
    module.add_class::<InputLimits>()?;
    module.add_class::<Program>()?;
    module.add_function(wrap_pyfunction!(list_devices, module)?)?;
    module.add_function(wrap_pyfunction!(force_stop, module)?)
}
