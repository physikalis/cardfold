"""Testtresor als KDBX 4 mit erfundenen Daten, nur mit der Python-Standardbibliothek und openssl.

AES-KDF statt Argon2: So schreiben ältere Programme, Cardfold stellt die Datei beim ersten Öffnen um.
"""
import base64
import hashlib
import hmac
import os
import struct
import subprocess
import time
import uuid
from xml.sax.saxutils import escape

PASSWORT = "nur-zum-testen-1"
FORM = "de.physikalis.cardfold.testform"
GEHEIM = "JBSWY3DPEHPK3PXP"
ANMELDUNG = {"Title": "Testform", "UserName": "erika@example.org", "Password": "geheim-Test-1", "URL": f"androidapp://{FORM}",
             "Notes": "", "otp": f"otpauth://totp/Testform?secret={GEHEIM}&period=30&digits=6"}
KARTE = {"Title": "Testkarte", "UserName": "", "Password": "", "URL": "", "Notes": "", "Cardfold Type": "credit_card", "Issuer": "Musterbank",
         "Card Number": "4111 1111 1111 1111", "Cardholder": "ERIKA MUSTER", "Expiry": "08/35", "CVV": "123", "Network": "visa"}
SCHRIFTEN = [{"Title": t, "UserName": u, "Password": "geheim", "URL": "https://example.net", "Notes": n}
             for t, u, n in [("日本語の項目", "花子", "漢字とかな"), ("한국어 항목", "영희", "한글")]]
GESCHUETZT = {"Password", "otp", "Card Number", "CVV"}


def openssl(verfahren, schluessel, iv, daten):
    return subprocess.run(["openssl", "enc", verfahren, "-nopad", "-K", schluessel.hex(), "-iv", iv.hex()], input=daten, capture_output=True, check=True).stdout


def chacha20(schluessel, nonce, daten):
    return openssl("-chacha20", schluessel, bytes(4) + nonce, daten)


def einmalcode(t=None):
    b = hmac.digest(base64.b32decode(GEHEIM), struct.pack(">Q", int(t or time.time()) // 30), "sha1")
    return f"{(struct.unpack('>I', b[b[-1] & 15:][:4])[0] & 0x7FFFFFFF) % 10**6:06}"


def _xml(name, eintraege, strom):
    zeit = base64.b64encode(struct.pack("<q", int(time.time()) + 62135596800)).decode()
    kennung = lambda: base64.b64encode(uuid.uuid4().bytes).decode()
    zeiten = f"<Times><LastModificationTime>{zeit}</LastModificationTime><CreationTime>{zeit}</CreationTime><LastAccessTime>{zeit}</LastAccessTime>" \
             f"<ExpiryTime>{zeit}</ExpiryTime><Expires>False</Expires><UsageCount>0</UsageCount><LocationChanged>{zeit}</LocationChanged></Times>"
    # Alle geschützten Werte teilen sich einen Schlüsselstrom in der Reihenfolge der Datei.
    klar = [v.encode() for e in eintraege for k, v in e.items() if k in GESCHUETZT]
    geheim = strom(b"".join(klar))
    teile = []
    for k in klar:
        teile.append(base64.b64encode(geheim[:len(k)]).decode())
        geheim = geheim[len(k):]
    teile.reverse()
    aus = ""
    for e in eintraege:
        werte = "".join(f"<String><Key>{k}</Key>" + (f'<Value Protected="True">{teile.pop()}</Value>' if k in GESCHUETZT else f"<Value>{escape(v)}</Value>") + "</String>" for k, v in e.items())
        aus += f"<Entry><UUID>{kennung()}</UUID><IconID>0</IconID>{zeiten}{werte}</Entry>"
    return f'<?xml version="1.0" encoding="utf-8"?><KeePassFile><Meta><Generator>Cardfold-Probe</Generator><DatabaseName>{name}</DatabaseName>' \
           f"<RecycleBinEnabled>True</RecycleBinEnabled></Meta><Root><Group><UUID>{kennung()}</UUID><Name>{name}</Name><IconID>48</IconID>{zeiten}{aus}</Group></Root></KeePassFile>"


def schreiben(pfad, name, eintraege, runden=6000):
    saat, kdf, iv, innen = os.urandom(32), os.urandom(32), os.urandom(12), os.urandom(64)
    feld = lambda art, b: struct.pack("<BI", art, len(b)) + b
    eintrag = lambda art, n, b: struct.pack("<BI", art, len(n)) + n + struct.pack("<I", len(b)) + b
    kdf_angaben = struct.pack("<H", 0x0100) + eintrag(0x42, b"$UUID", bytes.fromhex("c9d9f39a628a4460bf740d08c18a4fea")) \
        + eintrag(0x05, b"R", struct.pack("<Q", runden)) + eintrag(0x42, b"S", kdf) + b"\0"
    kopf = struct.pack("<III", 0x9AA2D903, 0xB54BFB67, 0x00040000) + feld(2, bytes.fromhex("d6038a2b8b6f4cb5a524339a31dbb59a")) \
        + feld(3, struct.pack("<I", 0)) + feld(4, saat) + feld(7, iv) + feld(11, kdf_angaben) + feld(0, b"\r\n\r\n")

    k = hashlib.sha256(hashlib.sha256(PASSWORT.encode()).digest()).digest()
    # CBC über Nullen verschlüsselt jedes Mal den vorigen Block: genau die Runden der AES-KDF in einem Aufruf.
    k = hashlib.sha256(b"".join(openssl("-aes-256-cbc", kdf, h, bytes(16 * runden))[-16:] for h in (k[:16], k[16:]))).digest()
    haupt = hashlib.sha256(saat + k).digest()
    basis = hashlib.sha512(saat + k + b"\x01").digest()
    siegel = lambda i, b: hmac.digest(hashlib.sha512(struct.pack("<Q", i) + basis).digest(), b, "sha256")

    s = hashlib.sha512(innen).digest()
    inhalt = feld(1, struct.pack("<I", 3)) + feld(2, innen) + feld(0, b"") + _xml(name, eintraege, lambda b: chacha20(s[:32], s[32:44], b)).encode()
    daten = chacha20(haupt, iv, inhalt)
    block = lambda i, b: siegel(i, struct.pack("<QI", i, len(b)) + b) + struct.pack("<I", len(b)) + b
    with open(pfad, "wb") as f:
        f.write(kopf + hashlib.sha256(kopf).digest() + siegel(2**64 - 1, kopf) + block(0, daten) + block(1, b""))
