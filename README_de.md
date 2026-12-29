# icharger

> 🇬🇧 English version: [README.md](README.md)

[![Build](https://github.com/the78mole/icharger/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/the78mole/icharger/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/the78mole/icharger?label=release)](https://github.com/the78mole/icharger/releases/latest)
[![GitHub Pages](https://img.shields.io/github/deployments/the78mole/icharger/github-pages?label=pages)](https://the78mole.github.io/icharger/)
[![Lizenz: MIT](https://img.shields.io/github/license/the78mole/icharger)](LICENSE)
[![Renovate](https://img.shields.io/badge/renovate-enabled-brightgreen.svg)](https://renovatebot.com)

Treiber für Ladegeräte der Reihe Junsi iCharger X über USB, für Rust und
Python. Er liest Messwerte, verwaltet Programme, startet und stoppt das Laden
und nutzt das Ladegerät als Netzteil.

**Stand:** In Entwicklung. An einem X12 geprüft: Lesen, ein Programm ändern sowie das
Netzteil mit 5 V ohne Last starten und stoppen. **Laden und alles andere mit
einem Akku ist an einem echten Ladegerät noch nicht ausprobiert.** Der X6 ist
vorbereitet, aber nicht getestet.

> [!WARNING]
> Lithium-Akkus können in Brand geraten, wenn sie mit falschen Einstellungen
> geladen werden. Lass sie beim Laden nie unbeaufsichtigt. Das Ladegerät macht
> weiter, wenn das Programm endet oder USB abbricht. Stoppe es also vorher.

## Python

Jedes [Release](https://github.com/the78mole/icharger/releases/latest) enthält
Pakete für Linux, Windows und macOS, für Python ab 3.10:

```sh
pip install icharger-<version>-<plattform>.whl
```

```python
import icharger

# Liest nur.
with icharger.Charger.open() as charger:
    print(charger.info.model, charger.info.firmware)
    print(charger.measure().input_voltage, "V")

# "browse" wählt auch Programme an, um sie zu lesen, "control" darf alles.
with icharger.Charger.open("control") as charger:
    for program in charger.programs():
        print(program.slot, program.name, program.chemistry, program.charge_current)
    charger.start("charge", slot=0, chemistry="LiPo", cells=6)
    print(charger.status())
    charger.stop()
```

Ohne Ladegerät hilft das simulierte:

```python
simulated = icharger.SimulatedCharger()
simulated.connect_battery(cells=6, cell_voltage=3.7, capacity=5.0)
charger = icharger.Charger.simulated(simulated, "control")
charger.start("charge", slot=0, chemistry="LiPo")
simulated.advance(3600)
print(charger.measure())
```

Als Netzteil nutzt das Ladegerät ein Programm vom Typ "Power". Spannung und
Strom sind darin gespeichert, und beim Start werden sie noch einmal verlangt:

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

Ohne das Feature `hid` enthält die Bibliothek nur das simulierte Ladegerät.

## Was die Bibliothek prüft

- Ein Programm startet nur, wenn es für die Zellchemie gemacht ist, die du
  nennst, und nicht, wenn es auf eine andere Zellenzahl eingestellt ist.
- Das Netzteil startet nur, wenn das Programm die Spannung und den Strom hat,
  die du nennst, und wenn es nach einem Stromausfall nicht von selbst
  einschaltet.
- Werte außerhalb der Nenndaten des Modells oder des Bereichs der Zellchemie
  werden abgelehnt.
- Ein unbekanntes Modell lässt sich nur lesen.
- Stoppen wartet, bis das Ladegerät meldet, dass es gestoppt hat, und
  scheitert sonst. Ohne Last sinkt die Spannung am Ausgang danach nur langsam.
- Zu einem Ladegerät kann nur eine Verbindung gleichzeitig offen sein. Ein
  Ladegerät, das ein anderes Programm benutzt, stoppt `icharger.force_stop()`.
  Programme ohne diese Bibliothek, zum Beispiel DataExplorer, kennen die Sperre
  nicht. Schließe sie vorher. Unter Windows und macOS gilt die Sperre nur
  zwischen Programmen desselben Benutzers.

Den angeschlossenen Akku prüft das Ladegerät nach dem Start selbst. Frage also
mit `status()` nach, ob das Programm wirklich läuft.

## Zugriff unter Linux

Scheitert das Öffnen mit "Permission denied", erlaube es mit einer Datei
`/etc/udev/rules.d/70-icharger.rules`:

```text
KERNEL=="hidraw*", ATTRS{idVendor}=="0483", ATTRS{idProduct}=="5751", TAG+="uaccess"
```

Führe danach `sudo udevadm control --reload` aus und stecke das Ladegerät neu
an.

## Aufbau

| Pfad | Inhalt |
| --- | --- |
| [`core`](core) | Bibliothek in Rust mit dem simulierten Ladegerät |
| [`python`](python) | Paket für Python |
| [`docs/protocol.md`](docs/protocol.md) | Protokoll des Ladegeräts und woher es bekannt ist (Englisch) |
| [`req`](req) | Anforderungen als StrictDoc-Dokumente |
| [`tools`](tools) | Übersichtsseite, Lizenzen und Version für den Workflow |
| [`tests`](tests) | Tests für die Werkzeuge |

[CONTRIBUTING_de.md](CONTRIBUTING_de.md) beschreibt, wie man sie baut.

## Versionen und Releases

Jeder Push auf `main` ergibt eine neue Version. Der Workflow
[`Build`](.github/workflows/build.yml) berechnet sie aus den Commit-Nachrichten
seit dem letzten Tag:

| Commit-Nachricht | Wirkung | Beispiel |
| --- | --- | --- |
| enthält `!:` oder `BREAKING CHANGE:` | erste Stelle | aus 1.4.2 wird 2.0.0 |
| enthält `feat:` oder `feat(bereich):` | mittlere Stelle | aus 1.4.2 wird 1.5.0 |
| alles andere | letzte Stelle | aus 1.4.2 wird 1.4.3 |

Er erstellt ein Release mit den Paketen für Python und den Anforderungen in
einer Datei und veröffentlicht die
[Übersichtsseite](https://the78mole.github.io/icharger/) mit Anforderungen,
Testbericht und Coverage. Bei einem Pull Request baut er alles, veröffentlicht
aber nichts.

## Mitmachen

Fehlerberichte, Wünsche und Pull Requests sind willkommen, siehe
[CONTRIBUTING_de.md](CONTRIBUTING_de.md). Melde Sicherheitslücken bitte wie in
[SECURITY_de.md](SECURITY_de.md) beschrieben.

## Lizenz

icharger steht unter der [MIT-Lizenz](LICENSE). Es besteht keine Verbindung zu
Junsi.
