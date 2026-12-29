# Löschfristen für Drohnenfotos und Videos – Entscheidung (SUL-122)

- **Stand:** 29.12.2026
- **Ändert:** das Nicht-Ziel „Löschfristen“ in `2026-10-18-einsaetze-und-flugmappe-design.md` und `2026-10-18-einsatz-ui-design.md`, die Lücke im Eingang aus ADR 0004.
- Keine Rechtsberatung. Die Fristen selbst setzt die Verwaltung in der App, am besten nach Rücksprache mit dem Datenschutz des DRK.

## Rechtslage

| Quelle | Vorgabe |
|---|---|
| § 35 d Abs. 3 NBrandSchG und wortgleich § 32 b Abs. 3 NKatSG, Gesetz vom 06.11.2024 (Nds. GVBl. 2024 Nr. 91), [Materialband des Landtags](https://www.landtag-niedersachsen.de/parlamentsdokumente/gesetzesmaterialien/19_wp/Matband_19-03799.pdf) | Mit Drohnen gewonnene personenbezogene Daten „sind unverzüglich, spätestens jedoch nach zwei Monaten zu löschen“. Ausnahmen: gerichtliche Verfahren, Verwaltungsverfahren, Aus- und Fortbildung (dann anonymisiert oder mit Einwilligung). |
| [DRK-Dienstvorschrift Drohnen](https://www.brk.de/fileadmin/user_upload/DV_Einsatz_von_Drohnen_im_Bevoelkerungsschutz.pdf), Kap. 3.4, und [EGRED 2](https://www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Krisenmanagement/EGRED2.pdf?__blob=publicationFile&v=17) | „einschließlich aller Kopien, sind nach Zweckerreichung unverzüglich zu löschen“, ohne Zahl |
| [Art. 30 Abs. 3 BayFwG](https://www.gesetze-bayern.de/Content/Pdf/BayFwG-30?all=False) (Vergleich) | unverzüglich, spätestens nach zwei Monaten; die Löschung ist zu dokumentieren |
| [Orientierungshilfe Drohnen des TLfDI](https://www.tlfdi.de/fileadmin/tlfdi/gesetze/orientierungshilfen/Orientierungshilfe_Drohnen_Stand_August_2021.pdf), Abschnitt 4 d (Vergleich) | Wer speichert, legt eine Löschfrist fest und prüft sie regelmäßig (Art. 5 Abs. 1 lit. e DSGVO) |

Nicht geprüft: ob die niedersächsischen Paragrafen nach November 2024 geändert wurden, und ob das DRK in jedem Einsatz „zuständige Stelle“ im Sinn dieser Gesetze ist. Auch ohne sie bleibt es bei „unverzüglich“ aus der Dienstvorschrift.

## Empfehlung

- **Fotos 30 Tage** nach Abschluss: Zeit für Nachbesprechung, Bericht und Übergabe an die Einsatzleitung.
- **Videos 14 Tage** nach Abschluss: Sie zeigen durchgehend auch Unbeteiligte und greifen stärker ein, für den Bericht reichen meist Fotos.

Beide Zahlen sind eine eigene Abwägung innerhalb der gesetzlichen Höchstdauer. Die zwei Monate laufen ab der Aufnahme, die Frist in Suchlage ab dem Abschluss. Der Abstand lässt Luft für mehrtägige Einsätze und für Sicherungen.

## Entscheidungen

| Thema | Entscheidung |
|---|---|
| Voreinstellung | Keine Frist. Löschen ist endgültig, deshalb fängt es erst an, wenn die Verwaltung eine Frist setzt. |
| Beginn | Abschluss des Einsatzes. Vorbereitete und laufende Einsätze sind nie betroffen, ebenso keine mit einem noch laufenden Flug. |
| Umfang Fotos | Originale und Vorschauen im Fotospeicher, Reste im Eingang, Zeilen in der Datenbank. |
| Umfang Videos | Aufzeichnungen der Flüge des Einsatzes und alles, was zwischen Beginn und Abschluss aufgezeichnet wurde, außer Segmenten für Flüge außerhalb des Einsatzes. |
| Was bleibt | Einsatz, Flüge, Spuren, Zeichnungen, Verknüpfungen. Auch Einsätze mit Einsatztagebuch verlieren die Aufnahmen. |
| Geänderte Frist | Wirkt frühestens nach 24 Stunden, damit ein Tippfehler nichts sofort löscht. Sind Einsätze schon älter, fragt die Oberfläche vorher. |
| Fehler | Ist ein Speicher nicht erreichbar, bleibt der Rest liegen und kommt beim nächsten stündlichen Lauf dran. |
| Anzeige | Einsatzliste: nächster Löschtermin. Einsatzseite: Termin je Fotos und Videos, danach „Frist abgelaufen“ mit Datum. |

## Bewusst offen

- Flüge, Fotos und Videos **ohne Einsatz** haben keine Frist.
- Es gibt keine Sperre je Einsatz für Aufnahmen, die ein Verfahren braucht. Bis dahin vorher herunterladen.
- Fotos von Papierkarten aus der Flugmappe und rohe MQTT-Mitschnitte sind nicht erfasst.
- Sicherungen altern nach ihrer eigenen Regel (Runbook, „Löschfristen“).
