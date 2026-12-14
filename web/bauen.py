"""Baut den Cardfold Leser als eine einzige, offline nutzbare HTML-Datei.

Ablauf: cargo (wasm32) → wasm-bindgen (no-modules) → alles inline in dist/Cardfold Leser.html,
dazu SHA256SUMS.txt. Signieren macht signieren.sh (GPG, Schlüssel github@physikalis.de).
Aufruf: python bauen.py            öffentliche Fassung ohne Marken-Logos → dist/
        python bauen.py --mit-logos  nur für mich, mit Bank-/Kartennetz-Logos → dist-privat/
"""
import base64, hashlib, os, subprocess, sys
from pathlib import Path

HIER = Path(__file__).resolve().parent
WURZEL = HIER.parent
MIT_LOGOS = "--mit-logos" in sys.argv
DIST = HIER / ("dist-privat" if MIT_LOGOS else "dist")
FINGERPRINT = "3A88 7E05 9FE0 9E32 06DB  1B23 E02A 8900 8AA8 2FD2"
NAME = "Cardfold Leser.html"

env = dict(os.environ)
env["PATH"] = r"C:\Apps\x64\Rust\cargo\bin" + os.pathsep + env["PATH"]
env["RUSTUP_HOME"] = r"C:\Apps\x64\Rust\rustup"
env["CARGO_HOME"] = r"C:\Apps\x64\Rust\cargo"
if MIT_LOGOS: env.pop("CARDFOLD_OHNE_LOGOS", None)
else: env["CARDFOLD_OHNE_LOGOS"] = "1"

def lauf(*cmd):
    print("»", " ".join(map(str, cmd)))
    subprocess.run(cmd, cwd=HIER, env=env, check=True)

lauf(r"C:\Apps\x64\Rust\cargo\bin\cargo.exe", "build", "--release")
wasm_in = HIER / "target" / "wasm32-unknown-unknown" / "release" / "cardfold_web.wasm"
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
daten = "window.CF_WASM=" + repr(b64(pkg / "cardfold_web_bg.wasm")).replace("'", '"') + ";window.CF_VERIFY=" + __import__("json").dumps(verify) + ";"
app = (HIER / "www" / "app.js").read_text(encoding="utf-8")
skripte = [glue, daten, app]
hashes = " ".join("'sha256-" + base64.b64encode(hashlib.sha256(s.encode("utf-8")).digest()).decode() + "'" for s in skripte)

csp = ("default-src 'none'; script-src " + hashes + " 'wasm-unsafe-eval'; style-src 'unsafe-inline'; "
       "font-src data:; img-src data:; connect-src 'none'; form-action 'none'; base-uri 'none'")
style = f"""@font-face {{ font-family: Manrope; src: url(data:font/ttf;base64,{b64(fonts / 'Manrope-Variable.ttf')}) format('truetype'); font-weight: 200 800; }}
@font-face {{ font-family: Kredit; src: url(data:font/otf;base64,{b64(fonts / 'Kredit.otf')}) format('opentype'); }}
@font-face {{ font-family: 'Kredit Front'; src: url(data:font/otf;base64,{b64(fonts / 'Kredit Front.otf')}) format('opentype'); }}
@font-face {{ font-family: 'DejaVu Sans Mono'; src: url(data:font/ttf;base64,{b64(fonts / 'DejaVu Sans Mono.ttf')}) format('truetype'); }}
@font-face {{ font-family: MaterialIcons-Cardfold; src: url(data:font/otf;base64,{b64(fonts / 'MaterialIcons-Cardfold.otf')}) format('opentype'); }}
""" + (HIER / "www" / "style.css").read_text(encoding="utf-8")

html = f"""<!DOCTYPE html>
<html lang="de">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Cardfold {version}">
<title>Cardfold Leser</title>
<style>{style}</style>
</head>
<body>
<noscript>Der Cardfold Leser braucht JavaScript und WebAssembly.</noscript>
<div id="app"></div>
<script>{glue}</script>
<script>{daten}</script>
<script>{app}</script>
</body>
</html>
"""
DIST.mkdir(exist_ok=True)
ziel = DIST / NAME
ziel.write_bytes(html.encode("utf-8"))
summe = hashlib.sha256(ziel.read_bytes()).hexdigest()
(DIST / "SHA256SUMS.txt").write_text(f"{summe}  {NAME}\n", encoding="utf-8", newline="\n")
# Lizenzen: Bibliotheken laut cargo tree, dazu Schriften
baum = subprocess.run([r"C:\Apps\x64\Rust\cargo\bin\cargo.exe", "tree", "--target", "wasm32-unknown-unknown", "-e", "normal",
                       "--prefix", "none", "-f", "{p}\t{l}"], cwd=HIER, env=env, check=True, capture_output=True, text=True).stdout
zeilen = sorted({z.replace(" (*)", "").strip() for z in baum.splitlines() if z.strip() and not z.startswith("cardfold-web")})
lizenz = ["Cardfold Leser – Lizenzen", "=========================", "",
          "Cardfold Leser: GPL-3.0-or-later (Physikalis, github@physikalis.de)", "",
          "Schriften (in der HTML-Datei eingebettet):",
          "  Manrope – Copyright 2019 The Manrope Project Authors, SIL Open Font License 1.1 (https://openfontlicense.org)",
          "  Kredit – Ray Larabie, CC0 1.0 (gemeinfrei)",
          "  DejaVu Sans Mono – Bitstream Vera Fonts License, DejaVu-Änderungen gemeinfrei",
          "  Material Icons (Auszug) – Google, Apache License 2.0", "",
          "Rust-Bibliotheken (Name Version – Lizenz):"] + ["  " + z.replace("\t", " – ") for z in zeilen]
if not MIT_LOGOS:
    lizenz += ["", "Marken-Logos von Banken und Kartennetzen sind in dieser Fassung nicht enthalten."]
(DIST / "LIZENZEN.txt").write_text("\n".join(lizenz) + "\n", encoding="utf-8", newline="\n")
summen = "".join(f"{hashlib.sha256((DIST / n).read_bytes()).hexdigest()}  {n}\n" for n in (NAME, "LIZENZEN.txt"))
(DIST / "SHA256SUMS.txt").write_text(summen, encoding="utf-8", newline="\n")
print(f"fertig: {ziel} ({ziel.stat().st_size // 1024} KB)\nSHA-256 {summe}")
