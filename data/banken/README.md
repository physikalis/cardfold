# Bankdaten

Je Land eine Datei (`de.md`, `pe.md`, …; Name = Länderkürzel nach ISO 3166). Je Bank oder Kartenherausgeber
eine Überschrift `## <Kennung>` und darunter eine Tabelle: **eine Zeile = eine Angabe**, mit eigener Quelle
und eigenem Prüfdatum.

## Kennung

- Gibt es die Bank in `data/designs/banks_*.json`, gilt dieselbe Kennung (z. B. `dkb`, `bcp`, `easybank-de`);
  darüber finden Bankdaten und Kartendesign zueinander.
- Sonst Kleinbuchstaben und Bindestriche (`bank-norwegian`, `hanseatic`).
- Nummern und Seiten gelten je Markt. Bietet ein Herausgeber in mehreren Ländern an, bekommt er in jedem
  Land einen eigenen Abschnitt, die weiteren mit Länderzusatz (`revolut-es`).
- Jede Kennung kommt nur einmal vor, auch über alle Dateien.

## Spalten

`| Feld | Wert | Status | Geprüft | Quelle | Anmerkung |`

| Spalte | Inhalt |
|---|---|
| Feld | fester Schlüssel, siehe unten; ein Feld darf mehrfach vorkommen |
| Wert | die Angabe selbst |
| Status | `belegt` = auf der Seite der Bank bzw. im offiziellen Store selbst gelesen; `unsicher` = nur Suchmaschinenauszug, Drittseite oder ungeprüfte Übernahme; `offen` = nicht gefunden (Wert leer); `alt` = früher gültiger Wert |
| Geprüft | TT.MM.JJJJ |
| Quelle | eine URL |
| Anmerkung | freier Text, z. B. Öffnungszeiten |

Ein senkrechter Strich im Text wird als `\|` geschrieben.

**Ändert sich eine Angabe:** die neue Zeile eintragen und die alte Zeile **stehen lassen**, ihr Status wird
`alt`. Daran erkennt Cardfold, dass ein gespeicherter Eintrag veraltet ist, und zeigt „Aktualisierte Daten
verfügbar“. Selbst eingetragene Nummern, die nie in dieser Liste standen, werden nie beanstandet.

## Felder

| Feld | Bedeutung |
|---|---|
| name, kurz | voller Name, Kurzname (`kurz` steht im Kartennamen, z. B. „BCP Visa Debit“) |
| frueher | **frühere** Namen, durch `;` getrennt. Ein Eintrag mit einem solchen Namen gilt als veraltet |
| alias | andere Schreibweisen des heutigen Namens, durch `;` getrennt (nur zur Erkennung) |
| produkt | `Bezeichnung; Netz; Art` — Netz: `visa`, `visa_debit`, `vpay`, `mastercard`, `debit_mastercard`, `maestro`, `girocard`, `amex`, `diners`, `discover`, `jcb`, `unionpay`; Art: `credit`, `debit`, `prepaid`, `charge` |
| bin | Nummernanfang, 6 bis 8 Ziffern, nur wenn von der Bank selbst veröffentlicht |
| bin_herausgeber | Name des Herausgebers, wie er in der offenen BIN-Sammlung steht; `*` als Platzhalter (für `bins_bauen.py`) |
| sperrnotruf_inland, sperrnotruf_ausland | Karte sperren |
| service_inland, service_ausland | Kundenservice |
| login | Anmeldeseite des Online-Bankings |
| website | Startseite |
| app_play, app_appstore, app_fdroid, app_huawei, app_sonst | Verweise auf die Banking-App |
| hinweis | Text, den Cardfold beim Eintrag anzeigt, z. B. Wechsel des Kartengeschäfts |
| je_nach | Felder (durch `;` getrennt), bei denen keine Nummer allgemein gilt, weil sie je Region oder Kartenart verschieden ist. Cardfold füllt dann nichts voraus (bei `login` nur die Startseite der Bank) und bietet alle zur Auswahl an. Die Anmerkung jeder Nummer sagt, wofür sie gilt |

## Nummernanfänge (`bins.csv`)

`bin;netz;art;kategorie;bank`. Die Datei wird erzeugt, nicht von Hand gepflegt:

```powershell
python data/banken/bins_bauen.py <Pfad zu bin-list-data.csv>
```

Quelle ist [venelinkochev/bin-list-data](https://github.com/venelinkochev/bin-list-data)
(CC BY 4.0, gefiltert und umgeformt). Die Sammlung ist **seit Februar 2025 archiviert** und nicht
amtlich. Welche Herausgeber übernommen werden, steht in den Länderdateien als `bin_herausgeber`.
Selbst gepflegte Nummernanfänge kommen als Feld `bin` in die Länderdatei und gehen vor.

## Veröffentlichen (Nachladen ohne Programm-Update)

```powershell
python data/banken/paket_bauen.py bankdaten
```

Das Skript schreibt `bankdaten.paket` (ebenso `designs`, `vorlagen` und `logos`). Mit `--signieren` fragt es
`minisign` nach dem Passwort und hängt eine Unterschrift an; ohne sie fragt Cardfold beim Import nach.
Die Datei wird im Browser heruntergeladen und in Cardfold importiert.
Einzelheiten: `Einbindung.md`.

## Regeln

- Nichts raten und nichts ableiten: Was nicht gelesen wurde, ist `offen`.
- Verweise und Nummern sind sicherheitsrelevant (falsche Anmeldeseite = Phishing). `belegt` nur, wenn die
  Seite wirklich gelesen wurde.
- Keine Bank- oder Netzlogos in diesem Ordner.
