# FROSTLINE 09: LAST EXPRESS — запуск и деплой

2.5D-игра на Rust + `macroquad` из одной кодовой базы: ПК (Windows/Linux/macOS),
WebAssembly (PWA, 9:16) и Android APK.

## Шпаргалка: 3 команды

### 1. ПК (нативная сборка и запуск)

```powershell
cargo run --release
```

Готовый бинарник: `target\release\frostline09.exe`.
Сохранения (`frostline.gfx`, `frostline.sound`, `frostline.best`, `frostline.wins`) — в `local.data` рядом с
рабочей директорией запуска.

Установщик Windows (Inno Setup 6):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build_installer.ps1
```

Результат — `dist\Frostline09_Setup.exe` (ярлыки на рабочем столе и в меню Пуск,
деинсталлятор). Скрипт установщика: `installer\frostline09.iss`.

### 2. WebAssembly (web-версия)

```powershell
rustup target add wasm32-unknown-unknown
powershell -ExecutionPolicy Bypass -File scripts\build_web.ps1
python -m http.server 8080 --directory web
```

Открыть `http://localhost:8080/`. Скрипт собирает release-wasm
(`[profile.release]`: `opt-level = "z"`, `lto`, `panic = "abort"`, `strip`) и кладёт его
в `web\frostline09.wasm` (~1.5 МБ).

Готовая web-сборка опубликована на GitHub Pages в ветке `main` (папка `web/`):
**https://urijpopov475-debug.github.io/frostline09/** — открывается на телефоне как PWA
(«Установить приложение» / «На экран „Домой“»).

### 3. Android APK

```powershell
cargo install cargo-quad-apk
rustup target add aarch64-linux-android
powershell -ExecutionPolicy Bypass -File scripts\build_apk.ps1
```

Скрипт проверяет `cargo-quad-apk`, Android SDK (`ANDROID_HOME` / `ANDROID_SDK_ROOT`),
Android NDK (`ANDROID_NDK_HOME` / `NDK_HOME`), собирает `cargo quad-apk build --release`
и копирует APK в `dist\frostline09.apk`. Оригинал появляется в
`target\quad-apk\release\apk\frostline09.apk`. Установка:
`adb install -r dist\frostline09.apk` или `cargo quad-apk run --release -p android`.
Если SDK/NDK и `cargo-quad-apk` не установлены, скрипт завершится с понятной ошибкой
(гигабайтные SDK не требуются для ПК/веб-сборки).

## Деплой web-версии

Web-версия — статические файлы в `web\`:

```
index.html            PWA-оболочка, загрузчик wasm, boot/fatal-оверлеи
frostline09.wasm      собирается scripts\build_web.ps1 (коммитится в репозиторий)
mq_js_bundle.js       gl.js + audio + sapp_jsutils + quad_net (macroquad 0.4.16)
sapp_jsutils.js       env.js_* и глобальные js_object/consume_js_object/get_js_object
quad-storage.js       env.quad_storage_* (localStorage)
sw.js                 service worker: network-first + офлайн-кэш
manifest.webmanifest  PWA-манифест (standalone, portrait, #050608)
icon-192.png / icon-512.png / apple-touch-icon.png
```

1. Выполнить `scripts\build_web.ps1`.
2. Выложить **всё содержимое `web\`** (включая `frostline09.wasm`) на любой статический
   хостинг с HTTPS: GitHub Pages, Netlify, Cloudflare Pages, nginx и т.п.
   Для подпапки (например, `https://example.com/frostline09/`) всё работает как есть:
   пути в `index.html`, `sw.js` и `manifest.webmanifest` относительные (`./`).
3. Проверить: `sw.js` и манифест регистрируются только на HTTPS или `localhost`/`127.0.0.1`.
   Онлайн всегда отдаётся свежая сборка (network-first), офлайн — из кэша
   `frostline09-v2`; `index.html` можно установить на домашний экран как PWA.
   В этом репозитории GitHub Pages настроен на ветку `main`, папку `/web`.

Порядок скриптов в `index.html` менять нельзя: `mq_js_bundle.js` → `sapp_jsutils.js` →
`quad-storage.js`. Встроенная копия `sapp_jsutils` в бандле держит таблицу JS-объектов
приватно, поэтому `sapp_jsutils.js` подключается после бандла и перекрывает `env.js_*`
согласованно с `quad-storage.js` (иначе ключи `localStorage` превращаются в `"undefined"`).

## Полезные детали

- **Линковка wasm32.** `build.rs` добавляет `--allow-undefined` для `wasm32`: crate'ы
  `quad-storage-sys` и `sapp-jsutils` объявляют JS-импорты без
  `#[link(wasm_import_module = "env")]`, и новый `rust-lld` иначе валит линковку.
- **Сид генератора.** `nanorand::WyRand::new()` на `wasm32-unknown-unknown` паникует
  («Failed to source any entropy!»), поэтому `Game::new()` сеет `WyRand::new_seed(...)`
  вручную (в вебе — от часов `macroquad::get_time()`, на ПК — от `SystemTime`).
- **Пресеты графики.** ECO (по умолчанию на web/Android/iOS; 30 FPS, RT 0.6x = 324×576,
  `FilterMode::Nearest`), MED (45–60 FPS, нативное разрешение, шейдер прожектора и тёплых
  окон), ULTRA (60+ FPS, полный постпроцесс: метель, искры, рефлексы, марево, тряска).
  Переключение — кнопка «ГРАФИКА» в меню/HUD или клавиша `G`; выбор хранится в
  `localStorage` (`frostline.gfx`).
- **Управление.** `W/D` — тяга, `S/A` — тормоз, `G` — графика, `M` — звук,
  `P`/`Esc` — пауза, `Enter` — старт/подтверждение, `1/2/3` — выбор в событиях;
  на сенсорных экранах — кнопки «ТЯГА»/«ТОРМОЗ»; тап по локомотиву — гудок.
- **Звук.** Шесть вшитых WAV (`assets/sfx/`: `wheels`, `horn`, `steam`, `impact`,
  `click`, `chime`; 16-bit PCM 22050 Гц, генерируются `python scripts\gen_sfx.py`)
  подключены через `include_bytes!` и `macroquad::audio`. Инициализация — только после
  первого клика/тапа/клавиши (WebAudio Autoplay Policy). Стук колёс — цикл с темпом и
  громкостью от скорости и тяги; гудок — старт рейса, прибытие и тап по локомотиву;
  пар — утечка/сброс клапана; удар — таран завала/авария; перезвон — новогодние
  события и победа. Переключатель «ЗВУК: ВКЛ/ВЫКЛ» — в меню и HUD, состояние в
  `frostline.sound`.
- **Шрифты.** IBM Plex Sans / IBM Plex Sans Condensed (OFL, `assets/fonts/`,
  лицензия `OFL-IBMPlexSans.txt`) вшиты в бинарник; кириллица, без засечек.
- **Путевые события (15).** `src/events.rs` — 6 плохих испытаний, 5 хороших передышек и
  4 новогодних события; `poll` запускает ближайшее по маршруту несработавшее событие.
  На каждой кнопке выбора показаны последствия в скобках: `[-15 УГОЛЬ | +20 ТЕПЛО]`
  (красный — потери, изумрудно-бирюзовый — выгода, латунь — таймеры/апгрейды/статусы).
  Временные эффекты (тикают только в движении, отражаются в строке HUD):
  - **Крио-шторм -65°C** — видимость падает, потери тепла ×2.1 + 0.38 ед/с, белая мгла
    в сцене и шейдере;
  - **Северное сияние (Аврора)** — реактор сам набирает давление +4.5 ед/с, небо и шейдер
    переливаются изумрудно-бирюзовым;
  - **Попутный ветер с перевала** — расход угля равен нулю;
  - **Праздничный пунш** — потери тепла ×0.70, мораль +0.10/с, окна светятся теплее;
  - **Спасённые инженеры** — тяга −4% за инженера (макс. 4), но на каждой станции
    бесплатно ремонтируют корпус (+6 за инженера);
  - **Контейнер с апгрейдом** (салют) — бесплатный уровень корпуса или реактора
    (на максимуме — +3 запчасти).
  Сценные эффекты: гирлянды на ели «Полярной Звезды» (3320 м), салют с цветными
  частицами и светом на снегу (3760 м), ящик с пуншем на рельсах (4080 м).
- **Отладочные скриншоты (ПК).**
  `$env:FROSTLINE_SHOTS="C:\temp\shots"; $env:FROSTLINE_SHOTS_ONLY="01,11,16,18,19,20"; cargo run --release`
  — 25 шагов из `shots::steps()` в `src/main.rs` (префиксы имён; номера 16–25 показывают
  новые события: крио-шторм, аврору, ель, салют, ящик с пуншем и их модалки).
- **PWA-иконки.** Пересобираются скриптом
  `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make_icons.ps1`.
- **Скрипты `scripts\*.ps1`** сохранены в UTF-8 с BOM, чтобы Windows PowerShell 5.1
  корректно читал кириллицу.
