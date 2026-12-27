# Sicherheit

> 🇬🇧 English version: [SECURITY.md](SECURITY.md)

## Unterstützte Versionen

Sicherheitskorrekturen gibt es für die jeweils neueste Version.

## Eine Sicherheitslücke melden

Bitte melde Sicherheitslücken nicht als öffentliches Issue. Nutze die private
Meldung von GitHub: im Repository unter **Security** den Knopf
[**Report a vulnerability**](https://github.com/the78mole/icharger/security/advisories/new).

Hilfreich sind die Version von icharger, das Betriebssystem und eine
Beschreibung, wie sich das Problem auslösen lässt.

icharger ist ein Freizeitprojekt. Eine Antwort kommt so schnell wie
möglich, eine feste Frist gibt es nicht.

## Was dazugehört

Diese Bibliothek steuert Ladegeräte. Falsche Befehle können Akkus beschädigen
und einen Brand auslösen. Relevant sind vor allem:

- Befehle, die das Ladegerät erreichen, obwohl eine Prüfung sie verhindern soll,
- Probleme beim Lesen der Antworten des Ladegeräts,
- Probleme in der Veröffentlichung (Releases, Projektseite, Workflows).
