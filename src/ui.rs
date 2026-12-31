//! FROSTLINE 09: LAST EXPRESS — интерфейс, HUD, меню, станция, события.
//!
//! Середина сцены фиксирована, приборы привязаны к краям окна.

use macroquad::prelude::*;
use crate::voyage::Page;
mod pages;
mod wide;
use crate::i18n::{self, tr, distance};

use crate::audio::Cue;
use crate::events::{self, EVENTS};
use crate::render::{
    mixc, rgb, rgba, with_a, C_BRASS, C_WARM,
};
use crate::state::{
    upgrade_def, AheadInfo, DefeatReason, Game, GfxMode, InputFrame, Outcome, Screen, Tone,
    COAL_MAX, HEAT_MAX, HUD_H, LOGICAL_H, LOGICAL_W, MORALE_MAX, PANEL_Y, PARTS_MAX,
    PRESSURE_MAX, SECTOR_NAMES, STATION_NAMES, STATION_POS, TRACK_END, UPGRADE_ORDER,
};

// ---------------------------------------------------------------------------
// Шрифты
// ---------------------------------------------------------------------------

const C_SNOW: Color = Color::new(0.90, 0.95, 0.97, 1.0);
const C_FROST: Color = Color::new(0.45, 0.81, 0.87, 1.0);
const C_ALARM: Color = Color::new(1.0, 0.45, 0.40, 1.0);
const MUTED: Color = Color::new(0.65, 0.74, 0.80, 1.0);

pub struct Fonts {
    pub head: Font,
    pub body: Font,
    pub bold: Font,
}

impl Fonts {
    pub fn load() -> Self {
        // IBM Plex Sans (OFL): Condensed SemiBold для заголовков и крупных
        // цифр, Regular для текста, SemiBold для подписей и акцентов.
        let head = load_ttf_font_from_bytes(include_bytes!(
            "../assets/fonts/IBMPlexSansCondensed-SemiBold.ttf"
        ))
        .expect("IBM Plex Sans Condensed SemiBold font");
        let body = load_ttf_font_from_bytes(include_bytes!(
            "../assets/fonts/IBMPlexSans-Regular.ttf"
        ))
        .expect("IBM Plex Sans Regular font");
        let bold = load_ttf_font_from_bytes(include_bytes!(
            "../assets/fonts/IBMPlexSans-SemiBold.ttf"
        ))
        .expect("IBM Plex Sans SemiBold font");
        let fonts = Fonts { head, body, bold };
        // Загрузить алфавит до первой отрисовки: при росте атласа в середине
        // кадра WebGL теряет текстуру, уже использованную для предыдущих строк.
        let alphabet = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,:!?-+%/()·—«»";
        for face in [Face::Head, Face::Bold, Face::Body] {
            text_w(&fonts, alphabet, face, 16.0);
            if face == Face::Body {
                text_w(&fonts, &alphabet.to_lowercase(), face, 16.0);
            }
        }
        text_w(&fonts, "FROSTLINE 09", Face::Head, 64.0);
        fonts
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Head,
    Body,
    Bold,
}

fn font_of<'a>(fonts: &'a Fonts, face: Face) -> &'a Font {
    match face {
        Face::Head => &fonts.head,
        Face::Body => &fonts.body,
        Face::Bold => &fonts.bold,
    }
}

// Используем один набор глифов на начертание и отдельный для логотипа.
fn raster_size(face: Face, size: f32) -> u16 {
    match face {
        Face::Head if size > 48.0 => 64,
        Face::Head => 28,
        _ => 16,
    }
}

fn text_w(fonts: &Fonts, s: &str, face: Face, size: f32) -> f32 {
    let raster = raster_size(face, size);
    measure_text(&tr(s), Some(font_of(fonts, face)), raster, size / raster as f32).width
}

fn text(fonts: &Fonts, s: &str, x: f32, y: f32, face: Face, size: f32, color: Color) {
    draw_text_ex(
        &tr(s),
        x,
        y,
        TextParams {
            font: Some(font_of(fonts, face)),
            font_size: raster_size(face, size),
            font_scale: size / raster_size(face, size) as f32,
            color,
            ..Default::default()
        },
    );
}

fn text_center(fonts: &Fonts, s: &str, cx: f32, y: f32, face: Face, size: f32, color: Color) {
    let w = text_w(fonts, s, face, size);
    text(fonts, s, cx - w * 0.5, y, face, size, color);
}

fn text_right(fonts: &Fonts, s: &str, rx: f32, y: f32, face: Face, size: f32, color: Color) {
    let w = text_w(fonts, s, face, size);
    text(fonts, s, rx - w, y, face, size, color);
}

/// Нарисовать текст по центру прямоугольника (по вертикали — оптическая середина).
fn text_center_rect(
    fonts: &Fonts,
    s: &str,
    r: Rect,
    face: Face,
    size: f32,
    color: Color,
) {
    let size = size.min(size * (r.w - 10.0) / text_w(fonts, s, face, size).max(1.0));
    let w = text_w(fonts, s, face, size);
    let y = r.y + r.h * 0.5 + size * 0.36;
    text(fonts, s, r.x + (r.w - w) * 0.5, y, face, size, color);
}

/// Разбивка текста по словам под заданную ширину.
pub fn wrap_text(fonts: &Fonts, s: &str, face: Face, size: f32, max_w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let s = tr(s);
    for paragraph in s.split('\n') {
        let mut cur = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", cur, word)
            };
            if !cur.is_empty() && text_w(fonts, &candidate, face, size) > max_w {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = candidate;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

/// Нарисовать многострочный текст, вернуть Y следующей строки.
fn draw_wrapped(
    fonts: &Fonts,
    s: &str,
    x: f32,
    y: f32,
    face: Face,
    size: f32,
    color: Color,
    max_w: f32,
    line_h: f32,
) -> f32 {
    let lines = wrap_text(fonts, s, face, size, max_w);
    let mut cy = y;
    for line in &lines {
        text(fonts, line, x, cy, face, size, color);
        cy += line_h;
    }
    cy
}

// ---------------------------------------------------------------------------
// Примитивы панелей и кнопок
// ---------------------------------------------------------------------------

fn fill(x: f32, y: f32, w: f32, h: f32, c: Color) {
    draw_rectangle(x, y, w, h, c);
}

fn panel(x: f32, y: f32, w: f32, h: f32, bg: Color, border: Color, accent: Color) {
    fill(x, y, w, h, bg);
    fill(x, y, w, 1.0, border);
    fill(x, y, 2.0, h, accent);
}

/// Лаконичный прогресс-бар: непрерывное заполнение, мягкий блик сверху,
/// никаких сегментных делений и лишнего шума.
fn pbar(x: f32, y: f32, w: f32, h: f32, ratio: f32, color: Color, bg: Color) {
    let r = ratio.clamp(0.0, 1.0);
    fill(x, y, w, h, bg);
    if r > 0.001 {
        let fw = w * r;
        fill(x, y, fw, h, color);
        fill(x, y, fw, (h * 0.36).max(1.0), with_a(WHITE, 0.14));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

#[derive(Clone, Copy)]
struct BtnStyle {
    hovered: bool,
    pressed: bool,
    disabled: bool,
}

impl BtnStyle {
    fn new(input: &InputFrame, r: Rect, disabled: bool) -> Self {
        BtnStyle {
            hovered: !disabled && input.hover_in(r),
            pressed: !disabled && input.down_in(r),
            disabled,
        }
    }
}

fn button(
    fonts: &Fonts,
    r: Rect,
    label: &str,
    sub: Option<&str>,
    kind: BtnKind,
    accent: Color,
    st: BtnStyle,
) {
    let primary = kind == BtnKind::Primary && !st.disabled;
    let mut bg = match kind {
        BtnKind::Primary => rgb(0xF2B458),
        BtnKind::Secondary => rgb(0x172631),
        BtnKind::Danger => rgb(0x321F23),
        BtnKind::Ghost => rgb(0x101820),
    };
    if st.disabled {
        bg = rgb(0x10171D);
    } else if st.pressed {
        bg = mixc(bg, BLACK, 0.19);
    } else if st.hovered {
        bg = mixc(bg, if primary { WHITE } else { accent }, 0.16);
    }
    fill(r.x, r.y, r.w, r.h, bg);
    fill(r.x, r.y, r.w, 1.0, with_a(WHITE, if primary { 0.45 } else { 0.13 }));
    let ink = if st.disabled { MUTED } else if primary { rgb(0x21190F) } else { C_SNOW };
    let cy = r.y + r.h * 0.5 + if st.pressed { 1.0 } else { 0.0 };
    if let Some(detail) = sub {
        let size = if primary { 25.0 } else { 19.0 };
        text(fonts, label, r.x + 18.0, cy + 1.0, Face::Head, size, ink);
        text(fonts, detail, r.x + 18.0, cy + 21.0, Face::Body, 15.0,
            if primary { ink } else if st.disabled { MUTED } else { accent });
    } else {
        text_center_rect(fonts, label, r, Face::Head, 19.0, ink);
    }
    if primary {
        let x = r.x + r.w - 30.0;
        draw_line(x - 14.0, cy, x + 7.0, cy, 3.0, ink);
        for sign in [-1.0, 1.0] {
            draw_line(x, cy + sign * 8.0, x + 8.0, cy, 3.0, ink);
        }
    }
}

// ---------------------------------------------------------------------------
// Раскладка: общие прямоугольники (используются и в interact, и в draw)
// ---------------------------------------------------------------------------

const PRESETS: [GfxMode; 3] = [GfxMode::Eco, GfxMode::Med, GfxMode::Ultra];

pub struct Layout {
    pub wide: f32,
    pub loco: Rect,
    cruise: Rect,
    emergency: Rect,
    extra: f32,
    sound: Rect,
    gfx: Rect,
    pause: Rect,
    boost: Rect,
    brake: Rect,
    start: Rect,
    help: Rect,
    settings: Rect,
    history: Rect,
    new_trip: Rect,
}

impl Layout {
    pub fn new(extra: f32) -> Self {
        Self {
            wide: 0.0,
            loco: LOCO_TAP,
            cruise: Rect::new(12.0, 660.0 + extra, 246.0, 54.0),
            emergency: Rect::new(268.0, 660.0 + extra, 260.0, 54.0),
            extra,
            sound: Rect::new(198.0, 6.0 - extra, 126.0, 46.0),
            gfx: Rect::new(330.0, 6.0 - extra, 134.0, 46.0),
            pause: Rect::new(470.0, 6.0 - extra, 58.0, 46.0),
            boost: Rect::new(268.0, 722.0 + extra, 260.0, 108.0),
            brake: Rect::new(268.0, 838.0 + extra, 260.0, 108.0),
            start: Rect::new(26.0, 684.0 + extra, 488.0, 76.0),
            help: Rect::new(26.0, 770.0 + extra, 238.0, 56.0),
            settings: Rect::new(274.0, 770.0 + extra, 240.0, 56.0),
            history: Rect::new(274.0, 836.0 + extra, 240.0, 56.0),
            new_trip: Rect::new(26.0, 836.0 + extra, 238.0, 56.0),
        }
    }

    // Станция, как и остальные модальные экраны, выровнена по центру.
    fn station() -> Self {
        Self::new(0.0)
    }

    fn journal(&self, saved: bool) -> Rect {
        if saved { self.history } else { Rect::new(self.new_trip.x, self.history.y, 488.0, self.history.h) }
    }

    fn cover(&self, color: Color) {
        fill(0.0, -self.extra, LOGICAL_W, LOGICAL_H + self.extra * 2.0, color);
    }
}

const LOCO_TAP: Rect = Rect { x: 326.0, y: 474.0, w: 92.0, h: 122.0 };

const HELP_CLOSE: Rect = Rect { x: 36.0, y: 874.0, w: 468.0, h: 60.0 };

const PAUSE_RESUME: Rect = Rect { x: 72.0, y: 324.0, w: 396.0, h: 64.0 };
const PAUSE_HELP: Rect = Rect { x: 72.0, y: 400.0, w: 396.0, h: 60.0 };
const PAUSE_RESTART: Rect = Rect { x: 72.0, y: 472.0, w: 396.0, h: 60.0 };
const PAUSE_MENU: Rect = Rect { x: 72.0, y: 544.0, w: 396.0, h: 60.0 };
const PAUSE_OPTIONS: Rect = Rect { x: 72.0, y: 616.0, w: 396.0, h: 60.0 };

const ST_INFO: Rect = Rect { x: 12.0, y: 176.0, w: 516.0, h: 106.0 };
const ST_REPAIR: Rect = Rect { x: 24.0, y: 314.0, w: 242.0, h: 76.0 };
const ST_WARM: Rect = Rect { x: 274.0, y: 314.0, w: 242.0, h: 76.0 };
const ST_UPG_X: f32 = 24.0;
const ST_UPG_Y0: f32 = 432.0;
const ST_UPG_W: f32 = 492.0;
const ST_UPG_H: f32 = 92.0;
const ST_UPG_GAP: f32 = 6.0;
const ST_UPGRADE_BTN_X: f32 = 368.0;
const ST_UPGRADE_BTN_W: f32 = 134.0;
const ST_DEPART: Rect = Rect { x: 24.0, y: 866.0, w: 492.0, h: 62.0 };

fn station_upgrade_row(i: usize) -> Rect {
    Rect {
        x: ST_UPG_X,
        y: ST_UPG_Y0 + i as f32 * (ST_UPG_H + ST_UPG_GAP),
        w: ST_UPG_W,
        h: ST_UPG_H,
    }
}

fn station_upgrade_btn(i: usize) -> Rect {
    let row = station_upgrade_row(i);
    Rect {
        x: ST_UPGRADE_BTN_X,
        y: row.y + 22.0,
        w: ST_UPGRADE_BTN_W,
        h: 48.0,
    }
}

const OUT_NEW: Rect = Rect { x: 64.0, y: 688.0, w: 412.0, h: 52.0 };
const OUT_MENU: Rect = Rect { x: 64.0, y: 750.0, w: 412.0, h: 44.0 };
const OUT_HELP: Rect = Rect { x: 64.0, y: 802.0, w: 412.0, h: 40.0 };

// ---------------------------------------------------------------------------
// Взаимодействие (вызывается до game.update)
// ---------------------------------------------------------------------------

/// Обработка ввода. Звуковые события складываются в `cues` (их проигрывает main).
pub fn interact(game: &mut Game, fonts: &Fonts, input: &InputFrame, cues: &mut Vec<Cue>, layout: &Layout) {
    game.pedal_boost = false;
    game.pedal_brake = false;

    if input.toggle_gfx {
        game.cycle_gfx();
        cues.push(Cue::Click);
    }
    // Клавиша M — быстрый тумблер звука на любом экране.
    if is_key_pressed(KeyCode::M) {
        game.toggle_sound();
        cues.push(Cue::Click);
    }

    let mapped;
    let input = if layout.wide > 0.0 && !wide::driving(game)
        && (!input.presses.is_empty() || !input.pointers.is_empty()) {
        mapped = wide::remap(game, fonts, input, layout);
        &mapped
    } else { input };

    if game.book.page != Page::None {
        pages::interact(game, input, cues);
        return;
    }

    let click = |cues: &mut Vec<Cue>| cues.push(Cue::Click);
    let toggle_sound = |game: &mut Game, cues: &mut Vec<Cue>| {
        game.toggle_sound();
        cues.push(Cue::Click);
    };

    match game.screen {
        Screen::Menu => {
            let saved = game.book.saved.is_some();
            if input.press_in(layout.start) || input.confirm {
                click(cues);
                if saved { game.continue_trip(); } else { pages::open_depot(game); }
            } else if input.press_in(layout.help) {
                click(cues);
                game.open_help();
            } else if input.press_in(layout.settings) {
                click(cues);
                game.book.page = Page::Settings;
            } else if input.press_in(layout.journal(saved)) {
                click(cues);
                game.book.page = Page::History;
            } else if saved && input.press_in(layout.new_trip) {
                click(cues);
                pages::open_depot(game);
            }
        }
        Screen::Help => {
            if input.press_in(HELP_CLOSE) || input.back || input.pause || input.confirm {
                click(cues);
                game.close_help();
            }
        }
        Screen::Driving => {
            if game.run.active_event.is_some() && input.back {
                game.go_menu();
            } else if game.run.active_event.is_some() {
                // Модалка события: клики по вариантам или клавиши 1/2/3.
                let ev_idx = game.run.active_event.unwrap();
                let ev = &EVENTS[ev_idx];
                let layout = event_layout(fonts, game, ev_idx);
                let mut picked: Option<usize> = None;
                for (i, r) in layout.choices.iter().enumerate().take(ev.choices.len()) {
                    let choice = &ev.choices[i];
                    let blocked = choice.need.map_or(false, |req| !req.met(&game.run));
                    if !blocked && (input.press_in(*r) || input.choice_keys[i]) {
                        picked = Some(i);
                        break;
                    }
                }
                if let Some(i) = picked {
                    click(cues);
                    game.apply_event_choice(i);
                }
            } else {
                if input.press_in(layout.sound) {
                    toggle_sound(game, cues);
                } else if input.press_in(layout.gfx) {
                    click(cues);
                    game.cycle_gfx();
                } else if input.press_in(layout.pause) || input.pause {
                    click(cues);
                    game.pause();
                } else {
                    game.pedal_boost = input.down_in(layout.boost);
                    game.pedal_brake = input.down_in(layout.brake);
                    if input.emergency_key || input.press_in(layout.emergency) {
                        game.run.emergency_stop();
                        click(cues);
                    } else if input.cruise_key || input.press_in(layout.cruise) {
                        game.run.toggle_cruise();
                        click(cues);
                    }
                    // Тап по локомотиву — гудок.
                    if input.press_in(layout.loco)
                        && !input.press_in(layout.boost)
                        && !input.press_in(layout.brake)
                    {
                        cues.push(Cue::Horn);
                    }
                }
            }
        }
        Screen::Paused => {
            if input.press_in(PAUSE_RESUME) || input.pause || input.back || input.confirm {
                click(cues);
                game.resume();
            } else if input.press_in(PAUSE_HELP) {
                click(cues);
                game.open_help();
            } else if input.press_in(PAUSE_OPTIONS) {
                click(cues);
                game.book.page = Page::Settings;
            } else if input.press_in(PAUSE_RESTART) {
                click(cues);
                pages::open_depot(game);
            } else if input.press_in(PAUSE_MENU) {
                click(cues);
                game.go_menu();
            }
        }
        Screen::Station => {
            let layout = Layout::station();
            if input.press_in(layout.sound) {
                toggle_sound(game, cues);
            } else if input.press_in(layout.gfx) {
                click(cues);
                game.cycle_gfx();
            }
            if input.press_in(ST_REPAIR) {
                if game.run.faults_count() > 0 {
                    click(cues);
                    game.book.page = Page::Workshop;
                } else if game.station_repair() {
                    click(cues);
                }
                return;
            }
            if input.press_in(ST_WARM) && game.warm_block().is_none() {
                click(cues);
                game.station_warm();
            }
            for (i, id) in UPGRADE_ORDER.iter().enumerate() {
                if input.press_in(station_upgrade_btn(i)) && game.upgrade_block(*id).is_none() {
                    click(cues);
                    game.station_upgrade(*id);
                }
            }
            if input.back {
                click(cues);
                game.go_menu();
            } else if input.press_in(ST_DEPART) || input.confirm {
                click(cues);
                game.station_depart();
            }
        }
        Screen::Outcome => {
            if input.press_in(OUT_NEW) || input.confirm {
                click(cues);
                pages::open_depot(game);
            } else if input.press_in(OUT_MENU) || input.back {
                click(cues);
                game.go_menu();
            } else if input.press_in(OUT_HELP) {
                click(cues);
                game.open_help();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Точка входа отрисовки UI
// ---------------------------------------------------------------------------

pub fn draw(game: &Game, fonts: &Fonts, input: &InputFrame, layout: &Layout) {
    // The landscape extends past the panel on 4:3 portrait displays.
    let margin = (screen_width() * LOGICAL_H / screen_height().max(1.0) - LOGICAL_W) * 0.5;
    if layout.wide == 0.0 && margin > 0.1 {
        let (top,bottom) = match (game.book.page,game.screen) {
            (Page::Depot,_) => (467.0,610.0),
            (Page::None,Screen::Menu) => (142.0,654.0),
            (Page::None,Screen::Driving|Screen::Paused) => (HUD_H,652.0),
            _ => (LOGICAL_H,LOGICAL_H),
        };
        for x in [-margin,LOGICAL_W] {
            fill(x,0.0,margin,top,rgb(0x070C12));
            fill(x,bottom,margin,LOGICAL_H-bottom,rgb(0x070C12));
        }
    }
    if layout.wide > 0.0 {
        wide::draw(game, fonts, input, layout);
        return;
    }
    if game.book.page != Page::None {
        pages::draw(game, fonts, input, layout);
        return;
    }
    if matches!(game.screen, Screen::Help | Screen::Station) {
        layout.cover(rgb(0x070C12));
    }
    match game.screen {
        Screen::Menu => {
            draw_menu(game, fonts, input, layout);
            draw_toast(game, fonts, layout);
        }
        Screen::Help => {
            draw_help(fonts, input, game.help_from);
        }
        Screen::Driving => {
            draw_hud(game, fonts, input, layout);
            draw_controls(game, fonts, input, layout);
            if game.run.active_event.is_none() && !pages::lesson(game,fonts,layout) {
                draw_toast(game, fonts, layout);
            }
            if let Some(ev_idx) = game.run.active_event {
                layout.cover(rgba(0x020406, 0.80));
                draw_event_modal(game, fonts, input, ev_idx);
            }
        }
        Screen::Station => {
            draw_hud(game, fonts, input, &Layout::station());
            draw_station(game, fonts, input);
        }
        Screen::Paused => {
            draw_hud(game, fonts, input, layout);
            draw_controls(game, fonts, input, layout);
            layout.cover(rgba(0x020406, 0.74));
            draw_pause(game, fonts, input);
        }
        Screen::Outcome => {
            layout.cover(rgba(0x020406, 0.80));
            draw_outcome(game, fonts, input);
        }
    }
    // Красная вспышка урона.
    if game.flash > 0.01 && matches!(game.screen, Screen::Driving | Screen::Paused | Screen::Outcome) {
        fill(0.0, HUD_H - layout.extra, LOGICAL_W, PANEL_Y - HUD_H + 2.0 * layout.extra, rgba(0xC93B38, 0.20 * game.flash));
    }
}

fn draw_toast(game: &Game, fonts: &Fonts, layout: &Layout) {
    let Some(t) = &game.toast else { return };
    let fade_in = (t.t / 0.18).clamp(0.0, 1.0);
    let fade_out = ((t.dur - t.t) / 0.4).clamp(0.0, 1.0);
    let a = fade_in * fade_out;
    if a <= 0.01 {
        return;
    }
    let accent = tone_color(t.tone);
    let top = if layout.wide > 0.0 { 104.0 } else if game.screen == Screen::Menu { 166.0 } else { HUD_H };
    let lines = wrap_text(fonts, &t.sub, Face::Body, 16.0, 428.0);
    let r = Rect::new((layout.wide.max(540.0)-464.0)*0.5, top + 12.0 - layout.extra, 464.0, 42.0 + 19.0 * lines.len() as f32);
    fill(r.x, r.y, r.w, r.h, rgba(0x081018, 0.94 * a));
    fill(r.x, r.y, 3.0, r.h, with_a(accent, a));
    let size = (16.0 * 428.0 / text_w(fonts,&t.title,Face::Bold,16.0)).min(16.0);
    text(fonts, &t.title, r.x + 18.0, r.y + 24.0, Face::Bold, size, with_a(accent, a));
    for (i, line) in lines.iter().enumerate() {
        text(fonts, line, r.x + 18.0, r.y + 45.0 + i as f32 * 19.0, Face::Body, 16.0, with_a(C_SNOW, a));
    }
    // Тонкая полоска времени.
    let remain = (1.0 - t.t / t.dur).clamp(0.0, 1.0);
    fill(r.x, r.y + r.h - 2.0, r.w * remain, 2.0, with_a(accent, 0.65 * a));
}

// ---------------------------------------------------------------------------
// Раскладка события
// ---------------------------------------------------------------------------

struct EventLayout {
    card: Rect,
    title_y: f32,
    body_y: f32,
    choices: Vec<Rect>,
    footer_y: f32,
}

/// Размер и межстрочный интервал строки последствий на кнопке выбора.
const PREV_SIZE: f32 = 14.0;
const PREV_LINE_H: f32 = 17.0;

/// Сегмент строки последствий: текст и стиль
/// (0 — пунктуация `[ | ]`, 1 — потеря, 2 — выгода, 3 — статус/бафф).
type PrevSeg = (String, u8);

/// Разбить последствия выбора на строки вида `[-15 УГОЛЬ | +20 ТЕПЛО]`.
/// Токены не рвутся посередине; перенос допускается только перед `|`.
fn preview_lines(
    fonts: &Fonts,
    effect: &events::EventEffect,
    blocked: bool,
    max_w: f32,
) -> Vec<Vec<PrevSeg>> {
    if blocked {
        return vec![vec![(
            "НЕДОСТУПНО · НЕ ХВАТАЕТ РЕСУРСОВ".to_string(),
            1,
        )]];
    }
    let tags = effect.tags();
    let total = tags.len();
    let mut lines: Vec<Vec<PrevSeg>> = Vec::new();
    let mut cur: Vec<PrevSeg> = Vec::new();
    let mut cur_w = 0.0f32;
    for (i, tag) in tags.iter().enumerate() {
        let style: u8 = match tag.sign {
            s if s < 0 => 1,
            s if s > 0 => 2,
            _ => 3,
        };
        let suffix = if i + 1 == total { "]" } else { "" };
        let prefix_new = if i == 0 { "[" } else { " | " };
        let prefix_cont = if i == 0 { "[" } else { "| " };
        let w_new = text_w(fonts, prefix_new, Face::Bold, PREV_SIZE)
            + text_w(fonts, &tag.text, Face::Bold, PREV_SIZE)
            + text_w(fonts, suffix, Face::Bold, PREV_SIZE);
        let prefix = if cur.is_empty() {
            prefix_new
        } else if cur_w + w_new > max_w {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0.0;
            prefix_cont
        } else {
            prefix_new
        };
        cur_w += text_w(fonts, prefix, Face::Bold, PREV_SIZE)
            + text_w(fonts, &tag.text, Face::Bold, PREV_SIZE)
            + text_w(fonts, suffix, Face::Bold, PREV_SIZE);
        cur.push((prefix.to_string(), 0));
        cur.push((tag.text.clone(), style));
        if !suffix.is_empty() {
            cur.push((suffix.to_string(), 0));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(vec![("[БЕЗ ПОСЛЕДСТВИЙ]".to_string(), 3)]);
    }
    lines
}

/// Нарисовать последствия выбора в суровом индустриальном стиле:
/// скобки и разделители — сталь, потери — тревожный красный, выгода — морозный
/// изумрудно-бирюзовый, статусы и баффы — латунь. Возвращает верх следующей строки.
fn draw_preview_lines(
    fonts: &Fonts,
    effect: &events::EventEffect,
    blocked: bool,
    x: f32,
    top: f32,
    max_w: f32,
) -> f32 {
    let lines = preview_lines(fonts, effect, blocked, max_w);
    let mut y = top;
    for line in &lines {
        let mut cx = x;
        for (seg, style) in line {
            let col = if blocked {
                C_ALARM
            } else {
                match *style {
                    0 => rgba(0x738A97, 0.92),
                    1 => rgb(0xE0625A),
                    2 => rgb(0x6FD6C2),
                    _ => C_BRASS,
                }
            };
            text(fonts, seg, cx, y + PREV_SIZE, Face::Bold, PREV_SIZE, col);
            cx += text_w(fonts, seg, Face::Bold, PREV_SIZE);
        }
        y += PREV_LINE_H;
    }
    y
}

/// Высота варианта ответа — общая формула для раскладки и отрисовки.
fn event_choice_height(need: bool, label_lines: usize, hint_lines: usize, preview_lines: usize) -> f32 {
    8.0 + label_lines as f32 * 22.0
        + 2.0
        + hint_lines as f32 * 18.0
        + 3.5
        + if need { 17.0 } else { 0.0 }
        + preview_lines as f32 * PREV_LINE_H
        + 9.0
}

fn event_layout(fonts: &Fonts, game: &Game, ev_idx: usize) -> EventLayout {
    let ev = &EVENTS[ev_idx.min(EVENTS.len() - 1)];
    let card_x = 24.0;
    let card_w = 492.0;
    let inner_x = card_x + 22.0;
    let inner_w = card_w - 44.0;

    let body_lines = wrap_text(fonts, ev.body, Face::Body, 16.0, inner_w);
    let body_h = body_lines.len() as f32 * 21.0;

    let tw = inner_w - if crate::device().touch { 38.0 } else { 66.0 };
    let mut heights = Vec::new();
    for ch in ev.choices.iter() {
        let ll = wrap_text(fonts, ch.label, Face::Bold, 17.0, tw).len().max(1);
        let hl = wrap_text(fonts, ch.hint, Face::Body, 16.0, tw).len().max(1);
        let blocked = ch.need.map_or(false, |req| !req.met(&game.run));
        let pl = preview_lines(fonts, &ch.effect, blocked, tw).len().max(1);
        let need = ch.need.is_some();
        let h = event_choice_height(need, ll, hl, pl);
        heights.push(h);
    }
    let choices_h: f32 = heights.iter().sum::<f32>() + 7.0 * heights.len().saturating_sub(1) as f32;

    // Относительная раскладка от верха карточки.
    let title_rel = 72.0;
    let body_rel = 106.0;
    let choices_rel = body_rel + body_h + 7.0;
    let choices_end = choices_rel + choices_h;
    let footer_rel = choices_end + 31.0;
    let total_h = footer_rel + 15.0;

    let card_y = (LOGICAL_H - total_h) * 0.5;

    let mut choices = Vec::new();
    let mut cy = card_y + choices_rel;
    for height in heights {
        choices.push(Rect::new(inner_x, cy, inner_w, height));
        cy += height + 7.0;
    }
    EventLayout {
        card: Rect::new(card_x, card_y, card_w, total_h),
        title_y: card_y + title_rel,
        body_y: card_y + body_rel,
        choices,
        footer_y: card_y + footer_rel,
    }
}

/// Отрисовать абзац с переносами; `top` — верх первой строки, возвращает верх следующей.
#[allow(clippy::too_many_arguments)]
fn draw_para(
    fonts: &Fonts,
    s: &str,
    x: f32,
    mut top: f32,
    face: Face,
    size: f32,
    box_h: f32,
    color: Color,
    max_w: f32,
) -> f32 {
    for line in wrap_text(fonts, s, face, size, max_w) {
        text(fonts, &line, x, top + size, face, size, color);
        top += box_h;
    }
    top
}

fn small_button(
    fonts: &Fonts,
    r: Rect,
    label: &str,
    sub: Option<&str>,
    accent: Color,
    st: BtnStyle,
) {
    let hovered = st.hovered && !st.disabled;
    let pressed = st.pressed && !st.disabled;
    let mut bg = rgb(0x1B2B37);
    if st.disabled {
        bg = rgba(0x080B0F, 0.60);
    } else if hovered {
        bg = mixc(bg, accent, 0.20);
    } else if pressed {
        bg = mixc(bg, rgb(0x020406), 0.30);
    } else {
        bg = mixc(bg, accent, 0.05);
    }
    fill(r.x, r.y, r.w, r.h, bg);
    // Верхний акцент 2px на hover, иначе тонкий левый акцент.
    if hovered {
        fill(r.x, r.y, r.w, 2.0, with_a(accent, 0.85));
    } else {
        fill(
            r.x,
            r.y,
            2.0,
            r.h,
            if st.disabled { rgba(0x3A4652, 0.50) } else { with_a(accent, 0.85) },
        );
    }
    if pressed {
        fill(r.x, r.y, r.w, r.h, rgba(0x000000, 0.22));
    }
    let col = if st.disabled {
        MUTED
    } else if hovered {
        WHITE
    } else {
        C_SNOW
    };
    let dy = if pressed { 1.0 } else { 0.0 };
    match sub {
        Some(s) => {
            text_center(fonts, label, r.x + r.w * 0.5, r.y + r.h * 0.5 - 1.0 + dy, Face::Head, 16.0, col);
            text_center(
                fonts,
                s,
                r.x + r.w * 0.5,
                r.y + r.h * 0.5 + 17.0 + dy,
                Face::Body,
                14.0,
                with_a(accent, if st.disabled { 0.4 } else { 0.9 }),
            );
        }
        None => {
            let mut size = 14.0;
            while text_w(fonts, label, Face::Head, size) > r.w - 16.0 && size > 8.5 {
                size -= 0.5;
            }
            text_center_rect(fonts, label, Rect::new(r.x, r.y + dy, r.w, r.h), Face::Head, size, col);
        }
    }
}

// ---------------------------------------------------------------------------
// Меню
// ---------------------------------------------------------------------------

fn draw_menu(game: &Game, fonts: &Fonts, input: &InputFrame, layout: &Layout) {
    let pad = layout.extra;
    let bg = rgb(0x070C12);
    fill(0.0, -pad, LOGICAL_W, 142.0, bg);
    for i in 0..48 {
        let y = i as f32;
        fill(0.0, 142.0 - pad + y, LOGICAL_W, 1.0, with_a(bg, 1.0 - y / 48.0));
        fill(0.0, 606.0 + pad + y, LOGICAL_W, 1.0, with_a(bg, y / 48.0));
    }
    // Литеры и номер на одной базовой линии.
    let title_w = text_w(fonts, "FROSTLINE ", Face::Head, 64.0);
    let x = (LOGICAL_W - title_w - text_w(fonts, "09", Face::Head, 64.0)) * 0.5;
    text(fonts, "FROSTLINE", x, 91.0 - pad, Face::Head, 64.0, C_SNOW);
    text(fonts, "09", x + title_w, 91.0 - pad, Face::Head, 64.0, C_WARM);
    text_center(fonts, "L A S T   E X P R E S S", 270.0, 125.0 - pad, Face::Bold, 16.0, C_FROST);
    for i in 0..3 {
        let w = 100.0 - 20.0 * i as f32;
        let y = 113.0 - pad + 5.0 * i as f32;
        fill(165.0 - w, y, w, 2.0, C_BRASS);
        fill(375.0, y, w, 2.0, C_BRASS);
    }

    fill(0.0, 654.0 + pad, LOGICAL_W, 306.0, bg);
    let saved = game.book.saved.as_ref();
    let (title, detail) = if let Some(run) = saved {
        ("ПРОДОЛЖИТЬ", format!("{}   /   {}", tr(SECTOR_NAMES[run.sector()]), distance(run.distance())))
    } else {
        ("НОВЫЙ РЕЙС", "Выбрать локомотив и напарника".into())
    };
    button(fonts, layout.start, title, Some(&detail),
        BtnKind::Primary, C_BRASS, BtnStyle::new(input, layout.start, false));
    let journal = layout.journal(saved.is_some());
    for (r, label) in [(layout.help,"КАК ИГРАТЬ"), (layout.settings,"НАСТРОЙКИ"), (journal,"ЖУРНАЛ")] {
        button(fonts, r, label, None, BtnKind::Secondary, C_FROST, BtnStyle::new(input,r,false));
    }
    if saved.is_some() {
        button(fonts,layout.new_trip,"НОВЫЙ РЕЙС",None,BtnKind::Secondary,C_BRASS,BtnStyle::new(input,layout.new_trip,false));
    }
    if game.book.storage_error {
        text_center(fonts, "Нет доступа к хранилищу. Прогресс только в памяти.",270.0,930.0+pad,Face::Bold,14.0,C_ALARM);
        return;
    }
    let best = if game.best_m < 1.0 { "—".to_string() } else { distance(game.best_m) };
    text(fonts, &crate::i18n::loc!("РЕКОРД  {}", "BEST  {}", best), 26.0, 930.0 + pad, Face::Bold, 15.0, MUTED);
    text_right(fonts, &crate::i18n::loc!("ПОБЕДЫ  {}", "WINS  {}", game.wins), 514.0, 930.0 + pad, Face::Bold, 15.0, MUTED);
}

// ---------------------------------------------------------------------------
// Справка «Как играть»
// ---------------------------------------------------------------------------

const HELP: [(&str, &str); 6] = [
    ("УПРАВЛЕНИЕ", "Удерживай тягу для разгона. Круиз держит текущую скорость, до 30 км/ч задаёт 85. Педаль отменяет круиз. Экстренный тормоз действует до остановки. Нажми на поезд для гудка."),
    ("КОТЁЛ И ЭКИПАЖ", "Отпусти тягу, чтобы восстановить давление и сберечь уголь. Тепло ниже 20 снижает мораль. При нулевой морали или разрушении корпуса рейс закончится."),
    ("ЗАВАЛЫ И МОСТЫ", "Перед завалом снизь скорость до 35 км/ч для расчистки. От 40 км/ч таран повредит состав. На мосту держи лимит до схода хвоста. Перегрузка может обрушить пролёт."),
    ("ЧЕТЫРЕ СТАНЦИИ", "Перроны каждые 4 км. Остановись от 90 м до станции до 55 м за ней. Получишь уголь и запчасти. В мастерской выбери узел для ремонта. Пропуск станции стоит 6 морали."),
    ("ПОСЛЕДНИЙ КУПОЛ", "На последних 90 м держи не больше 40 км/ч. После 20 км бесконечный рейс продолжается на новом участке."),
    ("КЛАВИАТУРА", "W / D — тяга     S / A — тормоз     C — круиз     Пробел — экстренный тормоз     P — пауза     G — графика     M — звук"),
];

fn route_text(r: &crate::state::Run) -> String {
    if r.endless { format!("{} {}   {}", tr("ЭТАП"), r.laps + 1, distance(r.distance())) }
    else { format!("{} / 20 {}", distance(r.pos), tr("км")) }
}

fn eta(r: &crate::state::Run) -> String {
    if r.speed < 5.0 { return String::new(); }
    let speed = r.cruise.unwrap_or(r.speed);
    format!("≈ {}", fmt_time(3.6 * r.distance_to_target() / speed.max(1.0)))
}

fn next_sign(game: &Game) -> (String, Color) {
    let r = &game.run;
    let (name, dist, limit) = match game.ahead_info() {
        AheadInfo::OnBridge { limit, remaining, .. } => ("МОСТ", remaining, limit),
        AheadInfo::Ice { dist } => ("ЗАВАЛ", dist, 35.0),
        AheadInfo::Bridge { dist, limit } => ("МОСТ", dist, limit),
        AheadInfo::Station { dist, .. } => ("ПЕРРОН", dist, 0.0),
        AheadInfo::Dome { dist } => ("КУПОЛ", dist, 40.0),
        _ => return ("—".into(), MUTED),
    };
    let advice = if limit > 0.0 {
        format!("{limit:.0} {}",tr("КМ/Ч"))
    } else if dist > 450.0 { format!("85 {}",tr("КМ/Ч")) }
        else { tr("СТОП").into_owned() };
    (format!("{} {} · {}", tr(name), distance(dist), advice),
        if dist < 220.0 && r.speed > limit { C_WARM } else { C_FROST })
}

fn auxiliaries(game: &Game, f: &Fonts, input: &InputFrame, layout: &Layout) {
    let cruise = if let Some(speed) = game.run.cruise {
        format!("{}  {:.0}", tr("КРУИЗ"), speed)
    } else { tr("КРУИЗ").into_owned() };
    for (r, label, active, col) in [
        (layout.cruise, cruise.as_str(), game.run.cruise.is_some(), C_FROST),
        (layout.emergency, "ЭКСТР. ТОРМОЗ", game.run.emergency, C_ALARM),
    ] {
        let bg = if active { col } else if input.hover_in(r) { rgb(0x20323D) } else { rgb(0x101B24) };
        panel(r.x, r.y, r.w, r.h, bg, with_a(col, 0.32), col);
        text_center_rect(f, label, r, Face::Head, 19.0, if active { BLACK } else { col });
    }
}

fn draw_help(fonts: &Fonts, input: &InputFrame, _from: Screen) {
    let x = 36.0;
    text(fonts, "КАК ИГРАТЬ", x, 60.0, Face::Head, 34.0, C_SNOW);
    text_right(fonts, "FROSTLINE 09", 504.0, 58.0, Face::Head, 18.0, C_FROST);
    let sections = HELP;
    let mut y = 106.0;
    for (title, body) in sections {
        if title == "КЛАВИАТУРА" && crate::device().touch { continue; }
        text(fonts, title, x, y, Face::Bold, 16.0, C_WARM);
        let line = x + text_w(fonts, title, Face::Bold, 16.0) + 14.0;
        fill(line, y - 6.0, 504.0 - line, 1.0, rgb(0x28404C));
        y = draw_wrapped(fonts, body, x, y + 25.0, Face::Body, 16.0, C_SNOW, 468.0, 21.0) + 22.0;
    }
    button(fonts, HELP_CLOSE, "ПОНЯТНО", None, BtnKind::Primary, C_BRASS,
        BtnStyle::new(input, HELP_CLOSE, false));
}

// ---------------------------------------------------------------------------
// Приборы и маршрут
// ---------------------------------------------------------------------------

fn tone_color(tone: Tone) -> Color {
    match tone {
        Tone::Neutral => rgba(0x9FB8C4, 0.9),
        Tone::Frost => C_FROST,
        Tone::Brass => C_BRASS,
        Tone::Alarm => C_ALARM,
    }
}

fn draw_hud(game: &Game, fonts: &Fonts, input: &InputFrame, layout: &Layout) {
    let run = &game.run;
    let t = game.time;

    let station = game.screen == Screen::Station;
    let y = -layout.extra;
    let height = if station { 128.0 } else { HUD_H };
    fill(0.0, y, LOGICAL_W, height, rgb(0x070C12));
    text(fonts, "FROSTLINE", 14.0, y + 37.0, Face::Head, 23.0, C_SNOW);
    text(fonts, "09", 136.0, y + 37.0, Face::Head, 23.0, C_WARM);

    for (r, label, col) in [
        (layout.sound, if game.sound_on { "ЗВУК ВКЛ" } else { "ЗВУК ВЫКЛ" }, C_FROST),
        (layout.gfx, game.gfx.label(), C_WARM),
    ] {
        let bg = if input.hover_in(r) { rgb(0x233744) } else { rgb(0x12202A) };
        fill(r.x, r.y, r.w, r.h, bg);
        text_center_rect(fonts, label, r, Face::Bold, 16.0, col);
    }
    if !station {
        let r = layout.pause;
        fill(r.x, r.y, r.w, r.h, if input.hover_in(r) { rgb(0x294252) } else { rgb(0x172631) });
        for dx in [21.0, 32.0] {
            fill(r.x + dx, r.y + 14.0, 6.0, 18.0, C_SNOW);
        }
    }

    // ---- Плитки ресурсов ----
    struct Tile {
        label: &'static str,
        value: f32,
        ratio: f32,
        color: Color,
        danger: bool,
    }
    let coal_v = run.coal.clamp(0.0, COAL_MAX);
    let heat_v = run.heat.clamp(0.0, HEAT_MAX);
    let tiles = [
        Tile {
            label: "УГОЛЬ",
            value: coal_v,
            ratio: coal_v / COAL_MAX,
            color: if coal_v <= 15.0 { C_ALARM } else { C_BRASS },
            danger: coal_v <= 15.0,
        },
        Tile {
            label: "ЗАПЧАСТИ",
            value: run.parts.clamp(0.0, PARTS_MAX),
            ratio: run.parts.clamp(0.0, PARTS_MAX) / PARTS_MAX,
            color: C_SNOW,
            danger: run.parts < 1.0,
        },
        Tile {
            label: "ТЕПЛО",
            value: heat_v,
            ratio: heat_v / HEAT_MAX,
            color: if heat_v <= 20.0 { C_ALARM } else if heat_v <= 50.0 { C_BRASS } else { C_FROST },
            danger: heat_v <= 20.0,
        },
        Tile {
            label: "ДАВЛЕНИЕ",
            value: run.pressure.clamp(0.0, PRESSURE_MAX),
            ratio: run.pressure.clamp(0.0, PRESSURE_MAX) / PRESSURE_MAX,
            color: if run.pressure > 86.0 || run.pressure < 14.0 { C_ALARM } else { C_BRASS },
            danger: run.pressure > 86.0 || run.pressure < 14.0,
        },
        Tile {
            label: "МОРАЛЬ",
            value: run.morale.clamp(0.0, MORALE_MAX),
            ratio: run.morale.clamp(0.0, MORALE_MAX) / MORALE_MAX,
            color: if run.morale <= 28.0 { C_ALARM } else { C_FROST },
            danger: run.morale <= 28.0,
        },
    ];
    for (i, tile) in tiles.iter().enumerate() {
        let x = 12.0 + i as f32 * 104.0;
        let ty = y + if station { 77.0 } else { 59.0 };
        let blink = if tile.danger { 0.72 + 0.28 * (t * 6.0).sin().abs() } else { 1.0 };
        let col = if tile.danger { C_ALARM } else { tile.color };
        fill(x, ty, 100.0, 62.0, if tile.danger { rgb(0x321B21) } else { rgb(0x101B24) });
        text_center(fonts, tile.label, x + 50.0, ty + 18.0, Face::Bold, 14.0, MUTED);
        text_center(fonts, &format!("{:.0}", tile.value), x + 50.0, ty + 46.0, Face::Head, 27.0, col);
        pbar(x + 6.0, ty + 54.0, 88.0, 4.0, tile.ratio, with_a(col, blink), rgb(0x263743));
    }
    if station { return; }

    // Маршрут с четырьмя станциями и конечным перроном.
    let prog = (run.pos / TRACK_END).clamp(0.0, 1.0);
    let target = if run.next_station < 4 { "ДО СТАНЦИИ" } else { "ДО КУПОЛА" };
    let route = route_text(run);
    text(fonts, &route, 14.0, y + 142.0, Face::Bold, 14.0, C_SNOW);
    text_center(fonts, &eta(run), 264.0, y + 142.0, Face::Bold, 14.0, C_FROST);
    text_right(fonts, &format!("{}  {}", tr(target), distance(run.distance_to_target())), 526.0, y + 142.0, Face::Bold, 14.0, C_WARM);
    let line_y = y + 155.0;
    pbar(18.0, line_y - 2.0, 504.0, 4.0, prog, C_FROST, rgb(0x304353));
    for (idx, &st) in STATION_POS.iter().enumerate() {
        let sx = 18.0 + 504.0 * st / TRACK_END;
        let col = if idx == run.next_station { C_WARM } else if idx < run.next_station { C_FROST } else { MUTED };
        draw_circle(sx, line_y, 5.0, col);
        draw_circle(sx, line_y, 2.5, rgb(0x070C12));
    }
    for h in &run.hazards {
        if h.state == crate::state::HazardState::Active && h.kind == crate::state::HazardKind::IceDrift && h.pos > run.pos {
            let x = 18.0 + 504.0 * h.pos / TRACK_END;
            fill(x - 1.0, line_y - 4.0, 2.0, 8.0, C_FROST);
        }
    }
    let tx = 18.0 + 504.0 * prog;
    draw_triangle(vec2(tx - 5.0, line_y - 7.0), vec2(tx - 5.0, line_y + 7.0), vec2(tx + 7.0, line_y), C_WARM);

    let max_hull = run.max_hull().max(1.0);
    let ratio = run.hull / max_hull;
    let hull_col = if ratio <= 0.25 { C_ALARM } else if ratio <= 0.5 { C_WARM } else { C_FROST };
    text(fonts, "КОРПУС", 14.0, y + 181.0, Face::Bold, 13.0, MUTED);
    let damaged = run.faults_count();
    let width = if damaged > 0 { 230.0 } else { 350.0 };
    pbar(83.0, y + 173.0, width, 6.0, ratio, hull_col, rgb(0x263743));
    if damaged > 0 {
        text(fonts, &crate::i18n::loc!("ОТКАЗЫ   {}", "FAULTS   {}", damaged), 330.0, y + 181.0, Face::Bold, 15.0, C_WARM);
    }
    text_right(fonts, &format!("{:.0} / {:.0}", run.hull.max(0.0), max_hull), 526.0, y + 181.0, Face::Bold, 14.0, hull_col);

    let alert = game.alert();
    let ac = tone_color(alert.tone);
    let blink = if alert.blink { 0.65 + 0.35 * (t * 9.0).sin().abs() } else { 1.0 };
    fill(0.0, y + 190.0, LOGICAL_W, 30.0, with_a(ac, 0.1));
    fill(12.0, y + 202.0, 6.0, 6.0, with_a(ac, blink));
    let mut size = 16.0;
    while size > 12.0 && text_w(fonts, &alert.text, Face::Bold, size) > 500.0 {
        size -= 1.0;
    }
    text(fonts, &alert.text, 28.0, y + 210.0, Face::Bold, size, ac);
}

// ---------------------------------------------------------------------------
// Нижняя панель: спидометр и педали
// ---------------------------------------------------------------------------

fn ui_arc(cx: f32, cy: f32, r: f32, thick: f32, a0: f32, a1: f32, color: Color, seg: usize) {
    if a1 <= a0 {
        return;
    }
    let steps = ((seg as f32) * ((a1 - a0) / (std::f32::consts::TAU)).max(0.08)).ceil() as usize;
    let steps = steps.max(2);
    let mut prev = vec2(cx + (r - thick * 0.5) * a0.cos(), cy + (r - thick * 0.5) * a0.sin());
    for i in 1..=steps {
        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
        let cur = vec2(cx + (r - thick * 0.5) * a.cos(), cy + (r - thick * 0.5) * a.sin());
        draw_line(prev.x, prev.y, cur.x, cur.y, thick, color);
        prev = cur;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pedal(
    fonts: &Fonts,
    r: Rect,
    label: &str,
    sub: &str,
    key: &str,
    value: f32,
    accent: Color,
    active: bool,
    hovered: bool,
    enabled: bool,
) {
    let dim = if enabled { 1.0 } else { 0.42 };
    let mut bg = mixc(rgb(0x101923), accent, 0.055);
    if active {
        bg = mixc(bg, accent, 0.20);
    } else if hovered && enabled {
        bg = mixc(bg, accent, 0.10);
    }
    fill(r.x, r.y, r.w, r.h, with_a(bg, dim));
    // Верхний акцент 2px: ярко на нажатии, мягко на hover.
    if active && enabled {
        fill(r.x, r.y, r.w, 2.0, with_a(accent, 0.85));
    } else if hovered && enabled {
        fill(r.x, r.y, r.w, 2.0, with_a(accent, 0.40));
    }
    // Левый акцент 2px (на нажатии — 4px).
    fill(
        r.x,
        r.y,
        if active && enabled { 4.0 } else { 2.0 },
        r.h,
        with_a(accent, if enabled { 1.0 } else { 0.45 }),
    );
    if active && enabled {
        fill(r.x, r.y, r.w, r.h, rgba(0x000000, 0.10));
    }
    let dy = if active && enabled { 1.0 } else { 0.0 };
    let label_col = with_a(if active { WHITE } else { C_SNOW }, dim);
    text(fonts, label, r.x + 20.0, r.y + 39.0 + dy, Face::Head, if label.contains("20%") { 22.0 } else { 28.0 }, label_col);
    text(fonts, sub, r.x + 21.0, r.y + 64.0 + dy, Face::Body, 16.0, with_a(MUTED, dim));
    // Чип с клавишами.
    if !crate::device().touch {
    let kw = text_w(fonts, key, Face::Bold, 12.0) + 18.0;
    let kr = Rect::new(r.x + r.w - kw - 14.0, r.y + 14.0, kw, 24.0);
    fill(kr.x, kr.y, kr.w, kr.h, rgba(0x06090D, 0.88));
    fill(kr.x, kr.y, 2.0, kr.h, with_a(accent, 0.65));
    text_center_rect(
        fonts,
        key,
        Rect::new(kr.x + 2.0, kr.y, kr.w - 2.0, kr.h),
        Face::Bold,
        12.0,
        with_a(C_SNOW, 0.85 * dim),
    );
    }
    // Цифровой процент рядом с полосой.
    text_right(
        fonts,
        &format!("{:.0}%", value.clamp(0.0, 1.0) * 100.0),
        r.x + r.w - 14.0,
        r.y + 65.0,
        Face::Head,
        19.0,
        with_a(accent, dim),
    );
    // Плавная непрерывная шкала вместо сегментной.
    let bx = r.x + 20.0;
    let by = r.y + r.h - 21.0;
    let bw = r.w - 40.0;
    pbar(
        bx,
        by,
        bw,
        7.0,
        value,
        with_a(accent, 0.92 * dim),
        rgba(0x161F27, 0.96),
    );
}

fn draw_controls(game: &Game, fonts: &Fonts, input: &InputFrame, layout: &Layout) {
    let run = &game.run;
    let driving = game.screen == Screen::Driving && run.active_event.is_none();
    let pedals_enabled = driving && run.clearing.is_none();

    let pad = layout.extra;
    fill(0.0, 652.0 + pad, LOGICAL_W, 70.0, rgb(0x070C12));
    auxiliaries(game, fonts, input, layout);
    fill(0.0, PANEL_Y + pad, LOGICAL_W, LOGICAL_H - PANEL_Y, rgb(0x070C12));
    fill(0.0, PANEL_Y + pad, LOGICAL_W, 1.0, rgb(0x354B59));
    fill(12.0, 722.0 + pad, 246.0, 224.0, rgb(0x101B24));

    let cx = 135.0;
    let cy = 804.0 + pad;
    let r = 71.0;
    let a0 = 2.45f32;
    let a1 = 3.0 * std::f32::consts::PI - a0;
    let speed_max = 160.0f32;
    let v01 = (run.speed / speed_max).clamp(0.0, 1.0);
    ui_arc(cx, cy, r, 5.0, a0, a1, rgba(0x1B252D, 0.98), 40);
    // Заполненная часть дуги: мороз -> латунь к высоким скоростям.
    if v01 > 0.004 {
        let col = if v01 > 0.72 { C_BRASS } else { C_FROST };
        ui_arc(cx, cy, r, 5.0, a0, a0 + (a1 - a0) * v01, col, 40);
        let ha = a0 + (a1 - a0) * v01;
        fill(cx + (r - 3.5) * ha.cos() - 2.0, cy + (r - 3.5) * ha.sin() - 2.0, 4.0, 4.0, mixc(col, WHITE, 0.45));
    }
    // Деления и подписи.
    for k in 0..=16 {
        let f = k as f32 / 16.0;
        let a = a0 + (a1 - a0) * f;
        let major = k % 4 == 0;
        let r0 = if major { r - 10.0 } else { r - 6.5 };
        let r1 = r - 3.2;
        draw_line(cx + r0 * a.cos(), cy + r0 * a.sin(), cx + r1 * a.cos(), cy + r1 * a.sin(), if major { 1.6 } else { 1.0 }, if f <= v01 { rgba(0xDCEBF2, 0.85) } else { rgba(0x6D8593, 0.65) });
        if major {
            let lr = r - 22.0;
            let label = format!("{}", k * 10);
            let lx = cx + lr * a.cos();
            let ly = cy + lr * a.sin() + 2.6;
            text_center(fonts, &label, lx, ly, Face::Bold, 11.0, MUTED);
        }
    }
    // Стрелка.
    let na = a0 + (a1 - a0) * v01;
    let nx = cx + (r - 31.0) * na.cos();
    let ny = cy + (r - 31.0) * na.sin();
    draw_line(cx, cy, nx, ny, 2.2, if v01 > 0.72 { C_BRASS } else { C_WARM });
    draw_circle(cx, cy, 5.0, rgb(0x0B1116));
    draw_circle(cx, cy, 3.2, rgb(0x2C3D48));
    draw_circle(cx, cy, 1.6, if v01 > 0.72 { C_BRASS } else { C_WARM });

    // Цифровая скорость.
    let spd_col = if v01 > 0.72 { C_BRASS } else { C_SNOW };
    let spd_s = format!("{:.0}", run.speed.max(0.0));
    text_center(fonts, &spd_s, cx, 864.0 + pad, Face::Head, 38.0, spd_col);
    text_center(fonts, "КМ/Ч", cx, 882.0 + pad, Face::Bold, 14.0, C_FROST);
    fill(24.0, 890.0 + pad, 222.0, 1.0, rgb(0x304353));

    // Уклон.
    let grade = game.track.grade(run.pos);
    let (slope_txt, slope_col) = if grade > 0.006 {
        (crate::i18n::loc!("ПОДЪЁМ +{:.1}%", "UP +{:.1}%", grade * 100.0), C_BRASS)
    } else if grade < -0.006 {
        (crate::i18n::loc!("СПУСК -{:.1}%", "DOWN -{:.1}%", -grade * 100.0), C_FROST)
    } else {
        ("РОВНО".to_string(), rgba(0xBFD2DC, 0.9))
    };
    text(fonts, "УКЛОН", 24.0, 911.0 + pad, Face::Bold, 14.0, MUTED);
    text_right(fonts, &slope_txt, 246.0, 911.0 + pad, Face::Bold, 15.0, slope_col);

    // Впереди.
    let (ahead_txt, ahead_col) = next_sign(game);
    let mut ahead_size = 16.0;
    while text_w(fonts, &ahead_txt, Face::Bold, ahead_size) > 222.0 && ahead_size > 10.0 {
        ahead_size -= 1.0;
    }
    text_center(fonts, &ahead_txt, cx, 934.0 + pad, Face::Bold, ahead_size, ahead_col);

    let brake_down = pedals_enabled && (run.emergency || input.brake_key || input.down_in(layout.brake) || game.pedal_brake);
    let boost_down = pedals_enabled && !brake_down && (input.boost_key || input.down_in(layout.boost) || game.pedal_boost);
    let boost_hover = pedals_enabled && input.hover_in(layout.boost);
    let brake_hover = pedals_enabled && input.hover_in(layout.brake);
    let stopping = game.stopping_distance();
    let thrust = if run.broken(crate::consist::Fault::Engine) {
        "Тяга −14%".to_string()
    } else if run.lesson == 1 {
        "Удерживай".to_string()
    } else {
        crate::i18n::loc!("Уголь  {:.2} / с", "Coal  {:.2} / s", run.coal_rate())
    };
    let stopping = crate::i18n::loc!("До остановки  {:.0} м", "Stop in  {:.0} m", stopping.ceil());
    draw_pedal(
        fonts,
        layout.boost,
        "ТЯГА",
        &thrust,
        "W / D",
        run.throttle,
        C_BRASS,
        boost_down,
        boost_hover,
        pedals_enabled,
    );
    draw_pedal(
        fonts,
        layout.brake,
        if run.broken(crate::consist::Fault::Brakes) { "ТОРМОЗ −20%" } else { "ТОРМОЗ" },
        &stopping,
        "S / A",
        run.brake,
        C_ALARM,
        brake_down,
        brake_hover,
        pedals_enabled,
    );

    // Если идёт расчистка — поверх педалей индикатор процесса.
    if let Some(rem) = run.clearing {
        let prog = 1.0 - (rem / run.clearing_total.max(0.1)).clamp(0.0, 1.0);
        fill(268.0, 802.0 + pad, 260.0, 64.0, rgba(0x0A0E14, 0.88));
        fill(268.0, 802.0 + pad, 2.0, 64.0, C_BRASS);
        text_center(fonts, "РАСЧИСТКА ЗАВАЛА", 398.0, 826.0 + pad, Face::Head, 15.0, C_BRASS);
        pbar(291.0, 842.0 + pad, 214.0, 6.0, prog, C_BRASS, rgba(0x161F27, 0.96));
    }
}
// ---------------------------------------------------------------------------
// Станция: ремонт, обогрев, улучшения, отправление
// ---------------------------------------------------------------------------

fn section_label(fonts: &Fonts, label: &str, x: f32, y: f32, x_end: f32, color: Color) {
    text(fonts, label, x, y, Face::Bold, 15.0, color);
    let w = text_w(fonts, label, Face::Bold, 15.0);
    let lx = x + w + 10.0;
    if lx < x_end {
        fill(lx, y - 3.0, x_end - lx, 1.0, rgba(0x2C3540, 0.85));
        fill(lx, y - 4.0, 22.0, 3.0, with_a(color, 0.85));
    }
}

fn draw_station(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let idx = run
        .docked_at
        .unwrap_or_else(|| run.next_station.saturating_sub(1))
        .min(4);



    // --- Шапка станции ---
    let info = ST_INFO;
    panel(info.x, info.y, info.w, info.h, rgb(0x080D12), rgba(0x2C3540, 0.95), C_FROST);

    // Левая колонка: станция, название, прогресс.
    let left_x = info.x + 18.0;
    let left_w = 246.0;
    let head = crate::i18n::loc!("СТАНЦИЯ {} / 4 · {}", "STATION {} / 4 · {}", idx + 1, tr(SECTOR_NAMES[idx]));
    let mut head_size = 12.0;
    if text_w(fonts, &head, Face::Bold, head_size) > left_w {
        head_size = 10.0;
    }
    text(fonts, &head, left_x, info.y + 21.0, Face::Bold, head_size, C_FROST);
    let name = STATION_NAMES[idx];
    let mut name_size = 26.0;
    while text_w(fonts, name, Face::Head, name_size) > left_w && name_size > 15.0 {
        name_size -= 0.5;
    }
    text(fonts, name, left_x, info.y + 52.0, Face::Head, name_size, C_SNOW);
    let nw = text_w(fonts, name, Face::Head, name_size);
    fill(left_x, info.y + 59.0, nw.min(left_w), 2.0, C_BRASS);
    let sub_left = if idx == 4 {
        "ФИНАЛЬНЫЙ ПЕРРОН · КОНЕЦ МАРШРУТА".to_string()
    } else {
        crate::i18n::loc!("ПУТЬ {} · ЕЩЁ {}", "{} DOWN · {} LEFT", distance(run.pos), distance(TRACK_END - run.pos)
        )
    };
    text(fonts, &sub_left, left_x, info.y + 76.0, Face::Bold, 11.0, MUTED);
    let bonus = ["Депо   +8 угля", "Цех   +15 корпуса", "Котельная   +15 тепла", "Ночлег   +10 морали", "Последний Купол"];
    text(fonts, bonus[idx], left_x, info.y+96.0,Face::Bold,14.0,C_WARM);
    let rx = info.x + info.w - 16.0;
    let lx = info.x + 284.0;
    fill(lx - 10.0, info.y + 10.0, 1.0, info.h - 20.0, rgb(0x28404C));
    text(fonts, "+28 угля   +2 запчасти   +6 морали", lx, info.y + 21.0, Face::Bold, 12.0, C_WARM);
    let max_hull = run.max_hull().max(1.0);
    let hull_r = (run.hull / max_hull).clamp(0.0, 1.0);
    let hull_col = if hull_r <= 0.35 { C_ALARM } else if hull_r <= 0.6 { C_BRASS } else { C_FROST };
    text(fonts, "КОРПУС", lx, info.y + 43.0, Face::Bold, 12.0, rgba(0xBFD2DC, 0.85));
    text_right(fonts, &format!("{:.0} / {:.0}", run.hull.max(0.0), max_hull), rx, info.y + 43.0, Face::Head, 14.0, hull_col);
    pbar(lx, info.y + 49.0, rx - lx, 6.0, hull_r, with_a(hull_col, 0.9), rgba(0x151E25, 0.96));
    let next_txt = if idx < 4 {
        format!("{} · {}", tr(STATION_NAMES[idx + 1]), distance(STATION_POS[idx + 1] - run.pos))
    } else {
        "ПОСЛЕДНИЙ КУПОЛ".to_string()
    };
    text(fonts, "ДАЛЕЕ", lx, info.y + 73.0, Face::Bold, 11.0, MUTED);
    text(fonts, &next_txt, lx, info.y + 92.0, Face::Bold, 12.0, C_SNOW);

    // --- Обслуживание ---
    section_label(fonts, "ОБСЛУЖИВАНИЕ", 24.0, 306.0, 516.0, C_BRASS);

    let broken = run.faults_count();
    let repair_block = if broken > 0 { None } else { game.repair_block() };
    let repair_sub = if broken > 0 {
        crate::i18n::loc!("Повреждено узлов   {}", "Damaged components   {}", broken)
    } else { repair_block
        .map(|s| s.to_string())
        .unwrap_or_else(|| "+30 корпуса за 1 запчасть".to_string()) };
    button(
        fonts,
        ST_REPAIR,
        if broken > 0 { "МАСТЕРСКАЯ" } else { "РЕМОНТ КОРПУСА" },
        Some(&repair_sub),
        BtnKind::Secondary,
        C_FROST,
        BtnStyle::new(input, ST_REPAIR, repair_block.is_some()),
    );

    let warm_block = game.warm_block();
    let warm_sub = warm_block
        .map(|s| s.to_string())
        .unwrap_or_else(|| "+26 тепла за 10 угля".to_string());
    button(
        fonts,
        ST_WARM,
        "ОБОГРЕВ ВАГОНОВ",
        Some(&warm_sub),
        BtnKind::Secondary,
        C_BRASS,
        BtnStyle::new(input, ST_WARM, warm_block.is_some()),
    );

    // --- Улучшения ---
    section_label(fonts, "УЛУЧШЕНИЯ · ДЕЙСТВУЮТ ДО КОНЦА РЕЙСА", 24.0, 418.0, 516.0, C_BRASS);

    for (i, id) in UPGRADE_ORDER.iter().enumerate() {
        let id = *id;
        let row = station_upgrade_row(i);
        let def = upgrade_def(id);
        let level = run.upgrade_level(id);
        let maxed = level >= def.max_level;
        let block = game.upgrade_block(id);
        let can = block.is_none();
        let accent = if maxed {
            C_FROST
        } else if can {
            C_BRASS
        } else {
            rgba(0x4C5D69, 0.95)
        };

        // Подложка строки: полупрозрачный уголь + левый акцент 2px.
        fill(row.x, row.y, row.w, row.h, rgba(0x0A0E14, 0.82));
        fill(row.x, row.y, 2.0, row.h, with_a(accent, 0.9));
        if can {
            fill(row.x, row.y, row.w, 1.0, rgba(0xFFFFFF, 0.045));
        }

        // Название.
        text(fonts, def.name, row.x + 18.0, row.y + 27.0, Face::Head, 18.0, if maxed { mixc(C_SNOW, C_FROST, 0.35) } else { C_SNOW });
        let name_w = text_w(fonts, def.name, Face::Head, 18.0);
        // Пипсы уровня: лаконичные плашки без обводки.
        let pips_x = row.x + 18.0 + name_w + 12.0;
        for k in 0..def.max_level {
            let px = pips_x + k as f32 * 17.0;
            fill(px, row.y + 20.0, 14.0, 5.0, if k < level { C_BRASS } else { rgba(0x1A242C, 0.95) });
            if k < level {
                fill(px, row.y + 20.0, 14.0, 1.5, rgba(0xFFE7BE, 0.45));
            }
        }
        text(
            fonts,
            &crate::i18n::loc!("УР. {}/{}", "LV. {}/{}", level, def.max_level),
            pips_x + def.max_level as f32 * 17.0 + 4.0,
            row.y + 26.0,
            Face::Bold,
            13.0,
            if maxed { C_FROST } else { rgba(0xBFD2DC, 0.85) },
        );

        // Эффект.
        let fx = row.x + 18.0;
        let fx_size = (316.0 * 16.0 / text_w(fonts, def.effect, Face::Body, 16.0)).min(16.0);
        text(fonts, def.effect, fx, row.y + 46.0, Face::Body, fx_size, rgba(0xC6D6DE, 0.88));

        // Цена.
        let cost_txt = crate::i18n::loc!("ЦЕНА: {} ЗАПЧ. + {} УГЛЯ", "COST · {} PARTS + {} COAL", def.parts as i32, def.coal as i32);
        let cost_col = if maxed {
            rgba(0x7F95A3, 0.55)
        } else if can {
            C_BRASS
        } else {
            C_ALARM
        };
        text(fonts, &cost_txt, fx, row.y + 65.0, Face::Bold, 14.0, cost_col);

        // Статус.
        let (status_txt, status_col) = match block {
            Some(b) if maxed => (b, rgba(0x52A5B8, 0.75)),
            Some(b) => (b, C_ALARM),
            None => ("ДОСТУПНО К УСТАНОВКЕ", rgba(0x52A5B8, 0.95)),
        };
        fill(fx, row.y + 76.0, 4.0, 4.0, with_a(status_col, 0.95));
        text(fonts, status_txt, fx + 9.0, row.y + 83.0, Face::Bold, 13.0, status_col);

        // Кнопка.
        let br = station_upgrade_btn(i);
        let st = BtnStyle::new(input, br, block.is_some());
        let sub = if can {
            Some(crate::i18n::loc!("До ур. {}", "To level {}", level + 1))
        } else {
            None
        };
        let label = if maxed {
            "МАКСИМУМ"
        } else if can {
            "УЛУЧШИТЬ"
        } else {
            "НЕДОСТУПНО"
        };
        small_button(fonts, br, label, sub.as_deref(), if maxed { C_FROST } else { C_BRASS }, st);
    }

    // --- Отправление ---
    text_center(
        fonts,
        if broken > 0 { "Ремонт узлов доступен в мастерской" } else { "Состав готов к отправлению" },
        270.0,
        846.0,
        Face::Bold,
        15.0,
        rgba(0x7F99A7, 0.82),
    );
    button(
        fonts,
        ST_DEPART,
        "ОТПРАВИТЬСЯ В ПУТЬ",
        if crate::device().touch { None } else { Some("Продолжить рейс · Enter") },
        BtnKind::Primary,
        C_BRASS,
        BtnStyle::new(input, ST_DEPART, false),
    );
}

// ---------------------------------------------------------------------------
// Модалка события
// ---------------------------------------------------------------------------

fn draw_event_modal(game: &Game, fonts: &Fonts, input: &InputFrame, ev_idx: usize) {
    let ev = &EVENTS[ev_idx.min(EVENTS.len() - 1)];
    let layout = event_layout(fonts, game, ev_idx);
    let accent = tone_color(events::tone_of(ev.kind));
    let card = layout.card;
    let inner_x = card.x + 22.0;
    let inner_w = card.w - 44.0;

    // Карточка: полупрозрачная подложка rgba(10,14,20,0.82) + тонкий акцент.
    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), accent);
    fill(card.x, card.y, card.w, 2.0, with_a(accent, 0.85));

    // Бейдж типа события: лёгкая подложка с левым акцентом 2px.
    let badge_label = ev.kind.label();
    let bw = text_w(fonts, badge_label, Face::Bold, 12.0) + 22.0;
    let badge = Rect::new(inner_x, card.y + 20.0, bw, 20.0);
    fill(badge.x, badge.y, badge.w, badge.h, with_a(accent, 0.14));
    fill(badge.x, badge.y, 2.0, badge.h, accent);
    text_center_rect(
        fonts,
        badge_label,
        Rect::new(badge.x + 4.0, badge.y, badge.w - 4.0, badge.h),
        Face::Bold,
        12.0,
        accent,
    );
    text_right(
        fonts,
        &format!("{} · {}", tr(ev.kind.tag()), distance(events::marker(&game.run, ev_idx))),
        card.x + card.w - 22.0,
        card.y + 34.0,
        Face::Bold,
        11.0,
        MUTED,
    );
    // Заголовок.
    let mut t_size = 24.0;
    while text_w(fonts, ev.title, Face::Head, t_size) > inner_w && t_size > 16.0 {
        t_size -= 0.5;
    }
    text(fonts, ev.title, inner_x, layout.title_y, Face::Head, t_size, C_SNOW);
    fill(inner_x, card.y + 82.0, inner_w, 1.0, rgba(0xFFFFFF, 0.07));
    fill(inner_x, card.y + 81.0, 42.0, 2.0, accent);

    // Текст события.
    let _ = draw_para(fonts, ev.body, inner_x, layout.body_y - 16.0, Face::Body, 16.0, 21.0, rgba(0xD5E2E9, 0.90), inner_w);

    // Варианты ответа: крупные тактильные блоки с откликом на hover/press.
    let tw = inner_w - if crate::device().touch { 38.0 } else { 66.0 };
    for (i, ch) in ev.choices.iter().enumerate() {
        let r = layout.choices[i];
        let blocked = ch.need.map_or(false, |req| !req.met(&game.run));
        let hovered = !blocked && input.hover_in(r);
        let pressed = !blocked && input.down_in(r);
        let ch_accent = if blocked { rgba(0x56646F, 0.9) } else { accent };

        // Фон варианта: полупрозрачная подложка + цветовой код типа события.
        let mut bg = rgb(0x15232E);
        if blocked {
            bg = rgba(0x070A0E, 0.66);
        } else if pressed {
            bg = mixc(bg, rgb(0x000000), 0.34);
        } else if hovered {
            bg = mixc(bg, accent, 0.14);
        }
        fill(r.x, r.y, r.w, r.h, bg);
        if hovered {
            // Отклик наведения: верхний акцент 2px и утолщённый левый акцент.
            fill(r.x, r.y, r.w, 2.0, with_a(accent, 0.85));
            fill(r.x, r.y, 4.0, r.h, accent);
        } else {
            fill(r.x, r.y, 2.0, r.h, ch_accent);
            fill(r.x, r.y, r.w, 1.0, rgba(0xFFFFFF, 0.04));
        }

        let dy = if pressed { 1.0 } else { 0.0 };

        if !crate::device().touch {
        let kr = Rect::new(r.x + 14.0, r.y + 10.0 + dy, 22.0, 19.0);
        fill(kr.x, kr.y, kr.w, kr.h, rgba(0x06090D, 0.90));
        fill(kr.x, kr.y, 2.0, kr.h, with_a(ch_accent, 0.85));
        text_center_rect(
            fonts,
            &format!("{}", i + 1),
            Rect::new(kr.x + 2.0, kr.y, kr.w - 2.0, kr.h),
            Face::Bold,
            10.5,
            if blocked { rgba(0x93A5B0, 0.5) } else { mixc(accent, WHITE, 0.25) },
        );

        }
        // Тексты варианта.
        let tx = r.x + if crate::device().touch { 18.0 } else { 46.0 };
        let label_col = if blocked {
            MUTED
        } else if hovered {
            WHITE
        } else {
            C_SNOW
        };
        let mut top = r.y + 8.0 + dy;
        top = draw_para(fonts, ch.label, tx, top, Face::Bold, 17.0, 22.0, label_col, tw);
        top += 2.0;
        top = draw_para(
            fonts,
            ch.hint,
            tx,
            top,
            Face::Body,
            16.0,
            18.0,
            if blocked { MUTED } else { rgba(0xA9BFCA, 0.86) },
            tw,
        );
        top += 3.5;
        if let Some(req) = ch.need {
            let req_col = if blocked { C_ALARM } else { mixc(C_FROST, WHITE, 0.1) };
            let req_txt = if blocked {
                crate::i18n::loc!("УСЛОВИЕ: {} · НЕ ВЫПОЛНЕНО", "{} · NOT MET", req.label().to_uppercase())
            } else {
                crate::i18n::loc!("УСЛОВИЕ: {} · ВЫПОЛНЕНО", "{} · MET", req.label().to_uppercase())
            };
            text(fonts, &req_txt, tx, top + 12.0, Face::Bold, 12.0, req_col);
            top += 17.0;
        }
        // Последствия выбора: [-15 УГОЛЬ | +20 ТЕПЛО] с цветовой кодировкой.
        let _ = draw_preview_lines(fonts, &ch.effect, blocked, tx, top, tw);

        if hovered {
            // Лаконичная стрелка-указатель справа.
            let cx = r.x + r.w - 22.0;
            let cy = r.y + r.h * 0.5 + dy;
            draw_triangle(
                vec2(cx, cy - 5.0),
                vec2(cx, cy + 5.0),
                vec2(cx + 6.5, cy),
                with_a(accent, 0.95),
            );
        }
    }

    text_center(
        fonts,
        if crate::device().touch { "Выбери действие" } else { "Нажми на вариант или выбери его цифрой" },
        card.x + card.w * 0.5,
        layout.footer_y,
        Face::Bold,
        13.0,
        rgba(0x8FA8B5, 0.72),
    );
}

// ---------------------------------------------------------------------------
// Пауза
// ---------------------------------------------------------------------------

fn draw_pause(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let card = Rect::new(46.0, 212.0, 448.0, 524.0);
    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), C_FROST);
    fill(card.x, card.y, card.w, 2.0, C_FROST);

    // Заголовок.
    text_center(fonts, "ПАУЗА", 270.0, 262.0, Face::Head, 34.0, C_SNOW);
    text_center(
        fonts,
        &format!("{}   /   {}", distance(run.distance()), tr(SECTOR_NAMES[run.sector()])),
        270.0,
        296.0,
        Face::Bold,
        14.0,
        rgba(0x9FB8C4, 0.85),
    );

    button(
        fonts,
        PAUSE_RESUME,
        "ПРОДОЛЖИТЬ РЕЙС",
        None,
        BtnKind::Primary,
        C_BRASS,
        BtnStyle::new(input, PAUSE_RESUME, false),
    );
    button(
        fonts,
        PAUSE_HELP,
        "КАК ИГРАТЬ",
        None,
        BtnKind::Secondary,
        C_FROST,
        BtnStyle::new(input, PAUSE_HELP, false),
    );
    button(
        fonts,
        PAUSE_RESTART,
        "НОВЫЙ РЕЙС",
        None,
        BtnKind::Secondary,
        C_BRASS,
        BtnStyle::new(input, PAUSE_RESTART, false),
    );
    button(
        fonts,
        PAUSE_MENU,
        "СОХРАНИТЬ И ВЫЙТИ",
        None,
        BtnKind::Danger,
        C_ALARM,
        BtnStyle::new(input, PAUSE_MENU, false),
    );
    button(fonts, PAUSE_OPTIONS, "НАСТРОЙКИ",None,BtnKind::Secondary,C_FROST,BtnStyle::new(input,PAUSE_OPTIONS,false));
    let note = if game.book.storage_error { "Запись недоступна. Рейс останется в памяти." } else { "Прогресс сохранён на устройстве" };
    text_center(fonts,note,270.0,710.0,Face::Bold,16.0,MUTED);
}

// ---------------------------------------------------------------------------
// Итоги рейса
// ---------------------------------------------------------------------------

fn fmt_time(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn outcome_tile(fonts: &Fonts, r: Rect, label: &str, value: &str, accent: Color) {
    fill(r.x, r.y, r.w, r.h, rgb(0x12202B));
    fill(r.x, r.y, 2.0, r.h, with_a(accent, 0.85));
    fill(r.x, r.y, r.w, 1.0, rgba(0xFFFFFF, 0.04));
    text(fonts, label, r.x + 11.0, r.y + 20.0, Face::Bold, 12.0, MUTED);
    let mut vsize = 24.0;
    while text_w(fonts, value, Face::Head, vsize) > r.w - 20.0 && vsize > 10.0 {
        vsize -= 0.5;
    }
    text(fonts, value, r.x + 11.0, r.y + 50.0, Face::Head, vsize, accent);
}

fn draw_outcome(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let outcome = run.outcome.unwrap_or(Outcome::Defeat(DefeatReason::Hull));
    let victory = outcome.is_victory();
    let accent = if victory { C_BRASS } else { C_ALARM };
    let t = game.time;

    let card = Rect::new(32.0, 214.0, 476.0, 652.0);
    let inner_x = card.x + 24.0;
    let inner_w = card.w - 48.0;

    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), accent);
    fill(card.x, card.y, card.w, 2.0, with_a(accent, 0.85));

    // Верхняя строка.
    let tag = if victory { "РЕЙС ЗАВЕРШЁН · ПОБЕДА" } else { "РЕЙС ЗАВЕРШЁН · ПОРАЖЕНИЕ" };
    text(fonts, tag, inner_x, card.y + 32.0, Face::Bold, 12.0, accent);
    text_right(fonts, "FROSTLINE 09", card.x + card.w - 24.0, card.y + 32.0, Face::Bold, 12.0, rgba(0x7F99A7, 0.85));

    // Заголовок.
    let (title, story) = run.ending();
    let mut t_size = 31.0;
    while text_w(fonts, &title, Face::Head, t_size) > inner_w && t_size > 16.0 {
        t_size -= 1.0;
    }
    text(fonts, &title, inner_x, card.y + 76.0, Face::Head, t_size, if victory { C_SNOW } else { rgb(0xF4DAD8) });
    fill(inner_x, card.y + 90.0, inner_w, 1.0, rgba(0xFFFFFF, 0.07));
    fill(inner_x, card.y + 89.0, 56.0, 2.0, accent);

    // Описание.
    let body_end = draw_para(
        fonts,
        story,
        inner_x,
        card.y + 100.0,
        Face::Body,
        16.0,
        21.0,
        rgba(0xD3E0E7, 0.90),
        inner_w,
    );

    // ---- Плитки статистики ----
    let stats_y = (card.y + 206.0).max(body_end + 14.0);
    let gap = 7.0;
    let tile_w = (inner_w - gap * 2.0) / 3.0;
    let tile_h = 64.0;
    let max_hull = run.max_hull().max(1.0);
    let tiles_top: [(&str, String, Color); 3] = [
        ("ПРОЙДЕНО", distance(run.distance()), C_FROST),
        ("ВРЕМЯ В ПУТИ", fmt_time(run.time), C_SNOW),
        ("СТЫКОВКИ", format!("{}/{}", run.stations_docked,4*(run.laps+1)), C_FROST),
    ];
    let tiles_bot: [(&str, String, Color); 3] = [
        ("КОРПУС", format!("{:.0}/{:.0}", run.hull.max(0.0), max_hull), if run.hull / max_hull <= 0.35 { C_ALARM } else { C_FROST }),
        ("МОРАЛЬ", format!("{:.0}", run.morale.clamp(0.0, MORALE_MAX)), if run.morale <= 28.0 { C_ALARM } else { C_BRASS }),
        ("РЕКОРД", distance(game.best_m), C_BRASS),
    ];
    for (row_i, tiles) in [tiles_top, tiles_bot].iter().enumerate() {
        for (i, (label, value, col)) in tiles.iter().enumerate() {
            let r = Rect::new(
                inner_x + i as f32 * (tile_w + gap),
                stats_y + row_i as f32 * (tile_h + 6.0),
                tile_w,
                tile_h,
            );
            outcome_tile(fonts, r, label, value, *col);
        }
    }

    // ---- Схема маршрута ----
    let route_y = stats_y + tile_h * 2.0 + 6.0 + 26.0;
    text(fonts, "МАРШРУТ", inner_x, route_y - 12.0, Face::Bold, 12.0, rgba(0x8FA8B5, 0.85));
    let line_x0 = inner_x + 18.0;
    let line_x1 = inner_x + inner_w - 18.0;
    let line_y = route_y + 8.0;
    fill(line_x0, line_y - 1.0, line_x1 - line_x0, 2.0, rgb(0x1C2730));
    let pos01 = (run.pos / TRACK_END).clamp(0.0, 1.0);
    fill(line_x0, line_y - 1.0, (line_x1 - line_x0) * pos01, 2.0, with_a(accent, 0.9));
    for (i, &st) in STATION_POS.iter().enumerate() {
        let sx = line_x0 + (line_x1 - line_x0) * (st / TRACK_END);
        let reached = run.pos + 1.0 >= st;
        let is_dome = i == 4;
        let size = if is_dome { 5.0 } else { 4.0 };
        fill(sx - size, line_y - size + 1.0, size * 2.0, size * 2.0 - 2.0, if reached { accent } else { rgba(0x1A242C, 0.95) });
        let lbl = if is_dome { "КУПОЛ".to_string() } else { format!("{} {}", (i + 1) * 4, tr("км")) };
        let lbl_col = if reached { with_a(accent, 0.95) } else { rgba(0x708896, 0.8) };
        text_center(fonts, &lbl, sx, line_y + 23.0, Face::Bold, 11.0, lbl_col);
    }
    let mx = line_x0 + (line_x1 - line_x0) * pos01;
    fill(mx - 1.0, line_y - 7.0, 2.0, 14.0, C_WARM);
    draw_triangle(vec2(mx, line_y - 12.0), vec2(mx - 4.0, line_y - 18.0), vec2(mx + 4.0, line_y - 18.0), C_WARM);

    // ---- Новый рекорд / победы ----
    let note_y = route_y + 44.0;
    if run.new_record && run.distance() > 1.0 {
        let pulse = 0.72 + 0.28 * (t * 4.0).sin().abs();
        let nr = Rect::new(inner_x, note_y, inner_w, 26.0);
        fill(nr.x, nr.y, nr.w, nr.h, rgba(0x0A0E14, 0.82));
        fill(nr.x, nr.y, 2.0, nr.h, with_a(C_BRASS, pulse));
        fill(nr.x, nr.y, nr.w, 1.0, rgba(0xE29A3B, 0.22 * pulse));
        text_center_rect(fonts, &crate::i18n::loc!("НОВЫЙ РЕКОРД ДАЛЬНОСТИ · {}", "NEW DISTANCE RECORD · {}", distance(run.distance())), nr, Face::Bold, 13.0, C_BRASS);
    } else {
        text_center(
            fonts,
            &crate::i18n::loc!("РЕКОРД {} · ПОБЕДЫ {}", "BEST {} · WINS {}", distance(game.best_m), game.wins),
            card.x + card.w * 0.5,
            note_y + 17.0,
            Face::Bold,
            12.0,
            rgba(0x8FA8B5, 0.85),
        );
    }

    if game.book.new_badges != 0 {
        text_center(fonts, &crate::i18n::loc!("Новые достижения в журнале   +{}", "New logbook achievements   +{}",game.book.new_badges.count_ones()),
            270.0,673.0,Face::Bold,14.0,C_FROST);
    }
    button(
        fonts,
        OUT_NEW,
        "НОВЫЙ РЕЙС",
        None,
        BtnKind::Primary,
        C_BRASS,
        BtnStyle::new(input, OUT_NEW, false),
    );
    button(
        fonts,
        OUT_MENU,
        "В МЕНЮ",
        None,
        BtnKind::Secondary,
        C_FROST,
        BtnStyle::new(input, OUT_MENU, false),
    );
    button(
        fonts,
        OUT_HELP,
        "КАК ИГРАТЬ",
        None,
        BtnKind::Ghost,
        C_FROST,
        BtnStyle::new(input, OUT_HELP, false),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_controls_follow_screen_edges() {
        for pad in [0.0, 60.0, 105.0, 120.0, 160.0] {
            let layout = Layout::new(pad);
            assert_eq!(layout.pause.y + pad, 6.0);
            assert_eq!(layout.brake.bottom(), LOGICAL_H + pad - 14.0);
            assert!(layout.boost.bottom() < layout.brake.y);
            assert!(layout.start.bottom() < layout.help.y);
            assert!(layout.settings.bottom() < layout.history.y);
            assert!(layout.new_trip.right() < layout.journal(true).x);
            assert_eq!(layout.journal(false).right(),layout.start.right());
        }
    }
}
