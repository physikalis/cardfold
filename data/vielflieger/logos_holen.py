"""Holt die Logos der Vielfliegerprogramme, Fluggesellschaften und Allianzen nach data/logos.

    python data/vielflieger/logos_holen.py            # alle fehlenden bzw. geänderten Logos
    python data/vielflieger/logos_holen.py flying-blue # nur ein Programm (Kennung)

Dateinamen: <kennung>.svg, airline-<iata>.svg, allianz-<kennung>.svg. Vorhandene Dateien werden nie
überschrieben: weicht das neue Logo ab, wird die alte Datei in „<name> alt vom TT.MM.JJJJ.svg“ umbenannt.
Heruntergeladenes wird als fremde Daten behandelt: nur SVG oder PNG/JPEG, Skripte und Verweise nach außen
werden entfernt, PNG/JPEG kommen eingebettet in eine SVG-Hülle.
"""
import base64, datetime, re, struct, sys, time, urllib.error, urllib.parse, urllib.request
from pathlib import Path

HIER = Path(__file__).resolve().parent
LOGOS = HIER.parent / "logos"
UA = {"User-Agent": "Cardfold-Logoabruf/1.1 (privates Offline-Werkzeug) python-urllib"}


def quelle_aufloesen(url):
    """Wikipedia-/Commons-Dateiseite → direkte Datei (Special:FilePath auf demselben Wiki;
    unfreie Logos liegen nur auf der jeweiligen Sprach-Wikipedia, nicht auf Commons)."""
    m = re.match(r"https?://([a-z]+)\.(?:m\.)?(wikipedia|wikimedia)\.org/wiki/(?:File|Datei|Archivo|Fichier):(.+)", url)
    if m:
        wiki, art, name = m.groups()
        return f"https://{wiki}.{art}.org/wiki/Special:FilePath/{name}"
    return url


def laden(url, versuche=4):
    ziel = quelle_aufloesen(url)
    wiki = "wikipedia.org" in ziel or "wikimedia.org" in ziel
    # Wikimedia verlangt eine sprechende Kennung, andere Seiten sperren alles, was nicht wie ein Browser aussieht
    kopf = UA if wiki else {"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
                            "Accept": "image/svg+xml,image/*;q=0.8,*/*;q=0.5"}
    for n in range(versuche):
        try:
            with urllib.request.urlopen(urllib.request.Request(ziel, headers=kopf), timeout=30) as r:
                return r.read(5_000_000)
        except urllib.error.HTTPError as e:
            if e.code != 429 or n == versuche - 1:
                raise
            warte = int(e.headers.get("Retry-After") or 0) or 10 * (n + 1)
            time.sleep(min(warte, 60))


def png_groesse(b):
    if b[:8] == b"\x89PNG\r\n\x1a\n":
        return struct.unpack(">II", b[16:24])
    return None


def saeubern(b):
    """Liefert SVG-Text oder None, wenn die Datei kein Bild ist."""
    kopf = b[:512].lstrip()
    if kopf.startswith(b"<?xml") or kopf.startswith(b"<svg") or b"<svg" in b[:2048]:
        s = b.decode("utf-8", "replace")
        s = re.sub(r"(?is)<script\b.*?</script>", "", s)
        s = re.sub(r"(?is)<foreignObject\b.*?</foreignObject>", "", s)
        s = re.sub(r"""(?i)\son[a-z]+\s*=\s*("[^"]*"|'[^']*')""", "", s)
        s = re.sub(r"""(?i)(xlink:href|href)\s*=\s*("|')(https?:|javascript:)[^"']*\2""", "", s)
        return s if "<svg" in s else None
    groesse = png_groesse(b)
    mime = "image/png" if groesse else ("image/jpeg" if b[:3] == b"\xff\xd8\xff" else None)
    if not mime:
        return None
    w, h = groesse or (400, 200)
    data = base64.b64encode(b).decode()
    return (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
            f'viewBox="0 0 {w} {h}"><image width="{w}" height="{h}" xlink:href="data:{mime};base64,{data}"/></svg>\n')


def ablegen(name, svg):
    ziel = LOGOS / f"{name}.svg"
    if ziel.exists():
        if ziel.read_text(encoding="utf-8", errors="replace") == svg:
            return "gleich"
        heute = datetime.date.today().strftime("%d.%m.%Y")
        alt = LOGOS / f"{name} alt vom {heute}.svg"
        n = 2
        while alt.exists():
            alt = LOGOS / f"{name} alt vom {heute} ({n}).svg"
            n += 1
        ziel.rename(alt)
        ziel.write_text(svg, encoding="utf-8")
        return f"neu (alte Fassung: {alt.name})"
    ziel.write_text(svg, encoding="utf-8")
    return "neu"


def auftraege(nur=None):
    """(Dateiname, URL) aus allen Tabellen, je Dateiname die erste gültige Angabe."""
    sys.path.insert(0, str(HIER))
    import vielflieger_bauen as vb
    jobs = {}
    for datei in sorted(HIER.glob("*.md")):
        if datei.name in ("README.md", "pruefbericht.md"):
            continue
        for kennung, zeilen in vb.lesen(datei).items():
            if nur and kennung not in nur:
                continue
            for z in zeilen:
                if z["status"] == "alt" or not z["wert"]:
                    continue
                if z["feld"] == "logo":
                    name = f"allianz-{kennung}" if datei.name.startswith("allianzen") else kennung
                    jobs.setdefault(name, z["wert"])
                elif z["feld"] == "logo_airline":
                    iata, url = vb.teile(z["wert"], 2)
                    if iata and url:
                        jobs.setdefault(f"airline-{iata.lower()}", url)
    return jobs


def main():
    LOGOS.mkdir(exist_ok=True)
    jobs = auftraege(set(sys.argv[1:]) or None)
    ergebnis = {"neu": 0, "gleich": 0, "fehler": 0}
    for i, (name, url) in enumerate(sorted(jobs.items()), 1):
        if not url.startswith("https://"):
            print(f"{name}: übersprungen, keine HTTPS-Adresse ({url[:60]})")
            ergebnis["fehler"] += 1
            continue
        try:
            svg = saeubern(laden(url))
        except Exception as e:
            print(f"{name}: nicht ladbar – {str(e)[:70]}")
            ergebnis["fehler"] += 1
            continue
        if not svg:
            print(f"{name}: kein Bild unter {url[:70]}")
            ergebnis["fehler"] += 1
            continue
        r = ablegen(name, svg)
        ergebnis["gleich" if r == "gleich" else "neu"] += 1
        if r != "gleich":
            print(f"{name}: {r}")
        time.sleep(2)  # Server schonen (Wikimedia drosselt sonst mit 429)
    print(f"{len(jobs)} Logos: {ergebnis['neu']} neu, {ergebnis['gleich']} unverändert, {ergebnis['fehler']} fehlgeschlagen")


if __name__ == "__main__":
    main()
