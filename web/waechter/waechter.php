<?php
// Zweiter Wächter für netcup (geplante Aufgabe, täglich). bauen.py setzt die erwarteten Prüfsummen ein:
// Nach jeder neuen Fassung muss diese Datei neu hochgeladen werden, sonst schlägt sie zu Recht Alarm.
//
// Aufruf:  php waechter.php <Adresse der Seite> <Repository besitzer/name> <Mailadresse> [test]
// Die Datei gehört NICHT in den Web-Ordner (httpdocs). Sie braucht keinen Zugangsschlüssel.
// Sie meldet nur, sie verhindert nichts. Liegt sie im selben Paket wie WordPress, kann ein gehacktes
// WordPress sie verändern – deshalb gibt es daneben den Wächter auf GitHub.
if (PHP_SAPI !== 'cli') { http_response_code(404); exit; }

$SUMMEN = /*SUMMEN*/[];
$ORTE = /*ORTE*/[];   // beide Kopien des Readers

if ($argc < 4) { fwrite(STDERR, "Aufruf: php waechter.php <Adresse> <besitzer/name> <Mail> [test]\n"); exit(2); }
$orte = array_values(array_unique(array_merge([rtrim($argv[1], '/') . '/'], $ORTE)));
$basis = implode(' und ', $orte);
$repo = $argv[2];
$mail = $argv[3];
$test = ($argv[4] ?? '') === 'test';

function lade(string $url): ?string {
    $kontext = stream_context_create(['http' => ['timeout' => 60, 'header' => "User-Agent: cardfold-waechter\r\nCache-Control: no-cache\r\n"]]);
    foreach ([30, 60, 0] as $pause) {   // ein kurzer Aussetzer ist kein Alarm
        $inhalt = @file_get_contents($url, false, $kontext);
        if ($inhalt !== false) { return $inhalt; }
        sleep($pause);
    }
    return null;
}

$fehler = [];

// 1. Beide Kopien gegen die hier gespeicherten Prüfsummen (nicht gegen das, was GitHub behauptet)
foreach ($orte as $ort) {
    foreach ($SUMMEN as $name => $summe) {
        $pfade = [rawurlencode($name)];
        if ($name === 'index.html') { $pfade[] = ''; }
        foreach ($pfade as $pfad) {
            $inhalt = lade($ort . $pfad);
            $was = $ort . $name . ($pfad === '' ? ' (Startadresse)' : '');
            if ($inhalt === null) { $fehler[] = "$was: nicht abrufbar."; }
            elseif (hash('sha256', $inhalt) !== $summe) { $fehler[] = "$was: Inhalt weicht ab."; }
        }
    }
}
if (!$SUMMEN || count($orte) < 2) { $fehler[] = 'Keine Prüfsummen eingetragen (bitte die Datei aus dist/netcup/ verwenden).'; }

// 2. Läuft der Wächter auf GitHub noch? Öffentliche Schnittstelle, ohne Anmeldung.
$api = "https://api.github.com/repos/$repo/actions/workflows";
$liste = json_decode(lade($api) ?? '', true);
if (!isset($liste['workflows'])) {
    $fehler[] = 'GitHub-Zeitpläne nicht abfragbar.';
} else {
    $gesehen = 0;
    foreach ($liste['workflows'] as $w) {
        if (!preg_match('~/(waechter|wach-halten)\.yml$~', $w['path'])) { continue; }
        $gesehen++;
        if ($w['state'] !== 'active') { $fehler[] = "GitHub-Zeitplan „{$w['name']}“ ist abgeschaltet ({$w['state']}). Im Reiter Actions wieder einschalten."; }
    }
    if ($gesehen < 2) { $fehler[] = 'Ein GitHub-Zeitplan fehlt im Repository.'; }
}
$laeufe = json_decode(lade("$api/waechter.yml/runs?status=completed&per_page=1") ?? '', true);
$letzter = $laeufe['workflow_runs'][0] ?? null;
if (!$letzter) { $fehler[] = 'Noch kein abgeschlossener Lauf des Wächters auf GitHub.'; }
elseif ($letzter['conclusion'] !== 'success') { $fehler[] = 'Der letzte Lauf des Wächters auf GitHub ist fehlgeschlagen: ' . $letzter['html_url']; }
elseif (time() - strtotime($letzter['created_at']) > 3 * 86400) { $fehler[] = 'Der Wächter auf GitHub ist seit mehr als drei Tagen nicht gelaufen.'; }

// 3. Melden
$betreff = null;
if ($fehler) {
    $betreff = 'ALARM: Cardfold Reader';
    $text = "Bei $basis stimmt etwas nicht:\n\n - " . implode("\n - ", $fehler)
          . "\n\nNach einer neuen Fassung: waechter.php neu hochladen. Sonst die Seite abschalten (GitHub > Settings > Pages) und prüfen.\n";
} elseif ($test || date('j') === '1') {
    $betreff = 'Cardfold-Wächter läuft';
    $text = "Alles in Ordnung bei $basis (je " . count($SUMMEN) . " Dateien). Diese Nachricht kommt am Monatsersten;\nbleibt sie aus, läuft die netcup-Aufgabe nicht mehr.\n";
}
if ($betreff !== null) {
    $kopf = "Content-Type: text/plain; charset=utf-8\r\n";
    if (!mail($mail, $betreff, $text, $kopf)) { fwrite(STDERR, "Mail konnte nicht verschickt werden.\n"); }
    echo $betreff, "\n", $text;
} else {
    echo "In Ordnung.\n";
}
exit($fehler ? 1 : 0);
