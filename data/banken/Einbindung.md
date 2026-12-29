# Einbindung in die Oberfläche

Die Bankdaten sind am PC eingebaut. Android (`android/rust/src/edit.rs`, `ui/android.slint`) fehlt noch.

| Datei | Inhalt |
|---|---|
| `src/bankdaten.rs` | Liste, Erkennung, Vorschläge, Vergleich |
| `src/datenpaket.rs` | signierte Pakete (Bankdaten, Designs, Logos): Prüfen, Importieren, Anwenden |
| `src/vorbelegung.rs` | welche Felder Cardfold füllen darf, Kartenname |
| `src/bankdaten_ui.rs` | Editor, Auswahldialog, Hinweis, Einstellungen, „Im Browser holen“, „Datei importieren“ |
| `src/oberflaeche_test.rs` | bedient die Oberfläche unsichtbar im Speicher |

## Editor (Zahlkarten)

Reihenfolge: Kartennummer (Schreibmarke bei neuen Einträgen), Bank / Herausgeber, Produkt, Kartenname,
Netz, Kartenart, dann die übrigen Felder.

- Cardfold schreibt nur in leere Felder und in solche, die es seit dem Öffnen selbst gefüllt hat.
  Bei bestehenden Einträgen also nur in leere.
- Aus einer Liste Gewähltes (Produkt, Nummer) bleibt, solange die Bank dieselbe ist.
- Sperrnotruf 116 116: Die Banknummer ersetzt ihn. Gibt es je Kartenart eigene Nummern, bleibt er stehen
  und die Banknummern stehen zur Wahl. Bei nichtdeutschen Banken und bei easybank wird er entfernt.
- Frei getippte Banknamen übernehmen keine Angaben anderer Banken.

## „Aktualisierte Daten verfügbar“

Erscheint an der geöffneten Karte und zeigt je geänderter Angabe alt → neu **mit Quelle**. Drei Knöpfe:
„Übernehmen“ (neue Angabe speichern), „Beide behalten“ (neue Angabe speichern und die alte mit Datum als
Zeile in die Notizen schreiben, z. B. „Bis 28.12.2026 stand hier bei Sperrnummer: …“) und „Nicht mehr
anzeigen“ (speichert das Merkmal im ausgeblendeten Eintragsfeld `Cardfold Bankdaten`; ein anderer
Vorschlag erscheint wieder). „Später“ schließt, ohne etwas zu ändern.

## Nachladen: im Browser holen, als Datei importieren

Cardfold ruft nichts selbst aus dem Internet ab (es hat dafür keine Netzfunktion eingebaut). In den
Einstellungen öffnet „Im Browser holen“ nur einen Link; der Browser lädt die Paketdatei herunter,
und „Datei importieren …“ prüft und übernimmt sie. Es gibt fünf Paketarten, jeweils **eine Datei**
(Aufbau in `src/datenpaket.rs`):

| Paket | Inhalt | Wirkt |
|---|---|---|
| `bankdaten.paket` | Länderdateien und `bins.csv` | sofort, bestehender Hinweis „Aktualisierte Daten verfügbar“ |
| `designs.paket` | `banks_*.json` (Bankdesigns; gleiche Kennung ersetzt das eingebaute) | sofort |
| `logos.paket` | `*.svg` (Bank- und Netzlogos) | sofort; Logos des Pakets gehen den eingebauten vor |
| `vorlagen.paket` | `*.json` (Ausweisvorlagen; gleiche `id` ersetzt die eingebaute) | sofort |
| `eigene.paket` | eigene Länderdateien (`de.md`, `de-meine.md`) und `bins.csv` | sofort; ergänzt die Liste und bleibt bei Aktualisierungen erhalten |

**Eigene Ergänzungen.** Wer selbst eine Bank recherchiert hat, wählt unter „Datei importieren …“ einfach seine
`.md`-Datei (oder `bins.csv`); Cardfold verpackt sie zu `eigene.paket`. Eine Bank mit derselben Kennung ersetzt
die der Liste, neue Banken kommen dazu; spätere Datenpakete überschreiben das nicht. Auf GitHub landet nichts
ungeprüft: Vorschläge gehen als Pull Request an `physikalis/cardfold-bankdaten`, wo sie ein Betreuer prüft;
erst der Arbeitsablauf baut und unterschreibt die Pakete.
**Vertrauen.** Es hängt nichts an einer einzelnen Person. Jedes Paket darf ohne Unterschrift sein; dann
zeigt Cardfold vor dem Import Art, Stand, angegebene Quelle und Dateizahl und fragt nach. Eine
Unterschrift (minisign) ist ein Siegel: Passt sie zu einem Schlüssel aus `VERTRAUTE_SCHLUESSEL` in
`src/datenpaket.rs` (es dürfen mehrere Betreuer eingetragen sein), entfällt die Rückfrage. Passt sie zu
keinem, wird das Paket immer verworfen. Streng geprüft wird bei allen Paketen: Aufbau, Dateinamen
(keine Pfade, keine Windows-Gerätenamen), Designs müssen gültiges JSON sein, und der Stand darf nicht
älter sein als der vorhandene (kein Zurückspielen alter Nummern).

**Paket bauen:** `python data/banken/paket_bauen.py bankdaten|designs|vorlagen|logos` (mit `--signieren` und
einem Schlüssel von `minisign -G` entsteht das Siegel). Die Pakete selbst veröffentlicht, wer will:
Bankdaten, Designs und Ausweisvorlagen als Datei an eine „Release“ des öffentlichen Repositorys
`physikalis/cardfold-bankdaten` (`Art::adresse()` zeigt auf `…/releases/latest/download/<Datei>`; ein Link
auf die Rohdatei würde im Browser nur als Text angezeigt, nicht gespeichert). **Das Logopaket wird nicht
veröffentlicht** (Marken-Logos bleiben lokal); `paket_bauen.py logos` verweigert jede Ausgabe innerhalb
des Repositorys. Jeder Nutzer kann sich sein Logopaket selbst zusammenstellen: mit der **Logo-Werkstatt**
(`index.html`, Startseite von GitHub Pages `https://physikalis.github.io/cardfold-bankdaten/`; Vorlage
`logo_seite_vorlage.html`, gebaut von `logo_seite_bauen.py`, Aufbau wie die Wappen-Werkstatt: Land und Bank
wählen, Vorschau, „Zur Sammlung“, „Alle einsammeln“, eigene Dateien, Paket speichern). Die Seite enthält nur die
Liste der Banken (Name, Webseite, Wikidata-/Commons-Hinweise; aus `data/banken/*.md`, den Kartendesigns,
`data/logo-lizenzen.json`, `logo-quellen.json` und `logo-weitere.json` – Lateinamerika und Zahlungsdienste wie
Yape, Plin, Pix, Mercado Pago, Nequi, MODO), keine Logos. Alles läuft im Browser des Nutzers (höchstens
eine Anfrage je Sekunde): Zu jeder Bank sucht sie auf Wikidata den Eintrag, dessen Webseite zur Bank passt
(sonst nur als „nicht bestätigt“ zur Ansicht), nimmt dort das Logo (P154) oder, wenn keins hängt, das Logo der
Wikipedia-Seite (auch nicht frei lizenzierte, die nur dort liegen); freie Dateien von Wikimedia Commons stehen
direkt in der Liste. SVG wird gesäubert und übernommen, Rasterbilder (PNG, JPG) zeichnet die Seite zu SVG um
(Farbflächen mit nachgezogenen Umrissen) oder bettet sie ein. Beim Einsammeln kommen nur bestätigte Treffer
in die Sammlung; unsichere sieht der Nutzer einzeln an. Dazu eigene Dateien und `logos.paket` plus Nachweisliste
(Quelle, Datei, Urheber, Lizenz, Seite). Weil nichts verteilt wird, entstehen keine Weitergabe-Fragen; die
Warnung auf der Seite sagt das. Staatswappen kommen nicht dort hinein, die macht die Wappen-Werkstatt.

**Daten-Repository und Wächter.** `python data/banken/abgleich_daten_repo.py [--push]` kopiert Länderdateien,
Designs, Ausweisvorlagen, Skripte und die Logo-Sammelseite in das öffentliche Repository und committet dort;
der Arbeitsablauf „Pakete bauen“ erzeugt daraus die unterschriebenen Pakete. `waechter.py` (wöchentlich als
Arbeitsablauf „Wächter“) prüft, ob die Nummern noch auf den Quellseiten stehen und die Anmelde- und
Store-Adressen erreichbar sind; was vorher stimmte und jetzt nicht mehr, kommt als Issue. Seiten, die sich
nicht abrufen lassen, lösen nie eine Meldung aus.

Gespeichert wird im Einstellungsordner (`bankdaten.paket`, `designs.paket`, `logos.paket`) und bei jedem
Start erneut geprüft; die Deinstallation räumt die Dateien mit weg.

**Android** (`android/rust/src/daten.rs`, Dateiauswahl `pickDataFiles` in `MainActivity.kt`): gleiche Einstellungen
wie am PC (Stand, „Im Browser holen“, „Datei importieren …“, auch mehrere Dateien auf einmal). Kotlin kopiert die
gewählten Dateien in den Cache-Ordner (je höchstens gut 200 MB, Logo-Pakete entpackt höchstens 200 MiB), Rust prüft und übernimmt sie über dasselbe
`datenpaket.rs`; ein Paket ohne Unterschrift fragt im App-Dialog nach, jede Datei einzeln. Beim Start gelten
importierte Designs (`Templates::load_mit`) und Logos (über den eingebauten) sofort. Auf iOS ist der Abschnitt wie
der Wappen-Import ausgeblendet. Auch die Hinweise „Aktualisierte Daten verfügbar“ an gespeicherten Karten gibt es auf
Android (Banner in der Detailansicht, Dialog mit Quelle sowie „Übernehmen“, „Beide behalten“, „Nicht mehr anzeigen“
und „Später“; `bank.rs`: `abweichungen`, `neu_zeigen`, `neu_ergebnis`).

### Warum die Rückfrage und das Siegel

Die Liste enthält Anmeldeseiten und Sperrnummern. Wer sie verfälschen kann, leitet auf eine
Phishing-Seite oder eine fremde Telefonnummer um. HTTPS allein schützt nicht vor einem übernommenen
Konto beim Anbieter; ein Siegel der Betreuer schon, und ohne Siegel liegt die Entscheidung beim
Nutzer. Eine sichtbare Rückfrage mit Quelle ist die Absicherung gegen eine untergeschobene Datei
(„importiere diese Datei“). Auch jede Änderung an gespeicherten Karten wird einzeln angezeigt und nur
nach Bestätigung übernommen. Ältere Pakete werden abgewiesen.
