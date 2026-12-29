"""Gleicht das öffentliche Daten-Repository (physikalis/cardfold-bankdaten) mit diesem Repository ab.

Aufruf:  python data/banken/abgleich_daten_repo.py [--ziel ORDNER] [--push]

Kopiert Länderdateien, `bins.csv`, Bauskript, Wächter und die Logo-Quellenliste, die Bankdesigns (`data/designs/banks_*.json`) und die
Ausweisvorlagen (`data/doc_templates/*.json`) in das Daten-Repository, baut dort die Logo-Sammelseite (`index.html`), schreibt dort einen Commit und mit `--push`
auch nach GitHub. Dort baut der Arbeitsablauf „Pakete bauen“ die Pakete und unterschreibt sie. Nicht kopiert
werden Logos (Marken-Logos bleiben lokal) und die Grundmuster der Karten (sie gehören zum Programm).
Ziel: `--ziel`, sonst die Umgebungsvariable CARDFOLD_DATENREPO, sonst ein Ordner `cardfold-bankdaten` neben
dem Hauptordner dieses Repositorys.
"""

import argparse
import importlib.util
import os
import pathlib
import shutil
import subprocess
import sys

HIER = pathlib.Path(__file__).resolve().parent
REPO = HIER.parents[1]


def standard_ziel() -> pathlib.Path:
    if os.environ.get("CARDFOLD_DATENREPO"):
        return pathlib.Path(os.environ["CARDFOLD_DATENREPO"])
    # In einem Worktree (.claude/worktrees/<name>) liegt der Hauptordner drei Ebenen höher.
    for p in [REPO, *REPO.parents]:
        if (p.parent / "cardfold-bankdaten" / ".git").exists():
            return p.parent / "cardfold-bankdaten"
    sys.exit("Daten-Repository nicht gefunden: --ziel ORDNER oder CARDFOLD_DATENREPO angeben.")


def git(ziel: pathlib.Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(ziel), *args], check=True, capture_output=True, text=True).stdout.strip()


def spiegeln(quellen: list[pathlib.Path], ziel: pathlib.Path, behalten: set[str] = frozenset()) -> int:
    """Kopiert die Quelldateien nach `ziel`; Dateien im Ziel, die es in der Quelle nicht mehr gibt, werden entfernt."""
    ziel.mkdir(parents=True, exist_ok=True)
    namen = {q.name for q in quellen}
    n = 0
    for q in quellen:
        z = ziel / q.name
        if not z.exists() or z.read_bytes() != q.read_bytes():
            shutil.copyfile(q, z)
            n += 1
    for z in ziel.iterdir():
        if z.is_file() and z.name not in namen and z.name not in behalten:
            z.unlink()
            n += 1
    return n


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--ziel", type=pathlib.Path)
    p.add_argument("--push", action="store_true")
    a = p.parse_args()
    ziel = a.ziel or standard_ziel()
    if not (ziel / ".git").exists():
        sys.exit(f"{ziel} ist kein Git-Ordner")

    geaendert = 0
    # Wurzel: Länderdateien und Werkzeuge; vorhandene andere Dateien (README, Arbeitsabläufe …) bleiben
    for q in [*sorted(HIER.glob("??.md")), HIER / "bins.csv", HIER / "paket_bauen.py", HIER / "waechter.py", HIER / "logo-quellen.json", HIER / "logo-weitere.json", HIER / "logo-rezepte.json"]:
        z = ziel / q.name
        if not z.exists() or z.read_bytes() != q.read_bytes():
            shutil.copyfile(q, z)
            geaendert += 1
    for z in ziel.glob("??.md"):
        if not (HIER / z.name).exists():
            z.unlink()
            geaendert += 1
    geaendert += spiegeln(sorted((REPO / "data" / "designs").glob("banks_*.json")), ziel / "designs")
    geaendert += spiegeln(sorted(p for p in (REPO / "data" / "doc_templates").glob("*.json") if p.name != "laender.json"), ziel / "vorlagen")

    # Logo-Sammelseite (Startseite von GitHub Pages): nur Dateinamen und Wikidata-Kennungen, keine Logos
    spec = importlib.util.spec_from_file_location("logo_seite_bauen", HIER / "logo_seite_bauen.py")
    modul = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modul)
    seite = modul.seite().encode("utf-8")
    if not (ziel / "index.html").exists() or (ziel / "index.html").read_bytes() != seite:
        (ziel / "index.html").write_bytes(seite)
        geaendert += 1

    git(ziel, "add", "-A")
    if not git(ziel, "status", "--porcelain"):
        print("Daten-Repository ist schon auf dem Stand.")
        return
    kopf = subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    git(ziel, "commit", "-m", f"Abgleich mit cardfold-rs {kopf}\n\nCo-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>")
    print(f"{geaendert} Dateien abgeglichen, Commit angelegt.")
    if a.push:
        git(ziel, "push", "origin", "HEAD")
        print("Nach GitHub geschoben.")


if __name__ == "__main__":
    main()
