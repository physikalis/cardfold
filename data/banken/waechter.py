"""Wächter: prüft, ob die Angaben der Länderdateien noch auf ihren Quellen stehen.

Aufruf (im Daten-Repository neben den Länderdateien, oder in data/banken/):
    python waechter.py [--land DE,AT] [--hoechstens N] [--speichern] [--bericht bericht.md]

Je Zeile mit Status `belegt` oder `unsicher`:
  - Telefonnummern (sperrnotruf_*, service_*): Die Ziffern der Nummer müssen noch auf der Quellseite stehen.
  - Verweise (login, website, app_play, app_appstore): Die Adresse muss noch erreichbar sein.
Seiten, die sich nicht abrufen lassen (Sperre, Anmeldung, nur mit JavaScript), gelten als „nicht prüfbar“ und
lösen nie eine Meldung aus. Gemeldet wird nur, was beim vorigen Lauf noch stimmte und jetzt nicht mehr
(„Stand“ in waechter/stand.json). Der Erstlauf legt nur den Stand an. Es wird nichts verändert außer dieser
Stand-Datei; was geprüft werden muss, kommt als Bericht (GitHub-Issue durch den Arbeitsablauf).

Zusätzlich beobachtet er Seiten aus `waechter/beobachten.txt` (eine Adresse je Zeile, `#` = Kommentar) auf
Änderungen des sichtbaren Textes, z. B. für Vorschriften zu Ausweisdokumenten.
"""

import argparse
import concurrent.futures
import hashlib
import html
import json
import pathlib
import re
import sys
import threading
import time
import urllib.error
import urllib.request

ORDNER = pathlib.Path(__file__).resolve().parent
STAND = ORDNER / "waechter" / "stand.json"
BEOBACHTEN = ORDNER / "waechter" / "beobachten.txt"
NUMMERN = {"sperrnotruf_inland", "sperrnotruf_ausland", "service_inland", "service_ausland"}
VERWEISE = {"login", "website", "app_play", "app_appstore"}
AGENT = "Mozilla/5.0 (compatible; cardfold-waechter; +https://github.com/physikalis/cardfold-bankdaten)"
HOECHSTENS_BYTES = 3 * 1024 * 1024
PAUSE_JE_HOST = 1.0

_sperren: dict[str, threading.Lock] = {}
_letzter: dict[str, float] = {}
_gate = threading.Lock()


def host_von(url: str) -> str:
    return re.sub(r"^https?://([^/:?#]+).*$", r"\1", url).lower()


def abrufen(url: str) -> tuple[int | None, str]:
    """(HTTP-Status oder None, Text). Höchstens eine Anfrage je Sekunde und Host."""
    host = host_von(url)
    with _gate:
        sperre = _sperren.setdefault(host, threading.Lock())
    with sperre:
        warte = _letzter.get(host, 0) + PAUSE_JE_HOST - time.monotonic()
        if warte > 0:
            time.sleep(warte)
        try:
            anfrage = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept-Language": "de,en;q=0.8,es;q=0.6"})
            with urllib.request.urlopen(anfrage, timeout=20) as r:
                roh = r.read(HOECHSTENS_BYTES)
                status = r.status
                satz = r.headers.get_content_charset() or "utf-8"
        except urllib.error.HTTPError as e:
            status, roh, satz = e.code, b"", "utf-8"
        except Exception:
            status, roh, satz = None, b"", "utf-8"
        finally:
            _letzter[host] = time.monotonic()
    try:
        text = roh.decode(satz, errors="replace")
    except LookupError:
        text = roh.decode("utf-8", errors="replace")
    return status, text


def sichtbar(text: str) -> str:
    text = re.sub(r"(?is)<(script|style|noscript)\b.*?</\1>", " ", text)
    text = re.sub(r"(?s)<[^>]+>", " ", text)
    return re.sub(r"\s+", " ", html.unescape(text)).strip()


def ziffern(text: str) -> str:
    return re.sub(r"\D", "", text)


def zeilen_lesen(dateien: list[pathlib.Path]) -> list[dict]:
    """Zeilen aller Länderdateien: land, bank, feld, wert, status, quelle."""
    out = []
    for datei in dateien:
        bank = ""
        for z in datei.read_text(encoding="utf-8").splitlines():
            if z.startswith("## "):
                bank = z[3:].strip()
            elif z.startswith("|") and bank:
                s = [x.strip().replace("\\|", "|") for x in re.split(r"(?<!\\)\|", z.strip().strip("|"))]
                if len(s) >= 5 and s[2] in ("belegt", "unsicher"):
                    out.append({"land": datei.stem[:2].upper(), "bank": bank, "feld": s[0], "wert": s[1], "quelle": s[4]})
    return out


def pruefen(zeilen: list[dict], arbeiter: int = 8) -> dict[str, dict]:
    """Ergebnis je Zeile: {schluessel: {"befund": ok|fehlt|quelle-weg|nicht-pruefbar, ...}}."""
    seiten: dict[str, tuple[int | None, str]] = {}
    aufgaben = set()
    for z in zeilen:
        if z["feld"] in NUMMERN and z["wert"] and z["quelle"].startswith("http"):
            aufgaben.add(z["quelle"])
        elif z["feld"] in VERWEISE and z["wert"].startswith("http"):
            aufgaben.add(z["wert"])
    with concurrent.futures.ThreadPoolExecutor(arbeiter) as pool:
        for url, erg in zip(sorted(aufgaben), pool.map(abrufen, sorted(aufgaben))):
            seiten[url] = erg
    gesehen = {u: ziffern(sichtbar(t)) for u, (s, t) in seiten.items()}
    ergebnis = {}
    for z in zeilen:
        schluessel = f"{z['land']}/{z['bank']}/{z['feld']}/{z['wert']}"
        if z["feld"] in NUMMERN and z["wert"] and z["quelle"].startswith("http"):
            status, _ = seiten[z["quelle"]]
            nummer = ziffern(z["wert"])
            if status in (404, 410):
                befund = "quelle-weg"
            elif status is None or status >= 400 or len(nummer) < 3:
                befund = "nicht-pruefbar"
            elif not gesehen[z["quelle"]]:
                befund = "nicht-pruefbar"  # Seite ohne Text (JavaScript)
            else:
                befund = "ok" if nummer[-8:] in gesehen[z["quelle"]] else "fehlt"
        elif z["feld"] in VERWEISE and z["wert"].startswith("http"):
            status, _ = seiten[z["wert"]]
            befund = "fehlt" if status in (404, 410) else ("ok" if status and status < 400 else "nicht-pruefbar")
        else:
            continue
        ergebnis[schluessel] = {"befund": befund, "land": z["land"], "bank": z["bank"], "feld": z["feld"], "wert": z["wert"], "quelle": z["quelle"]}
    return ergebnis


def beobachtete_seiten() -> dict[str, str]:
    if not BEOBACHTEN.exists():
        return {}
    urls = [z.strip() for z in BEOBACHTEN.read_text(encoding="utf-8").splitlines() if z.strip() and not z.lstrip().startswith("#")]
    out = {}
    for url in urls:
        status, text = abrufen(url)
        if status and status < 400:
            out[url] = hashlib.sha256(sichtbar(text).encode("utf-8")).hexdigest()
    return out


def vergleichen(alt: dict, neu: dict) -> list[str]:
    """Meldungen: was vorher stimmte und jetzt nicht mehr."""
    meldungen = []
    for k, n in sorted(neu.items()):
        a = alt.get("zeilen", {}).get(k)
        if a and a["befund"] == "ok" and n["befund"] in ("fehlt", "quelle-weg"):
            was = {"fehlt": "nicht mehr auf der Quelle gefunden" if n["feld"] in NUMMERN else "nicht mehr erreichbar (404)",
                   "quelle-weg": "Quellseite nicht mehr vorhanden (404)"}[n["befund"]]
            meldungen.append(f"- **{n['land']} · {n['bank']} · {n['feld']}**: `{n['wert']}` {was} – Quelle: {n['quelle']}")
    return meldungen


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--land", help="nur diese Länderkürzel, z. B. DE,AT")
    p.add_argument("--hoechstens", type=int, help="nur die ersten N Zeilen (zum Ausprobieren)")
    p.add_argument("--speichern", action="store_true", help="Stand in waechter/stand.json fortschreiben")
    p.add_argument("--bericht", type=pathlib.Path, help="Bericht (Markdown) in diese Datei schreiben")
    a = p.parse_args()

    dateien = sorted(ORDNER.glob("??.md"))
    if a.land:
        wahl = {x.strip().lower() for x in a.land.split(",")}
        dateien = [d for d in dateien if d.stem in wahl]
    zeilen = zeilen_lesen(dateien)
    if a.hoechstens:
        zeilen = zeilen[: a.hoechstens]
    neu = pruefen(zeilen)
    seiten = beobachtete_seiten() if not a.land else {}

    alt = json.loads(STAND.read_text(encoding="utf-8")) if STAND.exists() else {}
    erstlauf = not alt
    meldungen = [] if erstlauf else vergleichen(alt, neu)
    for url, h in sorted(seiten.items()):
        if alt.get("seiten", {}).get(url) not in (None, h):
            meldungen.append(f"- **Beobachtete Seite hat sich geändert**: {url}")

    zahlen = {b: sum(1 for v in neu.values() if v["befund"] == b) for b in ("ok", "fehlt", "quelle-weg", "nicht-pruefbar")}
    print(f"{len(neu)} Angaben geprüft: {zahlen}", file=sys.stderr)
    bericht = ""
    if erstlauf:
        print("Erstlauf: Stand angelegt, keine Meldungen.", file=sys.stderr)
    elif meldungen:
        bericht = ("Der Wächter hat Änderungen gefunden. Bitte die Angaben an der Quelle prüfen und die Länderdatei anpassen "
                   "(Status `alt`, wenn der Wert nicht mehr gilt).\n\n" + "\n".join(meldungen)
                   + f"\n\nGeprüft: {len(neu)} Angaben ({zahlen['ok']} bestätigt, {zahlen['nicht-pruefbar']} nicht prüfbar).\n")
    if a.bericht:
        a.bericht.write_text(bericht, encoding="utf-8", newline="\n")
    elif bericht:
        print(bericht)
    if a.speichern:
        # Was nicht prüfbar war, behält den früheren Befund (eine kurze Störung der Seite löscht nichts).
        zeilen_neu = dict(alt.get("zeilen", {}))
        for k, v in neu.items():
            frueher = alt.get("zeilen", {}).get(k)
            zeilen_neu[k] = frueher if v["befund"] == "nicht-pruefbar" and frueher else v
        STAND.parent.mkdir(parents=True, exist_ok=True)
        STAND.write_text(json.dumps({"zeilen": zeilen_neu, "seiten": seiten or alt.get("seiten", {})}, ensure_ascii=False, indent=0, sort_keys=True) + "\n",
                         encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
