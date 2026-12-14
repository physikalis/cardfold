"""Erzeugt bins.csv aus der offenen BIN-Sammlung.

Aufruf:  python bins_bauen.py <Pfad zu bin-list-data.csv>

Quelle: https://github.com/venelinkochev/bin-list-data (CC BY 4.0, seit Februar 2025 archiviert).
Übernommen werden nur Zeilen der Herausgeber, die in den Länderdateien als `bin_herausgeber`
stehen, sowie alle girocard-Zeilen.
"""

import csv
import fnmatch
import pathlib
import re
import sys

ORDNER = pathlib.Path(__file__).resolve().parent

NETZE = {
    "VISA": "visa", "MASTERCARD": "mastercard", "MAESTRO": "maestro", "AMERICAN EXPRESS": "amex",
    "DINERS CLUB INTERNATIONAL": "diners", "DISCOVER": "discover", "JCB": "jcb",
    "CHINA UNION PAY": "unionpay", "GIROCARD": "girocard", "VPAY": "vpay",
}


def herausgeber() -> dict[tuple[str, str], str]:
    """(Land, Namensmuster) -> Kennung; `*` steht für beliebigen Text."""
    zuordnung: dict[tuple[str, str], str] = {}
    for datei in sorted(ORDNER.glob("??.md")):
        kennung = ""
        for zeile in datei.read_text(encoding="utf-8").splitlines():
            if zeile.startswith("## "):
                kennung = zeile[3:].strip()
                continue
            spalten = [s.strip() for s in zeile.strip().strip("|").split("|")]
            if len(spalten) < 3 or spalten[0] != "bin_herausgeber" or not spalten[1]:
                continue
            land, name = datei.stem.upper(), spalten[1]
            if re.match(r"^[A-Z]{2}:", name):
                land, name = name[:2], name[3:]
            vorher = zuordnung.setdefault((land, name.strip()), kennung)
            if vorher != kennung:
                sys.exit(f"Herausgeber doppelt zugeordnet: {land}:{name} -> {vorher}, {kennung}")
    return zuordnung


def umsetzen(z: dict[str, str]) -> tuple[str, str] | None:
    netz = NETZE.get(z["Brand"])
    if netz is None:
        return None
    kategorie = z["Category"].upper()
    art = {"DEBIT": "debit", "CREDIT": "credit", "CHARGE CARD": "charge"}.get(z["Type"].upper(), "")
    if "PREPAID" in kategorie:
        art = "prepaid"
    if netz == "visa" and kategorie in ("VPAY", "V PAY"):
        netz = "vpay"
    elif netz == "visa" and art == "debit":
        netz = "visa_debit"
    elif netz == "mastercard" and art == "debit":
        netz = "debit_mastercard"
    return netz, art


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    zuordnung = herausgeber()
    gefunden: set[tuple[str, str]] = set()
    namen: dict[tuple[str, str], str] = {}
    zeilen = []
    with open(sys.argv[1], encoding="utf-8", newline="") as f:
        for z in csv.DictReader(f):
            schluessel = (z["isoCode2"], z["Issuer"].strip())
            if schluessel not in namen:
                treffer = {(l, m): k for (l, m), k in zuordnung.items() if l == schluessel[0] and fnmatch.fnmatchcase(schluessel[1], m)}
                if len(set(treffer.values())) > 1:
                    sys.exit(f"Herausgeber passt zu mehreren Banken: {schluessel} -> {sorted(set(treffer.values()))}")
                gefunden.update(treffer)
                namen[schluessel] = next(iter(treffer.values()), "")
            kennung = namen[schluessel]
            ergebnis = umsetzen(z)
            if ergebnis is None or not (kennung or ergebnis[0] == "girocard"):
                continue
            if not re.fullmatch(r"\d{6,8}", z["BIN"]):
                continue
            kategorie = z["Category"].replace(";", ",").strip()
            zeilen.append(f"{z['BIN']};{ergebnis[0]};{ergebnis[1]};{kategorie};{kennung}")
    kopf = [
        "# bin;netz;art;kategorie;bank",
        "# Aus https://github.com/venelinkochev/bin-list-data, Lizenz CC BY 4.0",
        "# (https://creativecommons.org/licenses/by/4.0/). Gefiltert und umgeformt.",
        "# Stand der Quelle: Februar 2025. Nicht amtlich, alle Angaben unsicher.",
    ]
    (ORDNER / "bins.csv").write_text("\n".join(kopf + sorted(zeilen)) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(zeilen)} Nummernanfänge, {len(gefunden)} Herausgebermuster")
    fehlt = sorted(set(zuordnung) - gefunden)
    if fehlt:
        print("Nicht in der Sammlung gefunden:", "; ".join(f"{l}:{n}" for l, n in fehlt))


if __name__ == "__main__":
    main()
