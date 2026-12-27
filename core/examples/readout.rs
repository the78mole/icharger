//! Shows a connected charger. Only reads, nothing is written.
//!
//! `cargo run --example readout`

use icharger::{Access, Charger};

fn main() -> icharger::Result<()> {
    let mut charger = Charger::open(Access::ReadOnly)?;
    let info = charger.info().clone();
    println!(
        "{} (device ID {}), firmware {}",
        info.model.name(),
        info.device_id,
        info.firmware
    );
    println!("{:#?}", charger.status()?);
    println!("{:#?}", charger.measure()?);
    println!("{:#?}", charger.input_limits()?);
    println!("programs in slots {:?}", charger.slots()?);
    Ok(())
}
