# Baut Cardfold und daraus den Installer: installer\Ausgabe\Cardfold Setup <Version>.exe
# Läuft allein mit Windows PowerShell oder pwsh, aus jedem Ordner:
#   powershell -NoProfile -ExecutionPolicy Bypass -File installer\bauen.ps1
#     -Version 0.2.0   neue Versionsnummer in Cargo.toml und Cargo.lock eintragen, dann bauen
#     -OhneBau         vorhandene exe-Dateien aus target\release nur neu verpacken
# Braucht Rust und Inno Setup 6. ISCC.exe wird gesucht; sonst Pfad in $env:ISCC angeben.
# Rückgabewert 0 = Setup liegt bereit, alles andere = Fehler.
param(
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [switch]$OhneBau
)
$ErrorActionPreference = 'Stop'
$wurzel = Split-Path $PSScriptRoot
if ($Version -and $OhneBau) { throw '-Version braucht einen neuen Bau, also ohne -OhneBau.' }

# Vor dem langen Bau suchen, damit ein fehlendes Inno Setup sofort auffällt.
$iscc = @($env:ISCC
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    'C:\Apps\x64\Inno Setup 6\ISCC.exe'
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) nicht gefunden: https://jrsoftware.org/isdl.php' }

if (-not $OhneBau) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $rust = 'C:\Apps\x64\Rust'
        if (-not (Test-Path "$rust\cargo\bin\cargo.exe")) { throw 'Rust (cargo) nicht gefunden: https://rustup.rs' }
        $env:RUSTUP_HOME = "$rust\rustup"
        $env:CARGO_HOME = "$rust\cargo"
        $env:PATH = "$rust\cargo\bin;$env:PATH"
    }
    $laeuft = Get-Process cardfold-rs, cardfold-browser -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith("$wurzel\target\release\", [StringComparison]::OrdinalIgnoreCase) }
    if ($laeuft) { throw "Cardfold läuft aus $wurzel\target\release. Bitte erst schließen." }
    if (-not (Test-Path "$wurzel\data\logos\*")) { Write-Warning 'data\logos fehlt oder ist leer: Das Programm wird ohne diese Logos gebaut.' }

    $ErrorActionPreference = 'Continue'   # cargo meldet seinen Fortschritt auf stderr
    if ($Version) {
        $toml = "$wurzel\Cargo.toml"
        $text = [IO.File]::ReadAllText($toml)
        $neu = ([regex]'(?m)^version = "[^"]*"').Replace($text, "version = `"$Version`"", 1)
        [IO.File]::WriteAllText($toml, $neu)   # UTF-8 ohne BOM, Zeilenenden bleiben
        cargo update --workspace --offline --manifest-path $toml
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
    }
    cargo build --release --locked --manifest-path "$wurzel\Cargo.toml" --bin cardfold-rs --bin cardfold-browser
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

& $iscc /Qp "$PSScriptRoot\cardfold.iss"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$setup = Get-ChildItem "$PSScriptRoot\Ausgabe\*.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
"Fertig: $($setup.FullName)"
