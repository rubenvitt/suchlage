# Suchlage

Lokaler, internetunabhängiger Lagehub für Personensuchen im Katastrophenschutz: UAV-Livebild und Telemetrie, Suchsektoren, Abdeckungsnachweis, Hinweise und Export für die Einsatzleitung.

Nachfolger von `uav-lagebild` (archiviert). Stand: M1 abgenommen, M2 (Kartenelemente) umgesetzt, Feldabnahme offen.

Die Flugmappe (`uav-checklists`) legt über `/api/flugmappe/v2` Einsätze an und verknüpft sie; eingeschaltet wird das unter *Einstellungen → Flugmappe* (Runbook: `docs/betrieb/runbook-deployment.md`, Schritt 11).

Jeder Push auf `main` wird ein Release `v<Version>` mit Image in GHCR; welcher Stand läuft, zeigt die Systemseite (Runbook: `docs/betrieb/runbook-deployment.md`, Schritt 3).

## Entwickeln

    mise install          # Node 26.7.0, pnpm 11.10.0 (Rust 1.99.0 über rust-toolchain.toml)
    mise run ui           # nur die Oberfläche mit Beispieldaten, ohne Backend – http://127.0.0.1:5173
    mise run dev          # Broker, MediaMTX, Server, Oberfläche und Simulator – http://127.0.0.1:5173
    mise run check        # Qualitäts-Gate
    mise run dev:smoke    # Ende-zu-Ende mit echten Containern

Voraussetzungen: Docker, ffmpeg, jq. Kein 1Password nötig.

## Lizenz

Copyright (C) 2026 Ruben Vitt

Dieses Programm ist freie Software. Du darfst es unter den Bedingungen der
[GNU Affero General Public License, Version 3](LICENSE) (SPDX: `AGPL-3.0-only`) nutzen,
weitergeben und ändern, auch kommerziell. Wer eine geänderte Fassung weitergibt oder als
Netzdienst für andere betreibt, muss deren vollständigen Quellcode unter derselben Lizenz
zugänglich machen. Es gibt keine Gewährleistung.

Nicht unter dieser Lizenz stehen:

- Zeichen von Icons8 (`frontend/src/icons/`): Lizenz von Icons8, nicht weitergebbar unter der AGPL.
- Schriften: SIL Open Font License 1.1, Lizenztexte unter `frontend/src/assets/fonts/lizenzen/`.
- Bilder, Fotos und Grafiken Dritter: Sie behalten die Lizenz ihrer Quelle.
- Name und Zeichen des Deutschen Roten Kreuzes und das Rotkreuzzeichen: Sie sind rechtlich
  geschützt, diese Lizenz gibt kein Recht, sie zu verwenden.
