"""Baut die Logo-Werkstatt (logo_seite_vorlage.html + Bankliste aus data/banken/*.md, Kartendesigns und data/logo-lizenzen.json).

Aufruf:  python data/banken/logo_seite_bauen.py [--ausgabe index.html]

In die Seite kommt nur die Liste der Banken mit Name, Webseite und Wikidata-/Commons-Hinweisen, keine Logos.
Aufgenommen werden nur Einträge mit `frei: true` und bekannter Commons-Datei; Wappen (`wappen *.svg`) nicht,
die kommen aus der Wappen-Werkstatt. Die Seite holt die Dateien erst
im Browser des Nutzers.
"""

import argparse
import json
import pathlib
import re

HIER = pathlib.Path(__file__).resolve().parent
REPO = HIER.parents[1]


def liste() -> list[list[str]]:
    daten = json.loads((REPO / "data" / "logo-lizenzen.json").read_text(encoding="utf-8"))
    out = []
    for name, e in sorted(daten.items()):
        commons = e.get("commons") or ""
        if name.lower().startswith("wappen"):
            continue  # Staatswappen macht die Wappen-Werkstatt
        if e.get("frei") and commons.startswith("File:") and name.endswith(".svg") and commons.lower().endswith(".svg"):
            out.append([name, commons[len("File:"):]])
    return out


def bank_logo_name(bank_id: str) -> str:
    """Wie `bank_logo_name` in src/main.rs: Dateiname (ohne .svg) des Banklogos zu einer Bankkennung."""
    return {"easybank-de": "easybank", "amex-de": "amex", "diners-pe": "diners"}.get(bank_id, bank_id)


def wikidata() -> list[list[str]]:
    """Banken mit Wikidata-Eintrag (Logo wird im Browser über P154 gefunden), soweit nicht schon in der freien Liste."""
    quellen = json.loads((HIER / "logo-quellen.json").read_text(encoding="utf-8"))
    schon = {n for n, _ in liste()}
    return [[bank_logo_name(b) + ".svg", "", q] for b, q in sorted(quellen.items()) if not b.startswith("_") and bank_logo_name(b) + ".svg" not in schon]


def _bloecke(text: str):
    return re.split(r"^## ", text, flags=re.M)[1:]


def _feld(block: str, key: str) -> str:
    m = re.search(r"^\| " + re.escape(key) + r" \| ([^|]*)\|", block, re.M)
    return m.group(1).strip() if m else ""


def eintraege() -> list[dict]:
    """Alle Logos, die die Werkstatt anbietet: Banken aus data/banken/*.md und den Kartendesigns, dazu die Marken
    und Programme aus data/logo-lizenzen.json. Je Eintrag: f Dateiname, n Name, k Kurzname, l Land (ZZ = Marken und
    Programme), w Webseite, q Wikidata-Kennung (aus logo-quellen.json), c freie Commons-Datei."""
    lizenzen = json.loads((REPO / "data" / "logo-lizenzen.json").read_text(encoding="utf-8"))
    quellen = json.loads((HIER / "logo-quellen.json").read_text(encoding="utf-8"))
    frei = {n: e["commons"][len("File:"):] for n, e in lizenzen.items()
            if e.get("frei") and (e.get("commons") or "").startswith("File:") and n.lower().endswith(".svg")
            and not n.lower().startswith("wappen") and e["commons"].lower().endswith(".svg")}
    out: dict[str, dict] = {}

    def neu(bank_id: str, name: str, kurz: str, land: str, web: str):
        f = bank_logo_name(bank_id) + ".svg"
        if f in out:
            return
        out[f] = {"f": f, "n": name or kurz or bank_id, "k": kurz if kurz != name else "", "l": land.upper(),
                  "w": web, "q": quellen.get(bank_id, ""), "c": frei.get(f, "")}

    for datei in sorted(HIER.glob("??.md")):
        for b in _bloecke(datei.read_text(encoding="utf-8")):
            bank_id = b.split("\n", 1)[0].strip()
            neu(bank_id, _feld(b, "name"), _feld(b, "kurz"), datei.stem, _feld(b, "website"))
    for datei in sorted((REPO / "data" / "designs").glob("banks_*.json")):
        for b in json.loads(datei.read_text(encoding="utf-8")).get("banks", []):
            neu(b["id"], b.get("name", ""), "", b.get("country") or "ZZ", "")
    # Lateinamerika und Zahlungsdienste (logo-weitere.json); derselbe Dienst darf in mehreren Ländern stehen
    weitere = json.loads((HIER / "logo-weitere.json").read_text(encoding="utf-8"))["laender"]
    for land, liste_land in weitere.items():
        for e in liste_land:
            f = bank_logo_name(e["id"]) + ".svg"
            schluessel = f if f not in out else f + "|" + land
            if f in out and (out[f]["l"] == land or land == "ZZ"):
                continue
            out[schluessel] = {"f": f, "n": e["name"], "k": "", "l": land, "w": e["web"],
                               "q": quellen.get(e["id"], ""), "c": frei.get(f, "")}
    for bank_id in sorted(k for k in quellen if not k.startswith("_")):
        neu(bank_id, bank_id, "", "ZZ", "")
    # Marken und Programme (Fluggesellschaften, Netze, …) mit freier Commons-Datei
    for f, c in sorted(frei.items()):
        if f not in out and not re.search(r" (motiv|kurz|weiss|neu|icon|karte|farbig|ganz|kontur|senkrecht|schwarz|alt|silber|feld)\b", f):
            out[f] = {"f": f, "n": f[:-4], "k": "", "l": "ZZ", "w": "", "q": "", "c": c}
    # Rezepte: belegte Quelle je Logoname (auch Varianten wie „weiss“ und „kurz“), von denen keine Logos hier liegen
    rezepte = HIER / "logo-rezepte.json"
    if rezepte.exists():
        for name, r in sorted(json.loads(rezepte.read_text(encoding="utf-8"))["logos"].items()):
            f = name + ".svg"
            r = dict(r)
            n, land = r.pop("n", name), r.pop("l", "ZZ")
            land = land if len(land) == 2 else "ZZ"  # „international“, „eigene“ sind keine Länder
            treffer = [e for e in out.values() if e["f"] == f]
            for e in treffer:
                e["r"] = r
            if not treffer:
                out[f] = {"f": f, "n": n, "k": "", "l": land, "w": "", "q": "", "c": "", "r": r}
    for e in out.values():
        if len(e["l"]) != 2:    # z. B. „INT“: kein Ländercode, daran stürzt die Länderanzeige ab
            e["l"] = "ZZ"
    return sorted(out.values(), key=lambda e: (e["l"] == "ZZ", e["l"], e["n"].lower()))


def seite() -> str:
    lst = eintraege()
    text = (HIER / "logo_seite_vorlage.html").read_text(encoding="utf-8")
    text = text.replace("__LISTE__", json.dumps(lst, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/"))
    # Kartenmotive mit Logos: aus den gesammelten Logos zusammengesetzte Dateien
    rezepte = json.loads((HIER / "logo-rezepte.json").read_text(encoding="utf-8")) if (HIER / "logo-rezepte.json").exists() else {}
    ebenen = {n: dict(e) for n, e in rezepte.get("ebenen", {}).items()}
    # mitgelieferte Schriftzüge und einfache Muster der Motive; sie stehen allein oder unter den Logos
    schrift = HIER / "logo-schrift.json"
    if schrift.exists():
        for n, s in json.loads(schrift.read_text(encoding="utf-8")).items():
            if s.get("braucht_logo") and n not in ebenen:
                continue  # ohne das Logo lieber nichts: dann zeigt Cardfold den Banknamen
            ebenen.setdefault(n, {"viewBox": s["viewBox"], "teile": []})["schrift"] = {"viewBox": s["viewBox"], "svg": s["svg"]}
    motive = {"ebenen": ebenen, "grau": rezepte.get("grau", {}), "masse": rezepte.get("masse", {})}
    text = text.replace("__EBENEN__", json.dumps(motive, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/"))
    return text.replace("__ANZAHL__", str(len(lst)))


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--ausgabe", type=pathlib.Path, default=HIER / "logos-sammeln.html")
    a = p.parse_args()
    s = seite()
    a.ausgabe.write_text(s, encoding="utf-8", newline="\n")
    print(f"{a.ausgabe}: {len(eintraege())} Logos, {len(s)} Zeichen")
