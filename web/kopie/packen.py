"""Packt die zweite Kopie des Readers für cardfold.physikalis.de: genau die Dateien der signierten Liste, dazu Liste und Signatur.

Aufruf nach dem Unterschreiben: python packen.py <Ordner mit der veröffentlichten Fassung>
Ergebnis: dist/netcup/cardfold.physikalis.de.zip, im Dateimanager nach /cardfold.physikalis.de/httpdocs hochladen und dort entpacken."""
import hashlib, sys, time, zipfile
from pathlib import Path

HIER, quelle = Path(__file__).parent, Path(sys.argv[1])
liste = [z.split("  ", 1) for z in (quelle / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines() if z.strip()]
for summe, name in liste:
    assert hashlib.sha256((quelle / name).read_bytes()).hexdigest() == summe, f"{name} passt nicht zur Liste"
ziel = HIER.parent / "dist" / "netcup" / "cardfold.physikalis.de.zip"
ziel.parent.mkdir(parents=True, exist_ok=True)
with zipfile.ZipFile(ziel, "w", zipfile.ZIP_DEFLATED) as z:
    def rein(datei, name):
        info = zipfile.ZipInfo(name, time.localtime()[:6])
        info.create_system, info.external_attr = 3, 0o100644 << 16   # nur der Besitzer darf schreiben
        z.writestr(info, datei.read_bytes(), zipfile.ZIP_DEFLATED)
    rein(HIER / ".htaccess", ".htaccess")
    for name in [n for _, n in liste] + ["SHA256SUMS.txt", "SHA256SUMS.txt.asc"]:
        rein(quelle / name, f"dateien/{name}.daten")
print(f"{ziel}: {len(liste) + 2} Dateien")
