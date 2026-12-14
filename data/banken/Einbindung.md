# Einbindung in die Oberfläche (Skizze)

Das Modul `src/bankdaten.rs` ist fertig, aber noch nicht eingehängt. Betroffen sind `src/main.rs`,
`ui/app.slint` und für Android `android/rust/src/lib.rs` / `edit.rs`.

## 1. Reihenfolge im Editor

1. **Kartennummer** (erstes Feld, Schreibmarke steht hier bei neuen Einträgen)
2. **Bank / Herausgeber** (Auswahl, nach Ländern gegliedert, mit Suchfeld)
3. **Kartenprodukt** (Auswahl aus `Vorbelegung::produkte`, freie Eingabe möglich)
4. Netz, Kartenart, dann die übrigen Felder wie bisher

Heute steht die Bankauswahl als eigene Zeile (`EdRow::Bank`) am Ende der Kartengruppe und Netz und
Produkt vor der Nummer. Für die neue Reihenfolge reicht es, die Zeilen in `ed_rebuild` anders zu
sortieren; `data/builtin_types.json` muss dafür nicht geändert werden.

## 2. Vorausfüllen

Nach jeder Änderung an Nummer, Bank oder Produkt:

```rust
let v = daten.vorbelegen(&bankdaten::Eingabe { nummer, bank, produkt, land: Some("DE"), gelernt: Some(&learned) });
```

- `v.felder`: nur in **leere** Felder schreiben oder in Felder, die Cardfold selbst gefüllt hat
  (wie heute bei `network_manual` / `bank_manual`). Von Hand Getipptes nie überschreiben.
- `v.felder[i].unsicher`: Feld mit „bitte prüfen“ kennzeichnen.
- `v.auswahl`: Felder mit mehreren Nummern. Am Feld eine Liste mit Nummer und Anmerkung anbieten;
  bei `noetig` ist das Feld leer und sollte „bitte wählen“ zeigen.
- `v.kartenname`: Titelvorschlag, z. B. „BCP Visa Debit“.
- `v.bank`: in der Auswahl vorwählen; dessen Design wie bisher über die Kennung.
- `v.hinweise`: unter der Bankauswahl anzeigen.
- `land`: Land des Benutzers (Einstellung, Vorgabe aus Sprache/Region). Herausgeber wie Bank Norwegian
  oder Revolut haben je Markt eigene Nummern; die Kartennummer verrät nur das Ausgabeland.
- `v.pruefziffer == Some(false)`: Warnzeichen „Prüfziffer stimmt nicht“.
- `daten.netz_konflikt(netz, nummer)`: Warnzeichen „Nummer gehört zu …“.

Auswahlliste: `daten.banken_nach_laendern(&["DE", "PE"])` – die beiden Länder stehen oben, sinnvoll
ist die Reihenfolge nach den Ländern der vorhandenen Einträge.

## 3. „Aktualisierte Daten verfügbar“

```rust
let feld = |k: &str| eintrag.get(k).map(String::from);
let abweichungen = daten.vergleichen(&feld, None, Some("DE"));
```

Nicht leer → Hinweis am Eintrag, Dialog mit je einer Zeile „Feld: vorher → nachher“ und den Knöpfen
„Übernehmen“ und „Nicht mehr anzeigen“. Beim Ablehnen `bankdaten::merkmal(&abweichungen)` in einem
ausgeblendeten Eintragsfeld speichern und denselben Hinweis nicht erneut zeigen. Beim Übernehmen wie
beim normalen Bearbeiten speichern (Verlauf bleibt erhalten).

## 4. Einstellung „Bankdaten aktualisieren“

- Start: `bankdaten::laden(Some(&ordner))` statt `Bankdaten::eingebaut()`.
- Knopf: `bankdaten::nachladen(&holen, &ordner, &daten)` im Hintergrund; Meldung mit neuem Stand oder
  Fehlertext (`Fehler` ist auf Deutsch).
- Nichts wird ohne Knopfdruck abgerufen.

### Vor dem ersten Einsatz nötig

1. **Ablageort:** das öffentliche Repository `physikalis/cardfold-bankdaten` (nur Daten). Die
   Stammdaten bleiben hier in `data/banken/`; zum Veröffentlichen werden die Länderdateien, `bins.csv`
   und `paket_bauen.py` dorthin kopiert, dort `python paket_bauen.py` ausgeführt und gepusht.
2. **Schlüssel:** Du erzeugst ihn selbst (`minisign -G`), der geheime Teil bleibt bei dir. Die zweite
   Zeile der `.pub`-Datei kommt in `PRUEFSCHLUESSEL`. Solange sie fehlt, lädt Cardfold nichts nach.
3. **Abruf:** Es gibt noch keine HTTPS-Bibliothek im Projekt. Vorschlag: `ureq` (mit rustls), eine
   Funktion für PC und Android.

### Warum mit Signatur

Die Liste enthält Anmeldeseiten und Sperrnummern. Wer sie verfälschen kann, leitet auf eine
Phishing-Seite oder eine fremde Telefonnummer um. HTTPS allein schützt nicht vor einem übernommenen
Konto beim Anbieter; die Signatur mit deinem Schlüssel schon. Ältere Pakete werden abgewiesen.
