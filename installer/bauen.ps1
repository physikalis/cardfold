# Baut Cardfold und daraus den Installer: installer\Ausgabe\Cardfold Setup <Version> Build <Nummer>.exe
# Läuft allein mit Windows PowerShell oder pwsh, aus jedem Ordner:
#   powershell -NoProfile -ExecutionPolicy Bypass -File installer\bauen.ps1
#     -Version 0.2.0   neue Versionsnummer in Cargo.toml und Cargo.lock eintragen, dann bauen
#     -OhneBau         vorhandene exe-Dateien aus target\release nur neu verpacken
#     -Oeffentlich     Fassung zum Veröffentlichen: nur die frei lizenzierten Logos, abgelegt in Ausgabe\oeffentlich
#     -Leise           nebenher bauen: niedrigste CPU- und Speicherpriorität, nur 2 Übersetzungen gleichzeitig
# Braucht Rust und Inno Setup 6. ISCC.exe wird gesucht; sonst Pfad in $env:ISCC angeben.
# Rückgabewert 0 = Setup liegt bereit, alles andere = Fehler.
param(
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [switch]$OhneBau,
    [switch]$Oeffentlich,
    [switch]$Leise
)
$ErrorActionPreference = 'Stop'
$wurzel = Split-Path $PSScriptRoot
if ($Oeffentlich -and $OhneBau) { throw '-Oeffentlich braucht einen neuen Bau, also ohne -OhneBau.' }
if ($Version -and $OhneBau) { throw '-Version braucht einen neuen Bau, also ohne -OhneBau.' }

# Das Setup trägt die Versionsnummer der App im Namen. Sie kommt aus Cargo.toml; Android und iOS führen eigene
# Angaben. Bleibt der PC dahinter zurück, hieße das Setup nach einer alten Fassung: dann gar nicht erst bauen.
$pcVersion = if ($Version) { $Version }
    elseif ($OhneBau) { (Get-Item "$wurzel\target\release\Cardfold.exe").VersionInfo.ProductVersion }
    else { [regex]::Match([IO.File]::ReadAllText("$wurzel\Cargo.toml"), '(?m)^version = "([^"]*)"').Groups[1].Value }
foreach ($q in @(
        @('android\app\build.gradle.kts', 'versionName\s*=\s*"(\d+\.\d+\.\d+)'),
        @('ios\project.yml', 'MARKETING_VERSION:\s*"?(\d+\.\d+\.\d+)'))) {
    $datei = Join-Path $wurzel $q[0]
    if (-not (Test-Path $datei)) { continue }
    $app = [regex]::Match([IO.File]::ReadAllText($datei), $q[1]).Groups[1].Value
    if ($app -and [version]$app -gt [version]$pcVersion) {
        throw "Die App ist laut $($q[0]) bei $app, dieses Setup bekäme $pcVersion. Bitte mit -Version $app bauen."
    }
}

# Vor dem langen Bau suchen, damit ein fehlendes Inno Setup sofort auffällt.
$iscc = @($env:ISCC
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) nicht gefunden: https://jrsoftware.org/isdl.php' }

$jobs = @()
$logosVorher = $env:CARDFOLD_NUR_FREIE_LOGOS
$env:CARDFOLD_NUR_FREIE_LOGOS = if ($Oeffentlich) { '1' } else { $null }
$ausgabe = if ($Oeffentlich) { "$PSScriptRoot\Ausgabe\oeffentlich" } else { "$PSScriptRoot\Ausgabe" }
if ($Leise) {
    # cargo, rustc und ISCC erben beide Prioritäten von diesem Prozess.
    Add-Type -Namespace Cardfold -Name Speicher -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern System.IntPtr GetCurrentProcess();
[DllImport("kernel32.dll")] public static extern bool GetProcessInformation(System.IntPtr h, int c, out uint i, uint s);
[DllImport("kernel32.dll")] public static extern bool SetProcessInformation(System.IntPtr h, int c, ref uint i, uint s);
'@
    $ich = Get-Process -Id $PID
    $cpuVorher = $ich.PriorityClass
    [uint32]$speicherVorher = 5
    $null = [Cardfold.Speicher]::GetProcessInformation([Cardfold.Speicher]::GetCurrentProcess(), 0, [ref]$speicherVorher, 4)
    [uint32]$niedrig = 1
    $null = [Cardfold.Speicher]::SetProcessInformation([Cardfold.Speicher]::GetCurrentProcess(), 0, [ref]$niedrig, 4)
    $ich.PriorityClass = 'Idle'
    $jobs = '-j', '2'
}

try {
    if (-not $OhneBau) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw 'Rust (cargo) nicht gefunden: https://rustup.rs'
        }
        $laeuft = Get-Process Cardfold, cardfold-browser -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -and $_.Path.StartsWith("$wurzel\target\release\", [StringComparison]::OrdinalIgnoreCase) }
        if ($laeuft) { throw "Cardfold läuft aus $wurzel\target\release. Bitte erst schließen." }
        if (-not $Oeffentlich -and -not (Test-Path "$wurzel\data\logos\*")) { Write-Warning 'data\logos fehlt oder ist leer: Das Programm wird ohne diese Logos gebaut.' }

        $ErrorActionPreference = 'Continue'   # cargo meldet seinen Fortschritt auf stderr
        if ($Version) {
            $toml = "$wurzel\Cargo.toml"
            $text = [IO.File]::ReadAllText($toml)
            $neu = ([regex]'(?m)^version = "[^"]*"').Replace($text, "version = `"$Version`"", 1)
            [IO.File]::WriteAllText($toml, $neu)   # UTF-8 ohne BOM, Zeilenenden bleiben
            cargo update --workspace --offline --manifest-path $toml
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
        }
        cargo build @jobs --release --locked --manifest-path "$wurzel\Cargo.toml" --bin Cardfold --bin cardfold-browser
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
    }

    & $iscc /Qp "/O$ausgabe" "$PSScriptRoot\cardfold.iss"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $setup = Get-ChildItem "$ausgabe\*.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
    "Fertig: $($setup.FullName)"
} finally {
    $env:CARDFOLD_NUR_FREIE_LOGOS = $logosVorher
    if ($Leise) {
        # Wer das Skript in der eigenen Konsole aufruft, bekommt sie so zurück, wie sie war.
        $ich.PriorityClass = $cpuVorher
        $null = [Cardfold.Speicher]::SetProcessInformation([Cardfold.Speicher]::GetCurrentProcess(), 0, [ref]$speicherVorher, 4)
    }
}
