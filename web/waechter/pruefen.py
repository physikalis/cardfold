"""Wächter auf GitHub: vergleicht beide Kopien des Cardfold Readers (GitHub und cardfold.physikalis.de) Datei für Datei
mit der signierten Prüfsummenliste und den Emoji-Prüfcode auf der Leser-Seite von physikalis.de.

Aufruf: python pruefen.py [Adresse]   (ohne Adresse: die Pages-Seite dieses Repositorys)
Endet mit Fehler, sobald etwas nicht stimmt; GitHub schickt dann eine Mail über den fehlgeschlagenen Lauf.
Er meldet nur, er verhindert nichts.
"""
import datetime, hashlib, html, json, os, re, subprocess, sys, tempfile, time, urllib.parse, urllib.request
from pathlib import Path

HIER = Path(__file__).resolve().parent
FINGERABDRUCK = os.environ.get("CF_FINGERABDRUCK", "3A887E059FE09E3206DB1B23E02A89008AA82FD2")
PAUSE = float(os.environ.get("CF_PAUSE", 60))
SEITEN = [("de", "https://physikalis.de/werkzeuge/cardfold-leser/"), ("en", "https://physikalis.de/en/tools/cardfold-reader/"),
          ("es", "https://physikalis.de/es/herramientas/lector-cardfold/")]
SCHLUESSEL = Path(os.environ.get("CF_SCHLUESSEL", HIER / "Signaturschlüssel.asc"))


def adresse():
    if len(sys.argv) > 1:
        return sys.argv[1].rstrip("/") + "/"
    besitzer, name = os.environ["GITHUB_REPOSITORY"].split("/")
    return f"https://{name}/" if name.endswith(".github.io") else f"https://{besitzer}.github.io/{name}/"


def lade(url):
    """Lädt eine Datei. Ein kurzer Aussetzer ist kein Alarm, deshalb drei Versuche."""
    anfrage = urllib.request.Request(url, headers={"User-Agent": "cardfold-waechter", "Cache-Control": "no-cache"})
    for versuch in range(3):
        try:
            with urllib.request.urlopen(anfrage, timeout=60) as antwort:
                return antwort.read()
        except OSError:
            if versuch == 2:
                raise
            time.sleep(PAUSE)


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


def orte():
    """Die beiden Kopien, fest in der signierten sw.js. Für Tests: CF_ORTE, durch Leerzeichen getrennt."""
    if os.environ.get("CF_ORTE"):
        return os.environ["CF_ORTE"].split()
    return json.loads(re.search(r"const ORTE = (\[.*?\]);", (HIER / "sw.js").read_text(encoding="utf-8"))[1])


def datei_fehler(basis, eintraege):
    """Jede Datei der Kopie muss zur signierten Prüfsumme passen, auch unter der Startadresse ohne Dateinamen."""
    fehler = []
    for summe, name in eintraege:
        for pfad in [urllib.parse.quote(name)] + ([""] if name == "index.html" else []):
            try:
                ist = hashlib.sha256(lade(basis + pfad)).hexdigest()
            except OSError as e:
                fehler.append(f"{basis}{name}: nicht abrufbar ({e})")
                continue
            if ist != summe:
                fehler.append(f"{basis}{name}{'' if pfad else ' (Startadresse)'}: Inhalt weicht von der signierten Prüfsumme ab.")
    return fehler


def andere_fehler(basis, eintraege, hier_json):
    """Die andere Kopie muss vollständig gleich sein. Nur solange sie nach einer Veröffentlichung noch die vorige, ältere
    Fassung nennt, bleibt es bis zu zwei Tage still; in dieser Zeit nehmen die Leser ohnehin keine neue Fassung an."""
    hier = json.loads(hier_json)
    alter = datetime.datetime.now(datetime.timezone.utc) - datetime.datetime.fromisoformat(hier["stand"].replace("Z", "+00:00"))
    try:
        stand = json.loads(lade(basis + "fassung.json"))["stand"]
    except Exception as e:
        return [f"{basis}fassung.json: nicht lesbar ({type(e).__name__}: {e})"]
    if stand < hier["stand"] and alter <= datetime.timedelta(days=2):
        print(f"Hinweis: {basis} hat noch den Stand {stand}, GitHub {hier['stand']}.")
        return []
    liste = [(hashlib.sha256((HIER / "SHA256SUMS.txt").read_bytes()).hexdigest(), "SHA256SUMS.txt")] if (HIER / "SHA256SUMS.txt").exists() else []
    return datei_fehler(basis, eintraege + liste)


def seiten_fehler(summe, code):
    """Die Leser-Seite auf physikalis.de (WordPress) muss denselben Prüfcode zeigen. Ist sie nicht erreichbar, ist das kein Alarm."""
    fehler = []
    for sprache, url in ([] if os.environ.get("CF_ORTE") and not os.environ.get("CF_SEITEN") else SEITEN):
        url = os.environ.get("CF_SEITEN") or url
        try:
            text = lade(url).decode("utf-8")
        except OSError as e:
            print(f"Hinweis: {url} nicht erreichbar ({e}).")
            continue
        soll = re.search(r'data-soll="([0-9a-f]{64})"', text)
        block = re.search(r'<ul class="ph-cf-code[^"]*">(.*?)</ul>', text, re.S)
        emojis = [html.unescape(x) for x in re.findall(r"<span>(.*?)</span>", block[1])] if block else []
        if not soll or soll[1] != summe or emojis != [e[0] for e in code]:
            fehler.append(f"{url}: zeigt einen anderen Emoji-Prüfcode als den der signierten Fassung.")
    return fehler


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
    fehler += datei_fehler(basis, eintraege)
    summen = {n: s for s, n in eintraege}
    try:
        fehler += code_fehler(summen["index.html"], lade(basis + "pruefcode.json").decode("utf-8"))
    except Exception as e:   # auch eine kaputte Datei ist ein Alarm, kein Abbruch
        fehler.append(f"Emoji-Prüfcode nicht prüfbar ({type(e).__name__}: {e})")
    andere = [o for o in orte() if o != basis]
    for ort in andere:
        try:
            fehler += andere_fehler(ort, eintraege, lade(basis + "fassung.json"))
        except Exception as e:
            fehler.append(f"{ort}: nicht prüfbar ({type(e).__name__}: {e})")
    if "index.html" in summen:
        fehler += seiten_fehler(summen["index.html"], pruefcode(summen["index.html"]))
    if fehler:
        print("ALARM – Cardfold Reader")
        print("\n".join(" - " + f for f in fehler))
        sys.exit(1)
    print(f"In Ordnung: {len(eintraege)} Dateien passen zur signierten Liste, geprüft unter {', '.join([basis, *andere])}")


if __name__ == "__main__":
    main()
