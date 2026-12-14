# Online-Fassung veröffentlichen: GitHub Pages mit zwei Wächtern

Stand 13.12.2026 · vorbereitet, **noch nichts veröffentlicht**

## Was wo läuft

| Wo | Was | Wann |
|---|---|---|
| GitHub Pages | die App (`dist/github/`) | immer |
| GitHub, Zeitplan „Waechter“ | Online-Dateien gegen die signierte Liste prüfen | täglich |
| GitHub, Zeitplan „Wach halten“ | Lebenszeichen-Commit, beide Zeitpläne wieder einschalten | 1. und 15. |
| netcup, geplante Aufgabe | Online-Dateien gegen die eigenen Prüfsummen prüfen, GitHub-Wächter beobachten | täglich |

Der Laptop wird nur beim Veröffentlichen gebraucht. Auf netcup liegt **kein** GitHub-Zugangsschlüssel: Ein
gehacktes WordPress im selben Paket könnte ihn sonst lesen.

## Einmalig

1. **GitHub-Konto sichern** (Passkey oder zweiter Faktor).
2. **Kostenlose Organisation anlegen**, z. B. `cardfold-app`. Der Name wird zur Adresse.
3. Darin ein **öffentliches** Repository mit dem Namen `<organisation>.github.io`. Nichts anderes in dieser
   Organisation veröffentlichen, damit keine zweite Seite denselben Speicher im Browser nutzt.
4. Das Quelltext-Repository, auf das `README.md` verweist, muss öffentlich und auf dem Stand der Fassung sein (GPL).
5. GitHub-Benachrichtigungen: unter *Settings > Notifications > Actions* Mails für fehlgeschlagene Läufe einschalten.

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

Danach `dist/netcup/waechter.php` neu zu netcup hochladen. Bis dahin meldet netcup zu Recht eine Abweichung.

## netcup einrichten (einmalig)

1. `waechter.php` in einen Ordner **außerhalb** von `httpdocs` legen, z. B. `/waechter/`.
2. Geplante Aufgabe anlegen: *PHP-Skript ausführen*, täglich, Argumente:
   `https://<organisation>.github.io/ <organisation>/<organisation>.github.io <deine Mailadresse>`
3. Einmal mit zusätzlichem Argument `test` ausführen: Es muss eine Mail „Cardfold-Wächter läuft“ ankommen.

Am Monatsersten kommt eine Lebenszeichen-Mail. Bleibt sie aus, läuft die Aufgabe nicht mehr.

## Wenn ein Alarm kommt

Kommt er direkt nach einer neuen Fassung, fehlt meist nur das neue `waechter.php`. Sonst: Seite abschalten
(*Settings > Pages*), GitHub-Kennwort und Zugänge erneuern, Repository-Verlauf prüfen. Wer die Seite in dieser Zeit
benutzt hat, sollte sein Hauptpasswort und die wichtigen Zugänge ändern.

## Grenzen

- Die Wächter melden nur, sie verhindern nichts. Zwischen zwei Prüfungen liegt bis zu ein Tag.
- Wer das GitHub-Konto übernimmt, kann den GitHub-Wächter abschalten oder ändern; dann bleibt netcup.
- GitHub sagt nicht verbindlich, was einen Zeitplan wach hält. netcup meldet, wenn er trotzdem stillsteht.
- Der Signaturschlüssel läuft am 09.12.2028 ab; danach schlägt der GitHub-Wächter Alarm, bis er erneuert ist.
