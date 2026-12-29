"""Packt die frei gezeichneten Kartenmotive aus data/motive nach data/motive.paket (wird fest ins Programm eingebaut).

Aufruf: python data/motive_packen.py [--pruefen]

In data/motive liegen nur eigene Zeichnungen (Verläufe, Muster, Formen) und schlichte Ersatzverläufe. Schriftzüge,
Bildmarken, Figuren und übernommene Kartenbilder gehören nach data/logos und werden nicht veröffentlicht.

Aufbau (Zahlen little-endian): "CFMOTIV1", u32 Blockzahl, je Block u32 Länge und Deflate-Daten. Ein Block enthält die
Motive einer Bank: je Motiv u16 Namenslänge, Name, u32 Länge, SVG. Länge 0xFFFFFFFF und u16 Index: gleicher Inhalt wie
das Motiv mit diesem Index im selben Block. Vor den Blöcken steht je Block der gemeinsame Bankname (u16 Länge, Text).
"""
import os, re, struct, sys, zlib

HIER = os.path.dirname(os.path.abspath(__file__)); ORDNER = HIER + '/motive'; ZIEL = HIER + '/motive.paket'
VERBOTEN = re.compile(rb'<(text|image|script|foreignObject)\b|href="(?!#)|\son\w+=')

def paket():
    bloecke = {}
    for n in sorted(os.listdir(ORDNER)):
        if not n.endswith('.svg'): continue
        t = open(f'{ORDNER}/{n}', 'rb').read().replace(b'\r\n', b'\n')
        if VERBOTEN.search(t): sys.exit(f'{n}: enthält Text, Bild oder Verweis')
        bloecke.setdefault(n[:-4].split(' motiv')[0], []).append((n[:-4], t))
    kopf, daten = b'', b''
    for bank, motive in sorted(bloecke.items()):
        roh, da = b'', {}
        for i, (n, t) in enumerate(motive):
            q = n.encode(); roh += struct.pack('<H', len(q)) + q
            if t in da: roh += struct.pack('<IH', 0xFFFFFFFF, da[t])
            else: da[t] = i; roh += struct.pack('<I', len(t)) + t
        z = zlib.compressobj(9, zlib.DEFLATED, -15, 9); p = z.compress(roh) + z.flush(); b = bank.encode()
        kopf += struct.pack('<H', len(b)) + b; daten += struct.pack('<I', len(p)) + p
    return b'CFMOTIV1' + struct.pack('<I', len(bloecke)) + kopf + daten, sum(map(len, bloecke.values()))

if __name__ == '__main__':
    p, n = paket()
    if '--pruefen' in sys.argv:
        ok = os.path.exists(ZIEL) and open(ZIEL, 'rb').read() == p
        print('aktuell' if ok else 'veraltet: python data/motive_packen.py ausführen'); sys.exit(not ok)
    open(ZIEL, 'wb').write(p); print(f'{n} Motive, {len(p) / 1000:.0f} KB')
