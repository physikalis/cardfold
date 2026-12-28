# Online-Fassung veröffentlichen: zwei gleiche Kopien mit zwei Wächtern

Stand 28.12.2026 · **online** unter <https://physikalis.github.io/cardfold-reader/> und <https://cardfold.physikalis.de/> ·
beide Wächter eingerichtet

Repository `physikalis/cardfold-reader` (öffentlich), lokale Kopie im Ordner `cardfold-reader` neben diesem Repository.

Eine eigene Download-Datei gibt es seit dem 14.12.2026 nicht mehr. Wer prüfen will, lädt `index.html` mit Liste und
Signatur aus dem Repository. Erklärung, Startknopf und Prüfcode stehen auf <https://physikalis.de/werkzeuge/cardfold-leser/>.

## Was wo läuft

| Wo | Was | Wann |
|---|---|---|
| GitHub Pages | die App (`dist/github/`) | immer |
| netcup, `cardfold.physikalis.de` | dieselbe App, Datei für Datei gleich | immer |
| GitHub, Zeitplan „Waechter“ | beide Kopien gegen die signierte Liste prüfen, dazu den Prüfcode auf der Seite von physikalis.de | täglich |
| GitHub, Zeitplan „Wach halten“ | Lebenszeichen-Commit, beide Zeitpläne wieder einschalten | 1. und 15. |
| netcup, geplante Aufgabe | beide Kopien gegen die eigenen Prüfsummen prüfen, GitHub-Wächter beobachten | täglich |

Der Laptop wird nur beim Veröffentlichen gebraucht. Auf netcup liegt **kein** GitHub-Zugangsschlüssel: Ein
gehacktes WordPress im selben Paket könnte ihn sonst lesen.

## Einmalig (erledigt)

Repository angelegt, Pages auf Zweig `main` eingeschaltet, beide Zeitpläne einmal erfolgreich gelaufen. In der
Organisation `physikalis` möglichst keine weitere Seite über GitHub Pages veröffentlichen: Alle teilen sich denselben
Speicher im Browser. Seit dem 28.12.2026 gibt es dort dennoch die Wappen-Werkstatt (Repo `physikalis/wappen-werkstatt`);
ihre Content-Security-Policy lässt nur ihr eigenes Skript zu und darf nicht gelockert werden. Offen: Der Quelltext ist noch nicht öffentlich (die Lizenz ist GPL).

## Bei jeder neuen Fassung

Bauen und signieren (im Ordner `web`):

```powershell
python bauen.py
```

```powershell
gpg --armor --detach-sign "dist\github\SHA256SUMS.txt"
```

Den **Inhalt** von `dist/github/` (auch `.github`, `.nojekyll`, `.gitattributes`) in das Pages-Repository kopieren.
Vorher dort `git pull` (wegen der Lebenszeichen-Commits), dann committen und hochladen. Die neue Seite ist nach
etwa zehn Minuten überall sichtbar.

**Reihenfolge: erst GitHub, dann physikalis.de.** Bis beide gleich sind, lässt sich der Reader nicht neu installieren, und
installierte behalten ihre Fassung. Danach bei netcup (Plesk, Dateimanager) möglichst gleich nacheinander:

1. Zweite Kopie packen, `cardfold.physikalis.de.zip` nach `/cardfold.physikalis.de/httpdocs` hochladen, dort mit „Vorhandene
   Dateien ersetzen“ entpacken und die ZIP-Datei löschen:

   ```powershell
   python kopie\packen.py dist\github
   ```
2. `fassung.json` unter dem Namen `fassung.daten` nach `/httpdocs/cardfold/` (nur für installierte Leser 0.2.0 vom 28.12.2026
   mit dem Prüfcode 🐱 📱 🚧 🦆 🍊 🍦, die dort vergleichen).
3. `pruefcode.json` in den Ordner der WordPress-Seite, siehe unten.
4. `dist/netcup/waechter.php` nach `/waechter`. Bis dahin meldet netcup zu Recht eine Abweichung.

Zum Schluss beide Wächter einmal von Hand starten.

## Emoji-Prüfcode

`bauen.py` berechnet aus der SHA-256 von `index.html` sechs Emojis und schreibt sie in die README, in `pruefen.html`
(Prüffeld) und in `pruefcode.json` (Sollwert). Verfahren und Liste stehen nur in `pruefcode/pruefcode.js`: SHA-256 →
PBKDF2-HMAC-SHA-256 mit 1 000 000 Runden → die ersten sechs Byte wählen je eines von 256 Emojis (48 Bit). Jede
Änderung daran ändert alle Codes, dann `VERFAHREN` und `SALT` erhöhen.

Alle drei Dateien stehen in der signierten Liste. Die Wächter vergleichen nur, sie schreiben nie neue Sollwerte.
Nach jeder neuen Fassung `pruefcode.json` auf physikalis.de ersetzen, bei netcup in
`httpdocs/physikalis/wp-content/plugins/physikalis-werkzeuge/werkzeuge/cardfold-leser/` und in derselben Quelle unter
`Physikalis-Web/Code`. Die Seite <https://physikalis.de/werkzeuge/cardfold-leser/> zeigt ihn an (de, en, es). Der
GitHub-Wächter vergleicht sie mit der signierten Fassung.

## Vergleich vor Installation und Aktualisierung

`bauen.py` schreibt `fassung.json`: Stand (Bauzeit), Kennung und SHA-256 je Datei. Jede Kopie holt vor der Installation und
vor jeder Aktualisierung `fassung.json`, `sw.js` und alle Dateien der anderen Kopie und rechnet alles nach (Ablauf und Grenzen
am Anfang von `www/sw.js`). Nur bei völliger Gleichheit wird die Fassung übernommen, und erst dann bekommt die Seite ihr
Manifest, ohne das kein Browser „Als App installieren“ anbietet. Das iPhone erlaubt „Zum Home-Bildschirm“ immer; die so
gestartete App prüft selbst und öffnet ohne bestandene Prüfung keinen Tresor.

Dafür müssen beide Kopien `Access-Control-Allow-Origin: *` senden. GitHub Pages tut das von sich aus. Bei netcup liefert nginx
bekannte Endungen direkt aus, ohne diese Kopfzeile; deshalb liegen die Dateien als `dateien/<Name>.daten` und kommen über
`kopie/.htaccess` unter ihrem richtigen Namen. Neben der `.htaccess` nie zusätzlich eine echte `index.html` usw. ablegen.

Grenze: Wer den Server beherrscht, von dem installiert wird, kann den Vergleich aus der `sw.js` entfernen. Das bemerken nur
die Wächter und eine schon installierte Fassung, die vor der Aktualisierung selbst vergleicht.

## netcup (eingerichtet am 14.12.2026)

Plesk (CCP > Produkte > Webhosting > *Auto-Login WEB*):

- Datei `/waechter/waechter.php`, außerhalb von `httpdocs`.
- Geplante Aufgabe „Cardfold Reader: Wächter (täglich)“: *PHP-Skript ausführen*, PHP 8.5, täglich 08:30, Argumente
  `https://physikalis.github.io/cardfold-reader/ physikalis/cardfold-reader github@physikalis.de`.
  Scheitert PHP selbst, meldet Plesk das an dieselbe Adresse.
- Testmail: bei der Aufgabe `test` an die Argumente anhängen, *Jetzt ausführen*, `test` wieder entfernen.

Der Testlauf am 14.12.2026 war in Ordnung (8 Dateien). Am Monatsersten kommt eine Lebenszeichen-Mail. Bleibt sie
aus, läuft die Aufgabe nicht mehr.

## Wenn ein Alarm kommt

Kommt er direkt nach einer neuen Fassung, fehlt meist nur das neue `waechter.php`. Sonst: Seite abschalten
(*Settings > Pages*), GitHub-Kennwort und Zugänge erneuern, Repository-Verlauf prüfen. Wer die Seite in dieser Zeit
benutzt hat, sollte sein Hauptpasswort und die wichtigen Zugänge ändern.

## Grenzen

- Die Wächter melden nur, sie verhindern nichts. Zwischen zwei Prüfungen liegt bis zu ein Tag.
- Wer das GitHub-Konto übernimmt, kann den GitHub-Wächter abschalten oder ändern; dann bleibt netcup.
- GitHub sagt nicht verbindlich, was einen Zeitplan wach hält. netcup meldet, wenn er trotzdem stillsteht.
- Der Signaturschlüssel läuft am 09.12.2028 ab; danach schlägt der GitHub-Wächter Alarm, bis er erneuert ist.
