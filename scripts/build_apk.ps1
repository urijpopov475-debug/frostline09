# Сборка Android APK FROSTLINE 09 через cargo-quad-apk.
# Запуск: powershell -ExecutionPolicy Bypass -File scripts\build_apk.ps1
#
# Требуется окружение Android:
#   - cargo-quad-apk:   cargo install cargo-quad-apk
#   - rust target:      rustup target add aarch64-linux-android
#   - Android SDK (ANDROID_HOME или ANDROID_SDK_ROOT)
#   - Android NDK (ANDROID_NDK_HOME или NDK_HOME), совместимый с cargo-quad-apk
#   - Java JDK 17+ в PATH (нужен для сборки APK)
# Результат копируется в dist\frostline09.apk.
#
# Альтернатива без локального SDK/NDK — сборка в Docker-образе
# (см. документацию cargo-quad-apk: https://github.com/not-fl3/cargo-quad-apk).
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail([string]$msg) {
    Write-Host "[apk] ОШИБКА: $msg" -ForegroundColor Red
    exit 1
}

# 1. cargo-quad-apk
$quadApk = Get-Command cargo-quad-apk -ErrorAction SilentlyContinue
$hasCargoSub = $false
try { cargo quad-apk --version *> $null; $hasCargoSub = ($LASTEXITCODE -eq 0) } catch { $hasCargoSub = $false }
if (-not $quadApk -and -not $hasCargoSub) {
    Fail "cargo-quad-apk не установлен. Установите: cargo install cargo-quad-apk"
}

# 2. Android SDK
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "" }
if (-not $sdk -or -not (Test-Path $sdk)) {
    Fail "Android SDK не найден. Задайте ANDROID_HOME (или ANDROID_SDK_ROOT)."
}

# 3. Android NDK
$ndk = if ($env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME } elseif ($env:NDK_HOME) { $env:NDK_HOME } else { "" }
if (-not $ndk -or -not (Test-Path $ndk)) {
    Fail "Android NDK не найден. Задайте ANDROID_NDK_HOME (или NDK_HOME)."
}

# 4. Rust target для Android
$targets = (rustup target list --installed 2>$null) -join "`n"
if ($targets -notmatch "aarch64-linux-android") {
    Fail "Не установлен rust target aarch64-linux-android. Выполните: rustup target add aarch64-linux-android"
}

Write-Host "[apk] ANDROID_HOME = $sdk"
Write-Host "[apk] NDK          = $ndk"
Write-Host "[apk] Сборка release APK..."

cargo quad-apk build --release
if ($LASTEXITCODE -ne 0) { Fail "cargo quad-apk build завершился с ошибкой ($LASTEXITCODE)." }

$apk = Get-ChildItem -Path "target\quad-apk" -Recurse -Filter "*.apk" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "release" } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $apk) {
    $apk = Get-ChildItem -Path "target" -Recurse -Filter "*frostline09*.apk" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
}
if (-not $apk) {
    Fail "APK не найден после сборки (ожидался target\quad-apk\release\apk\frostline09.apk)."
}

New-Item -ItemType Directory -Force -Path (Join-Path $root "dist") | Out-Null
$dst = Join-Path $root "dist\frostline09.apk"
Copy-Item $apk.FullName $dst -Force
$len = (Get-Item $dst).Length
Write-Host ("[apk] dist\frostline09.apk ({0:N0} байт)" -f $len)
Write-Host "[apk] Установка на устройство: adb install -r dist\frostline09.apk"
