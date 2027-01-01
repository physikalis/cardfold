"""Baut aus den Vielflieger-Tabellen (*.md) die Importdatei vielflieger.json.

    python data/vielflieger/vielflieger_bauen.py            # nur bauen und prüfen
    python data/vielflieger/vielflieger_bauen.py --pruefen  # zusätzlich alle Quellseiten abrufen und vergleichen

Das Skript ändert nie die Angaben selbst. Geänderte Quellseiten landen in pruefbericht.md.
"""
import datetime, hashlib, html, json, re, sys, urllib.request
from pathlib import Path

HIER = Path(__file__).resolve().parent
ZIEL = HIER / "vielflieger.json"
STAND = HIER / "quellen_stand.json"
BERICHT = HIER / "pruefbericht.md"
ALLIANZSTUFEN = {"star_silver", "star_gold", "ow_ruby", "ow_sapphire", "ow_emerald", "st_elite", "st_elite_plus"}
ALLIANZEN = {"star", "oneworld", "skyteam", "keine"}
BARCODES = {"qr", "pdf417", "aztec", "code128", "none"}
STATUS = {"belegt", "unsicher", "offen", "alt"}

fehler, warnungen = [], []


def zellen(zeile):
    """Tabellenzeile in Zellen zerlegen, „\\|“ bleibt als senkrechter Strich im Text."""
    z = zeile.strip().strip("|")
    teile = re.split(r"(?<!\\)\|", z)
    return [t.strip().replace("\\|", "|") for t in teile]


def lesen(datei):
    """Liefert {kennung: [zeile, …]} mit zeile = dict(feld, wert, status, geprueft, quelle, anmerkung, datei, nr)."""
    abschnitte, aktuell = {}, None
    for nr, z in enumerate(datei.read_text(encoding="utf-8").splitlines(), 1):
        if z.startswith("## "):
            aktuell = z[3:].strip()
            if aktuell in abschnitte:
                fehler.append(f"{datei.name}:{nr}: Kennung „{aktuell}“ doppelt")
            abschnitte[aktuell] = []
            continue
        if aktuell is None or not z.startswith("|") or z.startswith("|---") or z.startswith("| Feld"):
            continue
        c = zellen(z)
        if len(c) < 6:
            c += [""] * (6 - len(c))
        feld, wert, status, geprueft, quelle, anm = c[:6]
        if status not in STATUS:
            fehler.append(f"{datei.name}:{nr}: Status „{status}“ unbekannt")
        abschnitte[aktuell].append(dict(feld=feld, wert=wert, status=status, geprueft=geprueft,
                                        quelle=quelle, anmerkung=anm, datei=datei.name, nr=nr))
    return abschnitte


def teile(wert, n):
    t = [x.strip() for x in wert.split(";")]
    return (t + [""] * n)[:n] if n else t


def gueltig(zeilen, feld):
    return [z for z in zeilen if z["feld"] == feld and z["status"] not in ("alt", "offen") and z["wert"]]


def eins(zeilen, feld):
    g = gueltig(zeilen, feld)
    return g[0]["wert"] if g else ""


def programm(kennung, zeilen, ort):
    p = {"id": kennung, "name": eins(zeilen, "name"), "kurz": eins(zeilen, "kurz") or eins(zeilen, "name")}
    p["frueher"] = [x for z in gueltig(zeilen, "frueher") for x in teile(z["wert"], 0) if x]
    p["allianz"] = eins(zeilen, "allianz") or "keine"
    if p["allianz"] not in ALLIANZEN:
        fehler.append(f"{ort}: allianz „{p['allianz']}“ unbekannt")
    p["waehrung"] = eins(zeilen, "waehrung")
    p["statuswaehrung"] = eins(zeilen, "statuswaehrung")
    logos_air = {}
    for z in gueltig(zeilen, "logo_airline"):
        iata, url = teile(z["wert"], 2)
        logos_air[iata.upper()] = url
    p["airlines"] = []
    for z in gueltig(zeilen, "airline"):
        iata, name, rolle = teile(z["wert"], 3)
        p["airlines"].append({"iata": iata.upper(), "name": name, "rolle": rolle or "eigen",
                              "logo": f"airline-{iata.lower()}" if iata else ""})
    stufen = []
    for z in gueltig(zeilen, "stufe"):
        name, rang, allianz = teile(z["wert"], 3)
        if allianz and allianz not in ALLIANZSTUFEN:
            fehler.append(f"{z['datei']}:{z['nr']}: Allianzstufe „{allianz}“ unbekannt")
        if not rang.strip():
            # Rang unbekannt (Recherche unsicher): hinter die bekannten Stufen stellen
            warnungen.append(f"{z['datei']}:{z['nr']}: Stufe „{name}“ ohne Rang, ans Ende gestellt")
            rang = max((s["rang"] for s in stufen), default=-1) + 1
        else:
            try:
                rang = int(rang)
            except ValueError:
                fehler.append(f"{z['datei']}:{z['nr']}: Rang „{rang}“ keine Zahl")
                rang = len(stufen)
        stufen.append({"name": name, "rang": rang, "allianzstufe": allianz, "farbe": "",
                       "qualifikation": [], "vorteile": [], "vorteile_partner": [], "unsicher": z["status"] == "unsicher"})
    nach_name = {s["name"].casefold(): s for s in stufen}

    def stufe_von(z):
        name, text = z["wert"].split(";", 1) if ";" in z["wert"] else ("", z["wert"])
        s = nach_name.get(name.strip().casefold())
        if s is None:
            fehler.append(f"{z['datei']}:{z['nr']}: Stufe „{name.strip()}“ in {kennung} nicht angelegt")
        return s, text.strip()

    for z in gueltig(zeilen, "farbe"):
        s, f = stufe_von(z)
        if s:
            if re.fullmatch(r"#[0-9A-Fa-f]{6}", f):
                s["farbe"] = f.upper()
            else:
                fehler.append(f"{z['datei']}:{z['nr']}: Farbe „{f}“ nicht #RRGGBB")
    for feld, ziel in (("qualifikation", "qualifikation"), ("vorteil", "vorteile"), ("vorteil_partner", "vorteile_partner")):
        for z in gueltig(zeilen, feld):
            s, t = stufe_von(z)
            if s and t:
                s[ziel].append(t)
    stufen.sort(key=lambda s: s["rang"])
    p["stufen"] = stufen
    for feld in ("gueltigkeit", "verfall", "barcode", "website", "login", "app_play", "app_appstore", "logo", "hinweis"):
        p[feld] = eins(zeilen, feld)
    if p["barcode"] and p["barcode"] not in BARCODES:
        warnungen.append(f"{ort}: barcode „{p['barcode']}“ unbekannt")
        p["barcode"] = ""
    n = eins(zeilen, "nummer")
    laenge, muster = teile(n, 2) if n else ("", "")
    p["nummer"] = {"laenge": int(laenge) if laenge.isdigit() else 0, "muster": muster}
    p["service"] = [{"nummer": z["wert"], "anmerkung": z["anmerkung"]} for z in gueltig(zeilen, "service")]
    p["alt"] = {z["feld"]: z["wert"] for z in zeilen if z["status"] == "alt" and z["wert"]}
    daten = [datum(z["geprueft"]) for z in zeilen if z["geprueft"]]
    p["geprueft"] = max(daten).strftime("%d.%m.%Y") if daten and all(daten) else ""
    p["quellen"] = sorted({z["quelle"] for z in zeilen if z["quelle"].startswith("http")})
    if not p["name"]:
        fehler.append(f"{ort}: name fehlt")
    if not stufen:
        warnungen.append(f"{ort}: keine Stufen")
    return p


def allianz(kennung, zeilen):
    a = {"id": kennung, "name": eins(zeilen, "name"), "logo": eins(zeilen, "logo"), "stufen": [], "mitglieder": []}
    namen = {}
    for z in gueltig(zeilen, "stufe"):
        k, name = teile(z["wert"], 2)
        if k not in ALLIANZSTUFEN:
            fehler.append(f"{z['datei']}:{z['nr']}: Allianzstufe „{k}“ unbekannt")
        namen[k] = {"id": k, "name": name, "vorteile": []}
        a["stufen"].append(namen[k])
    for z in gueltig(zeilen, "vorteil"):
        k, text = z["wert"].split(";", 1) if ";" in z["wert"] else ("", z["wert"])
        if k.strip() in namen:
            namen[k.strip()]["vorteile"].append(text.strip())
        else:
            fehler.append(f"{z['datei']}:{z['nr']}: Vorteil für unbekannte Stufe „{k.strip()}“")
    for z in gueltig(zeilen, "mitglied"):
        iata, name, prog = teile(z["wert"], 3)
        a["mitglieder"].append({"iata": iata.upper(), "name": name, "programm": prog})
    return a


def datum(t):
    try:
        return datetime.datetime.strptime(t, "%d.%m.%Y")
    except ValueError:
        return None


def seitentext(url):
    """Sichtbarer Text einer Seite (ohne Skripte, Stile, Leerraum), damit Werbewechsel nicht als Änderung zählen."""
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (Cardfold-Quellenpruefung)", "Accept-Language": "de,en;q=0.8"})
    with urllib.request.urlopen(req, timeout=30) as r:
        roh = r.read(4_000_000).decode(r.headers.get_content_charset() or "utf-8", "replace")
    roh = re.sub(r"(?is)<(script|style|noscript|svg)\b.*?</\1>", " ", roh)
    text = html.unescape(re.sub(r"<[^>]+>", " ", roh))
    return re.sub(r"\s+", " ", text).strip()


def pruefen(alle_zeilen):
    alt = json.loads(STAND.read_text(encoding="utf-8")) if STAND.exists() else {}
    neu, geaendert, kaputt = {}, [], []
    urls = sorted({z["quelle"] for z in alle_zeilen if z["quelle"].startswith("http") and z["status"] != "alt"})
    for i, url in enumerate(urls, 1):
        print(f"\r{i}/{len(urls)} Quellen abgerufen", end="", flush=True)
        try:
            h = hashlib.sha256(seitentext(url).encode()).hexdigest()
        except Exception as e:  # Netz, 403, Zeitüberschreitung
            kaputt.append((url, str(e)[:80]))
            if url in alt:
                neu[url] = alt[url]
            continue
        neu[url] = h
        if url in alt and alt[url] != h:
            geaendert.append(url)
    print()
    STAND.write_text(json.dumps(neu, indent=1, sort_keys=True), encoding="utf-8")
    heute = datetime.date.today().strftime("%d.%m.%Y")
    out = [f"# Prüfbericht vom {heute}", "",
           f"{len(urls)} Quellseiten, {len(geaendert)} geändert, {len(kaputt)} nicht abrufbar, "
           f"{sum(1 for u in urls if u not in alt)} zum ersten Mal abgerufen (noch kein Vergleich).", ""]
    if geaendert:
        out += ["## Geänderte Seiten", "", "Diese Seiten nachlesen und betroffene Zeilen aktualisieren:", ""]
        for u in geaendert:
            out.append(f"- {u}")
            for z in alle_zeilen:
                if z["quelle"] == u and z["status"] != "alt":
                    out.append(f"  - `{z['datei']}` Zeile {z['nr']}: {z['feld']} = {z['wert'][:90]}")
        out.append("")
    if kaputt:
        out += ["## Nicht abrufbar", "", "Oft sperren Fluggesellschaften automatische Abrufe; dann von Hand prüfen.", ""]
        out += [f"- {u} ({e})" for u, e in kaputt]
    BERICHT.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"Prüfbericht: {BERICHT} ({len(geaendert)} geändert, {len(kaputt)} nicht abrufbar)")


def main():
    programme, allianzen, alle = [], [], []
    for datei in sorted(HIER.glob("*.md")):
        if datei.name in ("README.md", BERICHT.name):
            continue
        for kennung, zeilen in lesen(datei).items():
            alle += zeilen
            if datei.name.startswith("allianzen"):
                allianzen.append(allianz(kennung, zeilen))
            else:
                programme.append(programm(kennung, zeilen, f"{datei.name} ## {kennung}"))
    ids = [p["id"] for p in programme]
    for k in {i for i in ids if ids.count(i) > 1}:
        fehler.append(f"Kennung „{k}“ in mehreren Dateien")
    bekannt = set(ids)
    for a in allianzen:
        for m in a["mitglieder"]:
            if m["programm"] and m["programm"] not in bekannt:
                warnungen.append(f"{a['id']}: Mitglied {m['iata']} verweist auf unbekanntes Programm „{m['programm']}“")
    for p in programme:
        for s in p["stufen"]:
            if s["allianzstufe"] and p["allianz"] != "keine" and not s["allianzstufe"].startswith({"star": "star", "oneworld": "ow", "skyteam": "st"}[p["allianz"]]):
                fehler.append(f"{p['id']}: Stufe {s['name']} hat Allianzstufe {s['allianzstufe']}, Programm gehört zu {p['allianz']}")
    for w in warnungen:
        print("Hinweis:", w)
    if fehler:
        for f in fehler:
            print("FEHLER:", f)
        sys.exit(f"{len(fehler)} Fehler – vielflieger.json nicht geschrieben")
    stand = max((datum(z["geprueft"]) for z in alle if datum(z["geprueft"])), default=None)
    paket = {"format": 1, "stand": stand.strftime("%d.%m.%Y") if stand else "",
             "allianzen": sorted(allianzen, key=lambda a: a["id"]),
             "programme": sorted(programme, key=lambda p: p["name"].casefold())}
    # Hausfarben (aus den Airline-Logos bestimmt) stehen nur in der JSON-Datei und bleiben beim Neubau erhalten
    farben = {p["id"]: p["markenfarbe"] for p in json.loads(ZIEL.read_text(encoding="utf-8"))["programme"] if p.get("markenfarbe")} if ZIEL.exists() else {}
    for p in paket["programme"]:
        if p["id"] in farben:
            p["markenfarbe"] = farben[p["id"]]
    ZIEL.write_text(json.dumps(paket, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"{ZIEL.name}: {len(programme)} Programme, {sum(len(p['stufen']) for p in programme)} Stufen, "
          f"{len(allianzen)} Allianzen, {len({a['iata'] for p in programme for a in p['airlines']})} Fluggesellschaften")
    if "--pruefen" in sys.argv:
        pruefen(alle)


if __name__ == "__main__":
    main()
