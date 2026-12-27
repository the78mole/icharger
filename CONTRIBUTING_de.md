# Mitmachen bei icharger

> 🇬🇧 English version: [CONTRIBUTING.md](CONTRIBUTING.md)

Danke für dein Interesse! Fehlerberichte, Wünsche und Pull Requests sind
willkommen.

## Bevor du anfängst

- Lies die [Anforderungen](https://the78mole.github.io/icharger/requirements/). Sie
  beschreiben, was icharger können soll. Das Feld `STAGE` zeigt, was zum ersten
  Umfang gehört (`Base`) und was bewusst später kommt (`Later`). Vielleicht
  ist deine Idee dort schon geplant.
- Eröffne für alles, was über eine Kleinigkeit hinausgeht, zuerst ein
  [Issue](https://github.com/the78mole/icharger/issues) oder eine
  [Diskussion](https://github.com/the78mole/icharger/discussions). So
  einigen wir uns auf den Weg, bevor du Zeit investierst.
- Halte jeden Pull Request bei einem Ergebnis, das sich in einem Stück prüfen
  lässt. Trenne Bibliothek, Anforderungen und Infrastruktur in eine
  kurze Folge von Pull Requests, wenn sie nicht zusammengehören.
- Die Hauptsprache des Projekts ist Englisch: Anforderungen, Dokumentation,
  Kommentare im Code, Fehlermeldungen, Commit-Nachrichten und Bezeichner. Die
  Dokumente gibt es zusätzlich auf Deutsch (`*_de.md`), die Anforderungen
  tragen ihre deutsche Fassung in einem Kommentar `[DE]`. Wer ein Dokument
  ändert, zieht die deutsche Fassung nach oder nennt im Pull Request, dass sie
  fehlt. Issues und Pull Requests auf Deutsch sind in Ordnung.

## Branches und Pull Requests

- Zweige von aktuellem `main` ab, nicht von einem Release-Tag.
- Baut ein Pull Request auf einem anderen auf, nenne die Reihenfolge und öffne
  den zweiten erst, wenn der erste gemergt ist. Mehrere Pull Requests, die
  dieselben ungemergten Commits enthalten, lassen sich nicht einzeln prüfen.
- Pull Requests werden per Squash gemergt. Der Titel des Pull Requests wird
  damit zur Commit-Nachricht auf `main`, und aus ihr berechnet der Workflow
  die nächste Version (siehe
  [Versionen und Releases](README_de.md#versionen-und-releases)). Der Titel folgt
  deshalb den Conventional Commits, zum Beispiel
  `feat: read the X6` oder `fix(core): report a lost connection`. `feat:` erhöht die
  mittlere Stelle, `!:` die erste, alles andere die letzte.
- Jeder Merge auf `main` geht ohne weiteren Schritt in ein Release. Folgen mehrere Merges dicht
  aufeinander, können sie in einem gemeinsamen Release landen. `main` muss
  deshalb immer benutzbar sein.
- Lass bei einem Pull Request aus einem Fork **Allow edits by maintainers**
  eingeschaltet.

## Entwicklungsumgebung

Du brauchst Rust (stable) und Python ab 3.10.

```sh
cargo test --workspace
python -m venv .venv && . .venv/bin/activate
pip install -r requirements-dev.txt
maturin develop -m python/Cargo.toml
pytest tests python/tests
```

Alle Tests nutzen das simulierte Ladegerät. `cargo run --example readout`
zeigt ein angeschlossenes und liest nur.

Für die Arbeit an den Anforderungen:

```sh
pip install -r req/requirements.txt
strictdoc export . --output-dir output
```

Das [README](README_de.md) beschreibt den Aufbau des Repositorys.

## Aufbau, an den sich Änderungen halten

- **Alles Verhalten steckt in der Bibliothek in Rust** (`core`). Die
  Python-Schnittstelle übersetzt es nur.
- **Sicherheit zuerst.** Ein falscher Befehl kann einen Akku in Brand setzen.
  Wer etwas startet oder ändert, prüft vor dem Schreiben alles, was sich
  prüfen lässt, und ein Test zeigt, dass bei einem Fehler nichts geschrieben
  wurde.
- **Das simulierte Ladegerät antwortet wie ein echtes.** Verhält sich ein
  echtes anders, kommt das in das simulierte und in
  [docs/protocol.md](docs/protocol.md), mit einem Hinweis, wie es
  herausgefunden wurde.
- **Schreibe nie die Systemeinstellungen** (Register ab 0x8400).

## Anforderungen

Die Anforderungen stehen als StrictDoc-Dokumente in [`req/sdoc`](req/sdoc),
[`req/README_de.md`](req/README_de.md) beschreibt Aufbau, Export und das Ändern im
Browser.

- Nenne im Pull Request die UIDs der Anforderungen, die er umsetzt oder
  berührt (zum Beispiel `CHG-001`, `SAF-002`).
- **Pflege den `STATUS` der betroffenen Anforderungen im selben Pull
  Request.** Die
  [Statistik](https://the78mole.github.io/icharger/requirements/choice_statistics.html)
  zeigt sonst einen Stand, der nicht zum Code passt.
  - `Implemented`: Der Code auf `main` erfüllt nach dem Merge die ganze Aussage.
    Ist nur ein Teil erfüllt, bleibt die Anforderung `Agreed`, und der
    Pull Request nennt, was fehlt.
  - `Verified`: Ein automatischer Test im Repository weist die Aussage
    nach. Nenne den Test im Pull Request.
  - Erfüllt eine Änderung eine Anforderung nicht mehr, geht der Status
    zurück auf `Agreed`.
- **Verknüpfe Code und Tests mit den Anforderungen**, und zwar mit einem
  `@relation`-Marker von StrictDoc im Kommentar. Eine UID nur im Fließtext
  eines Kommentars reicht nicht: Erst der Marker lässt die Stelle im Export
  bei der Anforderung erscheinen (Zeile `RELATIONS (File)`) und umgekehrt.
  - TypeScript: nur die ganze Datei, im Kopfkommentar.
  - Funktion, Methode, Test, in Rust auch Struktur, Feld und Variante: im
    Doc-Kommentar (`///`) oder Docstring
    `@relation(ARCH-001, ARCH-002, scope=function)`.
  - Python-Klasse: im Docstring `@relation(DEL-012, scope=class)`.
  - Ganze Datei: im Kopfkommentar (`//!`) oder im Docstring des Moduls
    `@relation(ARCH-001, scope=file)`.
  - Einzelne Konstante oder einzelnes Attribut in Python: als letzte
    Kommentarzeile davor `# @relation(DEL-011, scope=line)`. Die Zeile
    beginnt mit `# `, nicht mit `#:`, sonst erkennt StrictDoc den Marker
    nicht.
  - `scope=line` gilt nur für die eine Zeile nach dem Marker. Gehören mehrere
    Zeilen dazu (mehrzeiliger Wert, mehrere Konstanten oder Methoden), dann
    klammere sie mit `# @relation(DEL-013, scope=range_start)` davor und
    `# @relation(DEL-013, scope=range_end)` danach.
  - Mehrere UIDs stehen durch Komma und Leerzeichen getrennt in einem Marker.
    Bereiche wie "DEL-010 bis DEL-013" schreibst du aus.
  - Ein Test verweist auf die Anforderung, die er nachweist.
- Verhalten, das keine Anforderung deckt, braucht zuerst eine Anforderung.
  Neue Anforderungen beginnen mit dem Status `Proposed`. Schreibe sie auf
  Englisch und gib die deutsche Fassung in einem Kommentar mit, der mit
  `[DE]` beginnt.
- Ändere die Aussage einer abgestimmten Anforderung nicht nebenbei. Schlage
  die neue Formulierung im Pull Request vor und begründe sie.
- Führe nach Änderungen an den Anforderungen oder an den Markern
  `strictdoc format .` und `strictdoc export . --output-dir output` aus. Der
  Export bricht bei unbekannten UIDs ab, auch bei solchen in einem
  `@relation`-Marker.

## Checkliste für den Pull Request

Das sind die Befehle, die auch der Workflow ausführt. Laufen sie lokal durch,
sollte der Workflow grün sein:

- `cargo test --workspace --locked` läuft durch
- `cargo fmt --all -- --check` ist sauber
- `cargo clippy --workspace --locked --all-targets -- -D warnings` ist sauber
- `pytest tests python/tests` läuft nach `maturin develop -m python/Cargo.toml` durch
- bei Änderungen an `python`: in `python` läuft
  `python -m mypy.stubtest icharger --allowlist stubtest-allowlist.txt` durch
- bei Änderungen an den Anforderungen oder an `@relation`-Markern:
  `strictdoc export . --output-dir output`

Bei geänderten Abhängigkeiten: `python tools/check_licenses.py` läuft durch.
Dafür müssen die Pakete aus `requirements-dev.txt` und `req/requirements.txt`
installiert sein.

Außerdem:

- Neues Verhalten und neue Fehlerfälle haben Tests.
- README.md und README_de.md sind angepasst, wenn sich das Verhalten für Nutzer ändert.
- Der Diff enthält nur die Arbeit dieses Pull Requests: keine Build-Ausgaben
  (`target/`, `output/`), keine persönlichen Einstellungen, kein
  Aufräumen nebenbei.
- Die Versionsnummer änderst du nicht von Hand. Sie entsteht beim Bauen.

Erster Pull Request aus einem Fork? Der Workflow wartet dann unter Umständen
auf eine Freigabe. Das ist eine Einstellung von GitHub für neue Mitwirkende
und kein Fehler von dir.

## Lizenz der Beiträge

icharger steht unter der [MIT-Lizenz](LICENSE), und Beiträge stehen
ebenfalls unter ihr ("inbound = outbound"). Es gibt keine
Beitragsvereinbarung (CLA). Das Urheberrecht an deinem Beitrag bleibt bei dir.

Mit einem Beitrag bestätigst du, dass du ihn unter der MIT-Lizenz einreichen
darfst. Übernimm keinen Code aus einer Quelle, deren Lizenz nicht zur
MIT-Lizenz passt (zum Beispiel GPL). Das Verhalten eines anderen Werkzeugs
nachzubauen ist in Ordnung, den Code zu übersetzen oder abzuschreiben nicht.

Dasselbe gilt für Abhängigkeiten. `tools/check_licenses.py` enthält die
erlaubten Lizenzen, bei jeder anderen schlägt der Workflow fehl. Bestandteile
von icharger brauchen eine Lizenz ohne Bedingungen für den Code von icharger, etwa
MIT, Apache-2.0 oder BSD. Werkzeuge, die icharger nur bauen oder testen, dürfen
auch unter der MPL-2.0 stehen. Um eine weitere Lizenz zu erlauben, trage sie
dort ein und nenne im Pull Request den Grund.

## Sicherheitslücken

Melde Sicherheitslücken nicht als öffentliches Issue, sondern wie in
[SECURITY_de.md](SECURITY_de.md) beschrieben.
