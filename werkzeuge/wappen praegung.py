"""Wappen für die Passumschläge erzeugen (Ausgabe nach data/logos, dort nicht im Repository).

Ablauf: 1. PNG-Fassung des Wappens von Wikimedia Commons laden (Wikimedia rendert das SVG selbst; manche SVGs
mit verknüpften Symbolen zeichnen andere Leser unvollständig). 2. In eine einfarbige Prägung umwandeln wie auf
echten Pässen: Figuren gefüllt, Felder (Flächen, die andere Figuren umschließen) leer mit Rand, feine dunkle
Linien und Grenzen zwischen Farbflächen als Aussparung; große Fläche neben deutlich hellerer großer Fläche
(Schachbrett, Kreuz) leer. 3. Als 2-Bit-PNG in eine SVG-Hülle „wappen <CODE>.svg“ packen; die App färbt sie in
der Prägefarbe des Landes (Vorlage: umschlag_schrift).

Aufruf: python "wappen praegung.py" <Zielordner data/logos>   (lädt langsam, Wikimedia sperrt schnelle Abrufe)
Ergebnis immer mit Fotos echter Pässe vergleichen.
"""
import base64, os, time, urllib.parse, urllib.request

import sys, io, numpy as np, pymupdf
from PIL import Image, ImageFilter
from scipy import ndimage as nd

def rendern(f, H):
    p = pymupdf.open(f)[0]; z = H / p.rect.height
    return np.asarray(Image.open(io.BytesIO(p.get_pixmap(matrix=pymupdf.Matrix(z, z), alpha=True).tobytes("png"))).convert("RGBA")).astype(np.int32)

def png(f, H):
    im = Image.open(f).convert("RGBA")
    return np.asarray(im.resize((round(im.width * H / im.height), H), Image.LANCZOS)).astype(np.int32)

def praegung(f, H=1400):
    a = png(f, H) if not isinstance(f, str) or f.lower().endswith(".png") else rendern(f, H); deck = a[..., 3] > 128
    rgb = Image.fromarray(a[..., :3].astype(np.uint8)).quantize(24, method=Image.Quantize.MEDIANCUT)
    lab = np.asarray(rgb).astype(np.int32); lab[~deck] = -1
    pal = np.array(rgb.getpalette()[:72]).reshape(-1, 3)
    lum = (pal @ [0.2126, 0.7152, 0.0722]) / 255
    k = max(3, H // 140) | 1          # Strichstärke, ab der etwas Fläche ist
    st = np.ones((k, k), bool)
    # feine Linien: dunkle Pixel, die eine Öffnung nicht überstehen
    dunkel = deck & (lum[np.clip(lab, 0, None)] < 0.3)
    linie = dunkel & ~nd.binary_opening(dunkel, st)
    gesamt = deck.sum()
    feld = np.zeros_like(deck); flaeche = np.zeros_like(deck)
    for c in np.unique(lab[deck & ~linie]):
        m = (lab == c) & ~linie
        comp, n = nd.label(m)
        if n == 0: continue
        groesse = nd.sum(m, comp, range(1, n + 1))
        for i in np.nonzero(groesse > gesamt * 0.002)[0] + 1:
            ci = comp == i
            sl = nd.find_objects(ci.astype(int))[0]
            sub = ci[sl]
            loch = nd.binary_fill_holes(sub) & ~sub
            inhalt = (loch & deck[sl]).sum()
            if inhalt > 0.12 * sub.sum() and sub.sum() > gesamt * 0.03: feld[sl] |= sub
            else: flaeche[sl] |= sub
        # Kleinteile immer gefüllt
        flaeche |= m & ~feld & ~flaeche & np.isin(comp, np.nonzero(groesse <= gesamt * 0.002)[0] + 1)
    b = max(1, H // 500)
    # Große gefüllte Flächen, die an eine deutlich hellere große Fläche grenzen (Schachbrett, Kreuz im Feld): leer
    gross = np.zeros(lab.shape, np.int32); hell = [0.0]; nr = 0
    for c in np.unique(lab[flaeche]):
        cc, nn = nd.label(flaeche & (lab == c))
        if nn == 0: continue
        gr = nd.sum(cc > 0, cc, range(1, nn + 1))
        for i in np.nonzero(gr > gesamt * 0.02)[0] + 1:
            nr += 1; gross[cc == i] = nr; hell.append(lum[c])
    r = 3 * b
    for i, sl in enumerate(nd.find_objects(gross), start=1):
        if sl is None: continue
        sl2 = tuple(slice(max(0, x.start - r - 1), x.stop + r + 1) for x in sl)
        g = gross[sl2]; m = g == i
        nachbarn = np.unique(g[nd.binary_dilation(m, iterations=r) & ~m])
        if hell[i] > 0.1 and any(hell[j] > hell[i] + 0.25 for j in nachbarn if j > 0):
            ganz = np.zeros_like(flaeche); ganz[sl2] = m
            flaeche &= ~ganz; feld |= ganz
    # Grenzen zwischen verschiedenen Farbflächen innerhalb der Füllung -> Aussparung
    grenze = np.zeros_like(deck)
    grenze[:, 1:] |= (lab[:, 1:] != lab[:, :-1]); grenze[1:, :] |= (lab[1:, :] != lab[:-1, :])
    grenze = nd.binary_dilation(grenze & flaeche, iterations=max(0, b - 1)) if b > 1 else grenze & flaeche
    voll = flaeche & ~grenze
    # Linien: am Feld oder am Rand der Figur golden, mitten in der Füllung ausgespart
    nah = nd.binary_dilation(feld | ~deck, iterations=k)
    voll |= linie & nah
    # Felder: nur ein Rand
    rand = feld & nd.binary_dilation(~feld, iterations=2 * b)
    voll |= rand
    return voll


QUELLEN = {  # Dateiname auf Wikimedia Commons
    'ARG': 'Coat of arms of Argentina.svg',
    'AUS': 'Coat of arms of the Commonwealth of Australia.svg',
    'AUT': 'Coat of arms of Austria.svg',
    'BEL': 'Great coat of arms of Belgium.svg',
    'BGR': 'Coat of arms of Bulgaria.svg',
    'BOL': 'Escudo de Bolivia.svg',
    'BRA': 'Coat of arms of Brazil.svg',
    'CAN': 'Royal Coat of arms of Canada.svg',
    'CHE': 'Coat of arms of Switzerland.svg',
    'CHL': 'Coat of arms of Chile (c).svg',
    'COL': 'Coat of arms of Colombia.svg',
    'CRI': 'Coat of arms of Costa Rica.svg',
    'CUB': 'Coat of arms of Cuba.svg',
    'CYP': 'Coat of arms of Cyprus (2006).svg',
    'CZE': 'Coat of arms of the Czech Republic.svg',
    'D': 'Bundesadler Bundesorgane.svg',
    'DNK': 'National Coat of arms of Denmark.svg',
    'DOM': 'Coat of arms of the Dominican Republic.svg',
    'ECU': 'Coat of arms of Ecuador.svg',
    'ESP': 'Escudo de España (variant).svg',
    'EST': 'Coat of arms of Estonia.svg',
    'FIN': 'Coat of arms of Finland.svg',
    'FRA': 'Arms of the French Republic.svg',
    'GBR': 'Coat of arms of the United Kingdom (2022, variant 2).svg',
    'GRC': 'Coat of arms of Greece.svg',
    'GTM': 'Coat of arms of Guatemala.svg',
    'HND': 'Coat of arms of Honduras.svg',
    'HRV': 'Coat of arms of Croatia.svg',
    'HTI': 'Coat of arms of Haiti.svg',
    'HUN': 'Coat of arms of Hungary.svg',
    'IRL': 'Coat of arms of Ireland.svg',
    'ISL': 'Coat of arms of Iceland.svg',
    'ITA': 'Emblem of Italy.svg',
    'LIE': 'Staatswappen-Liechtensteins.svg',
    'LTU': 'Coat of arms of Lithuania.svg',
    'LUX': 'Greater coat of arms of the grand-duchy of Luxembourg.svg',
    'LVA': 'Coat of arms of Latvia.svg',
    'MEX': 'Coat of arms of Mexico.svg',
    'MLT': 'Coat of arms of Malta.svg',
    'NIC': 'Coat of arms of Nicaragua.svg',
    'NLD': 'Royal coat of arms of the Netherlands.svg',
    'NOR': 'Coat of arms of Norway.svg',
    'NZL': 'Coat of arms of New Zealand.svg',
    'PAN': 'Coat of arms of Panama.svg',
    'PER': 'Escudo nacional del Perú.svg',
    'POL': 'Herb Polski.svg',
    'PRT': 'Coat of arms of Portugal.svg',
    'PRY': 'Coat of arms of Paraguay.svg',
    'ROU': 'Coat of arms of Romania.svg',
    'SLV': 'Coat of arms of El Salvador.svg',
    'SVK': 'Coat of arms of Slovakia.svg',
    'SVN': 'Coat of arms of Slovenia.svg',
    'SWE': 'Lesser coat of arms of Sweden.svg',
    'URY': 'Coat of arms of Uruguay.svg',
    'USA': 'Greater coat of arms of the United States.svg',
    'VEN': 'Coat of arms of Venezuela.svg',
}


def laden(name):
    ua = {"User-Agent": "Cardfold-Werkzeug/0.1 (Passumschlag)"}
    url = "https://commons.wikimedia.org/wiki/Special:FilePath/" + urllib.parse.quote(name) + "?width=1280"
    for versuch in range(5):
        try:
            b = urllib.request.urlopen(urllib.request.Request(url, headers=ua), timeout=90).read()
            if b[:4] == b"\x89PNG": return io.BytesIO(b)
        except Exception as e: print(name, e)
        time.sleep(30 * (versuch + 1))
    raise SystemExit(f"{name}: nicht geladen")

def huelle(maske):
    L = Image.fromarray((maske * 255).astype(np.uint8)); L = L.crop(L.getbbox()); L.thumbnail((10000, 700), Image.LANCZOS)
    idx = np.clip((np.asarray(L).astype(int) + 42) // 85, 0, 3).astype(np.uint8)
    p = Image.fromarray(idx, "P"); p.putpalette([0, 0, 0] * 4)
    b = io.BytesIO(); p.save(b, "PNG", optimize=True, transparency=bytes([0, 85, 170, 255]), bits=2)
    w, h = p.size
    return (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            f'<!-- Praegung wie auf dem Passumschlag (Figuren gefuellt, Felder leer), aus dem Wappen auf Wikimedia Commons -->'
            f'<image width="{w}" height="{h}" xlink:href="data:image/png;base64,{base64.b64encode(b.getvalue()).decode()}"/></svg>')

if __name__ == "__main__":
    ziel = sys.argv[1]
    for code, name in QUELLEN.items():
        maske = praegung(laden(name))
        open(os.path.join(ziel, f"wappen {code}.svg"), "w", encoding="utf-8").write(huelle(maske))
        print(code, "fertig"); time.sleep(8)
