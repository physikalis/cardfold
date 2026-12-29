"""Baut ein signiertes Datenpaket zum Importieren in Cardfold (Aufbau: src/datenpaket.rs).

Aufruf:
    python paket_bauen.py bankdaten            # Länderdateien + bins.csv  -> bankdaten.paket
    python paket_bauen.py designs              # data/designs/banks_*.json -> designs.paket
    python paket_bauen.py vorlagen             # Ausweisvorlagen (data/doc_templates) -> vorlagen.paket
    python paket_bauen.py logos --ausgabe ORDNER [--logos QUELLE]   # *.svg -> logos.paket
    python paket_bauen.py pruefen DATEI SCHLUESSEL.pub             # Unterschrift kontrollieren

Ohne weitere Angabe entsteht ein Paket ohne Unterschrift; Cardfold fragt beim Import nach. Mit
`--signieren` wird es mit `minisign` unterschrieben (das Passwort des geheimen Schlüssels tippt man
selbst ein); die Unterschrift steht als letzter Abschnitt „=== signatur“ in derselben Datei. Pakete
mit einer Unterschrift der Betreuer (Schlüsselliste `VERTRAUTE_SCHLUESSEL` in `src/datenpaket.rs`)
nimmt Cardfold ohne Rückfrage an.

Marken-Logos von Banken und Kartennetzen dürfen nicht veröffentlicht werden: Das Logopaket
wird deshalb nie innerhalb des Repositorys geschrieben.
"""

import argparse
import datetime
import pathlib
import subprocess
import sys
import tempfile

ORDNER = pathlib.Path(__file__).resolve().parent
# Im Programm-Repository liegt das Skript in data/banken/, im Daten-Repository (physikalis/cardfold-bankdaten)
# neben den Länderdateien im Wurzelordner.
FLACH = ORDNER.parent.name != "data"
REPO = ORDNER if FLACH else ORDNER.parents[1]
DESIGNS = ORDNER / "designs" if FLACH else REPO / "data" / "designs"
VORLAGEN = ORDNER / "vorlagen" if FLACH else REPO / "data" / "doc_templates"
MARKE = "\n=== signatur\n"

ARTEN = {
    "bankdaten": ("cardfold-bankdaten 1", "bankdaten.paket"),
    "designs": ("cardfold-designs 1", "designs.paket"),
    "logos": ("cardfold-logos 1", "logos.paket"),
    "vorlagen": ("cardfold-vorlagen 1", "vorlagen.paket"),
}


def quellen(art: str, logos: pathlib.Path) -> list[pathlib.Path]:
    if art == "bankdaten":
        return sorted(ORDNER.glob("??.md")) + [ORDNER / "bins.csv"]
    if art == "designs":
        return sorted(DESIGNS.glob("banks_*.json"))
    if art == "vorlagen":
        return sorted(p for p in VORLAGEN.glob("*.json") if p.name != "laender.json")
    return sorted(logos.glob("*.svg"))


QUELLE = "https://github.com/physikalis/cardfold-bankdaten"


def inhalt(art: str, dateien: list[pathlib.Path], stand: str) -> str:
    teile = [f"{ARTEN[art][0]}\nstand: {stand}\nquelle: {QUELLE}\n"]
    for datei in dateien:
        text = datei.read_text(encoding="utf-8").replace("\r\n", "\n").rstrip("\n")
        if any(z.startswith("=== ") for z in text.split("\n")):
            sys.exit(f"{datei.name}: eine Zeile beginnt mit „=== “; das würde den Aufbau stören")
        teile.append(f"=== {datei.name}\n{text}\n")
    return "".join(teile)


def innerhalb_des_repos(pfad: pathlib.Path) -> bool:
    return REPO in pfad.resolve().parents or pfad.resolve() == REPO


def signieren(roh: str, art: str, stand: str, schluessel: pathlib.Path | None) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        datei = pathlib.Path(tmp) / "inhalt"
        datei.write_bytes(roh.encode("utf-8"))
        sig = pathlib.Path(tmp) / "inhalt.minisig"
        # Passwortabfrage von minisign läuft im Terminal des Aufrufers.
        befehl = ["minisign", "-S", "-m", str(datei), "-x", str(sig), "-t", f"cardfold {art} {stand}"]
        if schluessel:
            befehl[2:2] = ["-s", str(schluessel)]
        subprocess.run(befehl, check=True)
        return sig.read_text(encoding="utf-8").replace("\r\n", "\n")


def pruefen(datei: pathlib.Path, oeffentlich: pathlib.Path) -> None:
    """Prüft die eingebettete Unterschrift einer Paketdatei wie Cardfold (zur Kontrolle nach dem Bauen)."""
    roh = datei.read_bytes()
    pos = roh.rfind(MARKE.encode())
    if pos < 0:
        sys.exit(f"{datei.name}: keine Unterschrift gefunden")
    with tempfile.TemporaryDirectory() as tmp:
        inhalt = pathlib.Path(tmp) / "inhalt"
        sig = pathlib.Path(tmp) / "inhalt.minisig"
        inhalt.write_bytes(roh[:pos])
        sig.write_bytes(roh[pos + len(MARKE):])
        subprocess.run(["minisign", "-V", "-p", str(oeffentlich), "-m", str(inhalt), "-x", str(sig)], check=True)


def main() -> None:
    if len(sys.argv) == 4 and sys.argv[1] == "pruefen":
        pruefen(pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3]))
        return
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("art", choices=sorted(ARTEN))
    p.add_argument("--ausgabe", type=pathlib.Path, help="Zielordner (Standard: dieser Ordner; bei logos Pflicht)")
    p.add_argument("--logos", type=pathlib.Path, default=REPO / "data" / "logos", help="Quelle der Logos")
    p.add_argument("--signieren", action="store_true", help="mit minisign unterschreiben")
    p.add_argument("--schluessel", type=pathlib.Path, help="geheimer minisign-Schlüssel (Standard: der von minisign)")
    a = p.parse_args()

    ausgabe = a.ausgabe or ORDNER
    if a.art == "logos" and (a.ausgabe is None or innerhalb_des_repos(ausgabe)):
        sys.exit("Das Logopaket muss außerhalb des Repositorys liegen: --ausgabe ORDNER angeben.")
    dateien = quellen(a.art, a.logos)
    if not dateien:
        sys.exit("Keine Quelldateien gefunden.")
    stand = datetime.datetime.now().strftime("%Y-%m-%dT%H:%M")
    roh = inhalt(a.art, dateien, stand)
    ergebnis = roh + MARKE + signieren(roh, a.art, stand, a.schluessel) if a.signieren else roh
    ausgabe.mkdir(parents=True, exist_ok=True)
    ziel = ausgabe / ARTEN[a.art][1]
    ziel.write_bytes(ergebnis.encode("utf-8"))
    print(f"{ziel}: {len(dateien)} Dateien, Stand {stand}, {ziel.stat().st_size} Bytes")


if __name__ == "__main__":
    main()
