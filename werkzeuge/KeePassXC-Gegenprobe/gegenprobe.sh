#!/bin/bash
# Gegenprobe Cardfold ↔ KeePassXC (nur Testdaten, Passwort „Test-Passwort 123!“):
#   1. Testtresor als KeePass-XML bauen, mit keepassxc-cli importieren, Ausgangsstand exportieren
#   2. Kopie in der echten Cardfold-Oberfläche (im Speicher) öffnen, Anzeige prüfen, jeden Eintrag bearbeiten und speichern
#   3. mit keepassxc-cli wieder lesen und vergleichen: nichts darf verloren gehen
# Aufruf: gegenprobe.sh <leerer Arbeitsordner> <Test-exe von „cargo test --release --bin cardfold-rs --no-run“>
set -e
ORDNER="$1"; EXE="$2"
CLI="${KEEPASSXC_CLI:-/c/Apps/x64/KeePassXC/keepassxc-cli.exe}"
PW='Test-Passwort 123!'
HIER="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$ORDNER/bilder"
python -I "$HIER/testtresor_xml.py" "$ORDNER/gegenprobe.xml"
rm -f "$ORDNER/gegenprobe.kdbx"
printf '%s\n%s\n' "$PW" "$PW" | "$CLI" import -q -p "$ORDNER/gegenprobe.xml" "$ORDNER/gegenprobe.kdbx"
printf '%s\n' "$PW" | "$CLI" export -q "$ORDNER/gegenprobe.kdbx" > "$ORDNER/vorher.xml"
cp "$ORDNER/gegenprobe.kdbx" "$ORDNER/cardfold.kdbx"
CARDFOLD_KPXC="$(cygpath -w "$ORDNER/cardfold.kdbx")" CARDFOLD_PROBE="$(cygpath -w "$ORDNER/bilder")" "$EXE" kpxc_gegenprobe --include-ignored
printf '%s\n' "$PW" | "$CLI" export -q "$ORDNER/cardfold.kdbx" > "$ORDNER/nachher.xml"
python -I "$HIER/vergleich.py" "$ORDNER/vorher.xml" "$ORDNER/nachher.xml"
# Anhang byteweise
a=$(printf '%s\n' "$PW" | "$CLI" attachment-export -q --stdout "$ORDNER/gegenprobe.kdbx" Banken/Hauptkonto vertrag.txt | sha256sum)
b=$(printf '%s\n' "$PW" | "$CLI" attachment-export -q --stdout "$ORDNER/cardfold.kdbx" Banken/Hauptkonto vertrag.txt | sha256sum)
[ "$a" = "$b" ] && echo "Anhang vertrag.txt: unverändert" || { echo "FEHLER: Anhang vertrag.txt verändert"; exit 1; }
# So zeigt KeePassXC die Verweise nach dem Speichern in Cardfold
printf '%s\n' "$PW" | "$CLI" show -q -s "$ORDNER/cardfold.kdbx" Banken/Zweitzugang
