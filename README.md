# icharger

> 🇩🇪 Deutsche Fassung: [README_de.md](README_de.md)

[![Build](https://github.com/the78mole/icharger/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/the78mole/icharger/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/the78mole/icharger?label=release)](https://github.com/the78mole/icharger/releases/latest)
[![GitHub Pages](https://img.shields.io/github/deployments/the78mole/icharger/github-pages?label=pages)](https://the78mole.github.io/icharger/)
[![License: MIT](https://img.shields.io/github/license/the78mole/icharger)](LICENSE)
[![Renovate](https://img.shields.io/badge/renovate-enabled-brightgreen.svg)](https://renovatebot.com)

Driver for Junsi iCharger battery chargers of the X series over USB, for Rust
and Python. It reads measurements, manages programs, starts and stops
charging, and uses the charger as a power supply.

**Status:** In development. Checked on an X12: reading, changing a program, and
starting and stopping the power supply at 5 V without a load. **Charging and all
other operations with a battery were not tried on a real charger yet.** The X6
is prepared, but not tested.

> [!WARNING]
> Lithium batteries can catch fire when they are charged with wrong settings.
> Never leave them alone while charging. The charger goes on with what it does
> when the program ends or USB is lost, so stop it first.

## Python

Every [release](https://github.com/the78mole/icharger/releases/latest) contains
packages for Linux, Windows and macOS, for Python 3.10 or newer:

```sh
pip install icharger-<version>-<platform>.whl
```

```python
import icharger

# Only reads.
with icharger.Charger.open() as charger:
    print(charger.info.model, charger.info.firmware)
    print(charger.measure().input_voltage, "V")

# "browse" also selects programs to read them, "control" may do everything.
with icharger.Charger.open("control") as charger:
    for program in charger.programs():
        print(program.slot, program.name, program.chemistry, program.charge_current)
    charger.start("charge", slot=0, chemistry="LiPo", cells=6)
    print(charger.status())
    charger.stop()
```

Without a charger, the simulated one helps:

```python
simulated = icharger.SimulatedCharger()
simulated.connect_battery(cells=6, cell_voltage=3.7, capacity=5.0)
charger = icharger.Charger.simulated(simulated, "control")
charger.start("charge", slot=0, chemistry="LiPo")
simulated.advance(3600)
print(charger.measure())
```

As a power supply, the charger uses a program of the type "Power". Voltage and
current are stored in it, and starting asks for them again:

```python
charger.change_program(9, supply_voltage=12.0, supply_current=2.0)
charger.start_power_supply(9, voltage=12.0, current=2.0)
```

## Rust

```toml
[dependencies]
icharger = { git = "https://github.com/the78mole/icharger" }
```

```rust
use icharger::{Access, Charger, Chemistry, Operation, StartRequest};

let mut charger = Charger::open(Access::Control)?;
charger.start(&StartRequest::new(Operation::Charge, 0, Chemistry::LiPo).cells(6))?;
println!("{:.2} A", charger.measure()?.current);
charger.stop()?;
```

Without the feature `hid`, the library contains only the simulated charger.

## What the library checks

- A program only starts if it is made for the chemistry you name, and not if
  it is set to another number of cells.
- The power supply only starts if the program has the voltage and current you
  name, and if it does not switch on by itself after a power failure.
- Values outside the ratings of the model or the range of the chemistry are
  refused.
- An unknown model can only be read.
- Stopping waits until the charger reports that it has stopped, and fails
  otherwise. Without a load, the voltage at the output then falls only slowly.
- Only one connection to a charger can be open at a time. To stop a charger that
  another program uses, call `icharger.force_stop()`. Programs that do not use
  this library, such as DataExplorer, do not know this lock. Close them first.
  On Windows and macOS, the lock only works among programs of the same user.

The charger checks the connected battery itself after the start. So ask
`status()` whether the program really runs.

## Access on Linux

If opening fails with "Permission denied", allow it with a file
`/etc/udev/rules.d/70-icharger.rules`:

```text
KERNEL=="hidraw*", ATTRS{idVendor}=="0483", ATTRS{idProduct}=="5751", TAG+="uaccess"
```

Then run `sudo udevadm control --reload` and plug the charger in again.

## Layout

| Path | Content |
| --- | --- |
| [`core`](core) | Library in Rust with the simulated charger |
| [`python`](python) | Package for Python |
| [`docs/protocol.md`](docs/protocol.md) | Protocol of the charger and how it is known |
| [`req`](req) | Requirements as StrictDoc documents |
| [`tools`](tools) | Overview page, licenses and version for the workflow |
| [`tests`](tests) | Tests for the tools |

[CONTRIBUTING.md](CONTRIBUTING.md) describes how to build it.

## Versions and releases

Every push to `main` results in a new version. The workflow
[`Build`](.github/workflows/build.yml) computes it from the commit messages
since the last tag:

| Commit message | Effect | Example |
| --- | --- | --- |
| contains `!:` or `BREAKING CHANGE:` | first number | 1.4.2 becomes 2.0.0 |
| contains `feat:` or `feat(scope):` | middle number | 1.4.2 becomes 1.5.0 |
| anything else | last number | 1.4.2 becomes 1.4.3 |

It creates a release with the packages for Python and the requirements in one
file, and publishes the [overview page](https://the78mole.github.io/icharger/)
with requirements, test report and coverage. For a pull request, it builds
everything but publishes nothing.

## Contributing

Bug reports, feature requests and pull requests are welcome, see
[CONTRIBUTING.md](CONTRIBUTING.md). Please report security vulnerabilities as
described in [SECURITY.md](SECURITY.md).

## License

icharger is licensed under the [MIT License](LICENSE). It is not affiliated
with Junsi.
