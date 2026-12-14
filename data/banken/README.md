# Bankdaten (Entwurf zur Freigabe, 13.12.2026)

Je Land eine Datei (`de.md`, `pe.md`, …). Je Bank eine Überschrift `## <Kennung>` und darunter eine Tabelle:
**eine Zeile = eine Angabe**, mit eigener Quelle und eigenem Prüfdatum.

Die Kennung ist dieselbe wie in `data/designs/banks_*.json` (z. B. `dkb`, `bcp`); darüber finden
Bankdaten und Kartendesign zueinander.

## Spalten

| Spalte | Inhalt |
|---|---|
| Feld | fester Schlüssel, siehe unten; ein Feld darf mehrfach vorkommen |
| Wert | die Angabe selbst |
| Status | `belegt` = auf der offiziellen Seite der Bank bzw. im offiziellen Store selbst gelesen; `unsicher` = nur Suchmaschinenauszug, Drittseite oder ungeprüfte Übernahme; `offen` = nicht gefunden |
| Geprüft | TT.MM.JJJJ |
| Quelle | eine URL |
| Anmerkung | freier Text, z. B. Öffnungszeiten |

Zeilen mit `offen` haben einen leeren Wert; Cardfold übernimmt sie nicht.
Ein senkrechter Strich im Text wird als `\|` geschrieben.

## Felder

| Feld | Bedeutung |
|---|---|
| name, kurz | voller Name, Kurzname |
| frueher | frühere Namen, durch `;` getrennt (dient auch der Erkennung über den Namen) |
| produkt | `Bezeichnung; Netz; Art` — Netz: `visa`, `visa_debit`, `vpay`, `mastercard`, `debit_mastercard`, `maestro`, `girocard`, `amex`, `diners`, `discover`, `jcb`, `unionpay`; Art: `credit`, `debit`, `prepaid`, `charge` |
| bin | Nummernanfang, 6 bis 8 Ziffern |
| sperrnotruf_inland, sperrnotruf_ausland | Karte sperren |
| service_inland, service_ausland | Kundenservice |
| login | Anmeldeseite des Online-Bankings |
| website | Startseite |
| app_play, app_appstore, app_fdroid, app_huawei, app_sonst | Verweise auf die Banking-App |
| hinweis | Text, den Cardfold beim Eintrag anzeigt, z. B. Wechsel des Kartengeschäfts |
