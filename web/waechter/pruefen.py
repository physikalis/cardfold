"""Wächter auf GitHub: vergleicht die Online-Dateien des Cardfold Readers mit der signierten Prüfsummenliste.

Aufruf: python pruefen.py [Adresse]   (ohne Adresse: die Pages-Seite dieses Repositorys)
Endet mit Fehler, sobald etwas nicht stimmt; GitHub schickt dann eine Mail über den fehlgeschlagenen Lauf.
Er meldet nur, er verhindert nichts.
"""
import datetime, hashlib, json, os, re, subprocess, sys, tempfile, urllib.parse, urllib.request
from pathlib import Path

HIER = Path(__file__).resolve().parent
FINGERABDRUCK = os.environ.get("CF_FINGERABDRUCK", "3A887E059FE09E3206DB1B23E02A89008AA82FD2")
SCHLUESSEL = Path(os.environ.get("CF_SCHLUESSEL", HIER / "Signaturschlüssel.asc"))


def adresse():
    if len(sys.argv) > 1:
        return sys.argv[1].rstrip("/") + "/"
    besitzer, name = os.environ["GITHUB_REPOSITORY"].split("/")
    return f"https://{name}/" if name.endswith(".github.io") else f"https://{besitzer}.github.io/{name}/"


def lade(url):
    anfrage = urllib.request.Request(url, headers={"User-Agent": "cardfold-waechter", "Cache-Control": "no-cache"})
    with urllib.request.urlopen(anfrage, timeout=60) as antwort:
        return antwort.read()


def signatur_gueltig(liste, signatur):
    with tempfile.TemporaryDirectory() as ordner:
        o = Path(ordner)
        (o / "liste").write_bytes(liste)
        (o / "liste.asc").write_bytes(signatur)
        (o / "schluessel.asc").write_bytes(SCHLUESSEL.read_bytes())
        gpg = ["gpg", "--homedir", ".", "--batch", "--no-autostart", "--status-fd", "1"]
        subprocess.run([*gpg, "--import", "schluessel.asc"], cwd=o, capture_output=True, check=True)
        lauf = subprocess.run([*gpg, "--verify", "liste.asc", "liste"], cwd=o, capture_output=True, text=True, errors="replace")
        # VALIDSIG nennt am Ende den Fingerabdruck des Hauptschlüssels; abgelaufene/widerrufene Schlüssel zählen nicht.
        status = [z.split() for z in lauf.stdout.splitlines() if z.startswith("[GNUPG:]")]
        gueltig = any(z[1] == "VALIDSIG" and FINGERABDRUCK in (z[2], z[-1]) for z in status)
        gut = any(z[1] == "GOODSIG" for z in status)
        return lauf.returncode == 0 and gueltig and gut


def pruefcode(summe):
    """Emoji-Prüfcode neu berechnen. Verfahren und Liste kommen aus pruefcode.js im Repository."""
    js = (HIER / "pruefcode.js").read_text(encoding="utf-8")
    liste = json.loads(re.search(r"/\*LISTE\*/(.*?)/\*ENDE\*/", js, re.S)[1])
    salt, runden = re.search(r'SALT = "([^"]+)"', js)[1], int(re.search(r"RUNDEN = (\d+)", js)[1])
    return [liste[i] for i in hashlib.pbkdf2_hmac("sha256", bytes.fromhex(summe), salt.encode(), runden, 32)[:6]]


def code_fehler(summe, soll_json):
    """Der angezeigte Code muss zur signierten Prüfsumme von index.html gehören. Der Wächter vergleicht nur, er schreibt nichts."""
    code, fehler = pruefcode(summe), []
    soll = json.loads(soll_json)
    if soll["sha256"] != summe or [[c["emoji"], c["de"], c["en"], c["es"]] for c in soll["code"]] != code:
        fehler.append("pruefcode.json: Emoji-Prüfcode gehört nicht zur signierten Prüfsumme von index.html.")
    liesmich = (HIER / "README.md").read_text(encoding="utf-8")
    if liesmich.count("| " + " | ".join(e[0] for e in code) + " |") != 2:
        fehler.append("README.md: Emoji-Prüfcode fehlt oder ist falsch.")
    return fehler


def zweite_fehler(hier_json):
    """physikalis.de muss dieselbe fassung.json haben. Bleibt sie länger zurück, bekommen die Leser keine neue Fassung mehr."""
    adresse2 = os.environ.get("CF_ZWEITE") or re.search(r'const ZWEITE = "([^"]+)"', (HIER / "sw.js").read_text(encoding="utf-8"))[1]
    hier = json.loads(hier_json)
    alter = datetime.datetime.now(datetime.timezone.utc) - datetime.datetime.fromisoformat(hier["stand"].replace("Z", "+00:00"))
    frist = alter > datetime.timedelta(days=2)   # nach einer Veröffentlichung darf physikalis.de kurz nachhinken
    try:
        dort = json.loads(lade(adresse2))
        stand = dort["stand"]
    except Exception as e:
        return [f"{adresse2}: nicht lesbar ({type(e).__name__}: {e})"] if frist else []
    if stand == hier["stand"]:
        return [] if dort == hier else [f"{adresse2}: gleicher Stand, aber andere Prüfsummen als auf GitHub."]
    return [f"{adresse2}: Stand {stand}, auf GitHub {hier['stand']}. Bitte fassung.json dort erneuern."] if frist else []


def main():
    basis, fehler = adresse(), []
    try:
        liste, signatur = lade(basis + "SHA256SUMS.txt"), lade(basis + "SHA256SUMS.txt.asc")
    except OSError as e:
        sys.exit(f"ALARM – {basis}: Prüfsummenliste oder Signatur nicht abrufbar ({e})")
    if not signatur_gueltig(liste, signatur):
        fehler.append("Signatur der Prüfsummenliste ist ungültig oder stammt nicht vom erwarteten Schlüssel.")
    hier = HIER / "SHA256SUMS.txt"
    if hier.exists() and hier.read_bytes() != liste:
        fehler.append("Die Online-Liste weicht von der Liste im Repository ab.")
    eintraege = [z.split("  ", 1) for z in liste.decode("utf-8").splitlines() if z.strip()]
    namen = [n for _, n in eintraege]
    if "index.html" not in namen or "sw.js" not in namen:
        fehler.append("In der Liste fehlen index.html oder sw.js.")
    for summe, name in eintraege:
        # Die Startadresse ohne Dateinamen muss dieselbe index.html liefern.
        for pfad in [urllib.parse.quote(name)] + ([""] if name == "index.html" else []):
            try:
                ist = hashlib.sha256(lade(basis + pfad)).hexdigest()
            except OSError as e:
                fehler.append(f"{name}: nicht abrufbar ({e})")
                continue
            if ist != summe:
                fehler.append(f"{name}{'' if pfad else ' (Startadresse)'}: Inhalt weicht von der signierten Prüfsumme ab.")
    summen = {n: s for s, n in eintraege}
    try:
        fehler += code_fehler(summen["index.html"], lade(basis + "pruefcode.json").decode("utf-8"))
    except Exception as e:   # auch eine kaputte Datei ist ein Alarm, kein Abbruch
        fehler.append(f"Emoji-Prüfcode nicht prüfbar ({type(e).__name__}: {e})")
    try:
        fehler += zweite_fehler(lade(basis + "fassung.json"))
    except Exception as e:
        fehler.append(f"fassung.json nicht prüfbar ({type(e).__name__}: {e})")
    if fehler:
        print("ALARM – Cardfold Reader unter " + basis)
        print("\n".join(" - " + f for f in fehler))
        sys.exit(1)
    print(f"In Ordnung: {len(eintraege)} Dateien unter {basis} passen zur signierten Liste.")


if __name__ == "__main__":
    main()
