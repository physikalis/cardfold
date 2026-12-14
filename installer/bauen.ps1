# Baut Cardfold und daraus den Installer: installer\Ausgabe\Cardfold Setup <Version>.exe
# Braucht Rust und Inno Setup 6. ISCC.exe wird gesucht; sonst Pfad in $env:ISCC angeben.
# -OhneBau: vorhandene exe-Dateien aus target\release verwenden.
param([switch]$OhneBau)
$ErrorActionPreference = 'Stop'
$wurzel = Split-Path $PSScriptRoot

if (-not $OhneBau) {
    cargo build --release --locked --manifest-path "$wurzel\Cargo.toml" --bin cardfold-rs --bin cardfold-browser
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

$iscc = @($env:ISCC
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    'C:\Apps\x64\Inno Setup 6\ISCC.exe'
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) nicht gefunden – https://jrsoftware.org/isdl.php' }

& $iscc /Qp "$PSScriptRoot\cardfold.iss"
exit $LASTEXITCODE
