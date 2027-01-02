#!/usr/bin/env python3
"""Spielt die Prüfliste der Android-App im Emulator durch (.github/workflows/emulator.yml), nur mit der Standardbibliothek.

Aufruf: python3 emulator.py <Ordner mit neu.apk, alt.apk, testform.apk> <Ergebnisordner> [Abschnitt …]
Ergebnis: pruefliste.txt („bestanden“/„FEHLER“ je Punkt), Bildschirmfotos und das Protokoll der App.

Nur für einen leeren Emulator mit Root (google_apis): Gerätesperre, Sprache und die Daten der App werden überschrieben.
Kotlin- und Systemdialoge liest uiautomator; die Slint-Oberfläche hat keine Textknoten, dort zählen Lage (android.slint),
Farbe (bild.py) und die Dateien der App.
"""
import json
import os
import re
import shlex
import struct
import subprocess
import sys
import time
import traceback
import xml.etree.ElementTree as ET
from pathlib import Path

import testtresor
from bild import FLAECHE, PRIMAER, PRIMAER_HELL, SEKUNDAER_HELL, Bild

APP, FORM = "de.physikalis.cardfold", testtresor.FORM
TASTATUR, DIENST = f"{APP}/.rs.Tastatur", f"{APP}/{APP}.rs.CardfoldAutofillService"
DATEN = f"/data/data/{APP}"
TRESOR, ZWEITER, PIN = "Testtresor.kdbx", "Zweiter.kdbx", "1234"
APKS, AUS = Path(sys.argv[1]), Path(sys.argv[2])
TEXTE = json.loads((Path(__file__).parents[2] / "data/l10n/app_de.arb").read_text(encoding="utf-8"))
T = TEXTE.__getitem__

fehler = 0


# ---- Ergebnis -----------------------------------------------------------------------------------

def melden(punkt, was, ok, grund=""):
    global fehler
    zeile = f"{'bestanden' if ok else 'FEHLER   '}  {punkt:<4} {was}" + ("" if ok or not grund else f": {grund}")
    print(zeile, flush=True)
    with open(AUS / "pruefliste.txt", "a", encoding="utf-8") as f: f.write(zeile + "\n")
    if not ok:
        fehler += 1
        print(f"::error::API {API}, Punkt {punkt}: {was}{': ' + grund if grund else ''}", flush=True)
    return ok


def warte(bis, sek=20, schritt=0.7):
    """Wartet, bis [bis] etwas Wahres liefert; sonst dessen letzte Antwort."""
    ende = time.time() + sek
    while not (r := bis()) and time.time() < ende: time.sleep(schritt)
    return r


class Abbruch(Exception):
    """Ohne diesen Schritt geht es in diesem Abschnitt nicht weiter."""


def muss(r, was):
    if not r: raise Abbruch(was)
    return r


# ---- Gerät --------------------------------------------------------------------------------------

def adb(*a, roh=False, sek=120):
    try: r = subprocess.run(["adb", *map(str, a)], capture_output=True, timeout=sek)
    except subprocess.TimeoutExpired: return b"" if roh else ""
    return r.stdout if roh else (r.stdout + r.stderr).decode("utf-8", "replace")


def sh(befehl, **k): return adb("shell", befehl, **k)


def taste(*codes): sh("input keyevent " + " ".join(map(str, codes)))


ZURUECK, START, EINGABE, LOESCHEN, SCHLAFEN, WECKEN = 4, 3, 66, 67, 223, 224


def tippen(x, y):
    """Antippen an einer Stelle in dp."""
    sh(f"input tap {int(x * DP)} {int(y * DP)}")
    time.sleep(0.8)


def schreiben(text): sh(f"input text {shlex.quote(text)}")


letzte_groesse = None


def bild():
    """Bis Android 11 verweigert das System das Foto ganz, solange ein geschütztes Fenster (FLAG_SECURE) zu sehen ist;
    spätere Fassungen schwärzen das Fenster. Beides zählt als schwarz."""
    global letzte_groesse
    roh = adb("exec-out", "screencap", roh=True)
    if len(roh) < 1000 and letzte_groesse and API <= 30:
        b, h = letzte_groesse
        return Bild(struct.pack("<II", b, h) + bytes(b * h * 4), DP)
    b = Bild(muss(roh, "kein Bildschirmfoto"), DP)
    letzte_groesse = b.b, b.h
    return b


def lage(name):
    """Was Android gerade meldet, für die Fehlersuche neben dem Bild."""
    zeilen = [f"vorn: {vorn()}", f"gesperrt: {gesperrt()}"]
    for dienst, muster in (("input_method", r"mInputShown|mIsInputViewShown|mImeShowing|mWindowVisible|mCurClient="), ("window", r"mCurrentFocus|mImeShowing|InputMethod.*visible"), ("fingerprint", r"count|enroll|Sensor")):
        zeilen += [f"{dienst}: {z.strip()[:200]}" for z in sh(f"dumpsys {dienst}").splitlines() if re.search(muster, z)][:25]
    zeilen += [f"{k.art} {'an' if k.an else 'aus'} „{k.text or k.name}“ {k.x0:.0f},{k.y0:.0f}" for k in knoten() if k.text or k.name or k.art in ("Button", "EditText")][:40]
    (AUS / f"{name}.txt").write_text("\n".join(zeilen), encoding="utf-8")


def foto(name):
    (AUS / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", roh=True))
    return bild()


def knoten(fenster=False):
    """Textknoten des aktiven Fensters, mit [fenster] auch von Tastatur und Vorschlagsliste (kennt nicht jede Android-Version)."""
    for _ in range(3):
        sh(f"rm -f /sdcard/ui.xml; uiautomator dump {'--windows ' if fenster else ''}/sdcard/ui.xml", sek=40)
        x = adb("exec-out", "cat", "/sdcard/ui.xml", roh=True)
        try: return [Knoten(n) for n in ET.fromstring(x).iter("node")]
        except ET.ParseError:
            if fenster: return []
            time.sleep(1)
    return []


class Knoten:
    def __init__(self, n):
        self.text, self.name, self.art = n.get("text", ""), n.get("content-desc", ""), n.get("class", "").rsplit(".", 1)[-1]
        self.fokus, self.an = n.get("focused") == "true", n.get("enabled") == "true"
        self.x0, self.y0, self.x1, self.y1 = (int(z) / DP for z in re.findall(r"-?\d+", n.get("bounds")))

    def tippen(self): tippen((self.x0 + self.x1) / 2, (self.y0 + self.y1) / 2)


def finde(*texte, art=None, fenster=False, teil=False):
    for k in knoten(fenster):
        if art and k.art != art: continue
        # Manche Knöpfe melden ihre Beschriftung in Großbuchstaben.
        da = [k.text.casefold(), k.name.casefold()]
        if not texte or any((t.casefold() in da[0] if teil else t.casefold() in da) for t in texte): return k
    return None


def ausmasse():
    """Größe in dp sowie Statusleiste und Navigationsleiste in der jetzigen Lage."""
    global B, H, OBEN, UNTEN, LINKS
    b = bild()
    B, H = b.b / DP, b.h / DP
    f = sh("dumpsys window")
    def leiste(namen):
        r = [tuple(int(z) / DP for z in m) for m in re.findall(rf"(?:{namen})\b[^\n]*?frame=\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", f)]
        return [x for x in r if abs(x[2] - x[0] - B) < 2 and 0 < x[3] - x[1] < 100]
    OBEN = max([x[3] for x in leiste("ITYPE_STATUS_BAR|type=statusBars") if x[1] <= 0], default=24)
    # Die Kameraaussparung kann höher sein als die Statusleiste; die App hält beides frei (hochkant liegt sie oben).
    if H > B: OBEN = max([OBEN] + [int(z) / DP for z in re.findall(r"DisplayCutout\{insets=Rect\(0, (\d+) - 0, 0\)", f)])
    LINKS = max([0] + [int(z) / DP for z in re.findall(r"DisplayCutout\{insets=Rect\((\d+), 0 - 0, 0\)", f)]) if B > H else 0
    UNTEN = max([H - x[1] for x in leiste("ITYPE_NAVIGATION_BAR|type=navigationBars") if x[3] >= H - 1], default=0)


def vorn():
    m = re.search(r"(?:topResumedActivity|mResumedActivity|ResumedActivity)\S*\s*ActivityRecord\{\S+ \S+ (\S+)", sh("dumpsys activity activities"))
    return m.group(1) if m else ""


def gesperrt(): return "deviceLocked=1" in sh("dumpsys trust")


def geraet_entsperren():
    taste(WECKEN)
    if not gesperrt(): return
    for _ in range(3):
        sh("wm dismiss-keyguard")
        time.sleep(1.5)
        schreiben(PIN)
        taste(EINGABE)
        if warte(lambda: not gesperrt(), 8): return
    raise Abbruch("Gerät ließ sich nicht entsperren")


def finger(bis, versuche=5):
    """Finger auflegen, bis [bis] gilt; der Sensor nimmt ihn erst an, wenn der Dialog steht."""
    for _ in range(versuche):
        time.sleep(1.5)
        adb("emu", "finger", "touch", 1)
        time.sleep(0.5)
        adb("emu", "finger", "remove")
        if r := warte(bis, 8): return r
    return bis()


def hat_finger(): return re.search(r'"count":\s*[1-9]', sh("dumpsys fingerprint")) is not None


def sprache(kennung):
    """Gerätesprache umstellen; die Oberfläche von Android startet dafür neu."""
    if sh("getprop persist.sys.locale").strip() == kennung: return
    sh(f"settings put system system_locales {kennung}; setprop persist.sys.locale {kennung}; stop; sleep 3; start")
    time.sleep(15)
    muss(warte(lambda: "stopped" in sh("getprop init.svc.bootanim") and "package:" in sh("pm path android"), 240, 3), f"Android startet mit {kennung} nicht")
    time.sleep(10)
    geraet_entsperren()
    taste(START)


# ---- App ----------------------------------------------------------------------------------------

def app_datei(name):
    """Inhalt einer Datei der App; leer, wenn es sie nicht gibt."""
    return adb("exec-out", f"cat {DATEN}/{name} 2>/dev/null", roh=True)


def app_ablegen(lokal, name):
    adb("push", lokal, "/data/local/tmp/ablage")
    ziel = f"{DATEN}/files/{name}"
    # Eigentümer und SELinux-Kennung wie der Datenordner, sonst dürfte die App die Datei nicht lesen.
    sh(f'mkdir -p {DATEN}/files; cp /data/local/tmp/ablage {ziel}; chown $(stat -c %u:%g {DATEN}) {DATEN}/files {ziel}; '
       f'chcon $(stat -c %C {DATEN}) {DATEN}/files {ziel}; chmod 600 {ziel}; rm /data/local/tmp/ablage')


def app_schreiben(name, text):
    p = AUS / "ablage.tmp"
    p.write_text(text, encoding="utf-8")
    app_ablegen(p, name)
    p.unlink()


def app_einstellen(**werte):
    """Bildschirmfotos erlauben wie mit dem Schalter in den Einstellungen; die Frage nach dem Ausfüllen gilt als gestellt."""
    alt = app_datei("files/einstellungen.json")
    app_schreiben("einstellungen.json", json.dumps((json.loads(alt) if alt else {}) | {"screenshotsBlocked": False, "theme": 1} | werte))
    app_schreiben("bildschirmfotos-erlaubt", "")
    app_schreiben("autofill-gefragt", "1")


def tresor_ablegen(name, eintraege):
    p = AUS / name
    testtresor.schreiben(p, p.stem, eintraege)
    app_ablegen(p, name)
    p.unlink()


def installieren(apk):
    r = adb("install", "-r", "-g", APKS / apk, sek=400)
    muss("Success" in r, f"{apk} ließ sich nicht installieren: {r.strip()[-300:]}")


def fassung(): return (re.search(r"versionName=(\S+)", sh(f"dumpsys package {APP}")) or [0, ""])[1]


def app_start(neu=True):
    if neu: sh(f"am force-stop {APP}")
    sh(f"am start -W -n {APP}/{APP}.rs.MainActivity")


def schirm(b=None):
    """Welcher Bildschirm der App ist zu sehen?"""
    b = b or bild()
    if b.schwarz(): return "schwarz"
    # Hinter einer Rückfrage ist alles auf 60 % abgedunkelt.
    if b.ist(4, H / 2, tuple(int(c * 0.6) for c in FLAECHE)): return "rückfrage"
    voll = b.knoepfe(PRIMAER)
    if any(k[2] - k[0] >= 0.6 * B for k in voll): return "sperre"
    if any(k[3] <= OBEN + 64 and k[2] >= B - 24 for k in voll): return "editor"
    # Nach dem Editor: Dessen Hinweise am unteren Rand haben dieselbe Farbe wie der Knopf der Liste.
    if any(k[2] >= B - 20 and k[3] - k[1] >= 50 for k in b.knoepfe(PRIMAER_HELL, 50)): return "liste"
    return "sonst"


def auf(*schirme, sek=90):
    """Wartet auf einen dieser Bildschirme und nennt ihn (sonst leer)."""
    return warte(lambda: (s := schirm()) in schirme and s, sek)


def oben(): return OBEN + 4  # so setzt lib.rs den oberen Rand


def kopf(n):
    """n-ter Knopf der Kopfzeile von rechts (je 44 dp)."""
    tippen(B - 26 - 44 * n, oben() + 28)


def tastatur_offen():
    """Es zählt der Systemdienst; was die Tastatur über sich selbst meldet (mIsInputViewShown), bleibt nach dem Schließen stehen."""
    d = sh("dumpsys input_method")
    m = re.findall(r"mInputShown=(true|false)", d)
    return "true" in m if m else "mIsInputViewShown=true" in d


def tastatur_zu():
    if tastatur_offen():
        taste(ZURUECK)
        warte(lambda: not tastatur_offen(), 5)


def rueckfragen_weg():
    for _ in range(4):
        if schirm() != "rückfrage": return
        taste(ZURUECK)
        time.sleep(1.5)


def oeffnen_mit_passwort():
    """Hauptpasswort eintippen; danach ist die Liste oder eine Rückfrage zu sehen."""
    for versuch in range(3):
        muss(auf("sperre"), "Sperrbildschirm erscheint nicht")
        time.sleep(1)
        k = max(muss(warte(lambda: bild().knoepfe(PRIMAER), 10), "Knopf „Entsperren“ ist nicht zu sehen"), key=lambda k: k[2] - k[0])
        tippen(B / 2, k[1] - 38)
        if versuch: taste(*[LOESCHEN] * 30)
        schreiben(testtresor.PASSWORT)
        taste(EINGABE)
        if s := auf("liste", "rückfrage", sek=60): return s
    raise Abbruch("Tresor öffnet sich mit dem Hauptpasswort nicht")


def bio(tresor=TRESOR): return f"ct:{tresor}" in app_datei("shared_prefs/bio.xml").decode("utf-8", "replace")


def benutzt(tresor=TRESOR):
    """Wann wurde der Tresor zuletzt geöffnet? (tresormerker.json)"""
    j = app_datei("files/tresormerker.json")
    return (json.loads(j).get(tresor) or {}).get("benutzt", 0) if j else 0


def gibt_es(name): return bool(sh(f"ls {DATEN}/files/{shlex.quote(name)} 2>/dev/null").strip())


def grundzustand(mit_finger=True):
    """Neue Fassung mit Testtresor, Fingerabdruck wie verlangt; was ein früherer Abschnitt schon hergestellt hat, bleibt."""
    geraet_entsperren()
    if "package:" not in sh(f"pm path {APP}") or not fassung().startswith(NEU): installieren("neu.apk")
    sh(f"am force-stop {APP}; pm grant {APP} android.permission.POST_NOTIFICATIONS 2>/dev/null")
    ausfuellen(False)
    if not gibt_es(TRESOR): tresor_ablegen(TRESOR, ALLE)
    app_schreiben("aktuell", TRESOR)
    app_einstellen(lockScreenOff=True, lockSecs=120)
    if mit_finger and not bio():
        app_start()
        oeffnen_mit_passwort()
        rueckfragen_weg()
        kopf(2)
        muss(finger(bio), "Fingerabdruck ließ sich nicht einrichten")


def ausfuellen(an): sh(f"settings put secure autofill_service {DIENST if an else 'null'}")


def eintrag_suchen(titel, suchen=True):
    """Von der Liste in die Detailansicht des Eintrags; ohne Suche der oberste (Koreanisch: getippte Buchstaben würden zu Hangul)."""
    if suchen:
        tippen(B / 2, oben() + 56 + 28)
        schreiben(titel)
        time.sleep(1.5)
    for dy in range(190, 320, 22):
        tippen(B / 2, oben() + dy)
        if schirm() == "sonst": return
    raise Abbruch(f"Eintrag „{titel}“ ließ sich nicht öffnen")


def editor_oeffnen(titel, suchen=True):
    eintrag_suchen(titel, suchen)
    # Die Tastatur schließt die App selbst; „Zurück“ erst, wenn sie bleibt, sonst führte es zur Liste.
    if not warte(lambda: not tastatur_offen(), 6): tastatur_zu()
    time.sleep(1)
    kopf(1)
    if not auf("editor", sek=15):
        lage("editor")
        raise Abbruch("Editor öffnet sich nicht")


# ---- fremde App und Tastatur --------------------------------------------------------------------

def form_start():
    """Testformular frisch öffnen; liefert seine Eingabefelder mit ihrer Lage."""
    sh(f"am force-stop {FORM}")
    form_zeigen()
    muss(warte(lambda: finde("E-Mail"), 20), "Testformular erscheint nicht")
    return sorted((k for k in knoten() if k.art == "EditText"), key=lambda k: k.y0)


def form_zeigen():
    """Wie vom Startbildschirm aus: Läuft das Formular schon, kommt es unverändert nach vorn."""
    sh(f"am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {FORM}/.FormActivity --ez protokoll true")


def form_stand(was):
    """Letzter Stand seit dem Öffnen: „fokus“ oder „wert <Feld>“. Aus dem Protokoll des Formulars, denn solange die Restzeit
    eines Zwei-Faktor-Codes läuft, kommt uiautomator nicht zur Ruhe."""
    r = ""
    for z in sh("logcat -d -v raw -s testform:I").splitlines():
        if z == "start": r = ""
        elif z.startswith(was + "|"): r = z.split("|", 1)[1]
    return r


def eingesetzt(punkt, was, feld, soll):
    ok = warte(lambda: form_stand(f"wert {feld}") == soll, 5)
    return melden(punkt, was, ok, f"in „{feld}“ steht „{form_stand(f'wert {feld}')}“")


class Tasten:
    """Lage der Tasten nach dem Aufbau in Tastatur.kt (Zeilen 54 dp, dazwischen die Felder)."""
    def __init__(self):
        self.lage(UNTEN)
        self.spalten = 4 if B > 560 else 2
        self.links = 0  # quer kann die Tastatur neben der Kameraaussparung beginnen

    def lage(self, leiste):
        self.leiste = leiste
        self.unten = H - leiste - 4
        self.mitte = self.unten - 54 - (110 if H < 480 else 170)
        self.oben = self.mitte - 58

    def waehlen(self): tippen(B - 50, self.mitte - 27)
    def feld(self, i): tippen(self.links + 5 + (i % self.spalten + 0.5) * (B - self.links - 10) / self.spalten, self.mitte + 27 + 54 * (i // self.spalten))
    def _reihe(self, anteil): tippen(self.links + 5 + anteil / 6.2 * (B - self.links - 10), self.unten - 27)
    def weiter(self): self._reihe(1.8)
    def zurueck(self): self._reihe(4.7)
    def eingabe(self): self._reihe(5.7)

    def da(self, b=None):
        """Ist die Cardfold-Tastatur zu sehen? (ihr Hintergrund links neben der untersten Reihe)"""
        b = b or bild()
        # Mit Gestensteuerung hält Android 11 unter einer Tastatur 48 dp frei statt nur die Höhe des Strichs.
        for leiste in dict.fromkeys((self.leiste, UNTEN, 48)):
            self.lage(leiste)
            for x in {0, LINKS}:
                if b.ist(x + 2, self.unten - 27, (227, 229, 234), 6):
                    self.links = x
                    return True
        return False

    def mit_feldern(self):
        b = bild()
        return self.da(b) and b.ist(self.links + 20, self.mitte + 9, (255, 255, 255), 4)


def tastatur_an():
    # In Cardfolds eigenen Feldern schaltet die Tastatur gleich wieder auf die gewöhnliche um: Cardfold darf nicht mehr vorn sein.
    if vorn().startswith(f"{APP}/"):
        taste(START)
        muss(warte(lambda: not vorn().startswith(f"{APP}/"), 10), "Cardfold bleibt vorn")
    # Nach dem Installieren kennt das System die Tastatur erst etwas später: wiederholen, bis sie gewählt ist.
    aus = [""]
    def an():
        aus[0] = sh(f"ime enable {TASTATUR} 2>&1; ime set {TASTATUR} 2>&1")
        return APP in sh("settings get secure default_input_method")
    muss(warte(an, 30, 2), f"Cardfold-Tastatur lässt sich nicht einschalten: {aus[0].strip()[-300:]} | bekannt: {sh('ime list -s -a').split()}")


def auswahl(): return finde(T("andKtChoose"), fenster=False)


def form_mit_tastatur():
    feld = form_start()[0]
    t = Tasten()
    muss(warte(lambda: feld.tippen() or warte(t.da, 5), 25), "Cardfold-Tastatur erscheint im Testformular nicht")
    return t, feld


def waehlen_mit_finger(t):
    t.waehlen()
    muss(finger(auswahl), "nach dem Finger erscheint die Auswahl nicht")
    muss(finde("Testform", teil=True), "Eintrag „Testform“ fehlt in der Auswahl").tippen()
    return warte(t.mit_feldern, 12)


# ---- Abschnitte ---------------------------------------------------------------------------------

def schriften():
    """Punkt 1: Gerätesprache Japanisch, Koreanisch, Deutsch."""
    grundzustand(mit_finger=False)
    for kurz, kennung in (("ja", "ja-JP"), ("ko", "ko-KR"), ("de", "de-DE")):
        try:
            sprache(kennung)
            app_einstellen()
            app_start()
            def zeige(was, soll):
                time.sleep(2)
                b = foto(f"1-{kurz}-{was}")
                n, s = b.ersatzzeichen(), schirm(b)
                melden(1, f"Schrift {kurz}: {was}", n == 0 and s == soll, f"{n} Ersatzkästchen" if n else f"statt „{soll}“ ist „{s}“ zu sehen")
            muss(auf("sperre", sek=150), "Sperrbildschirm erscheint nicht")
            zeige("sperrbildschirm", "sperre")
            oeffnen_mit_passwort()
            rueckfragen_weg()
            zeige("liste", "liste")
            editor_oeffnen("Testform", suchen=kurz != "ko")
            zeige("editor", "editor")
            app_start()
            oeffnen_mit_passwort()
            rueckfragen_weg()
            # Ohne hinterlegten Finger fehlt dessen Knopf in der Kopfzeile.
            kopf(3 if hat_finger() and not bio() else 2)
            zeige("einstellungen", "sonst")
            if kurz == "de": sprachauswahl()
            for seite in range(2, 7):
                wischen()
                time.sleep(1.5)
                n = foto(f"1-{kurz}-einstellungen-{seite}").ersatzzeichen()
                if n: melden(1, f"Schrift {kurz}: Einstellungen, Seite {seite}", False, f"{n} Ersatzkästchen")
        except Abbruch as e:
            foto(f"1-{kurz}-abbruch")
            melden(1, f"Schrift {kurz}", False, str(e))


def wischen():
    """Eine Seite weiter, am Rand neben den Eingabefeldern."""
    sh(f"input swipe {int(7 * DP)} {int(H * 0.75 * DP)} {int(7 * DP)} {int(H * 0.25 * DP)} 500")


def sprachauswahl():
    # Zweite Überschrift am linken Rand: „Sprache“, gleich darunter die Auswahlliste.
    k = [z for z in bild().bloecke(PRIMAER) if 14 <= z[0] <= 20 and z[1] > oben() + 56]
    if not melden(1, "Sprachauswahl gefunden", len(k) > 1, "Überschrift nicht erkannt"): return
    tippen(B / 2, k[1][3] + 30)
    time.sleep(1.5)
    n = foto("1-de-sprachauswahl").ersatzzeichen()
    melden(1, "Schrift de: Sprachauswahl", n == 0, f"{n} Ersatzkästchen")
    taste(ZURUECK)
    time.sleep(1)


def geraetesperre():
    """Vorbereitung: PIN und Fingerabdruck im Emulator hinterlegen."""
    sprache("de-DE")
    if hat_finger(): return
    print(sh(f"locksettings set-disabled false; locksettings set-pin {PIN}; locksettings get-disabled").strip())
    print(sh("pm list features | grep -i finger; am start -W -a android.settings.FINGERPRINT_ENROLL").strip(), flush=True)
    zuletzt = ""
    for i in range(60):
        time.sleep(1.5)
        seite, ks = vorn(), knoten()
        if hat_finger() and "ingerprint" not in seite: break
        jetzt = f"{seite}: " + ", ".join(f"{k.art} „{k.text}“" for k in ks if k.art in ("Button", "EditText"))
        if jetzt != zuletzt: print(jetzt, flush=True)
        zuletzt = jetzt
        if seite and "settings" not in seite:   # Android hat die Einrichtung abgebrochen: von vorn
            sh("am start -W -a android.settings.FINGERPRINT_ENROLL")
            continue
        eingabe = next((k for k in ks if k.art == "EditText"), None)
        if eingabe:
            schreiben(PIN)
            taste(EINGABE)
            continue
        if "FindSensor" in seite or "Enrolling" in seite:
            adb("emu", "finger", "touch", 1)
            time.sleep(0.4)
            adb("emu", "finger", "remove")
            if "Enrolling" in seite and not hat_finger(): continue
        # Der Knopf rechts unten führt weiter („Mehr“, „Ich stimme zu“, „Weiter“, „Fertig“).
        # Auf der Sensorseite gibt es nur „Überspringen“ oder „Später“, dort geht es mit dem aufgelegten Finger weiter.
        knoepfe = [k for k in ks if k.art == "Button" and k.an and not re.search("überspring|abbrech|später", k.text, re.I)]
        if knoepfe: max(knoepfe, key=lambda k: (round(k.y1 / 20), k.x1)).tippen()
        if i % 10 == 9: foto(f"0-finger-{i}"); lage(f"0-finger-{i}")
    foto("0-finger")
    melden(0, "Vorbereitung: PIN und Fingerabdruck im Gerät", hat_finger(), f"zuletzt {vorn()}")
    taste(START)


def update():
    """Punkt 2: veröffentlichte Fassung mit Fingerabdruck, neue darüber."""
    if API < 31: return print("Update: nur ab API 31, die veröffentlichte Fassung läuft im Übersetzer von API 30 nicht")
    adb("uninstall", APP)
    installieren("alt.apk")
    alt = fassung()
    ausfuellen(False)
    tresor_ablegen(TRESOR, ALLE)
    app_einstellen()
    app_schreiben("testmodus", "")
    app_start()
    oeffnen_mit_passwort()
    rueckfragen_weg()
    kopf(2)
    muss(finger(lambda: b'name="ct"' in app_datei("shared_prefs/bio.xml")), f"Fingerabdruck ließ sich in {alt} nicht einrichten")
    foto("2-alt")
    sh(f"am force-stop {APP}")
    installieren("neu.apk")
    sh(f"rm {DATEN}/files/testmodus")
    melden(2, f"Update von {alt} auf {fassung()} installiert", fassung().startswith(NEU) and alt != fassung())
    app_start()
    muss(auf("sperre"), "Sperrbildschirm erscheint nach dem Update nicht")
    foto("2-neu-sperre")
    offen = finger(lambda: schirm() == "liste")
    foto("2-neu")
    melden(2, "Finger öffnet den Tresor nach dem Update ohne neue Einrichtung", offen)
    melden(2, "alter Platz dem Tresor zugeordnet", bio(), "ct:… fehlt in bio.xml")


def zwei_tresore():
    """Dateien öffnen und Punkt 3: zweiter Tresor über „Öffnen mit“, sein Fingerabdruck abgebrochen, er selbst gelöscht."""
    grundzustand()
    sh(f"rm -f {DATEN}/files/{ZWEITER}")
    p = AUS / ZWEITER
    testtresor.schreiben(p, "Zweiter", [testtresor.ANMELDUNG | {"Title": "Nur im zweiten", "URL": ""}])
    adb("push", p, f"/sdcard/Download/{ZWEITER}")
    p.unlink()
    app_start()
    muss(auf("sperre"), "Sperrbildschirm erscheint nicht")
    sh("am start -a android.intent.action.VIEW -t vnd.android.document/directory -d content://com.android.externalstorage.documents/document/primary%3ADownload")
    if k := warte(lambda: finde(ZWEITER), 15):
        datei_tippen(k, lambda: gibt_es(ZWEITER) or not finde(ZWEITER))
        time.sleep(1)
        for name in ("Cardfold", "Nur diesmal", "Nur einmal", "Einmal"):  # Auswahl der App, falls mehrere passen
            if not gibt_es(ZWEITER) and (k := finde(name)): k.tippen()
    foto("3-oeffnen-mit")
    if not melden("D", "Tresordatei aus der Dateiverwaltung mit Cardfold geöffnet", warte(lambda: gibt_es(ZWEITER), 15), f"vorn ist {vorn()}"):
        tresor_ablegen(ZWEITER, [testtresor.ANMELDUNG])
        app_schreiben("aktuell", ZWEITER)
        app_start()
    time.sleep(2)
    foto("3-zweiter-sperre")
    oeffnen_mit_passwort()
    rueckfragen_weg()
    melden("D", "übergebener Tresor öffnet sich mit seinem Passwort", warte(lambda: benutzt(ZWEITER), 10), "es wurde ein anderer geöffnet")
    kopf(2)
    k = warte(lambda: finde(T("andKtBioUsePassword")), 10)
    k.tippen() if k else taste(ZURUECK)
    time.sleep(2)
    foto("3-abgebrochen")
    melden(3, "abgebrochene Einrichtung für B lässt den Platz von A stehen", bio() and not bio(ZWEITER))
    kopf(1)
    muss(auf("sperre", sek=15), "„Jetzt sperren“ sperrt nicht")
    tastatur_zu()
    b = bild()
    unter = max(k[3] for k in b.knoepfe(PRIMAER))
    # Unter „Entsperren“: Schlüsseldatei, „Tresore verwalten“, „Von einem Gerät übernehmen“.
    zeilen = [z for z in b.bloecke(PRIMAER) if z[1] > unter and z[0] > 30]
    muss(len(zeilen) > 1, "„Tresore verwalten“ nicht gefunden")
    tippen(B / 2, (zeilen[1][1] + zeilen[1][3]) / 2)
    muss(auf("sonst", sek=10), "„Tresore verwalten“ öffnet sich nicht")
    if not any(k[2] - k[0] > 0.8 * B for k in bild().knoepfe(SEKUNDAER_HELL)):  # mit Navigationsleiste passt nicht alles auf eine Seite
        wischen()
        time.sleep(1.5)
    b = foto("3-tresore")
    # Der letzte Textknopf vor dem breiten „Tresordatei öffnen“ ist „Entfernen“ des letzten Tresors, also von B.
    breit = muss([k for k in b.knoepfe(SEKUNDAER_HELL) if k[2] - k[0] > 0.8 * B], "Liste der Tresore nicht erkannt")[0][1]
    z = muss([z for z in b.bloecke(PRIMAER) if z[3] < breit - 8], "„Entfernen“ nicht gefunden")[-1]
    tippen((z[0] + z[2]) / 2, (z[1] + z[3]) / 2)
    b = foto("3-entfernen")
    # Enge Farbtoleranz: Der Rahmen der gewählten Karte hat fast dieselbe Farbe.
    knoepfe = b.knoepfe(SEKUNDAER_HELL, tol=3)
    breit = [k for k in knoepfe if k[2] - k[0] > 0.8 * B][0][1]
    k = muss([k for k in knoepfe if k[3] < breit and k[0] > 0.5 * B], "Rückfrage zum Löschen fehlt")[-1]
    tippen((k[0] + k[2]) / 2, (k[1] + k[3]) / 2)
    weg = warte(lambda: not gibt_es(ZWEITER), 10)
    foto("3-geloescht")
    melden(3, "B gelöscht, A noch da", weg and gibt_es(TRESOR))
    rueckfragen_weg()
    taste(ZURUECK)
    vorher = benutzt()
    muss(auf("sperre", sek=10), "Sperrbildschirm erscheint nach dem Löschen nicht")
    offen = finger(lambda: schirm() == "liste")
    foto("3-a-offen")
    melden(3, "A öffnet sich weiter mit dem Finger", offen and benutzt() > vorher)
    anmelden_ausfuellen(3)


def vorschlag_antippen(feld):
    """Der Vorschlag „Cardfold entsperren“ hängt unter dem Feld; sichtbar für uiautomator ist er nicht überall."""
    feld.tippen()
    time.sleep(4)
    k = finde(T("biometricReason"), fenster=True)
    k.tippen() if k else tippen((feld.x0 + feld.x1) / 2, feld.y1 + 24)


def anmelden_ausfuellen(punkt):
    ausfuellen(True)
    vorschlag_antippen(form_start()[0])
    soll = testtresor.ANMELDUNG
    finger(lambda: form_stand("wert E-Mail"))
    foto(f"{punkt}-ausgefuellt")
    eingesetzt(punkt, "Ausfüllen mit dem Finger: Benutzername", "E-Mail", soll["UserName"])
    eingesetzt(punkt, "Ausfüllen mit dem Finger: Passwort", "Passwort", soll["Password"])
    ausfuellen(False)


def tastatur_finger():
    """Punkt 4 und die Tasten aus Punkt 7 im Hochformat."""
    grundzustand()
    tastatur_an()
    t, feld = form_mit_tastatur()
    foto("4-leer")
    melden(4, "vor der Auswahl keine Felder", not t.mit_feldern())
    t.waehlen()
    muss(finger(auswahl), "nach dem Finger erscheint die Auswahl nicht")
    melden(4, "Auswahl ist auf Bildschirmfotos schwarz", auswahl_verdeckt(), "Liste ist zu sehen")
    muss(finde("Testform", teil=True), "Eintrag „Testform“ fehlt in der Auswahl").tippen()
    if not melden(4, "Tastatur kommt nach der Auswahl von selbst wieder", warte(t.mit_feldern, 12)):
        foto("4-nicht-wieder")
        feld.tippen()
        muss(warte(t.mit_feldern, 10), "Tastatur zeigt auch nach dem Antippen keine Felder")
    foto("4-felder")
    soll = testtresor.ANMELDUNG
    t.feld(0)
    eingesetzt(4, "Benutzername eingesetzt", "E-Mail", soll["UserName"])
    t.weiter()
    melden(7, "„Nächstes Feld“ geht zum Passwort", form_stand("fokus") == "Passwort", form_stand("fokus"))
    t.feld(1)
    eingesetzt(4, "Passwort eingesetzt", "Passwort", soll["Password"])
    t.weiter()
    melden(7, "„Nächstes Feld“ geht zur Kartennummer", form_stand("fokus") == "Kartennummer", form_stand("fokus"))
    jetzt = time.time()
    t.feld(2)
    code = form_stand("wert Kartennummer")
    melden(4, "Zwei-Faktor-Code eingesetzt", code in {testtresor.einmalcode(jetzt + d) for d in (-30, 0, 30)}, f"Feld enthält „{code}“")
    foto("4-eingesetzt")
    t.zurueck()
    eingesetzt(7, "Löschtaste nimmt ein Zeichen weg", "Kartennummer", code[:-1])
    t.eingabe()
    melden(7, "Eingabetaste führt zum nächsten Feld", form_stand("fokus") == "Karteninhaber", form_stand("fokus"))


def auswahl_verdeckt():
    """FLAG_SECURE: Das Foto darf die weiße Liste nicht zeigen; an der Stelle des Eintrags ist es schwarz."""
    k = finde("Testform", teil=True)
    b = foto("4-auswahl")
    return bool(k) and all(b.ist(x, (k.y0 + k.y1) / 2, (0, 0, 0), 4) for x in (k.x0 + 8, (k.x0 + k.x1) / 2, k.x1 - 8))


def tastatur_passwort():
    """Punkt 5: getipptes Hauptpasswort, dafür wechselt die Tastatur."""
    grundzustand()
    tastatur_an()
    t, feld = form_mit_tastatur()
    t.waehlen()
    k = warte(lambda: finde(T("andKtBioUsePassword")), 10)
    k.tippen() if k else taste(ZURUECK)
    muss(warte(lambda: finde(T("unlockButton")), 10), "Passwortdialog erscheint nicht")
    time.sleep(2)
    ime = lambda: sh("settings get secure default_input_method").strip()
    melden(5, "im Passwortfeld erscheint die gewöhnliche Tastatur", warte(lambda: not ime().startswith(APP + "/"), 8), ime())
    melden(5, "Tastatur ist ohne Antippen des Feldes offen", warte(tastatur_offen, 8))
    foto("5-passwort")
    schreiben(testtresor.PASSWORT)
    muss(finde(T("unlockButton")), "„Entsperren“ fehlt").tippen()
    muss(warte(auswahl, 60), "Auswahl erscheint nach dem Passwort nicht")
    finde("Testform", teil=True).tippen()
    k = warte(lambda: finde("Cardfold", teil=True), 8)
    foto("5-tastaturauswahl")
    if melden(5, "Android bietet die Tastaturauswahl an", k, f"vorn ist {vorn()}"): k.tippen()
    else: tastatur_an()
    time.sleep(2)
    melden(5, "Cardfold-Tastatur wieder gewählt", ime().startswith(APP + "/"), ime())
    if not warte(t.mit_feldern, 5): feld.tippen()
    melden(5, "Felder stehen bereit", warte(t.mit_feldern, 10))
    foto("5-felder")
    t.feld(0)
    eingesetzt(5, "Benutzername eingesetzt", "E-Mail", testtresor.ANMELDUNG["UserName"])


def tastatur_gesperrt():
    """Punkt 6: Bildschirm aus und an."""
    grundzustand()
    tastatur_an()
    t, feld = form_mit_tastatur()
    muss(waehlen_mit_finger(t), "Felder erscheinen nicht")
    taste(SCHLAFEN)
    time.sleep(3)
    taste(WECKEN)
    time.sleep(3)
    b = foto("6-sperrbildschirm")
    melden(6, "Gerät ist gesperrt, dort keine Cardfold-Tastatur", gesperrt() and not t.da(b))
    geraet_entsperren()
    time.sleep(2)
    if not t.da(): feld.tippen()
    muss(warte(t.da, 10), "Tastatur erscheint nach dem Entsperren nicht")
    foto("6-danach")
    melden(6, "nach dem Entsperren keine Felder mehr", not t.mit_feldern())
    t.feld(0)
    melden(6, "Antippen setzt nichts mehr ein", not form_stand("wert E-Mail"), form_stand("wert E-Mail"))


def tastatur_quer():
    """Punkt 7: Gestenleiste und Querformat."""
    grundzustand()
    tastatur_an()
    sh("cmd overlay enable com.android.internal.systemui.navbar.gestural")
    time.sleep(4)
    ausmasse()
    try:
        t, _ = form_mit_tastatur()
        b = foto("7-hoch-gesten")
        melden(7, "Hochformat: Tasten enden über der Gestenleiste", UNTEN > 0 and not b.ist(B / 2, H - t.leiste + 1, (255, 255, 255), 4), f"Leiste {UNTEN:.0f} dp, Tastatur {t.leiste:.0f} dp darüber")
        for versuch in range(3):
            # Der Emulator schaltet die automatische Drehung gelegentlich selbst wieder ein; dann steht das Gerät wieder hoch.
            sh("settings put system accelerometer_rotation 0; settings put system user_rotation 1")
            time.sleep(4)
            ausmasse()
            try:
                muss(B > H, "Gerät dreht sich nicht ins Querformat")
                t, _ = form_mit_tastatur()
                break
            except Abbruch:
                b = bild()
                if versuch == 2 or b.b > b.h: raise
        f = muss(next((k for k in knoten() if k.art == "EditText" and k.fokus), None), "kein Eingabefeld zu sehen")
        melden(7, "Querformat: Eingabefeld bleibt sichtbar", f.y1 <= t.oben + 4, f"Feld bis {f.y1:.0f} dp, Tastatur ab {t.oben:.0f} dp")
        melden(7, "Querformat: Felder nach der Auswahl", waehlen_mit_finger(t))
        foto("7-quer")
        t.feld(0)
        eingesetzt(7, "Querformat: Benutzername eingesetzt", "E-Mail", testtresor.ANMELDUNG["UserName"])
        t.weiter()
        foto("7-quer-weiter")
        melden(7, "Querformat: „Nächstes Feld“ geht weiter", form_stand("fokus") == "Passwort", form_stand("fokus"))
    except Exception:
        foto("7-abbruch")  # bevor das Gerät zurückgedreht wird
        raise
    finally:
        sh("settings put system user_rotation 0; cmd overlay disable com.android.internal.systemui.navbar.gestural")
        time.sleep(4)
        ausmasse()


def ausfuelldialog():
    """Punkt 10: offene Eintragsliste, Startbildschirm, zurück."""
    grundzustand()
    sh("ime reset")
    ausfuellen(True)
    k = muss(next((f for f in form_start() if f.text == "Kartennummer"), None), "Kartenfeld fehlt")
    vorschlag_antippen(k)
    muss(finger(auswahl), "Auswahl der Karten erscheint nicht")
    melden(10, "Karten erst nach Auswahl", finde("Testkarte", teil=True) is not None)
    foto("10-liste")
    taste(START)
    time.sleep(3)
    form_zeigen()
    time.sleep(3)
    foto("10-zurueck")
    melden(10, "Eintragsliste ist nach der Rückkehr geschlossen", not auswahl() and "AutofillAuthActivity" not in sh("dumpsys activity activities"), vorn())
    ausfuellen(False)


def karte_in_gruppen():
    """Punkt 10: Kartennummer auf vier Felder verteilt, Ablauf als „MM“ und „JJ“."""
    grundzustand()
    sh("ime reset")
    ausfuellen(True)
    sh(f"am force-stop {FORM}")
    sh(f"am start -W -n {FORM}/.FormActivity --ez protokoll true --es form gruppen")
    vorschlag_antippen(muss(warte(lambda: finde("Kartennummer", art="EditText"), 20), "Formular mit Gruppen erscheint nicht"))
    muss(finger(auswahl), "Auswahl der Karten erscheint nicht")
    muss(finde("Testkarte", teil=True), "Testkarte fehlt in der Auswahl").tippen()
    for feld, soll in [("Kartennummer", "4111"), ("Teil 2", "1111"), ("Teil 3", "1111"), ("Teil 4", "1111"), ("MM", "08"), ("JJ", "35"), ("CVV", "123")]:
        eingesetzt(10, f"Karte in Gruppen: {feld}", feld, soll)
    foto("10-gruppen")
    ausfuellen(False)


def rauschbild(name):
    """PNG, das sich nicht verdichten lässt, damit es an der Größe des Tresors zu erkennen ist."""
    import zlib
    n = 128
    teil = lambda art, b: struct.pack(">I", len(b)) + art + b + struct.pack(">I", zlib.crc32(art + b))
    p = AUS / name
    p.write_bytes(b"\x89PNG\r\n\x1a\n" + teil(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0))
                  + teil(b"IDAT", zlib.compress(b"".join(b"\0" + os.urandom(3 * n) for _ in range(n)))) + teil(b"IEND", b""))
    adb("push", p, f"/sdcard/Download/{name}")
    sh(f"am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Download/{name}")
    p.unlink()


def beruehren(x, y):
    """Tipp über den Bildschirm des Emulators selbst. `input tap` meldet bis Android 11 keinen Finger als Werkzeug,
    und die Dateiverwaltung übergeht solche Tipps."""
    geraete = re.split(r"(?m)^add device \d+: ", sh("getevent -lp"))
    touch = [g for g in geraete if "ABS_MT_POSITION_X" in g]
    g = muss(next((g for g in touch if "multi_touch_1\"" in g), touch[0] if touch else None), "kein Touchscreen gefunden")
    grenze = lambda achse: int(re.search(rf"{achse}\s.*?max (\d+)", g).group(1))
    weg = g.split()[0]
    sende = lambda *paare: "; ".join(f"sendevent {weg} {a} {b} {c}" for a, b, c in paare)
    druck = [(3, 58, 1024)] if "ABS_MT_PRESSURE" in g else []
    an = sende((3, 47, 0), (3, 57, 7), (3, 53, int(x / B * grenze("ABS_MT_POSITION_X"))), (3, 54, int(y / H * grenze("ABS_MT_POSITION_Y"))), *druck, (1, 330, 1), (0, 0, 0))
    aus = sh(f"{an}; sleep 0.08; {sende((3, 57, -1), (1, 330, 0), (0, 0, 0))}")
    if aus.strip(): print(f"Touchscreen: {aus.strip()[:300]}", flush=True)


def datei_tippen(k, fertig):
    """Datei in der Dateiverwaltung öffnen: auf den Namen, sonst auf das Vorschaubild darüber."""
    druecken = beruehren if API <= 30 else tippen
    for y in ((k.y0 + k.y1) / 2, k.y0 - 70):
        druecken((k.x0 + k.x1) / 2, y)
        if warte(fertig, 5): return


def datei_waehlen(name):
    """In der Dateiauswahl von Android."""
    for _ in range(3):
        if k := warte(lambda: finde(name), 6):
            datei_tippen(k, lambda: not finde(name))
            return
        tippen(28, OBEN + 28)  # Seitenleiste mit den Speicherorten
        if k := warte(lambda: finde("Downloads", "Download"), 5): k.tippen()
    raise Abbruch(f"{name} steht nicht in der Dateiauswahl")


def anhaengen():
    """Im Editor ganz nach unten und „Datei anhängen“ antippen."""
    tastatur_zu()
    for _ in range(8): wischen()
    time.sleep(1.5)
    # Der letzte Knopf mit Rand am linken Rand; darunter folgen nur die Schlagwörter.
    z = muss([z for z in bild().bloecke(PRIMAER) if 28 <= z[0] <= 44 and z[1] > oben() + 56], "„Datei anhängen“ nicht gefunden")[-1]
    tippen((z[0] + z[2]) / 2, (z[1] + z[3]) / 2)
    muss(warte(lambda: APP not in vorn(), 10), "Dateiauswahl öffnet sich nicht")


def sperre_nach_auswahl():
    """Punkt 8. Die App misst mit elapsedRealtime, das keine Uhr verstellt: Hier hilft nur wirkliches Warten (14 min)."""
    grundzustand()
    app_einstellen(lockScreenOff=False, lockSecs=120)
    sh("ime reset")
    for n in ("bild1.png", "bild2.png"): rauschbild(n)
    groesse = lambda: int(sh(f"stat -c %s {DATEN}/files/{TRESOR}").strip() or 0)
    vorher = groesse()
    app_start()
    oeffnen_mit_passwort()
    rueckfragen_weg()
    editor_oeffnen("Testform")
    anhaengen()
    time.sleep(180)
    datei_waehlen("bild1.png")
    time.sleep(3)
    foto("8-nach-3-min")
    if not melden(8, "nach 3 min Auswahl bleibt der Editor offen", schirm() == "editor", schirm()): return
    anhaengen()
    time.sleep(660)
    datei_waehlen("bild2.png")
    time.sleep(4)
    foto("8-nach-11-min")
    melden(8, "nach 11 min Auswahl ist gesperrt", schirm() == "sperre", schirm())
    melden(8, "Entwurf verschlüsselt abgelegt", sh(f"ls {DATEN}/files/entwuerfe/{TRESOR}").strip().endswith(".entwurf"))
    s = oeffnen_mit_passwort()
    time.sleep(1)
    b = foto("8-entwurf")
    if not melden(8, "Entwurf wird angeboten", s == "rückfrage" or schirm(b) == "rückfrage", s): return
    k = muss(b.knoepfe(PRIMAER), "„Weiter bearbeiten“ nicht gefunden")[-1]
    tippen((k[0] + k[2]) / 2, (k[1] + k[3]) / 2)
    muss(auf("editor", sek=15), "Entwurf öffnet den Editor nicht")
    for _ in range(8): wischen()
    time.sleep(1.5)
    b = foto("8-entwurf-editor")
    k = next(k for k in b.knoepfe(PRIMAER) if k[3] <= OBEN + 64)
    tippen((k[0] + k[2]) / 2, (k[1] + k[3]) / 2)
    warte(lambda: schirm() != "editor", 20)
    time.sleep(2)
    # Zwei Bilder zu je gut 49 kB
    melden(8, "beide Bilder sind im Tresor", groesse() - vorher > 95_000, f"Tresor wuchs um {groesse() - vorher} Byte")
    melden(8, "Entwurf danach gelöscht", not sh(f"ls {DATEN}/files/entwuerfe/{TRESOR} 2>/dev/null").strip())


# ---- Ablauf -------------------------------------------------------------------------------------

ALLE = [testtresor.ANMELDUNG, testtresor.KARTE, *testtresor.SCHRIFTEN]
ABSCHNITTE = [schriften, geraetesperre, update, zwei_tresore, tastatur_finger, tastatur_passwort, tastatur_gesperrt, tastatur_quer, ausfuelldialog, karte_in_gruppen, sperre_nach_auswahl]


def protokoll():
    """Nur Zeilen unserer App (ihre Prozessnummern nennt das Ereignisprotokoll), dazu die des Systems zum Fingerabdruck."""
    pids = set(re.findall(rf"am_proc_start\s*: \[\d+,(\d+),\d+,{re.escape(APP)},", (AUS / "logcat.tmp").read_text(encoding="utf-8", errors="replace")))
    zeilen, absturz, finger_zeilen = [], [], []
    for z in (AUS / "logcat.tmp").read_text(encoding="utf-8", errors="replace").splitlines():
        t = z.split(None, 6)
        if len(t) < 6 or "am_proc_start" in z: continue
        if re.match(r"(?i:.*(biometric|fingerprint)|auth|udfps)|wm_(on_resume|on_paused|on_top_resumed|set_resumed|create|task_moved)", t[5]): finger_zeilen.append(z)
        if t[2] in pids or (t[5].startswith("DEBUG") and APP in z): zeilen.append(z)
        if (t[2] in pids and ("FATAL EXCEPTION" in z or "Absturz:" in z)) or f">>> {APP} <<<" in z: absturz.append(z)
    (AUS / "logcat-app.txt").write_text("\n".join(zeilen), encoding="utf-8")
    (AUS / "logcat-finger.txt").write_text("\n".join(finger_zeilen), encoding="utf-8")
    (AUS / "logcat.tmp").unlink()
    melden("–", "kein Absturz der App", bool(pids) and not absturz, (absturz or ["Prozesse der App nicht im Protokoll"])[0][:300])


def main():
    global API, DP, NEU
    AUS.mkdir(parents=True, exist_ok=True)
    adb("root")
    time.sleep(3)
    adb("wait-for-device")
    API = int(sh("getprop ro.build.version.sdk"))
    DP = int(re.findall(r"\d+", sh("wm density"))[-1]) / 160
    NEU = (APKS / "version.txt").read_text().strip()
    sh("logcat -G 16M; logcat -c")
    log = subprocess.Popen(["adb", "logcat", "-v", "threadtime", "-b", "main,system,crash,events"], stdout=open(AUS / "logcat.tmp", "wb"), stderr=subprocess.DEVNULL)
    sh("cmd uimode night no; svc power stayon true; settings put secure lock_screen_lock_after_timeout 0; settings put system screen_off_timeout 1800000; settings put system accelerometer_rotation 0; "
       "settings put global window_animation_scale 0; settings put global transition_animation_scale 0; settings put global animator_duration_scale 0; "
       "settings put secure show_ime_with_hard_keyboard 1; locksettings set-disabled true; input keyevent 82")
    ausmasse()
    print(f"API {API}, {B:.0f} x {H:.0f} dp, oben {OBEN:.0f}, unten {UNTEN:.0f}, {sh('getprop ro.product.cpu.abilist').strip()}", flush=True)
    installieren("testform.apk")
    for f in ABSCHNITTE:
        if sys.argv[3:] and f.__name__ not in sys.argv[3:]: continue
        print(f"::group::{f.__name__}", flush=True)
        try: f()
        except Exception as e:
            if not isinstance(e, Abbruch): traceback.print_exc()
            melden("!", f"Abschnitt „{f.__name__}“ abgebrochen", False, f"{type(e).__name__}: {e}")
            try: foto(f"abbruch-{f.__name__}"); lage(f"abbruch-{f.__name__}")
            except Exception: pass
        print("::endgroup::", flush=True)
    log.terminate()
    log.wait()
    protokoll()
    print(f"{fehler} Fehler")
    sys.exit(1 if fehler else 0)


if __name__ == "__main__": main()
