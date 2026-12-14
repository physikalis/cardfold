"""Wächter auf GitHub: vergleicht die Online-Dateien des Cardfold Readers mit der signierten Prüfsummenliste.

Aufruf: python pruefen.py [Adresse]   (ohne Adresse: die Pages-Seite dieses Repositorys)
Endet mit Fehler, sobald etwas nicht stimmt; GitHub schickt dann eine Mail über den fehlgeschlagenen Lauf.
Er meldet nur, er verhindert nichts.
"""
import hashlib, os, subprocess, sys, tempfile, urllib.parse, urllib.request
from pathlib import Path

HIER = Path(__file__).resolve().parent
FINGERABDRUCK = os.environ.get("CF_FINGERABDRUCK", "3A887E059FE09E3206DB1B23E02A89008AA82FD2")
SCHLUESSEL = Path(os.environ.get("CF_SCHLUESSEL", HIER / "Signaturschlüssel.asc"))


def adresse():
    if len(sys.argv) > 1:
        return sys.argv[1].rstrip("/") + "/"
    besitzer, name = os.environ["GITHUB_REPOSITORY"].split("/")
    return f"https://{name}/" if name.endswith(".github.io") else f"https://{besitzer}.github.io/{name}/"


def lade(url):
    anfrage = urllib.request.Request(url, headers={"User-Agent": "cardfold-waechter", "Cache-Control": "no-cache"})
    with urllib.request.urlopen(anfrage, timeout=60) as antwort:
        return antwort.read()


def signatur_gueltig(liste, signatur):
    with tempfile.TemporaryDirectory() as ordner:
        o = Path(ordner)
        (o / "liste").write_bytes(liste)
        (o / "liste.asc").write_bytes(signatur)
        (o / "schluessel.asc").write_bytes(SCHLUESSEL.read_bytes())
        gpg = ["gpg", "--homedir", ".", "--batch", "--no-autostart", "--status-fd", "1"]
        subprocess.run([*gpg, "--import", "schluessel.asc"], cwd=o, capture_output=True, check=True)
        lauf = subprocess.run([*gpg, "--verify", "liste.asc", "liste"], cwd=o, capture_output=True, text=True, errors="replace")
        # VALIDSIG nennt am Ende den Fingerabdruck des Hauptschlüssels; abgelaufene/widerrufene Schlüssel zählen nicht.
        status = [z.split() for z in lauf.stdout.splitlines() if z.startswith("[GNUPG:]")]
        gueltig = any(z[1] == "VALIDSIG" and FINGERABDRUCK in (z[2], z[-1]) for z in status)
        gut = any(z[1] == "GOODSIG" for z in status)
        return lauf.returncode == 0 and gueltig and gut


def main():
    basis, fehler = adresse(), []
    try:
        liste, signatur = lade(basis + "SHA256SUMS.txt"), lade(basis + "SHA256SUMS.txt.asc")
    except OSError as e:
        sys.exit(f"ALARM – {basis}: Prüfsummenliste oder Signatur nicht abrufbar ({e})")
    if not signatur_gueltig(liste, signatur):
        fehler.append("Signatur der Prüfsummenliste ist ungültig oder stammt nicht vom erwarteten Schlüssel.")
    hier = HIER / "SHA256SUMS.txt"
    if hier.exists() and hier.read_bytes() != liste:
        fehler.append("Die Online-Liste weicht von der Liste im Repository ab.")
    eintraege = [z.split("  ", 1) for z in liste.decode("utf-8").splitlines() if z.strip()]
    namen = [n for _, n in eintraege]
    if "index.html" not in namen or "sw.js" not in namen:
        fehler.append("In der Liste fehlen index.html oder sw.js.")
    for summe, name in eintraege:
        # Die Startadresse ohne Dateinamen muss dieselbe index.html liefern.
        for pfad in [urllib.parse.quote(name)] + ([""] if name == "index.html" else []):
            try:
                ist = hashlib.sha256(lade(basis + pfad)).hexdigest()
            except OSError as e:
                fehler.append(f"{name}: nicht abrufbar ({e})")
                continue
            if ist != summe:
                fehler.append(f"{name}{'' if pfad else ' (Startadresse)'}: Inhalt weicht von der signierten Prüfsumme ab.")
    if fehler:
        print("ALARM – Cardfold Reader unter " + basis)
        print("\n".join(" - " + f for f in fehler))
        sys.exit(1)
    print(f"In Ordnung: {len(eintraege)} Dateien unter {basis} passen zur signierten Liste.")


if __name__ == "__main__":
    main()
