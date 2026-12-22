# Vergleicht zwei KeePassXC-XML-Exporte (vorher/nachher): nichts darf verloren gehen.
import sys, xml.etree.ElementTree as ET
sys.stdout.reconfigure(encoding='utf-8')
ERLAUBT_GEAENDERT = {("Hauptkonto", "Notes")}
def eintraege(pfad):
    root = ET.parse(pfad).getroot()
    bins = {b.get("ID"): b.text for b in root.iter("Binary") if b.get("ID") is not None}
    out = {}
    def gruppe(g, weg):
        name = g.findtext("Name")
        for e in g.findall("Entry"):
            d = {"gruppe": weg + [name]}
            d["felder"] = {s.findtext("Key"): (s.findtext("Value") or "", s.find("Value").get("ProtectInMemory") == "True") for s in e.findall("String")}
            for k in ["IconID", "ForegroundColor", "BackgroundColor", "OverrideURL", "Tags", "QualityCheck"]:
                d[k] = e.findtext(k)
            at = e.find("AutoType")
            d["autotype"] = ET.tostring(at, encoding="unicode") if at is not None else None
            d["anhaenge"] = {b.findtext("Key"): b.find("Value").get("Ref") for b in e.findall("Binary")}
            d["customdata"] = {i.findtext("Key"): i.findtext("Value") for i in e.findall("CustomData/Item")}
            h = e.find("History")
            d["verlauf"] = [{s.findtext("Key"): s.findtext("Value") or "" for s in he.findall("String")} for he in (h.findall("Entry") if h is not None else [])]
            out[e.findtext("UUID")] = d
        for sub in g.findall("Group"): gruppe(sub, weg + [name])
    gruppe(root.find("Root/Group"), [])
    return out, root
a, ra = eintraege(sys.argv[1]); b, rb = eintraege(sys.argv[2])
fehler = []; hinweise = []
for u, x in a.items():
    if u not in b: fehler.append(f"Eintrag fehlt: {x['felder'].get('Title')}"); continue
    y = b[u]; t = x["felder"].get("Title", ("",))[0]
    for k, v in x["felder"].items():
        if k not in y["felder"]: fehler.append(f"{t}: Feld {k} fehlt")
        elif y["felder"][k] != v:
            (hinweise if (t, k) in ERLAUBT_GEAENDERT else fehler).append(f"{t}: {k} {v!r} -> {y['felder'][k]!r}")
    for k in y["felder"]:
        if k not in x["felder"]: hinweise.append(f"{t}: neues Feld {k} = {y['felder'][k][0][:60]!r}")
    for k in ["gruppe", "IconID", "ForegroundColor", "BackgroundColor", "OverrideURL", "Tags", "QualityCheck", "autotype"]:
        if x[k] != y[k]: fehler.append(f"{t}: {k} {x[k]!r} -> {y[k]!r}")
    if set(x["anhaenge"]) != set(y["anhaenge"]): fehler.append(f"{t}: Anhänge {x['anhaenge']} -> {y['anhaenge']}")
    for k, v in x["customdata"].items():
        if y["customdata"].get(k) != v: fehler.append(f"{t}: CustomData {k} {v!r} -> {y['customdata'].get(k)!r}")
    for k in y["customdata"]:
        if k not in x["customdata"]: hinweise.append(f"{t}: neues CustomData {k}")
    alt = x["verlauf"]; neu = y["verlauf"]
    if neu[:len(alt)] != alt: fehler.append(f"{t}: Verlauf verändert ({len(alt)} -> {len(neu)})")
    elif len(neu) > len(alt): hinweise.append(f"{t}: Verlauf +{len(neu)-len(alt)}")
# Anhang-Inhalte (nur, wenn beide Exporte sie in Meta/Binaries tragen; KDBX 4 legt sie in den inneren Kopf,
# dann prüft gegenprobe.sh sie mit „keepassxc-cli attachment-export“)
def bininhalt(r):
    return {b.get("ID"): b.text for b in r.iter("Binary") if b.get("ID") is not None}
ba, bb = bininhalt(ra), bininhalt(rb)
for u, x in a.items():
    for n, ref in x["anhaenge"].items():
        if ba and bb and u in b and n in b[u]["anhaenge"] and ba.get(ref) != bb.get(b[u]["anhaenge"][n]): fehler.append(f"Anhang {n}: Inhalt verändert")
for k in ["DatabaseName", "Generator"]:
    va, vb = ra.findtext(f"Meta/{k}"), rb.findtext(f"Meta/{k}")
    if va != vb: hinweise.append(f"Meta {k}: {va!r} -> {vb!r}")
print(f"{len(a)} Einträge vorher, {len(b)} nachher")
print("HINWEISE:"); [print("  " + h) for h in hinweise]
print("FEHLER:" if fehler else "FEHLER: keine"); [print("  " + f) for f in fehler]
sys.exit(1 if fehler else 0)
