"""Baut den Cardfold Reader: in dist/github/ die Online-Fassung (eine HTML-Seite, installierbare App) für GitHub Pages
samt Wächter und in dist/netcup/ den zweiten Wächter. Anleitung: „Anleitung Veröffentlichung.md“.

Ablauf: cargo (wasm32) → wasm-bindgen (no-modules) → alles inline in index.html, dazu SHA256SUMS.txt (mit GPG,
Schlüssel github@physikalis.de, unterschreiben). Eine eigene Download-Datei wird nicht mehr veröffentlicht.
Aufruf: python bauen.py            öffentliche Fassung → dist/, nur Logos/Wappen mit freiem Urheberrecht
                                     (laut data/logo-lizenzen.json "frei": true, Nachweis in LIZENZEN.txt)
        python bauen.py --mit-logos  nur für mich: eine Datei mit allen Bank-/Kartennetz-Logos → dist-privat/
Logo-Ordner: Umgebungsvariable CARDFOLD_LOGOS, sonst ../data/logos (z. B. CARDFOLD_LOGOS auf den Hauptordner
setzen, wenn in einem Worktree gebaut wird).
"""
import base64, datetime, hashlib, json, os, re, subprocess, sys, urllib.parse
from pathlib import Path

HIER = Path(__file__).resolve().parent
WURZEL = HIER.parent
MIT_LOGOS = "--mit-logos" in sys.argv
DIST = HIER / ("dist-privat" if MIT_LOGOS else "dist")
# Zwei gleiche Kopien; jede vergleicht sich vor Installation und Aktualisierung mit der anderen, siehe www/sw.js
ORTE = ["https://physikalis.github.io/cardfold-reader/", "https://cardfold.physikalis.de/"]
STAND = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
FINGERPRINT = "3A88 7E05 9FE0 9E32 06DB  1B23 E02A 8900 8AA8 2FD2"
NAME = "Cardfold Reader.html" if MIT_LOGOS else "index.html"   # worauf sich „Echtheit prüfen“ bezieht

env = dict(os.environ)
env["PATH"] = r"C:\Apps\x64\Rust\cargo\bin" + os.pathsep + env["PATH"]
env["RUSTUP_HOME"] = r"C:\Apps\x64\Rust\rustup"
env["CARGO_HOME"] = r"C:\Apps\x64\Rust\cargo"
env.pop("CARDFOLD_OHNE_LOGOS", None)
if MIT_LOGOS: env.pop("CARDFOLD_NUR_FREIE_LOGOS", None)
else: env["CARDFOLD_NUR_FREIE_LOGOS"] = "1"   # build.rs bettet dann nur Dateien mit "frei": true ein
LOGO_ORDNER = Path(env.get("CARDFOLD_LOGOS") or WURZEL / "data" / "logos")
LOGO_LIZENZEN = json.loads((WURZEL / "data" / "logo-lizenzen.json").read_text(encoding="utf-8"))

def lauf(*cmd):
    print("»", " ".join(map(str, cmd)))
    subprocess.run(cmd, cwd=HIER, env=env, check=True)

lauf(r"C:\Apps\x64\Rust\cargo\bin\cargo.exe", "build", "--release")
wasm_in = Path(env.get("CARGO_TARGET_DIR") or HIER / "target") / "wasm32-unknown-unknown" / "release" / "cardfold_web.wasm"
pkg = HIER / "pkg"
lauf(r"C:\Apps\x64\Rust\cargo\bin\wasm-bindgen.exe", "--target", "no-modules", "--no-typescript", "--out-dir", str(pkg), str(wasm_in))

b64 = lambda p: base64.b64encode(Path(p).read_bytes()).decode()
fonts = WURZEL / "ui" / "fonts"
version = next(l.split('"')[1] for l in (WURZEL / "Cargo.toml").read_text(encoding="utf-8").splitlines() if l.startswith("version"))

verify = {
 "de": f"""Diese Datei: {NAME} (Cardfold {version})

1. Prüfsumme bilden
   Windows:  certutil -hashfile "{NAME}" SHA256
   Mac/Linux: shasum -a 256 "{NAME}"
   Der Wert muss genau mit der Zeile in SHA256SUMS.txt übereinstimmen.

2. Signatur der Liste prüfen (GnuPG)
   gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
   Erwartet: „Gute Signatur von Physikalis <github@physikalis.de>“
   Fingerabdruck: {FINGERPRINT}
   Den Fingerabdruck am besten auf einem zweiten Weg vergleichen (z. B. GitHub-Profil oder persönlich).

3. Nur die geprüfte Datei verwenden, am besten offline von der eigenen Festplatte.
   Diese Seite verbietet sich selbst jede Netzverbindung; das gilt aber nur, solange niemand sie verändert hat.""",
 "en": f"""This file: {NAME} (Cardfold {version})

1. Compute the checksum
   Windows:  certutil -hashfile "{NAME}" SHA256
   Mac/Linux: shasum -a 256 "{NAME}"
   The value must match the line in SHA256SUMS.txt exactly.

2. Verify the signature of the list (GnuPG)
   gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
   Expected: "Good signature from Physikalis <github@physikalis.de>"
   Fingerprint: {FINGERPRINT}
   Compare the fingerprint through a second channel (e.g. GitHub profile or in person).

3. Use only the verified file, preferably offline from your own disk.
   This page forbids itself any network connection, but only as long as nobody has modified it.""",
 "es": f"""Este archivo: {NAME} (Cardfold {version})

1. Calcular la suma de comprobación
   Windows:  certutil -hashfile "{NAME}" SHA256
   Mac/Linux: shasum -a 256 "{NAME}"
   El valor debe coincidir exactamente con la línea de SHA256SUMS.txt.

2. Comprobar la firma de la lista (GnuPG)
   gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
   Esperado: «Firma correcta de Physikalis <github@physikalis.de>»
   Huella: {FINGERPRINT}
   Compara la huella por un segundo canal (p. ej. perfil de GitHub o en persona).

3. Usa solo el archivo comprobado, mejor sin conexión desde tu propio disco.
   Esta página se prohíbe cualquier conexión de red, pero solo mientras nadie la haya modificado."""}

glue = (pkg / "cardfold_web.js").read_text(encoding="utf-8")
daten = "window.CF_WASM=" + repr(b64(pkg / "cardfold_web_bg.wasm")).replace("'", '"') + ";window.CF_VERIFY=" + json.dumps(verify) + ";"
app = (HIER / "www" / "app.js").read_text(encoding="utf-8")
skripte = [glue, daten, app]
hashes = " ".join("'sha256-" + base64.b64encode(hashlib.sha256(s.encode("utf-8")).digest()).decode() + "'" for s in skripte)

def csp(server):
    return ("default-src 'none'; script-src " + hashes + " 'wasm-unsafe-eval'; style-src 'unsafe-inline'; font-src data:; "
            + ("img-src data: 'self'; manifest-src 'self'; worker-src 'self'; " if server else "img-src data:; ")
            + "connect-src 'none'; form-action 'none'; base-uri 'none'")

SYMBOLE = ["Cardfold Symbol 192.png", "Cardfold Symbol 512.png", "Cardfold Symbol maskierbar 512.png", "Cardfold Symbol Apple 180.png"]
url = lambda n: urllib.parse.quote(n)
kopf_app = f"""
<link id="manifest" rel="x-manifest" href="manifest.webmanifest">
<link rel="icon" type="image/png" href="{url(SYMBOLE[0])}">
<link rel="apple-touch-icon" href="{url(SYMBOLE[3])}">
<meta name="theme-color" content="#f4fbfa" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#0e1514" media="(prefers-color-scheme: dark)">"""
style = f"""@font-face {{ font-family: Manrope; src: url(data:font/ttf;base64,{b64(fonts / 'Manrope-Variable.ttf')}) format('truetype'); font-weight: 200 800; }}
@font-face {{ font-family: Kredit; src: url(data:font/otf;base64,{b64(fonts / 'Kredit.otf')}) format('opentype'); }}
@font-face {{ font-family: 'Kredit Front'; src: url(data:font/otf;base64,{b64(fonts / 'Kredit Front.otf')}) format('opentype'); }}
@font-face {{ font-family: 'DejaVu Sans Mono'; src: url(data:font/ttf;base64,{b64(fonts / 'DejaVu Sans Mono.ttf')}) format('truetype'); }}
@font-face {{ font-family: MaterialIcons-Cardfold; src: url(data:font/otf;base64,{b64(fonts / 'MaterialIcons-Cardfold.otf')}) format('opentype'); }}
""" + (HIER / "www" / "style.css").read_text(encoding="utf-8")

def seite(server):
    return f"""<!DOCTYPE html>
<html lang="{"en" if server else "de"}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="{csp(server)}">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Cardfold {version}">
<title>Cardfold Reader</title>{kopf_app if server else ""}
<style>{style}</style>
</head>
<body>
<noscript>{"Cardfold Reader needs JavaScript and WebAssembly." if server else "Der Cardfold Reader braucht JavaScript und WebAssembly."}</noscript>
<div id="app"></div>
<script>{glue}</script>
<script>{daten}</script>
<script>{app}</script>
</body>
</html>
"""

def pruefcode(summe, js):
    """Emoji-Prüfcode zu einer SHA-256-Prüfsumme; Liste, Salt und Runden stehen nur in pruefcode/pruefcode.js."""
    liste = json.loads(re.search(r"/\*LISTE\*/(.*?)/\*ENDE\*/", js, re.S)[1])
    assert len(liste) == 256 and all(len({e[k].lower() for e in liste}) == 256 for k in range(4)), "Emoji-Liste nicht eindeutig"
    salt, runden = re.search(r'SALT = "([^"]+)"', js)[1], int(re.search(r"RUNDEN = (\d+)", js)[1])
    roh = hashlib.pbkdf2_hmac("sha256", bytes.fromhex(summe), salt.encode(), runden, 32)
    return int(re.search(r"VERFAHREN = (\d+)", js)[1]), [dict(zip(("emoji", "de", "en", "es"), liste[i])) for i in roh[:6]]

DIST.mkdir(exist_ok=True)
# Lizenzen: Bibliotheken laut cargo tree, dazu Schriften
baum = subprocess.run([r"C:\Apps\x64\Rust\cargo\bin\cargo.exe", "tree", "--target", "wasm32-unknown-unknown", "-e", "normal",
                       "--prefix", "none", "-f", "{p}\t{l}"], cwd=HIER, env=env, check=True, capture_output=True, text=True).stdout
zeilen = sorted({z.replace(" (*)", "").strip() for z in baum.splitlines() if z.strip() and not z.startswith("cardfold-web")})
lizenz = ["Cardfold Reader – Lizenzen", "=========================", "",
          "Cardfold Reader: GPL-3.0-or-later (Physikalis, github@physikalis.de)", "",
          "Schriften (in der HTML-Datei eingebettet):",
          "  Manrope – Copyright 2019 The Manrope Project Authors, SIL Open Font License 1.1 (https://openfontlicense.org)",
          "  Kredit – Ray Larabie, CC0 1.0 (gemeinfrei)",
          "  DejaVu Sans Mono – Bitstream Vera Fonts License, DejaVu-Änderungen gemeinfrei",
          "  Material Icons (Auszug) – Google, Apache License 2.0", "",
          "Rust-Bibliotheken (Name Version – Lizenz):"] + ["  " + z.replace("\t", " – ") for z in zeilen]
# Logos: Nachweis aller eingebetteten freien Dateien (dieselbe Auswahl wie in build.rs)
freie = sorted(n for n, e in LOGO_LIZENZEN.items() if e.get("frei") and not n.startswith("wappen ") and (LOGO_ORDNER / n).is_file())
lizenz += ["", "Logos", "-----",
           "In dieser Datei sind nur Logos mit freiem Urheberrecht eingebettet (gemeinfrei, CC0, CC BY oder",
           "CC BY-SA), jeweils aus Wikimedia Commons. Bearbeitete Fassungen (umgefärbt, zugeschnitten, als Prägung",
           "umgezeichnet) stehen unter derselben Lizenz wie die Vorlage.",
           "Die Logos sind Marken der jeweiligen Inhaber. Sie dienen nur dazu, die eigene Karte des Nutzers zu",
           "kennzeichnen; eine Verbindung zu den Inhabern oder deren Zustimmung besteht nicht. Staatswappen sind nicht",
           "enthalten; wer sie sehen will, lädt seine eigene Datei aus der Wappen-Werkstatt.",
           ""]
for n in freie:
    e = LOGO_LIZENZEN[n]
    lizenz.append(f"  {n}")
    if e.get("commons"):
        lizenz.append("    Quelle: https://commons.wikimedia.org/wiki/" + urllib.parse.quote(e["commons"].replace(" ", "_"), safe=":/()',"))
    lizenz.append(f"    Urheber: {e.get('autor') or 'unbekannt'}")
    lizenz.append(f"    Lizenz: {e.get('lizenz') or 'gemeinfrei'}" + (f" – {e['lizenz_url']}" if e.get("lizenz_url") else ""))
    if e.get("bearbeitet"):
        lizenz.append(f"    Bearbeitung: {e['bearbeitet']}")
if MIT_LOGOS:
    lizenz += ["", "Diese private Fassung enthält zusätzlich Logos ohne freie Lizenz; sie darf nicht weitergegeben werden."]
else:
    lizenz += ["", "Weitere Marken-Logos von Banken und Kartennetzen sind in dieser Fassung nicht enthalten."]
lizenztext = ("\n".join(lizenz) + "\n").encode("utf-8")
if MIT_LOGOS:
    ziel = DIST / NAME
    ziel.write_bytes(seite(False).encode("utf-8"))
    (DIST / "LIZENZEN.txt").write_bytes(lizenztext)
    (DIST / "SHA256SUMS.txt").write_text("".join(f"{hashlib.sha256((DIST / n).read_bytes()).hexdigest()}  {n}\n"
                                                 for n in (NAME, "LIZENZEN.txt")), encoding="utf-8", newline="\n")
# ---- Online-Fassung (installierbare App) für GitHub Pages, mit Wächtern
# Nur mit freien Logos (data/logo-lizenzen.json); alle übrigen Marken-Logos bleiben lokal und dürfen nicht veröffentlicht werden.
if not MIT_LOGOS:
    seiten = DIST / "github"
    (seiten / ".github" / "workflows").mkdir(parents=True, exist_ok=True)
    (seiten / "SHA256SUMS.txt.asc").unlink(missing_ok=True)   # alte Signatur passt nach dem Neubau nicht mehr
    def schreibe(ziel_datei, inhalt):
        ziel_datei.write_bytes(inhalt if isinstance(inhalt, bytes) else inhalt.encode("utf-8"))
    manifest = {"name": "Cardfold Reader", "short_name": "Cardfold", "description": "View KeePass vaults (.kdbx) in the browser – read only.",
                "lang": "en", "id": "./", "start_url": "./", "scope": "./", "display": "standalone",
                "background_color": "#f4fbfa", "theme_color": "#006a6a",
                "icons": [{"src": url(SYMBOLE[0]), "sizes": "192x192", "type": "image/png"},
                          {"src": url(SYMBOLE[1]), "sizes": "512x512", "type": "image/png"},
                          {"src": url(SYMBOLE[2]), "sizes": "512x512", "type": "image/png", "purpose": "maskable"}]}
    schreibe(seiten / "index.html", seite(True))
    schreibe(seiten / "manifest.webmanifest", json.dumps(manifest, ensure_ascii=False, indent=1) + "\n")
    for n in SYMBOLE:
        schreibe(seiten / n, (HIER / "www" / n).read_bytes())
    schreibe(seiten / "LIZENZEN.txt", lizenztext)
    inhalt = ["index.html", "manifest.webmanifest", *SYMBOLE]
    sri = [[url(n), "sha256-" + base64.b64encode(hashlib.sha256((seiten / n).read_bytes()).digest()).decode()] for n in inhalt]
    sw = (HIER / "www" / "sw.js").read_text(encoding="utf-8")
    kennung = hashlib.sha256(json.dumps(sri).encode()).hexdigest()[:16]
    for marke, wert in (("__VERSION__", kennung), ("__STAND__", STAND), ("__ORTE__", json.dumps(ORTE)), ("__DATEIEN__", json.dumps(sri))):
        assert sw.count(marke) == 1, marke
        sw = sw.replace(marke, wert)
    schreibe(seiten / "sw.js", sw)
    # Emoji-Prüfcode für index.html: Prüffeld (pruefen.html), Berechnung (pruefcode.js) und Sollwert (pruefcode.json).
    # Alle drei stehen mit in der signierten Liste, die Wächter prüfen sie also wie jede andere Datei.
    pc = lambda n: (HIER / "pruefcode" / n).read_text(encoding="utf-8")
    index_summe = hashlib.sha256((seiten / "index.html").read_bytes()).hexdigest()
    verfahren, code = pruefcode(index_summe, pc("pruefcode.js"))
    soll = {"verfahren": verfahren, "version": version, "datei": "index.html", "sha256": index_summe, "code": code}
    skript = pc("pruefcode.js") + pc("pruefen.js").replace("__SOLL__", json.dumps(soll, ensure_ascii=False))
    feld_seite = pc("pruefen.html").replace("__VERSION__", version)
    csp_quelle = lambda s: "'sha256-" + base64.b64encode(hashlib.sha256(s.encode("utf-8")).digest()).decode() + "'"
    stil = re.search(r"<style>(.*?)</style>", feld_seite, re.S)[1]
    feld_csp = (f"default-src 'none'; script-src {csp_quelle(skript)}; style-src {csp_quelle(stil)}; img-src 'self'; "
                "connect-src 'none'; form-action 'none'; base-uri 'none'")
    schreibe(seiten / "pruefen.html", feld_seite.replace("__CSP__", feld_csp).replace("__SKRIPT__", skript))
    schreibe(seiten / "pruefcode.js", pc("pruefcode.js"))
    schreibe(seiten / "pruefcode.json", json.dumps(soll, ensure_ascii=False, indent=1) + "\n")
    summen = {n: hashlib.sha256((seiten / n).read_bytes()).hexdigest()
              for n in [*inhalt, "sw.js", "LIZENZEN.txt", "pruefen.html", "pruefcode.js", "pruefcode.json"]}
    # Beide Kopien enthalten dieselbe Datei; die Leser vergleichen sie vor Installation und Aktualisierung
    schreibe(seiten / "fassung.json", json.dumps({"stand": STAND, "version": version, "kennung": kennung, "dateien": summen}, ensure_ascii=False, indent=1) + "\n")
    summen["fassung.json"] = hashlib.sha256((seiten / "fassung.json").read_bytes()).hexdigest()
    schreibe(seiten / "SHA256SUMS.txt", "".join(f"{h}  {n}\n" for n, h in summen.items()))
    w = HIER / "waechter"
    text = lambda n: (w / n).read_text(encoding="utf-8")
    schreibe(seiten / ".nojekyll", "")
    schreibe(seiten / ".gitattributes", "* -text\n")   # Git darf keine Zeilenenden ändern, sonst passen die Prüfsummen nicht
    tabelle = lambda s: "| " + " | ".join(c["emoji"] for c in code) + " |\n" + "|" + ":-:|" * 6 + "\n| " + " | ".join(c[s] for c in code) + " |"
    schreibe(seiten / "README.md", text("Liesmich.md").replace("__VERSION__", version).replace("__CODE_EN__", tabelle("en")).replace("__CODE_DE__", tabelle("de")))
    schreibe(seiten / "pruefen.py", text("pruefen.py"))
    schreibe(seiten / "Signaturschlüssel.asc", text("Signaturschlüssel.asc"))
    for n in ("waechter.yml", "wach-halten.yml"):
        schreibe(seiten / ".github" / "workflows" / n, text(n))
    (DIST / "netcup").mkdir(exist_ok=True)
    feld = "[" + "".join(f"\n    '{n}' => '{h}'," for n, h in summen.items()) + "\n]"
    php = text("waechter.php")
    assert "/*SUMMEN*/[]" in php
    schreibe(DIST / "netcup" / "waechter.php", php.replace("/*SUMMEN*/[]", feld).replace("/*ORTE*/[]", "['" + "', '".join(ORTE) + "']"))

    ziel = seiten / "index.html"

print(f"fertig: {ziel} ({ziel.stat().st_size // 1024} KB)\nSHA-256 {hashlib.sha256(ziel.read_bytes()).hexdigest()}")
if not MIT_LOGOS: print("Prüfcode " + " ".join(c["emoji"] + " " + c["de"] for c in code))
