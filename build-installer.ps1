# Snapr – Installer bauen
# Prüft die Voraussetzungen (Rust, C++ Build Tools, Tauri-CLI), installiert fehlende
# Teile auf Nachfrage per winget und baut danach den Windows-Installer.
# Ergebnis: dist\Snapr_<Version>_x64-setup.exe

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Step($text) { Write-Host "`n> $text" -ForegroundColor Cyan }
function Ok($text) { Write-Host "  OK  $text" -ForegroundColor Green }
function Ask($text) { (Read-Host "  $text [J/n]") -notmatch '^(n|nein)$' }

Write-Host ''
Write-Host '  Snapr – Installer bauen' -ForegroundColor White
Write-Host '  -----------------------'

# 1) Rust
Step 'Rust prüfen'
$env:Path += ";$env:USERPROFILE\.cargo\bin"
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (Ask 'Rust fehlt. Jetzt mit winget installieren?') {
        winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements
        & "$env:USERPROFILE\.cargo\bin\rustup.exe" default stable
    } else { throw 'Ohne Rust kann der Installer nicht gebaut werden.' }
}
Ok (cargo --version)

# 2) C++ Build Tools (Linker für Rust unter Windows)
Step 'C++ Build Tools prüfen'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$hasVc = (Test-Path $vswhere) -and (& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if (-not $hasVc) {
    if (Ask 'Visual Studio C++ Build Tools fehlen (ca. 2-3 GB). Jetzt installieren?') {
        winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-source-agreements --accept-package-agreements `
            --override '--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
    } else { throw 'Ohne C++ Build Tools kann Rust unter Windows nicht linken.' }
}
Ok 'C++ Build Tools vorhanden'

# 3) Tauri-CLI
Step 'Tauri-CLI prüfen'
$ErrorActionPreference = 'Continue'
$tauri = cargo tauri --version 2>$null
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -ne 0 -or -not $tauri) {
    Write-Host '  Installiere tauri-cli (einmalig, dauert ein paar Minuten) …'
    cargo install tauri-cli --version '^2' --locked
    if ($LASTEXITCODE -ne 0) { throw 'tauri-cli konnte nicht installiert werden.' }
    $tauri = cargo tauri --version
}
Ok $tauri

# 4) Bauen
Step 'Installer bauen (Release, beim ersten Mal 5-10 Minuten)'
cargo tauri build --bundles nsis
if ($LASTEXITCODE -ne 0) { throw 'Der Build ist fehlgeschlagen – siehe Meldungen oben.' }

# 5) Ergebnis einsammeln
$setup = Get-ChildItem 'src-tauri\target\release\bundle\nsis\*-setup.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { throw 'Installer-Datei nicht gefunden.' }
New-Item -ItemType Directory -Force -Path dist | Out-Null
Copy-Item $setup.FullName -Destination dist -Force
$target = Join-Path (Resolve-Path dist) $setup.Name

Write-Host ''
Write-Host "  Fertig: $target" -ForegroundColor Green
Write-Host '  Hinweis: Die Datei ist nicht signiert. Windows SmartScreen zeigt deshalb beim ersten'
Write-Host '  Start "Weitere Informationen" -> "Trotzdem ausführen".'
Start-Process explorer.exe "/select,`"$target`""
