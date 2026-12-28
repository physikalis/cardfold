# Konzept: Cardfold Reader ohne Herunterladen starten

Stand 13.12.2026 · **entschieden** · online unter <https://physikalis.github.io/cardfold-reader/>

## Entscheidung
Online-Fassung auf **GitHub Pages** (`physikalis/cardfold-reader`), als Übergangslösung für iPhone-Nutzer und Leute, die
nichts selbst prüfen, bis eine App im Store ist. Warnung mit Verweis auf KeePassium, KeePassDX und KeePassXC;
zwei Wächter (GitHub und netcup). Anleitung: „Anleitung Veröffentlichung.md“. Die netcup-Subdomain und die
Firefox-Erweiterung werden nicht verfolgt (Erweiterungen laufen nicht auf dem iPhone).
Der Rest dieses Papiers ist die Abwägung, die dazu geführt hat.

## Wunsch
Direkt auf physikalis.de starten. Der Code wird erst per Signatur geprüft und dann ausgeführt. Dazu Warnung,
Haftungshinweis und Verweis auf KeePassXC/KeePassDX.

## Befund: Die eingefrorene Ladeseite gibt es im Browser nicht
Die Idee war: ein kleiner Service Worker mit fest eingebautem öffentlichen Schlüssel startet nur signierte Fassungen.
Das hält einem gehackten Server nicht stand:

1. Den Service Worker holt der Browser selbst vom Server und vergleicht ihn bei jedem Aufruf, spätestens nach
   24 Stunden. Der alte Worker wird dabei nicht gefragt und kann den neuen nicht ablehnen.
2. Wer den Server beherrscht, liefert einen neuen Worker ohne Prüfung. Der darf sofort übernehmen.
3. Der Server kann den Speicher der Seite auch per Kopfzeile löschen lassen. Dann ist wieder „erster Besuch“.
4. Subresource Integrity und CSP kommen mit der Seite vom selben Server.

Damit stimmt der Satz aus der Aufgabenliste **nicht**, nach der ersten Installation sei das so sicher wie eine
heruntergeladene Datei.

Die Signaturprüfung würde nur helfen, wenn jemand die Programmdatei austauschen kann, den Worker aber nicht.
Auf einem Webspace liegen beide nebeneinander. Sie sähe nach Schutz aus und wäre fast keiner.
**Vorschlag: nicht bauen.**

Die Browser-Funktion, die das Problem lösen soll (WAICT), gibt es Mitte 2026 nur als Versuch in Firefox Nightly
(<https://hacks.mozilla.org/2026/05/trustworthy-javascript-for-the-open-web/>, <https://waict.dev/>).

## Zweiter Befund: nie in dieselbe Adresse wie WordPress
Liegt der Leser unter `physikalis.de/…`, teilt er sich den „Ursprung“ mit WordPress. Jedes Skript dort (Plugin,
Theme, eingeschleuster Code) kann den Offline-Speicher der App überschreiben, auch dauerhaft über eine spätere
Bereinigung des Servers hinaus, und ein Fenster mit dem Leser auslesen.
(Seit 28.12.2026 umgesetzt: zweite Kopie unter <https://cardfold.physikalis.de/>, Einrichtung in `kopie/.htaccess`.)

Eine Online-Fassung gehört deshalb auf eine **eigene Subdomain** (z. B. `cardfold.physikalis.de`) mit
ausschließlich diesen Dateien.

## Möglichkeiten

| | Weg | Gehackter Server kann Nutzer angreifen? | Komfort | Aufwand |
|---|---|---|---|---|
| A | Nur herunterladen und prüfen (heute) | nein, wenn geprüft | gering; keine installierbare App | keiner |
| B | Online-Seite und App auf eigener Subdomain, mit Warnung | **ja, bei jeder Nutzung mit Netz** | hoch | gebaut, nur hochladen |
| C | Erweiterung für Firefox | nein: Code kommt signiert von Mozilla, nicht vom Server | hoch, einmal installieren | neu zu bauen |
| D | Kleine Starterdatei auf der Festplatte lädt signierte Fassungen nach | nein | man muss doch herunterladen | neu zu bauen |

Zu **C**: Das kommt dem Wunsch „erst prüfen, dann ausführen“ am nächsten. Geprüft wird allerdings Mozillas
Signatur, nicht GnuPG. Man vertraut dann Mozilla und dem eigenen Entwicklerkonto dort (mit zweitem Faktor sichern).
Gilt für Firefox, nicht für Edge, Chrome oder iPhone. Das Konto müsstest du selbst anlegen.

Zu **D**: Technisch sauber, weil die Starterdatei nie vom Server kommt. Gegenüber A spart sie aber nur das erneute
Herunterladen bei neuen Fassungen. Nicht empfohlen.

## Restrisiken bei B
- Gehackter Server oder gestohlene Zugangsdaten zum Webspace: Hauptpasswort und ganzer Tresor lesbar, ohne dass
  man es merkt.
- Der Hinweis „neue Fassung“ in der App ist Komfort, kein Schutz. Nach dem Schließen aller Fenster gilt die neue
  Fassung ohnehin, und ein bösartiger Worker zeigt keinen Hinweis.
- Haftung: Der Hinweis „ohne Gewähr und, soweit gesetzlich zulässig, ohne Haftung“ ist keine Rechtsberatung;
  Vorsatz lässt sich nicht ausschließen.
- Unabhängig vom Weg: Browser-Erweiterungen mit Zugriff auf alle Seiten können mitlesen.

## Verworfen außerdem
- **Prüfskript auf der WordPress-Seite, das netcup und GitHub vergleicht und weiterleitet:** Der Prüfer sitzt an der
  schwächsten Stelle, und ein Server kann dem Prüfabruf andere Dateien liefern als dem Seitenaufruf.
- **Let's Encrypt / TLS-Zertifikate:** bestätigen die Domain, nicht den Inhalt.
- **Lokale Datei auf dem iPhone:** Die Dateien-App führt kein JavaScript aus.

## Nachtrag 14.12.2026

Die Download-Datei (Variante A) ist gestrichen: Auf dem iPhone läuft sie nicht, am PC und auf Android gibt es Programme.
