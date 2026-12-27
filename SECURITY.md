# Security

> 🇩🇪 Deutsche Fassung: [SECURITY_de.md](SECURITY_de.md)

## Supported versions

Security fixes are provided for the latest version.

## Reporting a vulnerability

Please do not report security vulnerabilities as a public issue. Use GitHub's
private reporting: in the repository under **Security**, the button
[**Report a vulnerability**](https://github.com/the78mole/icharger/security/advisories/new).

Helpful are the version of icharger, the operating system and a description of
how to trigger the problem.

icharger is a spare-time project. An answer comes as soon as possible; there
is no fixed deadline.

## Scope

This library controls battery chargers. Wrong orders can damage batteries and
start a fire. Relevant are mainly:

- orders that reach the charger although a check should prevent them,
- problems when reading answers from the charger,
- problems in the publication (releases, project page, workflows).
