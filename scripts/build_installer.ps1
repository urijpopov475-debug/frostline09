# Сборка Windows-установщика FROSTLINE 09 через Inno Setup 6 (ISCC.exe).
# Запуск: powershell -ExecutionPolicy Bypass -File scripts\build_installer.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$iscc = $null
$candidates = @(
    (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
)
foreach ($c in $candidates) {
    if (Test-Path $c) { $iscc = $c; break }
}
if (-not $iscc) {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $iscc = $cmd.Source }
}
if (-not $iscc) {
    Write-Error "ISCC.exe не найден. Установите Inno Setup 6: https://jrsoftware.org/isdl.php"
    exit 1
}

# Пересобираем release-бинарник, чтобы установщик получил свежую версию.
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force -Path (Join-Path $root "dist") | Out-Null
& $iscc (Join-Path $root "installer\frostline09.iss")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$setup = Join-Path $root "dist\Frostline09_Setup.exe"
if (Test-Path $setup) {
    $len = (Get-Item $setup).Length
    Write-Host ("[installer] dist\Frostline09_Setup.exe ({0:N0} байт)" -f $len)
}
