# Probiert das Seitenskript in einem unsichtbaren Edge mit leerem Profil aus: bash probe.sh <leerer Ordner>
# Die https-Abfrage entfällt nur in der Kopie, weil die Probeseite eine Datei ist.
cd "$(dirname "$0")" && cp probe.html seite/felder.js "$1/" && sed 's/ || location.protocol !== "https:"//g' seite/ausfuellen.js > "$1/ausfuellen.js"
O=$(cygpath -m "$1"); timeout 50 "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless --disable-gpu --no-first-run --disable-extensions --user-data-dir="$O/profil" --virtual-time-budget=3000 --dump-dom "file:///$O/probe.html" 2>/dev/null | grep -o '<pre id="ergebnis">[^<]*'
