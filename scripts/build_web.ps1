# Сборка WebAssembly-версии FROSTLINE 09 и раскладка её в web/.
# Запуск: powershell -ExecutionPolicy Bypass -File scripts\build_web.ps1
# Затем:  python -m http.server 8080 --directory web  и открыть http://localhost:8080/
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

cargo build --release --target wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$src = Join-Path $root "target\wasm32-unknown-unknown\release\frostline09.wasm"
$dst = Join-Path $root "web\frostline09.wasm"
Copy-Item $src $dst -Force
$len = (Get-Item $dst).Length
Write-Host ("[web] frostline09.wasm -> web/frostline09.wasm ({0:N0} байт)" -f $len)
Write-Host "[web] запуск: python -m http.server 8080 --directory web"
