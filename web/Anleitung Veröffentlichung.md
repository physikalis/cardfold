# Online-Fassung veröffentlichen: GitHub Pages mit zwei Wächtern

Stand 13.12.2026 · **online** unter <https://physikalis.github.io/cardfold-reader/> · netcup-Wächter eingerichtet

Repository `physikalis/cardfold-reader` (öffentlich), lokale Kopie im Ordner `cardfold-reader` neben diesem Repository.

Eine eigene Download-Datei gibt es seit dem 14.12.2026 nicht mehr. Wer prüfen will, lädt `index.html` mit Liste und
Signatur aus dem Repository. physikalis.de zeigt noch die alte Download-Seite; der Ersatz liegt in
„Entwurf physikalis.de Seite.html“ und ist **nicht veröffentlicht**.

## Was wo läuft

| Wo | Was | Wann |
|---|---|---|
| GitHub Pages | die App (`dist/github/`) | immer |
| GitHub, Zeitplan „Waechter“ | Online-Dateien gegen die signierte Liste prüfen | täglich |
| GitHub, Zeitplan „Wach halten“ | Lebenszeichen-Commit, beide Zeitpläne wieder einschalten | 1. und 15. |
| netcup, geplante Aufgabe | Online-Dateien gegen die eigenen Prüfsummen prüfen, GitHub-Wächter beobachten | täglich |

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

Danach `dist/netcup/waechter.php` neu zu netcup hochladen (Plesk, *Dateien > waechter*, vorhandene Datei ersetzen).
Bis dahin meldet netcup zu Recht eine Abweichung.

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
