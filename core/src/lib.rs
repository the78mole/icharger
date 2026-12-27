//! Driver for Junsi iCharger X6 and X12 battery chargers over USB.
//!
//! [`Charger`] reads measurements and programs, starts and stops them. It
//! talks to the instrument through a [`Transport`]: [`HidTransport`] for a
//! real charger, [`SimulatedCharger`] for tests without one.
//!
//! ```
//! use icharger::{Access, Charger, Chemistry, Operation, SimulatedCharger, StartRequest};
//!
//! # fn main() -> icharger::Result<()> {
//! let simulated = SimulatedCharger::x12();
//! simulated.connect_battery(6, 3.7, 5.0)?;
//! let mut charger = Charger::new(simulated, Access::Control)?;
//! charger.start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo))?;
//! println!("{:.2} A", charger.measure()?.current);
//! charger.stop()?;
//! # Ok(())
//! # }
//! ```

mod charger;
mod error;
mod frame;
#[cfg(feature = "hid")]
mod hid;
mod model;
mod program;
mod registers;
mod simulator;
mod transport;

#[cfg(feature = "hid")]
pub use charger::force_stop;
pub use charger::{Access, Charger, DeviceInfo, InputLimits, Measurement, Operation, StartRequest, Status};
pub use error::{Error, Result, RunError};
#[cfg(feature = "hid")]
pub use hid::{list_devices, HidTransport};
pub use model::{Model, Ratings};
pub use program::{Chemistry, PowerSupplySettings, Program, ProgramChange};
pub use simulator::SimulatedCharger;
pub use transport::{Packet, Transport, PACKET_SIZE};
