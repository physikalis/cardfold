# Testzugänge (nur erfundene Testwerte, keine echten Daten)

| Tresor | Ort | Hauptpasswort |
|---|---|---|
| Testtresor.kdbx, Android-Testtresor.kdbx | testdaten/, Redmi (App-Daten) | `Test-Passwort 123!` |
| Handy.kdbx (Abgleichtest über 127.0.0.1) | Scratch-Ordner `abgleich` | `Gerät-B Test 456!` |
| Testtresor (Laptop (Test)).kdbx, übernommen per Abgleich am 10.12.2026 | Redmi (App-Daten), öffnet sich jetzt beim Start | `test1234` |

Hinweis Redmi: Die Probe öffnet den zuletzt übernommenen Tresor (Datei `aktuell` in den App-Daten).
Der Fingerabdruck ist noch mit dem Passwort des ursprünglichen Testtresors eingerichtet.

Neues Handy per Synchronisation: Probe installieren, „Von anderem Gerät übernehmen“, Code am PC unter Synchronisation → Gerät hinzufügen; als neues Hauptpasswort für die Handy-Kopie z. B. `test1234`.
