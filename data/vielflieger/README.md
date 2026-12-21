# Vielfliegerdaten

Quelle für den Kartentyp „Vielfliegerkonto“. Aufbau wie `data/banken`: **eine Zeile = eine Angabe**, mit
eigener Quelle und eigenem Prüfdatum. Aus diesen Dateien baut `vielflieger_bauen.py` die Importdatei
`vielflieger.json`, die Cardfold (PC, Android, Leser) einliest.

| Datei | Inhalt |
|---|---|
| `allianzen_star.md`, `allianzen_oneworld.md`, `allianzen_skyteam.md` | Allianzstufen, Vorteile bei allen Mitgliedern, Mitglieder |
| `star.md`, `oneworld.md`, `skyteam.md` | Programme der Mitgliedsgesellschaften |
| `amerika_europa.md` | Programme ohne Allianz in Amerika und Europa |
| `asien_nahost_afrika_ozeanien.md` | Programme ohne Allianz in den übrigen Regionen |

## Abschnitte

Je Programm eine Überschrift `## <Kennung>` (Kleinbuchstaben und Bindestriche: `miles-more`, `flying-blue`,
`latam-pass`, `aadvantage`). Jede Kennung kommt über alle Dateien nur einmal vor. Ein Programm, das mehrere
Fluggesellschaften gemeinsam haben (Miles & More, Flying Blue, LATAM Pass), steht nur einmal, die
Gesellschaften als `airline`-Zeilen.

## Spalten

`| Feld | Wert | Status | Geprüft | Quelle | Anmerkung |`

| Spalte | Inhalt |
|---|---|
| Feld | fester Schlüssel, siehe unten; ein Feld darf mehrfach vorkommen |
| Wert | die Angabe selbst |
| Status | `belegt` = auf der Seite des Programms bzw. im offiziellen Store selbst gelesen; `unsicher` = nur Suchmaschinenauszug, Drittseite oder ungeprüfte Übernahme; `offen` = nicht gefunden (Wert leer); `alt` = früher gültiger Wert |
| Geprüft | TT.MM.JJJJ |
| Quelle | eine URL |
| Anmerkung | freier Text |

Ein senkrechter Strich im Text wird als `\|` geschrieben. **Ändert sich eine Angabe:** neue Zeile eintragen,
die alte Zeile stehen lassen und ihren Status auf `alt` setzen.

## Felder eines Programms

| Feld | Wert |
|---|---|
| name, kurz | voller Name, Kurzname (wie auf der Karte) |
| frueher | frühere Namen, durch `;` getrennt |
| airline | `IATA; Name; Rolle` – Rolle `eigen` (Programm der Gesellschaft) oder `teilnehmend` (sammelt und nutzt dasselbe Konto) |
| allianz | `star`, `oneworld`, `skyteam` oder `keine` |
| waehrung | Name der Prämienwährung (Meilen, Punkte, Avios …) |
| statuswaehrung | Name der Statuswährung (Points, XP, Loyalty Points, Statusmeilen …) |
| stufe | `Name; Rang; Allianzstufe` – Rang 0 = Einstieg, aufsteigend; Allianzstufe `star_silver`, `star_gold`, `ow_ruby`, `ow_sapphire`, `ow_emerald`, `st_elite`, `st_elite_plus` oder leer |
| farbe | `Stufe; #RRGGBB` – Grundfarbe der Statuskarte |
| qualifikation | `Stufe; Text` – was man für die Stufe braucht (kurz) |
| vorteil | `Stufe; Text` – ein Vorteil bei den eigenen Gesellschaften, je Zeile einer (Lounge, Freigepäck, Priorität, Sitzplatzwahl, Upgrades, Bonusmeilen) |
| vorteil_partner | `Stufe; Text` – Vorteil bei Partnern außerhalb der Allianz (z. B. LATAM bei Delta) |
| gueltigkeit | wie lange der Status gilt |
| verfall | wann Prämienmeilen verfallen |
| nummer | `Länge; Muster` der Mitgliedsnummer, z. B. `15; 222… oder 992…` |
| barcode | Strichcode der digitalen Karte: `qr`, `pdf417`, `aztec`, `code128` oder `none` |
| website, login | Startseite, Anmeldeseite |
| service | Telefonnummer, Anmerkung: für wen/welche Stufe |
| app_play, app_appstore | Verweise auf die App |
| logo | URL eines Programmlogos, möglichst SVG (offizielle Seite oder Wikimedia Commons, Dateiseite `…/wiki/File:…`) |
| logo_airline | `IATA; URL` – Logo einer beteiligten Fluggesellschaft |
| hinweis | Text, den Cardfold beim Eintrag zeigt (z. B. Programmwechsel) |

## Felder einer Allianz (`allianzen_*.md`)

| Feld | Wert |
|---|---|
| name | Name der Allianz |
| stufe | `Kennung; Name` – z. B. `star_gold; Star Alliance Gold` |
| vorteil | `Kennung; Text` – gilt bei allen Mitgliedern |
| mitglied | `IATA; Name; Programmkennung` |
| logo | URL des Allianzlogos |

## Skripte

```powershell
python data/vielflieger/vielflieger_bauen.py
```

baut `vielflieger.json` (prüft dabei Kennungen, Stufen, Farben und Verweise). Mit `--pruefen` ruft es
zusätzlich jede Quellseite ab und vergleicht sie mit dem letzten Abruf (`quellen_stand.json`). Geänderte
oder nicht mehr erreichbare Seiten stehen in `pruefbericht.md`, mit den Zeilen, die davon abhängen. Die
Angaben selbst ändert das Skript nie: Wer eine Seite nachgelesen hat, trägt die neue Zeile ein (die alte
wird `alt`) und baut neu.

```powershell
python data/vielflieger/logos_holen.py
```

lädt die Logos aus den Feldern `logo` und `logo_airline` nach `data/logos` (`<kennung>.svg`,
`airline-<iata>.svg`). Vorhandene Dateien werden nicht überschrieben: weicht das neue Logo ab, wird die
alte Datei zuerst in „… alt vom TT.MM.JJJJ“ umbenannt. `data/logos` bleibt außerhalb von Git.
