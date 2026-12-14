"""Fasst die Länderdateien und bins.csv zu bankdaten.paket zusammen (zum Nachladen).

Aufruf:  python paket_bauen.py
Danach unterschreiben:  minisign -Sm bankdaten.paket
Beide Dateien (bankdaten.paket, bankdaten.paket.minisig) gemeinsam veröffentlichen.
"""

import datetime
import pathlib

ORDNER = pathlib.Path(__file__).resolve().parent


def main() -> None:
    stand = datetime.datetime.now().strftime("%Y-%m-%dT%H:%M")
    teile = [f"cardfold-bankdaten 1\nstand: {stand}\n"]
    dateien = sorted(ORDNER.glob("??.md")) + [ORDNER / "bins.csv"]
    for datei in dateien:
        text = datei.read_text(encoding="utf-8").rstrip("\n")
        teile.append(f"=== {datei.name}\n{text}\n")
    (ORDNER / "bankdaten.paket").write_text("".join(teile), encoding="utf-8", newline="\n")
    print(f"bankdaten.paket: {len(dateien)} Dateien, Stand {stand}")


if __name__ == "__main__":
    main()
