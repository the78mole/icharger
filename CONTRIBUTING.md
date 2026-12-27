# Contributing to icharger

> 🇩🇪 Deutsche Fassung: [CONTRIBUTING_de.md](CONTRIBUTING_de.md)

Thank you for your interest! Bug reports, feature requests and pull requests
are welcome.

## Before you start

- Read the [requirements](https://the78mole.github.io/icharger/requirements/).
  They describe what icharger is meant to do. The field `STAGE` shows what
  belongs to the first scope (`Base`) and what deliberately comes later
  (`Later`). Your idea may already be planned there.
- For anything beyond a small fix, open an
  [issue](https://github.com/the78mole/icharger/issues) or a
  [discussion](https://github.com/the78mole/icharger/discussions) first. That
  way we agree on the approach before you invest time.
- Keep every pull request to one result that can be checked in one piece.
  Split library, requirements and infrastructure into a short series of pull
  requests if they do not belong together.
- The primary language of the project is English: requirements,
  documentation, code comments, error messages, commit messages and
  identifiers. The documents also exist in German (`*_de.md`), and the
  requirements carry their German wording in a comment starting with `[DE]`.
  If you change a document, update the German version too or say in the pull
  request that it is missing. Issues and pull requests in German are fine.

## Branches and pull requests

- Branch off the current `main`, not off a release tag.
- If a pull request builds on another one, state the order and open the second
  only after the first is merged. Several pull requests containing the same
  unmerged commits cannot be reviewed individually.
- Pull requests are squash-merged. The pull request title thus becomes the
  commit message on `main`, and the workflow computes the next version from it
  (see [Versions and releases](README.md#versions-and-releases)). The title
  therefore follows Conventional Commits, for example
  `feat: read the X6` or `fix(core): report a lost connection`. `feat:` bumps the middle
  number, `!:` the first, everything else the last.
- Every merge to `main` goes into a release without any further step. Merges in
  quick succession may end up in one release. `main` must therefore always be
  usable.
- For a pull request from a fork, keep **Allow edits by maintainers** enabled.

## Development environment

You need Rust (stable) and Python 3.10 or newer.

```sh
cargo test --workspace
python -m venv .venv && . .venv/bin/activate
pip install -r requirements-dev.txt
maturin develop -m python/Cargo.toml
pytest tests python/tests
```

All tests use the simulated charger. `cargo run --example readout` shows a
connected one and only reads.

For working on the requirements:

```sh
pip install -r req/requirements.txt
strictdoc export . --output-dir output
```

The [README](README.md) describes the layout of the repository.

## Architecture rules for changes

- **All behaviour is in the library in Rust** (`core`). The Python bindings
  only translate it.
- **Safety first.** A wrong order can set a battery on fire. An order to start
  or to change something checks everything it can before it writes, and a
  test shows that nothing was written if a check fails.
- **The simulated charger answers like a real one.** What a real charger does
  differently goes into the simulated one and into
  [docs/protocol.md](docs/protocol.md), with a note on how it was found out.
- **Never write the system settings** (registers from 0x8400).

## Requirements

The requirements are StrictDoc documents in [`req/sdoc`](req/sdoc);
[`req/README.md`](req/README.md) describes structure, export and editing in
the browser.

- Name the UIDs of the requirements the pull request implements or touches
  (for example `CHG-001`, `SAF-002`).
- **Update the `STATUS` of the affected requirements in the same pull
  request.** Otherwise the
  [statistics](https://the78mole.github.io/icharger/requirements/choice_statistics.html)
  show a state that does not match the code.
  - `Implemented`: after the merge, the code on `main` fulfils the whole
    statement. If only part is fulfilled, the requirement stays `Agreed`, and
    the pull request names what is missing.
  - `Verified`: an automated test in the repository proves the statement.
    Name the test in the pull request.
  - If a change no longer fulfils a requirement, the status goes back to
    `Agreed`.
- **Link code and tests to the requirements** with a StrictDoc `@relation`
  marker in a comment. A UID only in the prose of a comment is not enough:
  only the marker makes the location appear at the requirement in the export
  (row `RELATIONS (File)`) and vice versa.
  - TypeScript: whole file only, in the header comment.
  - Function, method, test, in Rust also struct, field and variant: in the doc
    comment (`///`) or docstring
    `@relation(ARCH-001, ARCH-002, scope=function)`.
  - Python class: in the docstring `@relation(DEL-012, scope=class)`.
  - Whole file: in the header comment (`//!`) or the module docstring
    `@relation(ARCH-001, scope=file)`.
  - Single constant or attribute in Python: as the last comment line before it
    `# @relation(DEL-011, scope=line)`. The line starts with `# `, not with
    `#:`, otherwise StrictDoc does not recognise the marker.
  - `scope=line` only applies to the one line after the marker. If several
    lines belong to it (multi-line value, several constants or methods),
    enclose them with `# @relation(DEL-013, scope=range_start)` before and
    `# @relation(DEL-013, scope=range_end)` after.
  - Several UIDs go into one marker, separated by comma and space. Write out
    ranges such as "DEL-010 to DEL-013".
  - A test references the requirement it proves.
- Behaviour not covered by a requirement needs a requirement first. New
  requirements start with the status `Proposed`. Write it in English and,
  if you can, add the German wording in a comment starting with `[DE]`.
- Do not change the statement of an agreed requirement in passing. Propose
  the new wording in the pull request and give reasons.
- After changes to the requirements or the markers, run `strictdoc format .`
  and `strictdoc export . --output-dir output`. The export aborts on unknown
  UIDs, including those in an `@relation` marker.

## Pull request checklist

These are the commands the workflow runs as well. If they pass locally, the
workflow should be green:

- `cargo test --workspace --locked` passes
- `cargo fmt --all -- --check` is clean
- `cargo clippy --workspace --locked --all-targets -- -D warnings` is clean
- `pytest tests python/tests` passes after `maturin develop -m python/Cargo.toml`
- for changes to `python`: in `python`,
  `python -m mypy.stubtest icharger --allowlist stubtest-allowlist.txt` passes
- for changes to the requirements or to `@relation` markers:
  `strictdoc export . --output-dir output`

For changes to the dependencies: `python tools/check_licenses.py` passes. It
needs the packages of `requirements-dev.txt` and `req/requirements.txt`.

Also:

- New behaviour and new error cases have tests.
- README.md and README_de.md are updated if the behaviour for users changes.
- The diff only contains the work of this pull request: no build output
  (`target/`, `output/`), no personal settings, no unrelated cleanup.
- Do not change the version number by hand. It is set at build time.

First pull request from a fork? The workflow may then wait for approval. That
is a GitHub setting for new contributors and not a mistake on your side.

## License of contributions

icharger is licensed under the [MIT License](LICENSE), and contributions are
licensed under it as well ("inbound = outbound"). There is no contributor
license agreement (CLA). You keep the copyright of your contribution.

By contributing you confirm that you may submit it under the MIT License. Do
not take code from a source whose license is incompatible with the MIT
License (for example GPL). Re-creating the behaviour of another tool is fine;
translating or copying its code is not.

The same applies to dependencies. `tools/check_licenses.py` lists the allowed
licenses, and the workflow fails for any other. Components of icharger need a
license without conditions for the code of icharger, such as MIT, Apache-2.0 or
BSD. Tools that only build or test icharger may also be under the MPL-2.0. To
allow another license, add it there and give the reason in the pull request.

## Security vulnerabilities

Do not report security vulnerabilities as a public issue, but as described in
[SECURITY.md](SECURITY.md).
