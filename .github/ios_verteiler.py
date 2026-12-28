"""Fragt für den iOS-Bau alle Mac-Arten von GitHub zugleich an, je Art ein eigener Lauf von ios-mac.yml.

GitHub hat seit November 2026 oft keinen Mac frei und wertet eine Anfrage nach 15 min als Fehler (mit Mail),
auch bei continue-on-error. Zurückgezogene Anfragen gelten nicht als Fehler. Darum: sobald ein Mac baut, werden
die übrigen Anfragen zurückgezogen; baut nach 12 min keiner, werden alle zurückgezogen und neu gestellt.
War stundenlang keiner frei, startet dieser Lauf seinen Nachfolger und endet ohne Fehler.
Er schlägt nur fehl, wenn ein Mac wirklich gebaut hat und scheiterte oder zwei Tage lang keiner frei war.
"""
import json, os, subprocess, sys, time
from datetime import datetime, timezone

MACS = [("macos-26", "arm64"), ("macos-15", "arm64"), ("macos-26-intel", "x86_64"), ("macos-15-intel", "x86_64")]
WARTEN = 12 * 60        # so lange auf einen Mac warten (GitHub bricht nach 15 min ab)
PAUSE = 3 * 60          # zwischen zwei Runden
LETZTE_RUNDE = 260 * 60  # danach keine neue Runde mehr, damit ein Bau noch in die 6 h dieses Laufs passt
AUFGEBEN = 48        # Stunden nach dem Commit: dann als Fehler melden
TAKT = 45


def gh(pfad, *mehr):
    """Ein Aufruf der GitHub-Schnittstelle; kurze Störungen überbrücken."""
    for versuch in range(4):
        r = subprocess.run(["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{pfad}", *mehr], capture_output=True, text=True)
        if r.returncode == 0:
            return json.loads(r.stdout) if r.stdout.strip() else {}
        time.sleep(10 * (versuch + 1))
    raise RuntimeError(f"{pfad}: {r.stderr.strip()}")


def laeufe(kennung):
    alle = gh("actions/workflows/ios-mac.yml/runs?event=workflow_dispatch&per_page=60")["workflow_runs"]
    return [l for l in alle if kennung in l["display_title"]]


def zurueckziehen(lauf):
    try:
        gh(f"actions/runs/{lauf['id']}/cancel", "-X", "POST")
    except RuntimeError as e:  # inzwischen fertig oder schon zurückgezogen
        print(e)


def hat_gebaut(lauf):
    """Schritte gibt es nur, wenn ein Mac den Auftrag angenommen hat."""
    return any(j["steps"] for j in gh(f"actions/runs/{lauf['id']}/jobs")["jobs"])


def runde(kennung, sha, zweig, warten=WARTEN):
    """True = gebaut, False = Baufehler, None = kein Mac frei."""
    for art, sim in MACS:
        gh("actions/workflows/ios-mac.yml/dispatches", "-X", "POST", "-f", f"ref={zweig}", "-f", f"inputs[os]={art}",
           "-f", f"inputs[sim]={sim}", "-f", f"inputs[sha]={sha}", "-f", f"inputs[kennung]={kennung}")
    beginn, angenommen, zurueck = time.monotonic(), set(), set()
    while True:
        time.sleep(TAKT)
        alle = laeufe(kennung)
        for l in alle:
            if l["id"] in angenommen or l["id"] in zurueck:
                continue
            if l["status"] == "in_progress" or (l["status"] == "completed" and hat_gebaut(l)):
                angenommen.add(l["id"]); print("Mac baut:", l["display_title"], l["html_url"], flush=True)
        if any(l["conclusion"] == "success" for l in alle):
            return True
        abgelaufen = time.monotonic() - beginn > warten
        if angenommen or abgelaufen:
            for l in alle:
                if l["status"] != "completed" and l["id"] not in angenommen | zurueck:
                    zurueckziehen(l); zurueck.add(l["id"])
        if angenommen:
            if all(l["status"] == "completed" for l in alle if l["id"] in angenommen):
                return False
        elif abgelaufen and all(l["status"] == "completed" for l in alle):
            # Im letzten Augenblick kann doch noch ein Mac übernommen haben; zurückgezogen ist zurückgezogen.
            return None


def main():
    zweig, lauf = os.environ["GITHUB_REF_NAME"], os.environ["GITHUB_RUN_ID"]
    if sys.argv[1:] == ["aufraeumen"]:
        for l in laeufe(f"[{lauf}-"):
            if l["status"] != "completed":
                zurueckziehen(l)
        return 0
    start, n = time.monotonic(), 0
    while time.monotonic() - start < LETZTE_RUNDE:
        n += 1
        sha = gh(f"commits/{zweig}")["sha"]  # immer den neuesten Stand des Zweigs bauen
        if any(l["conclusion"] == "success" for l in laeufe(sha)):
            print("Dieser Stand ist schon gebaut:", sha); return 0
        print(f"Runde {n}: {sha[:7]}", flush=True)
        ergebnis = runde(f"[{lauf}-{n}]", sha, zweig)
        if ergebnis is not None:
            print("Gebaut." if ergebnis else "::error::Der Bau ist fehlgeschlagen, siehe Lauf oben."); return 0 if ergebnis else 1
        print("Kein Mac frei.", flush=True); time.sleep(PAUSE)
    stand = gh(f"commits/{zweig}")["commit"]["committer"]["date"].replace("Z", "+00:00")
    if (datetime.now(timezone.utc) - datetime.fromisoformat(stand)).total_seconds() > AUFGEBEN * 3600:
        print(f"::error::Seit {AUFGEBEN} Stunden war kein Mac frei."); return 1
    gh("actions/workflows/ios.yml/dispatches", "-X", "POST", "-f", f"ref={zweig}")
    print("::notice::Kein Mac frei, der nächste Lauf fragt weiter an."); return 0


if __name__ == "__main__":
    sys.exit(main())
