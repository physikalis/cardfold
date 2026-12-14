# Einbindung in die Oberfläche

Die Bankdaten sind am PC eingebaut. Android (`android/rust/src/edit.rs`, `ui/android.slint`) fehlt noch.

| Datei | Inhalt |
|---|---|
| `src/bankdaten.rs` | Liste, Erkennung, Vorschläge, Vergleich, Nachladen |
| `src/vorbelegung.rs` | welche Felder Cardfold füllen darf, Kartenname |
| `src/bankdaten_ui.rs` | Editor, Auswahldialog, Hinweis, Einstellungen |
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

Erscheint an der geöffneten Karte. „Nicht mehr anzeigen“ speichert das Merkmal im ausgeblendeten
Eintragsfeld `Cardfold Bankdaten`; ein anderer Vorschlag erscheint wieder.

## Nachladen (noch ausgeschaltet)

Solange `PRUEFSCHLUESSEL` leer ist, ruft Cardfold nichts ab und der Knopf bleibt grau. Nötig ist:

1. **Schlüssel:** selbst erzeugen (`minisign -G`), der geheime Teil bleibt bei dir. Die zweite Zeile der
   `.pub`-Datei kommt in `PRUEFSCHLUESSEL`.
2. **Veröffentlichen:** Länderdateien, `bins.csv` und `paket_bauen.py` in das öffentliche Repository
   `physikalis/cardfold-bankdaten` kopieren, dort das Paket bauen, signieren und pushen (siehe `README.md`).

Abgerufen wird mit `ureq` (nur HTTPS), ausschließlich auf Knopfdruck. Gespeichert wird im
Einstellungsordner; die Deinstallation räumt die Dateien mit weg.

### Warum mit Signatur

Die Liste enthält Anmeldeseiten und Sperrnummern. Wer sie verfälschen kann, leitet auf eine
Phishing-Seite oder eine fremde Telefonnummer um. HTTPS allein schützt nicht vor einem übernommenen
Konto beim Anbieter; die Signatur mit deinem Schlüssel schon. Ältere Pakete werden abgewiesen.
