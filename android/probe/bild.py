"""Bildschirmfoto auswerten: Die Slint-Oberfläche hat keine Textknoten, also zeigen ihre festen Farben (ui/theme.slint, hell), was zu sehen ist."""
import struct

FLAECHE, PRIMAER, PRIMAER_HELL, SEKUNDAER_HELL = (244, 250, 250), (0, 105, 110), (156, 240, 246), (204, 232, 233)
SCHRIFT = (22, 29, 29)


class Bild:
    def __init__(self, roh, dichte):
        self.b, self.h = struct.unpack("<II", roh[:8])
        self.d = roh[len(roh) - self.b * self.h * 4:]
        self.dp = dichte

    def punkt(self, x, y):
        i = (min(max(int(y * self.dp), 0), self.h - 1) * self.b + min(max(int(x * self.dp), 0), self.b - 1)) * 4
        return tuple(self.d[i:i + 3])

    def ist(self, x, y, farbe, tol=12):
        return all(abs(a - b) <= tol for a, b in zip(self.punkt(x, y), farbe))

    def schwarz(self):
        """Ein Fenster mit FLAG_SECURE erscheint schwarz; Status- und Navigationsleiste können sichtbar bleiben."""
        rot = self.d[0::4]
        return rot.count(0) > 0.85 * len(rot)

    def maske(self, farbe, tol=12):
        """Je Bildpunkt 255, wenn er die Farbe hat, sonst 0."""
        zahl = None
        for k, c in enumerate(farbe):
            n = int.from_bytes(self.d[k::4].translate(bytes(255 if abs(i - c) <= tol else 0 for i in range(256))), "big")
            zahl = n if zahl is None else zahl & n
        return zahl.to_bytes(self.b * self.h, "big")

    def _gruppen(self, m, luecke):
        aus, b = [], self.b
        for y in range(self.h):
            if m.find(255, y * b, (y + 1) * b) < 0: continue
            if aus and y - aus[-1][1] <= luecke: aus[-1][1] = y
            else: aus.append([y, y])
        return aus

    def _spalten(self, m, y0, y1, luecke):
        zahl = 0
        for y in range(y0, y1 + 1): zahl |= int.from_bytes(m[y * self.b:(y + 1) * self.b], "big")
        z, aus, x = zahl.to_bytes(self.b, "big"), [], 0
        while (a := z.find(255, x)) >= 0:
            x = z.find(0, a)
            x = self.b if x < 0 else x
            if aus and a - aus[-1][1] <= luecke: aus[-1][1] = x
            else: aus.append([a, x])
        return aus

    def bloecke(self, farbe, tol=12, luecke=12):
        """Zusammenhängendes in dieser Farbe als (x0, y0, x1, y1) in dp, von oben nach unten."""
        m, d = self.maske(farbe, tol), self.dp
        return [(a / d, y0 / d, e / d, (y1 + 1) / d) for y0, y1 in self._gruppen(m, 2 * d) for a, e in self._spalten(m, y0, y1, luecke * d)]

    def knoepfe(self, farbe, breite=60, tol=12):
        """Gefüllte Flächen mit mindestens 30 dp Höhe (die Beschriftung unterbricht sie)."""
        return [k for k in self.bloecke(farbe, tol, 40) if k[3] - k[1] >= 30 and k[2] - k[0] >= breite]

    def ersatzzeichen(self):
        """Anzahl der Kästchen für fehlende Zeichen: In Manrope ein Stapel von zehn waagerechten Strichen,
        alle Spalten gleich. Zeichen wie ロ, 日 und 目 haben höchstens vier Striche."""
        n, d, m = 0, self.dp, self.maske(SCHRIFT, 110)  # alle dunklen Schriftfarben, auch PRIMAER
        for y0, y1 in self._gruppen(m, 2 * d):
            hoch = y1 - y0 + 1
            if not 7 * d <= hoch <= 30 * d: continue
            for a, e in self._spalten(m, y0, y1, 0):
                if not (e - a >= 4 * d and 0.5 <= (e - a) / hoch <= 1): continue
                zeilen = [m[y * self.b + a + 1:y * self.b + e - 1] for y in range(y0, y1 + 1)]
                if all(z.count(z[0]) == len(z) for z in zeilen) and sum(a[0] != b[0] for a, b in zip(zeilen, zeilen[1:])) >= 10: n += 1
        return n
