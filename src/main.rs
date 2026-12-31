//! FROSTLINE 09: LAST EXPRESS — точка входа.
//!
//! 2.5D-рейс на 20 км через пять секторов: уголь, тепло, давление котла,
//! мораль и корпус. Одна кодовая база для ПК (native), WebAssembly и Android.

mod i18n;
mod audio;
mod consist;
mod events;
mod render;
mod state;
mod ui;
mod voyage;

use macroquad::miniquad::conf::Conf;
use macroquad::prelude::*;

use audio::{Cue, Sfx};
use state::{Game, GfxMode, InputFrame, Outcome, Screen, LOGICAL_H, LOGICAL_W};

/// Конфигурация окна. На мобильных и в вебе — полноэкранный режим.
fn window_conf() -> Conf {
    let mobile = cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_arch = "wasm32"
    ));
    Conf {
        window_title: "FROSTLINE 09: LAST EXPRESS".to_owned(),
        window_width: 450,
        window_height: 800,
        window_resizable: true,
        high_dpi: true,
        fullscreen: mobile,
        sample_count: 1,
        ..Default::default()
    }
}

fn main() {
    macroquad::Window::from_config(window_conf(), amain());
}

#[cfg(target_arch = "wasm32")]
extern "C" {
    // JS-мост для вывода текста паники в консоль браузера (реализован в web/index.html).
    fn fl_js_log(ptr: *const u8, len: usize);
    fn fl_mobile_events(at_menu: i32) -> u32;
    fn fl_haptic(ms: u32);
    fn fl_fullscreen();
    fn fl_device_features() -> u32;
    fn fl_utc_day() -> u32;
}

fn utc_day() -> u32 {
    #[cfg(target_arch = "wasm32")]
    unsafe { fl_utc_day() }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::SystemTime;
        (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default().as_secs() / 86_400) as u32
    }
}

// Возможности текущего окна. У Android-приложения уже включён полный экран.
struct Device {
    haptics: bool,
    fullscreen: bool,
    bundled: bool,
    touch: bool,
}

fn device() -> Device {
    #[cfg(target_arch = "wasm32")]
    let flags = unsafe { fl_device_features() };
    #[cfg(not(target_arch = "wasm32"))]
    let flags = 2;
    Device {
        haptics: flags & 1 != 0,
        fullscreen: flags & 2 != 0,
        bundled: flags & 4 != 0,
        touch: flags & 8 != 0 || cfg!(any(target_os = "android", target_os = "ios")),
    }
}

fn vibrate(_ms: u32) {
    #[cfg(target_arch = "wasm32")]
    unsafe { fl_haptic(_ms) }
}

fn toggle_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    unsafe { fl_fullscreen() }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        static FULL: AtomicBool = AtomicBool::new(false);
        set_fullscreen(!FULL.fetch_xor(true, Ordering::Relaxed));
    }
}

// Выбираем качество по времени реальных кадров. После падения частоты
// не пробуем снова тот же дорогой режим до ручного выбора «Авто».
#[derive(Default)]
struct Quality {
    seconds: f32,
    frames: u32,
    ceiling: usize,
}

impl Quality {
    fn sample(&mut self, game: &mut Game, dt: f32) {
        if !game.book.preferences.auto {
            *self = Self::default();
            return;
        }
        if game.book.page != voyage::Page::None || !matches!(game.screen, Screen::Driving | Screen::Menu)
            || game.run.active_event.is_some() || dt <= 0.0 || dt > 0.8 { return; }
        self.seconds += dt;
        self.frames += 1;
        if self.seconds < 4.0 { return; }
        let rate = self.frames as f32 / self.seconds;
        self.seconds = 0.0;
        self.frames = 0;
        let level = GfxMode::ALL.iter().position(|&g| g == game.gfx).unwrap();
        if rate < 28.0 && level > 0 {
            self.ceiling = level;
            game.gfx = GfxMode::ALL[level - 1];
        } else if rate > 53.0 && level < 2 && (self.ceiling == 0 || level + 1 < self.ceiling) {
            game.gfx = GfxMode::ALL[level + 1];
        }
    }
}

/// В wasm32 паника по умолчанию молчит: ставим хук, который шлёт сообщение в console.error.
#[cfg(target_arch = "wasm32")]
fn install_wasm_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("[frostline09 panic] {}", info);
        unsafe { fl_js_log(msg.as_ptr(), msg.len()) };
    }));
}

/// Сбор кадрового ввода: мышь + мультитач + клавиатура.
fn gather_input(view: render::Viewport) -> InputFrame {
    let mut f = InputFrame::default();
    let sw = screen_width();
    let sh = screen_height();

    // Мышь (на ПК и в вебе).
    let (mx, my) = mouse_position();
    if mx >= -8.0 && my >= -8.0 && mx <= sw + 8.0 && my <= sh + 8.0 {
        if let Some(p) = view.point(vec2(mx, my)) {
            f.hover = p;
            f.hover_valid = true;
        }
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        if let Some(p) = view.point(vec2(mx, my)) {
            f.presses.push(p);
        }
    }
    if is_mouse_button_down(MouseButton::Left) {
        if let Some(p) = view.point(vec2(mx, my)) {
            f.pointers.push(p);
        }
    }

    // Касания (мультитач: две педали одновременно).
    let mut any_touch = false;
    for t in touches() {
        let Some(p) = view.point(t.position / screen_dpi_scale()) else {
            continue;
        };
        match t.phase {
            TouchPhase::Started => {
                any_touch = true;
                f.presses.push(p);
                f.pointers.push(p);
            }
            TouchPhase::Stationary | TouchPhase::Moved => {
                any_touch = true;
                f.pointers.push(p);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {}
        }
    }
    if any_touch {
        // На сенсорных устройствах подсветка «под пальцем» = последняя точка касания.
        if let Some(p) = f.pointers.last() {
            f.hover = *p;
            f.hover_valid = true;
        }
    }

    // Клавиатура.
    f.boost_key = is_key_down(KeyCode::W)
        || is_key_down(KeyCode::D)
        || is_key_down(KeyCode::Up)
        || is_key_down(KeyCode::Right);
    f.brake_key = is_key_down(KeyCode::S)
        || is_key_down(KeyCode::A)
        || is_key_down(KeyCode::Down)
        || is_key_down(KeyCode::Left);
    f.emergency_key = is_key_pressed(KeyCode::Space);
    f.cruise_key = is_key_pressed(KeyCode::C);
    f.toggle_gfx = is_key_pressed(KeyCode::G);
    f.pause = is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape);
    f.back = is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Backspace);
    f.confirm = is_key_pressed(KeyCode::Enter);
    f.choice_keys = [
        is_key_pressed(KeyCode::Key1),
        is_key_pressed(KeyCode::Key2),
        is_key_pressed(KeyCode::Key3),
    ];
    f
}

// ---------------------------------------------------------------------------
// Отладочный режим скриншотов (только native): FROSTLINE_SHOTS=<папка>
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
mod shots {
    use crate::state::*;

    pub struct Step {
        pub name: &'static str,
        pub wait: u32,
        pub setup: fn(&mut Game),
    }

    fn prep(game: &mut Game, gfx: GfxMode, pos: f32) {
        game.gfx = gfx;
        game.start_run();
        game.toast = None;
        game.flash = 0.0;
        game.shake = 0.0;
        game.run.pos = pos;
        // События, отметки которых уже позади, для скриншота считаем сработавшими.
        game.run.fired_events = crate::events::EVENTS
            .iter()
            .filter(|e| e.trigger_m < pos)
            .map(|e| e.id)
            .collect();
    }

    fn menu_med(game: &mut Game) {
        game.gfx = GfxMode::Med;
        game.go_menu();
        game.menu_pos = 15736.0;
    }

    fn menu_ultra(game: &mut Game) {
        game.gfx = GfxMode::Ultra;
        game.go_menu();
        game.menu_pos = 16888.0;
    }

    fn menu_eco(game: &mut Game) {
        game.gfx = GfxMode::Eco;
        game.go_menu();
        game.menu_pos = 15736.0;
    }

    fn drive_med_ice(game: &mut Game) {
        prep(game, GfxMode::Med, 1620.0);
        let r = &mut game.run;
        r.speed = 56.0;
        r.throttle = 0.85;
        r.heat = 72.0;
        r.pressure = 58.0;
        r.coal = 50.0;
        r.parts = 5.0;
    }

    fn drive_med_station(game: &mut Game) {
        prep(game, GfxMode::Med, 3752.0);
        let r = &mut game.run;
        r.speed = 24.0;
        r.throttle = 0.25;
        r.heat = 70.0;
        r.pressure = 56.0;
        r.coal = 51.0;
    }

    fn drive_med_bridge(game: &mut Game) {
        prep(game, GfxMode::Med, 6376.0);
        let r = &mut game.run;
        r.speed = 33.0;
        r.throttle = 0.30;
        r.heat = 66.0;
        r.pressure = 59.0;
        r.coal = 47.0;
        r.parts = 4.0;
        r.next_station = 1;
    }

    fn event_modal(game: &mut Game) {
        prep(game, GfxMode::Med, 2224.0);
        {
            let r = &mut game.run;
            r.speed = 46.0;
            r.throttle = 0.5;
            r.heat = 71.0;
            r.pressure = 57.0;
            r.coal = 49.0;
            r.parts = 3.0;
        }
        let input = InputFrame::default();
        for _ in 0..20 {
            game.update(1.0 / 60.0, &input);
            if game.run.active_event.is_some() {
                break;
            }
        }
    }

    fn drive_ultra_bridge(game: &mut Game) {
        prep(game, GfxMode::Ultra, 6360.0);
        let r = &mut game.run;
        r.speed = 31.0;
        r.throttle = 0.30;
        r.heat = 68.0;
        r.pressure = 63.0;
        r.coal = 50.0;
        r.parts = 4.0;
        r.next_station = 1;
    }

    fn drive_ultra_storm(game: &mut Game) {
        prep(game, GfxMode::Ultra, 13032.0);
        let r = &mut game.run;
        r.speed = 62.0;
        r.throttle = 0.85;
        r.heat = 54.0;
        r.pressure = 44.0;
        r.coal = 36.0;
        r.parts = 3.0;
        r.next_station = 3;
    }

    fn drive_ultra_ice(game: &mut Game) {
        prep(game, GfxMode::Ultra, 18384.0);
        let r = &mut game.run;
        r.speed = 52.0;
        r.throttle = 0.90;
        r.heat = 44.0;
        r.pressure = 50.0;
        r.coal = 30.0;
        r.parts = 3.0;
        r.next_station = 4;
    }

    fn station(game: &mut Game) {
        prep(game, GfxMode::Med, 8000.0);
        game.screen = Screen::Station;
        let r = &mut game.run;
        r.docked_at = Some(1);
        r.next_station = 2;
        r.parts = 2.0;
        r.coal = 52.0;
        r.heat = 58.0;
        r.hull = 74.0;
        r.morale = 64.0;
        r.upgrades.engine = 1;
        r.upgrades.hull = 2;
        r.upgrades.reactor = 0;
        r.upgrades.insulation = 0;
    }

    fn pause(game: &mut Game) {
        prep(game, GfxMode::Med, 4936.0);
        {
            let r = &mut game.run;
            r.speed = 44.0;
            r.throttle = 0.6;
            r.heat = 63.0;
            r.pressure = 55.0;
            r.coal = 44.0;
            r.parts = 4.0;
            r.next_station = 1;
        }
        game.pause();
    }

    fn outcome_victory(game: &mut Game) {
        prep(game, GfxMode::Med, 20000.0);
        game.best_m = 20000.0;
        game.wins = 3;
        game.screen = Screen::Outcome;
        let r = &mut game.run;
        r.time = 428.0;
        r.stations_docked = 4;
        r.next_station = 4;
        r.hull = 61.0;
        r.morale = 57.0;
        r.coal = 22.0;
        r.heat = 48.0;
        r.pressure = 40.0;
        r.new_record = true;
        r.outcome = Some(Outcome::Victory);
    }

    fn outcome_defeat(game: &mut Game) {
        prep(game, GfxMode::Med, 9272.0);
        game.best_m = 9272.0;
        game.wins = 0;
        game.screen = Screen::Outcome;
        let r = &mut game.run;
        r.time = 193.0;
        r.stations_docked = 2;
        r.next_station = 2;
        r.hull = 0.0;
        r.morale = 38.0;
        r.heat = 37.0;
        r.coal = 31.0;
        r.pressure = 52.0;
        r.new_record = true;
        r.outcome = Some(Outcome::Defeat(DefeatReason::Bridge));
    }

    fn help(game: &mut Game) {
        game.gfx = GfxMode::Med;
        game.go_menu();
        game.open_help();
    }

    /// Драйв в крио-шторме: белая мгла, снег и предупреждение в HUD.
    fn drive_ultra_cryo(game: &mut Game) {
        prep(game, GfxMode::Ultra, 1064.0);
        let r = &mut game.run;
        r.speed = 52.0;
        r.throttle = 0.85;
        r.heat = 58.0;
        r.pressure = 50.0;
        r.coal = 44.0;
        r.parts = 4.0;
        r.cryo_time = 12.0;
    }

    fn drive_eco_cryo(game: &mut Game) {
        prep(game, GfxMode::Eco, 1064.0);
        let r = &mut game.run;
        r.speed = 52.0;
        r.throttle = 0.85;
        r.heat = 58.0;
        r.pressure = 50.0;
        r.coal = 44.0;
        r.parts = 4.0;
        r.cryo_time = 12.0;
    }

    /// Северное сияние: изумрудно-бирюзовое небо и подзарядка реактора.
    fn drive_ultra_aurora(game: &mut Game) {
        prep(game, GfxMode::Ultra, 6968.0);
        let r = &mut game.run;
        r.speed = 56.0;
        r.throttle = 0.80;
        r.heat = 66.0;
        r.pressure = 48.0;
        r.coal = 44.0;
        r.parts = 4.0;
        r.next_station = 1;
        r.aurora_time = 22.0;
    }

    /// «Полярная Звезда»: украшенная ель с гирляндами у путей.
    fn polar_star_tree(game: &mut Game) {
        prep(game, GfxMode::Ultra, 13336.0);
        let r = &mut game.run;
        r.speed = 40.0;
        r.throttle = 0.5;
        r.heat = 62.0;
        r.pressure = 55.0;
        r.coal = 48.0;
        r.parts = 4.0;
        r.next_station = 3;
        r.punch_time = 30.0;
    }

    /// Новогодний салют над пустошью: залпы в небе и цветной свет на снегу.
    fn salute_sky(game: &mut Game) {
        prep(game, GfxMode::Ultra, 15056.0);
        let r = &mut game.run;
        r.speed = 40.0;
        r.throttle = 0.5;
        r.heat = 64.0;
        r.pressure = 58.0;
        r.coal = 46.0;
        r.parts = 4.0;
        r.next_station = 3;
    }

    /// Модалка салюта: выбор с бесплатным апгрейдом и цветными метками последствий.
    fn event_modal_salute(game: &mut Game) {
        prep(game, GfxMode::Med, 15028.0);
        {
            let r = &mut game.run;
            r.speed = 46.0;
            r.throttle = 0.45;
            r.heat = 64.0;
            r.pressure = 58.0;
            r.coal = 46.0;
            r.parts = 4.0;
            r.next_station = 3;
        }
        let input = InputFrame::default();
        for _ in 0..20 {
            game.update(1.0 / 60.0, &input);
            if game.run.active_event.is_some() {
                break;
            }
        }
    }

    /// Модалка крио-шторма: пример меток с таймером и штрафами.
    fn event_modal_cryo(game: &mut Game) {
        prep(game, GfxMode::Med, 864.0);
        {
            let r = &mut game.run;
            r.speed = 54.0;
            r.throttle = 0.8;
            r.heat = 66.0;
            r.pressure = 55.0;
            r.coal = 48.0;
            r.parts = 4.0;
        }
        let input = InputFrame::default();
        for _ in 0..20 {
            game.update(1.0 / 60.0, &input);
            if game.run.active_event.is_some() {
                break;
            }
        }
    }

    /// Модалка «Полярной Звезды»: длинный заголовок с кавычками и выбор с пуншем.
    fn event_modal_polar_star(game: &mut Game) {
        prep(game, GfxMode::Med, 13268.0);
        {
            let r = &mut game.run;
            r.speed = 46.0;
            r.throttle = 0.45;
            r.heat = 64.0;
            r.pressure = 58.0;
            r.coal = 46.0;
            r.parts = 4.0;
            r.next_station = 3;
        }
        let input = InputFrame::default();
        for _ in 0..20 {
            game.update(1.0 / 60.0, &input);
            if game.run.active_event.is_some() {
                break;
            }
        }
    }

    /// Модалка встречи с ледоколом Деда-Инженера (длинный заголовок).
    fn event_modal_santa(game: &mut Game) {
        prep(game, GfxMode::Med, 17748.0);
        {
            let r = &mut game.run;
            r.speed = 46.0;
            r.throttle = 0.45;
            r.heat = 64.0;
            r.pressure = 58.0;
            r.coal = 52.0;
            r.parts = 4.0;
            r.next_station = 4;
        }
        let input = InputFrame::default();
        for _ in 0..20 {
            game.update(1.0 / 60.0, &input);
            if game.run.active_event.is_some() {
                break;
            }
        }
    }

    /// Ящик с праздничным пуншем на рельсах + активный бафф «Пунш».
    fn punch_crate_drive(game: &mut Game) {
        prep(game, GfxMode::Ultra, 16376.0);
        let r = &mut game.run;
        r.speed = 40.0;
        r.throttle = 0.5;
        r.heat = 62.0;
        r.pressure = 55.0;
        r.coal = 46.0;
        r.parts = 4.0;
        r.next_station = 4;
        r.punch_time = 25.0;
    }

    pub fn steps() -> Vec<Step> {
        vec![
            Step { name: "01_menu_med", wait: 26, setup: menu_med },
            Step { name: "02_menu_ultra", wait: 26, setup: menu_ultra },
            Step { name: "03_menu_eco", wait: 18, setup: menu_eco },
            Step { name: "04_drive_med_ice", wait: 8, setup: drive_med_ice },
            Step { name: "05_drive_med_station", wait: 8, setup: drive_med_station },
            Step { name: "06_drive_med_bridge", wait: 8, setup: drive_med_bridge },
            Step { name: "07_event_modal", wait: 6, setup: event_modal },
            Step { name: "08_drive_ultra_bridge", wait: 8, setup: drive_ultra_bridge },
            Step { name: "09_drive_ultra_storm", wait: 8, setup: drive_ultra_storm },
            Step { name: "10_drive_ultra_ice", wait: 8, setup: drive_ultra_ice },
            Step { name: "11_station", wait: 6, setup: station },
            Step { name: "12_pause", wait: 6, setup: pause },
            Step { name: "13_outcome_victory", wait: 6, setup: outcome_victory },
            Step { name: "14_outcome_defeat", wait: 6, setup: outcome_defeat },
            Step { name: "15_help", wait: 4, setup: help },
            Step { name: "16_drive_ultra_cryo", wait: 8, setup: drive_ultra_cryo },
            Step { name: "17_drive_eco_cryo", wait: 16, setup: drive_eco_cryo },
            Step { name: "18_drive_ultra_aurora", wait: 8, setup: drive_ultra_aurora },
            Step { name: "19_polar_star_tree", wait: 8, setup: polar_star_tree },
            Step { name: "20_salute_sky", wait: 8, setup: salute_sky },
            Step { name: "21_event_modal_salute", wait: 6, setup: event_modal_salute },
            Step { name: "22_event_modal_cryo", wait: 6, setup: event_modal_cryo },
            Step { name: "23_punch_crate_drive", wait: 8, setup: punch_crate_drive },
            Step { name: "24_event_modal_polar_star", wait: 6, setup: event_modal_polar_star },
            Step { name: "25_event_modal_santa", wait: 6, setup: event_modal_santa },
        ]
    }
}

async fn amain() {
    #[cfg(target_arch = "wasm32")]
    install_wasm_panic_hook();
    let fonts = ui::Fonts::load();
    i18n::init();
    let mut game = Game::new();
    let mut quality = Quality::default();
    let mut renderer = render::Renderer::new(game.gfx);
    let mut sfx = Sfx::new();
    let mut cues: Vec<Cue> = Vec::new();

    // Отладочные скриншоты: FROSTLINE_SHOTS=<папка> (только native).
    #[cfg(not(target_arch = "wasm32"))]
    let shots_dir: Option<String> = std::env::var("FROSTLINE_SHOTS")
        .ok()
        .filter(|s| !s.trim().is_empty());
    #[cfg(target_arch = "wasm32")]
    let shots_dir: Option<String> = None;

    #[cfg(not(target_arch = "wasm32"))]
    let shot_steps: Vec<shots::Step> = if shots_dir.is_some() {
        let only: Vec<String> = std::env::var("FROSTLINE_SHOTS_ONLY")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut v = shots::steps();
        if !only.is_empty() {
            v.retain(|s| only.iter().any(|p| s.name.starts_with(p.as_str())));
        }
        v
    } else {
        Vec::new()
    };
    let shot_mode = shots_dir.is_some();
    if shot_mode {
        request_new_screen_size(LOGICAL_W, LOGICAL_H);
    }

    #[cfg(not(target_arch = "wasm32"))]
    let mut shot_idx: usize = 0;
    #[cfg(not(target_arch = "wasm32"))]
    let mut shot_frame: u32 = 0;
    #[cfg(target_arch = "wasm32")]
    let mut scene_elapsed = 1.0 / 30.0;

    loop {
        #[cfg(not(target_arch = "wasm32"))]
        let frame_start = std::time::Instant::now();
        let view = render::Viewport::new(screen_width(), screen_height());
        let mut layout = ui::Layout::new(view.extra);
        if view.wide > 0.0 { layout.landscape(view.wide); }
        layout.loco = render::loco_tap(&game, view);
        let elapsed = get_frame_time();
        let dt = if elapsed > 0.75 { 0.0 } else { elapsed.min(0.25) };

        // ------------------------------------------------------------------
        // Режим скриншотов (только native).
        // ------------------------------------------------------------------
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = &shots_dir {
            if shot_idx >= shot_steps.len() {
                break;
            }
            let step = &shot_steps[shot_idx];
            if shot_frame == 0 {
                (step.setup)(&mut game);
            }
            let input = InputFrame::default();
            game.pedal_boost = false;
            game.pedal_brake = false;
            game.update(dt, &input);
            renderer.sync(game.gfx);
            renderer.draw_scene(&game);
            renderer.present(&game, view);
            ui::draw(&game, &fonts, &input, &layout);
            shot_frame += 1;
            if shot_frame >= step.wait {
                let path = format!("{}/{}.png", dir.trim_end_matches(['/', '\\']), step.name);
                get_screen_data().export_png(&path);
                println!("[shot] {}", path);
                shot_idx += 1;
                shot_frame = 0;
            }
            next_frame().await;
            continue;
        }
        let _ = (&shots_dir, shot_mode);

        // ------------------------------------------------------------------
        // Обычный игровой цикл.
        // ------------------------------------------------------------------
        let input = gather_input(view);
        #[cfg(target_arch = "wasm32")]
        let input = {
            let top = game.screen == Screen::Menu && game.book.page == voyage::Page::None;
            let flags = unsafe { fl_mobile_events(i32::from(top)) };
            if flags & 1 != 0 {
                if game.book.page == voyage::Page::None { game.pause(); }
                game.checkpoint();
                InputFrame::default()
            } else if flags & 2 != 0 {
                InputFrame { pause: true, back: true, ..Default::default() }
            } else { input }
        };

        // WebAudio Autoplay Policy: инициализируем и загружаем звук только после
        // первого клика/тапа/нажатия клавиши игрока.
        let first_gesture = !input.presses.is_empty()
            || input.confirm
            || input.pause
            || input.back
            || input.toggle_gfx
            || input.choice_keys.iter().any(|&k| k);
        if !sfx.unlocked && first_gesture {
            sfx.unlock().await;
        }

        // Снимок состояния до обработки ввода — для звуковых переходов.
        #[cfg(target_arch = "wasm32")]
        let prev_gfx = game.gfx;
        let prev_page = game.book.page;
        let prev_laps = game.run.laps;
        let prev_screen = game.screen;
        let prev_event = game.run.active_event;
        let prev_pos = game.run.pos;
        let prev_hull = game.run.hull;
        let prev_fx_smash = game.run.fx_smash;
        let prev_fx_crash = game.run.fx_crash;
        let prev_fx_vent = game.run.fx_vent;
        let prev_clearing = game.run.clearing.is_some();
        let prev_outcome = game.run.outcome;

        cues.clear();
        ui::interact(&mut game, &fonts, &input, &mut cues, &layout);
        game.update(dt, &input);

        if game.screen == Screen::Driving && game.run.active_event.is_none()
            && game.book.page == voyage::Page::None && game.run.time > 0.0 {
            game.book.save_timer += get_frame_time().min(1.0);
        }
        let damage = prev_screen == Screen::Driving && game.run.hull < prev_hull
            && game.screen != Screen::Menu;
        if damage || game.book.save_timer >= 1.0 || prev_laps != game.run.laps
            || prev_screen != game.screen || prev_event != game.run.active_event
            || prev_page != game.book.page || prev_clearing != game.run.clearing.is_some()
            || (game.screen == Screen::Station && !input.presses.is_empty()) {
            game.checkpoint();
        }

        // --- Звуковые события по переходам состояния ---
        if prev_screen == Screen::Driving && game.screen == Screen::Driving
            && game.run.active_event.is_none() && game.run.lesson == 0
        {
            for (i, &(at, line)) in audio::CALLS.iter().enumerate() {
                if prev_pos < at && game.run.pos >= at {
                    cues.push(Cue::Radio(i));
                    game.toast("ДИСПЕТЧЕР", line, state::Tone::Frost);
                }
            }
        }
        if damage { cues.push(Cue::Strain); }
        // Гудок: старт рейса, прибытие на станцию, нажатие на локомотив (в interact).
        if game.screen == Screen::Driving
            && prev_screen != Screen::Driving
            && game.run.pos < 1.0
            && game.run.time < 0.25
        {
            cues.push(Cue::Horn);
        }
        if prev_screen == Screen::Driving && game.screen == Screen::Station {
            cues.push(Cue::Horn);
        }
        // Открытие события: пар при утечке, перезвон на новогодних событиях.
        if let Some(ev_idx) = game.run.active_event {
            if prev_event != Some(ev_idx) {
                let ev = &events::EVENTS[ev_idx.min(events::EVENTS.len() - 1)];
                if ev.id == "steam_leak" {
                    cues.push(Cue::Steam);
                }
                if ev.kind == events::EventKind::NewYear {
                    cues.push(Cue::Chime);
                }
            }
        }
        // Удар: таран завала, авария на мосту или начало расчистки.
        if prev_screen == Screen::Driving && ((game.run.fx_smash >= 1.0 && prev_fx_smash < 1.0)
            || (game.run.fx_crash >= 1.0 && prev_fx_crash < 1.0)
            || (game.run.clearing.is_some() && !prev_clearing))
        {
            cues.push(Cue::Impact);
            if game.book.preferences.vibration { vibrate(65); }
        }
        // Сброс пара клапаном давления.
        if game.run.fx_vent > 0.01 && prev_fx_vent <= 0.01 {
            cues.push(Cue::Steam);
        }
        // Финал: перезвон колокольчиков при победе.
        if game.run.outcome == Some(Outcome::Victory)
            && prev_outcome != Some(Outcome::Victory)
        {
            cues.push(Cue::Chime);
        }
        for cue in cues.drain(..) {
            sfx.queue(cue);
        }
        sfx.flush_pending(&game);
        sfx.update(&game, dt);
        quality.sample(&mut game, get_frame_time());

        renderer.sync(game.gfx);

        // На дисплеях 90/120 Гц не пересобираем пейзаж чаще целевых 30/60 Гц.
        // Ввод и интерфейс обрабатываются на каждом кадре.
        #[cfg(target_arch = "wasm32")]
        let skip_scene = {
            let period = if game.gfx == GfxMode::Eco { 1.0 / 30.0 } else { 1.0 / 60.0 };
            scene_elapsed += get_frame_time();
            if prev_gfx != game.gfx || prev_screen != game.screen || prev_page != game.book.page {
                scene_elapsed = 0.0;
                false
            } else if scene_elapsed + 0.0001 >= period {
                scene_elapsed = (scene_elapsed - period).clamp(0.0, period);
                false
            } else {
                true
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let skip_scene = false;

        if !skip_scene {
            renderer.draw_scene(&game);
        }
        renderer.present(&game, view);
        ui::draw(&game, &fonts, &input, &layout);

        next_frame().await;

        // Лимитер FPS для ПК: ECO — 30, MED — 60, ULTRA — без ограничения.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let target = match game.gfx {
                GfxMode::Eco => Some(1.0 / 30.0),
                GfxMode::Med => Some(1.0 / 60.0),
                GfxMode::Ultra => None,
            };
            if let Some(t) = target {
                let elapsed = frame_start.elapsed().as_secs_f32();
                if elapsed < t {
                    std::thread::sleep(std::time::Duration::from_secs_f64((t - elapsed) as f64));
                }
            }
        }
    }
}
