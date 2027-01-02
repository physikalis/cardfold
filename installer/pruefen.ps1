# Benutzt das öffentliche Setup in einem echten Windows, wie es auf einem fremden Rechner geschieht: einrichten, Tresor
# öffnen, Fenster schließen (der Browser behält seinen Zugang), zweiter Start, drüber einrichten, entfernen.
# Nur für leere Wegwerf-Rechner (GitHub): Es schreibt ins Benutzerprofil. Nur erfundene Testwerte.
param([Parameter(Mandatory)][string]$Ergebnis)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Dieses Skript läuft nur auf einem Wegwerf-Rechner von GitHub.' }
$wurzel = Split-Path $PSScriptRoot
$bau = "$wurzel\target\release"
$setup = Get-ChildItem "$PSScriptRoot\Ausgabe\oeffentlich\*.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
$null = New-Item -ItemType Directory -Force $Ergebnis
$probe = New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\probe"
$tresor = "$probe\Testtresor.kdbx"; $bund = "$probe\verbindung.json"
$env:CARDFOLD_PW = 'nur-zum-testen-1'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Fenster {
    delegate bool Ruf(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Ruf r, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint id);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [StructLayout(LayoutKind.Sequential)] public struct Kasten { public int Links, Oben, Rechts, Unten; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Kasten k);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static List<IntPtr> Sichtbar(int id) {
        var r = new List<IntPtr>();
        EnumWindows((h, p) => { uint i; GetWindowThreadProcessId(h, out i); var s = new StringBuilder(200); GetWindowText(h, s, 200);
            if (i == id && IsWindowVisible(h) && s.Length > 0) r.Add(h); return true; }, IntPtr.Zero);
        return r;
    }
}
'@
$fehler = [Collections.Generic.List[string]]::new()
function Pruefe([string]$Was, [bool]$Gut, [string]$Mehr = '') {
    "$(if ($Gut) { 'ok    ' } else { 'FEHLER' }) $Was$(if ($Mehr) { " – $Mehr" })" | Tee-Object -FilePath "$Ergebnis\ergebnis.txt" -Append
    if (-not $Gut) { $fehler.Add($Was); "::error::$Was $Mehr" }
}
function Warte-Auf([scriptblock]$Bis, [int]$Sekunden = 30) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.Elapsed.TotalSeconds -lt $Sekunden) { if (& $Bis) { return $true }; Start-Sleep -Milliseconds 300 }
    [bool](& $Bis)
}
function Bild([string]$Name) {
    try {
        $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $i = [Drawing.Bitmap]::new($b.Width, $b.Height)
        $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
        $i.Save("$Ergebnis\$Name.png"); $g.Dispose(); $i.Dispose()
    } catch { "Kein Bild '$Name': $_" }
}
function Laufende { @(Get-Process Cardfold -ErrorAction SilentlyContinue) }
function Frage([string[]]$Schritte) { (& "$bau\browsertest.exe" "$app\cardfold-browser.exe" $bund keys @Schritte 2>&1 | Out-String) }
function Richte-Ein { (Start-Process $setup.FullName '/VERYSILENT', '/SUPPRESSMSGBOXES', '/CURRENTUSER', '/LANG=de', "/LOG=`"$Ergebnis\setup.log`"" -PassThru -Wait).ExitCode }

Pruefe 'Setup ist da' ($null -ne $setup) "$($setup.Name), $([math]::Round($setup.Length / 1MB, 1)) MB"
& "$bau\testtresor.exe" neu $tresor $bund
Pruefe 'Testtresor angelegt' (Test-Path $tresor)

# 1. Einrichten
Pruefe 'Setup läuft durch' ((Richte-Ein) -eq 0)
$eintrag = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{5B0E6C3B-7A4E-4C0B-9E2C-3F3A1D9B8C41}_is1' -ErrorAction SilentlyContinue
$app = "$($eintrag.InstallLocation)".TrimEnd('\')
Pruefe 'Programm und Bote liegen im Programmordner' ($app -and (Test-Path "$app\Cardfold.exe") -and (Test-Path "$app\cardfold-browser.exe")) $app
$fassung = (Get-Item "$app\Cardfold.exe").VersionInfo.ProductVersion
Pruefe 'Version stimmt mit Cargo.toml überein' ($fassung -eq [regex]::Match([IO.File]::ReadAllText("$wurzel\Cargo.toml"), '(?m)^version = "([^"]*)"').Groups[1].Value) $fassung

# 2. Öffnen, als verbundener Browser lesen
$null = New-Item -ItemType Directory -Force "$env:APPDATA\Cardfold"
'{"ui.locale":"de","browser.enabled":true,"browser.afterLock":2,"browser.afterLockShown":true}' | Set-Content "$env:APPDATA\Cardfold\einstellungen.json"
$env:CARDFOLD_OPEN = $tresor
$p = Start-Process "$app\Cardfold.exe" -PassThru
$env:CARDFOLD_OPEN = $null
Pruefe 'Fenster erscheint' (Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -gt 0 } 60)
Pruefe 'Browser liest bei offenem Tresor' (Warte-Auf { (Frage 'test', 'logins=https://shop.example.org/login') -match 'erika@example.org' } 40)
# Ohne Anfragen muss die Verbindung stehen bleiben: Jede Trennung meldet dem Browser „gesperrt“, Speichern schlägt dann fehl.
$a = Frage 'test', 'wait=13', 'save=https://ruhe.example.org/login,ruhe,Ruhe-Test-9!', 'logins=https://ruhe.example.org/login'
$ruhe = ($a -split '>> test')[-1]
Pruefe 'Verbindung bleibt auch ohne Anfragen bestehen' ($a -match '>> test' -and $ruhe -notmatch 'database-locked') $(if ($ruhe -match 'database-locked') { $a })
Pruefe 'Browser speichert nach einer Pause' ($ruhe -match 'Ruhe-Test-9!') $(if ($ruhe -notmatch 'Ruhe-Test-9!') { $a })
Start-Sleep 2; Bild '1 offen'
$k = [Fenster+Kasten]::new(); $null = [Fenster]::GetWindowRect([Fenster]::Sichtbar($p.Id)[0], [ref]$k)
$frei = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; $rand = 12   # unsichtbarer Fensterrand
Pruefe 'Fenster passt auf den Bildschirm' ($k.Links -ge $frei.Left - $rand -and $k.Oben -ge $frei.Top - $rand -and $k.Rechts -le $frei.Right + $rand -and $k.Unten -le $frei.Bottom + $rand) "$($k.Links),$($k.Oben) bis $($k.Rechts),$($k.Unten), frei $($frei.Width) × $($frei.Height)"

# 2b. Minimieren: weg aus der Taskleiste, Tresor bleibt offen, danach wieder an derselben Stelle (auch maximiert)
function Lage { $f = [Fenster]::Sichtbar($p.Id); if (-not $f.Count) { return 'kein Fenster' }; $x = [Fenster+Kasten]::new(); $null = [Fenster]::GetWindowRect($f[0], [ref]$x); "$($x.Links),$($x.Oben),$($x.Rechts),$($x.Unten)" }
function Befehl([int]$Was) { foreach ($h in [Fenster]::Sichtbar($p.Id)) { $null = [Fenster]::PostMessage($h, 0x112, $Was, 0) } }
foreach ($art in 'normal', 'maximiert') {
    if ($art -eq 'maximiert') { Befehl 0xF030; Start-Sleep 3 }
    $vorher = Lage
    Befehl 0xF020
    Pruefe "Minimieren ($art) nimmt das Fenster aus der Taskleiste" (Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -eq 0 } 10)
    Start-Sleep 2
    Pruefe "Cardfold läuft weiter ($art)" (-not $p.HasExited)
    if ($art -eq 'normal') { Bild '1b minimiert' }
    $a = Frage 'test', 'logins=https://shop.example.org/login'
    Pruefe "Browser liest bei minimiertem Fenster ($art)" ($a -match 'erika@example.org')
    $q = Start-Process "$app\Cardfold.exe" -PassThru; $null = Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -gt 0 } 20; Start-Sleep 2
    $nachher = Lage
    Pruefe "Fenster steht wieder wie vorher ($art)" ($vorher -eq $nachher) "$vorher, danach $nachher"
    Bild "1c zurueck $art"
}
Befehl 0xF120; Start-Sleep 2
Pruefe 'Nach dem Maximieren wieder die normale Größe' ((Lage) -eq "$($k.Links),$($k.Oben),$($k.Rechts),$($k.Unten)") (Lage)

# 3. Fenster schließen: Programm läuft ohne Fenster weiter, der Browser liest und speichert
foreach ($h in [Fenster]::Sichtbar($p.Id)) { $null = [Fenster]::PostMessage($h, 0x10, 0, 0) }
Pruefe 'Fenster ist zu' (Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -eq 0 } 15)
Start-Sleep 2
Pruefe 'Cardfold läuft im Infobereich weiter' (-not $p.HasExited)
Bild '2 im Infobereich'
$a = Frage 'test', 'logins=https://shop.example.org/login'
Pruefe 'Browser liest nach dem Schließen' ($a -match 'erika@example.org') $(if ($a -notmatch 'erika@example.org') { $a })
$a = Frage 'test', 'save=https://neu.example.org,max,Neu-Test-9!'
$a = Frage 'test', 'logins=https://neu.example.org'
Pruefe 'Browser speichert nach dem Schließen' ($a -match 'Neu-Test-9!') $(if ($a -notmatch 'Neu-Test-9!') { $a })
Pruefe 'Dabei erscheint kein Fenster' ([Fenster]::Sichtbar($p.Id).Count -eq 0)
$p.Refresh(); $cpu = $p.TotalProcessorTime; Start-Sleep 20; $p.Refresh()
$last = ($p.TotalProcessorTime - $cpu).TotalSeconds / 20 * 100
Pruefe 'Im Hintergrund praktisch keine Rechenlast' ($last -lt 2) ("{0:n2} % eines Kerns, {1:n0} MB" -f $last, ($p.PrivateMemorySize64 / 1MB))

# 4. Zweiter Start holt das Fenster zurück, es bleibt bei einem Programm
$q = Start-Process "$app\Cardfold.exe" -PassThru
Pruefe 'Zweiter Start zeigt das vorhandene Fenster' (Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -gt 0 } 20)
Pruefe 'Der zweite Start endet wieder' (Warte-Auf { $q.HasExited } 20)
Pruefe 'Nur ein Cardfold läuft' ((Laufende).Count -eq 1)
Start-Sleep 1; Bild '3 wieder geöffnet, gesperrt'

# 5. Drüber einrichten, während Cardfold nur im Infobereich läuft: Es beendet sich selbst, Einstellungen bleiben
foreach ($h in [Fenster]::Sichtbar($p.Id)) { $null = [Fenster]::PostMessage($h, 0x10, 0, 0) }
$null = Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -eq 0 } 15
$t = [Diagnostics.Stopwatch]::StartNew()
Pruefe 'Setup läuft über das laufende Cardfold' ((Richte-Ein) -eq 0) ("{0:n0} s" -f $t.Elapsed.TotalSeconds)
Pruefe 'Das alte Cardfold hat sich dafür beendet' $p.HasExited
Pruefe 'Einstellungen bleiben' ((Get-Content "$env:APPDATA\Cardfold\einstellungen.json" -Raw) -match '"browser.enabled":\s*true')

# 6. Entfernen: Programm weg, Tresor und Sicherungen bleiben
$env:CARDFOLD_OPEN = $tresor; $p = Start-Process "$app\Cardfold.exe" -PassThru; $env:CARDFOLD_OPEN = $null
$null = Warte-Auf { (Frage 'test', 'logins=https://shop.example.org/login') -match 'erika@example.org' } 40
foreach ($h in [Fenster]::Sichtbar($p.Id)) { $null = [Fenster]::PostMessage($h, 0x10, 0, 0) }
$null = Warte-Auf { [Fenster]::Sichtbar($p.Id).Count -eq 0 } 15
$u = Start-Process "$app\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES' -PassThru -Wait
Pruefe 'Entfernen läuft durch' (Warte-Auf { -not (Test-Path "$app\Cardfold.exe") } 60) "Rückgabe $($u.ExitCode)"
Pruefe 'Kein Cardfold läuft mehr' ((Laufende).Count -eq 0)
Pruefe 'Keine Anmeldung im Browser bleibt zurück' (-not (Test-Path 'HKCU:\Software\Mozilla\NativeMessagingHosts\org.keepassxc.keepassxc_browser'))
Pruefe 'Der Tresor ist noch da' (Test-Path $tresor)
Bild '4 entfernt'

Laufende | Stop-Process -Force
"$($fehler.Count) Fehler"
exit [int]($fehler.Count -gt 0)
