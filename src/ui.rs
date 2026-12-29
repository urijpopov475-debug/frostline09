//! FROSTLINE 09: LAST EXPRESS — интерфейс, HUD, меню, станция, события.
//!
//! Весь UI рисуется в логических координатах 540x960 поверх сцены.
//! Стиль: тактический минимализм (Frostpunk 2): полупрозрачные подложки
//! rgba(10, 14, 20, 0.82), тонкие левые/верхние акценты 2px, лаконичные
//! прогресс-бары и крупные тактильные кнопки. Без рамок со всех сторон,
//! скруглений и декоративного шума.

use macroquad::prelude::*;

use crate::audio::Cue;
use crate::events::{self, EVENTS};
use crate::render::{
    mixc, rgb, rgba, with_a, C_ALARM, C_BRASS, C_FRAME, C_FROST, C_SNOW, C_WARM,
};
use crate::state::{
    upgrade_def, AheadInfo, DefeatReason, Game, GfxMode, InputFrame, Outcome, Screen, Tone,
    COAL_MAX, HEAT_MAX, HUD_H, LOGICAL_H, LOGICAL_W, MORALE_MAX, PANEL_Y, PARTS_MAX,
    PRESSURE_MAX, SECTOR_NAMES, STATION_NAMES, STATION_POS, TRACK_END, UPGRADE_ORDER,
};

// ---------------------------------------------------------------------------
// Шрифты
// ---------------------------------------------------------------------------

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
        Fonts { head, body, bold }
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

fn text_w(fonts: &Fonts, s: &str, face: Face, size: f32) -> f32 {
    measure_text(s, Some(font_of(fonts, face)), size.round() as u16, 1.0).width
}

fn text(fonts: &Fonts, s: &str, x: f32, y: f32, face: Face, size: f32, color: Color) {
    draw_text_ex(
        s,
        x,
        y,
        TextParams {
            font: Some(font_of(fonts, face)),
            font_size: size.round() as u16,
            font_scale: 1.0,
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
    let w = text_w(fonts, s, face, size);
    let y = r.y + r.h * 0.5 + size * 0.36;
    text(fonts, s, r.x + (r.w - w) * 0.5, y, face, size, color);
}

/// Разбивка текста по словам под заданную ширину.
pub fn wrap_text(fonts: &Fonts, s: &str, face: Face, size: f32, max_w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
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

/// Лёгкая полупрозрачная подложка в стиле тактического минимализма:
/// rgba(10, 14, 20, 0.82) + тонкий левый акцент 2px, без обводки со всех сторон.
fn panel(x: f32, y: f32, w: f32, h: f32, _fill_c: Color, _border_c: Color, accent: Color) {
    fill(x, y, w, h, rgba(0x0A0E14, 0.82));
    fill(x, y, 2.0, h, accent);
    fill(x, y, w, 1.0, rgba(0xFFFFFF, 0.04));
}

/// Компактная подложка чипа/плитки с левым или верхним акцентом 2px.
fn chip(x: f32, y: f32, w: f32, h: f32, bg: Color, accent: Color, left: bool) {
    fill(x, y, w, h, bg);
    if left {
        fill(x, y, 2.0, h, accent);
    } else {
        fill(x, y, w, 2.0, accent);
    }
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

fn keycap(fonts: &Fonts, label: &str, x: f32, y: f32, h: f32, color: Color) -> f32 {
    let w = text_w(fonts, label, Face::Bold, 10.0).max(16.0) + 10.0;
    fill(x, y, w, h, rgba(0x0A0E14, 0.82));
    fill(x, y + h - 2.0, w, 2.0, with_a(color, 0.60));
    text_center_rect(fonts, label, Rect::new(x, y, w, h - 2.0), Face::Bold, 10.0, color);
    w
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
    // Полупрозрачная подложка с лёгким оттенком типа кнопки.
    let mut bg = rgba(0x0A0E14, 0.82);
    bg = match kind {
        BtnKind::Primary => mixc(bg, rgb(0x3A2610), 0.62),
        BtnKind::Secondary => mixc(bg, rgb(0x121B23), 0.38),
        BtnKind::Danger => mixc(bg, rgb(0x2C1212), 0.52),
        BtnKind::Ghost => bg,
    };
    let hovered = st.hovered && !st.disabled;
    let pressed = st.pressed && !st.disabled;
    if hovered {
        bg = mixc(bg, accent, 0.15);
    }
    if pressed {
        bg = mixc(bg, rgb(0x020406), 0.38);
    }
    if st.disabled {
        bg = rgba(0x080B0F, 0.62);
    }
    fill(r.x, r.y, r.w, r.h, bg);

    // Мягкая верхняя кромка + тонкий акцент слева 2px (на hover — 4px).
    fill(
        r.x,
        r.y,
        r.w,
        1.0,
        if hovered { with_a(accent, 0.34) } else { rgba(0xFFFFFF, 0.045) },
    );
    let strip_w = if hovered { 4.0 } else { 2.0 };
    fill(
        r.x,
        r.y,
        strip_w,
        r.h,
        if st.disabled {
            rgba(0x3A4652, 0.55)
        } else if pressed {
            with_a(accent, 0.65)
        } else {
            accent
        },
    );

    let (label_col, sub_col) = if st.disabled {
        (rgba(0x8A9AA5, 0.40), rgba(0x8A9AA5, 0.30))
    } else {
        match kind {
            BtnKind::Primary => (
                if hovered { WHITE } else { rgb(0xFFF0D6) },
                rgba(0xE9D4B4, 0.82),
            ),
            BtnKind::Danger => (
                if hovered { WHITE } else { rgb(0xF8E3E1) },
                rgba(0xE0B3B0, 0.78),
            ),
            BtnKind::Secondary | BtnKind::Ghost => (
                if hovered { WHITE } else { C_SNOW },
                rgba(0x9FB8C4, 0.78),
            ),
        }
    };
    let dy = if pressed { 1.0 } else { 0.0 };
    match sub {
        Some(s) => {
            text(fonts, label, r.x + 20.0, r.y + r.h * 0.5 - 1.0 + dy, Face::Head, 19.0, label_col);
            text(fonts, s, r.x + 20.0, r.y + r.h * 0.5 + 15.0 + dy, Face::Body, 10.0, sub_col);
        }
        None => {
            let mut size = 16.5;
            while text_w(fonts, label, Face::Head, size) > r.w - 36.0 && size > 10.0 {
                size -= 0.5;
            }
            text_center_rect(
                fonts,
                label,
                Rect::new(r.x + 6.0, r.y + dy, r.w - 20.0, r.h),
                Face::Head,
                size,
                label_col,
            );
        }
    }
    if hovered {
        // Лаконичный указатель справа.
        let cx = r.x + r.w - 20.0;
        let cy = r.y + r.h * 0.5;
        draw_triangle(
            vec2(cx, cy - 5.0),
            vec2(cx, cy + 5.0),
            vec2(cx + 6.0, cy),
            with_a(accent, 0.95),
        );
    }
}

// ---------------------------------------------------------------------------
// Раскладка: общие прямоугольники (используются и в interact, и в draw)
// ---------------------------------------------------------------------------

const HUD_SOUND: Rect = Rect { x: 230.0, y: 9.0, w: 106.0, h: 27.0 };
const HUD_GFX: Rect = Rect { x: 342.0, y: 9.0, w: 128.0, h: 27.0 };
const HUD_PAUSE: Rect = Rect { x: 478.0, y: 9.0, w: 50.0, h: 27.0 };

const BOOST_RECT: Rect = Rect { x: 278.0, y: 740.0, w: 250.0, h: 102.0 };
const BRAKE_RECT: Rect = Rect { x: 278.0, y: 850.0, w: 250.0, h: 100.0 };

/// Зона локомотива в сцене: тап/клик по нему даёт гудок.
const LOCO_TAP: Rect = Rect { x: 326.0, y: 474.0, w: 92.0, h: 122.0 };

const MENU_START: Rect = Rect { x: 44.0, y: 706.0, w: 452.0, h: 56.0 };
const MENU_HELP: Rect = Rect { x: 44.0, y: 770.0, w: 220.0, h: 42.0 };
const MENU_SOUND: Rect = Rect { x: 276.0, y: 770.0, w: 220.0, h: 42.0 };
const MENU_GFX: Rect = Rect { x: 44.0, y: 820.0, w: 452.0, h: 42.0 };
const HELP_CLOSE: Rect = Rect { x: 150.0, y: 890.0, w: 240.0, h: 44.0 };

const PAUSE_RESUME: Rect = Rect { x: 88.0, y: 376.0, w: 364.0, h: 48.0 };
const PAUSE_HELP: Rect = Rect { x: 88.0, y: 436.0, w: 364.0, h: 44.0 };
const PAUSE_RESTART: Rect = Rect { x: 88.0, y: 490.0, w: 364.0, h: 44.0 };
const PAUSE_MENU: Rect = Rect { x: 88.0, y: 544.0, w: 364.0, h: 44.0 };

const ST_INFO: Rect = Rect { x: 12.0, y: 176.0, w: 516.0, h: 106.0 };
const ST_REPAIR: Rect = Rect { x: 24.0, y: 314.0, w: 246.0, h: 76.0 };
const ST_WARM: Rect = Rect { x: 270.0, y: 314.0, w: 246.0, h: 76.0 };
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
pub fn interact(game: &mut Game, fonts: &Fonts, input: &InputFrame, cues: &mut Vec<Cue>) {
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

    let click = |cues: &mut Vec<Cue>| cues.push(Cue::Click);
    let toggle_sound = |game: &mut Game, cues: &mut Vec<Cue>| {
        game.toggle_sound();
        cues.push(Cue::Click);
    };

    match game.screen {
        Screen::Menu => {
            if input.press_in(MENU_START) || input.confirm {
                click(cues);
                game.start_run();
            } else if input.press_in(MENU_HELP) {
                click(cues);
                game.open_help();
            } else if input.press_in(MENU_SOUND) || input.press_in(HUD_SOUND) {
                toggle_sound(game, cues);
            } else if input.press_in(MENU_GFX) || input.press_in(HUD_GFX) {
                click(cues);
                game.cycle_gfx();
            }
        }
        Screen::Help => {
            if input.press_in(HELP_CLOSE) || input.back || input.pause || input.confirm {
                click(cues);
                game.close_help();
            }
        }
        Screen::Driving => {
            if game.run.active_event.is_some() {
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
                if input.press_in(HUD_SOUND) {
                    toggle_sound(game, cues);
                } else if input.press_in(HUD_GFX) {
                    click(cues);
                    game.cycle_gfx();
                } else if input.press_in(HUD_PAUSE) || input.pause {
                    click(cues);
                    game.pause();
                } else {
                    game.pedal_boost = input.down_in(BOOST_RECT);
                    game.pedal_brake = input.down_in(BRAKE_RECT);
                    // Тап по локомотиву — гудок.
                    if input.press_in(LOCO_TAP)
                        && !input.press_in(BOOST_RECT)
                        && !input.press_in(BRAKE_RECT)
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
            } else if input.press_in(PAUSE_RESTART) {
                click(cues);
                game.start_run();
            } else if input.press_in(PAUSE_MENU) {
                click(cues);
                game.go_menu();
            } else if input.press_in(HUD_SOUND) {
                toggle_sound(game, cues);
            } else if input.press_in(HUD_GFX) {
                click(cues);
                game.cycle_gfx();
            }
        }
        Screen::Station => {
            if input.press_in(HUD_SOUND) {
                toggle_sound(game, cues);
            } else if input.press_in(HUD_GFX) {
                click(cues);
                game.cycle_gfx();
            }
            if input.press_in(ST_REPAIR) {
                click(cues);
                game.station_repair();
            }
            if input.press_in(ST_WARM) {
                click(cues);
                game.station_warm();
            }
            for (i, id) in UPGRADE_ORDER.iter().enumerate() {
                if input.press_in(station_upgrade_btn(i)) {
                    click(cues);
                    game.station_upgrade(*id);
                }
            }
            if input.press_in(ST_DEPART) || input.confirm || input.pause {
                click(cues);
                game.station_depart();
            }
        }
        Screen::Outcome => {
            if input.press_in(OUT_NEW) || input.confirm {
                click(cues);
                game.start_run();
            } else if input.press_in(OUT_MENU) || input.back {
                click(cues);
                game.go_menu();
            } else if input.press_in(OUT_HELP) {
                click(cues);
                game.open_help();
            } else if input.press_in(HUD_GFX) {
                game.cycle_gfx();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Точка входа отрисовки UI
// ---------------------------------------------------------------------------

pub fn draw(game: &Game, fonts: &Fonts, input: &InputFrame) {
    match game.screen {
        Screen::Menu => {
            draw_scene_menu_chrome(fonts);
            draw_menu(game, fonts, input);
            draw_toast(game, fonts);
        }
        Screen::Help => {
            draw_help(fonts, input, game.help_from);
        }
        Screen::Driving => {
            draw_hud(game, fonts, input);
            draw_controls(game, fonts, input);
            if game.run.active_event.is_none() {
                draw_toast(game, fonts);
            }
            if let Some(ev_idx) = game.run.active_event {
                draw_event_modal(game, fonts, input, ev_idx);
            }
        }
        Screen::Station => {
            draw_hud(game, fonts, input);
            draw_station(game, fonts, input);
        }
        Screen::Paused => {
            draw_hud(game, fonts, input);
            draw_controls(game, fonts, input);
            draw_pause(game, fonts, input);
        }
        Screen::Outcome => {
            draw_outcome(game, fonts, input);
        }
    }
    // Красная вспышка урона.
    if game.flash > 0.01 && matches!(game.screen, Screen::Driving | Screen::Paused | Screen::Outcome) {
        fill(0.0, HUD_H, LOGICAL_W, 960.0 - HUD_H, rgba(0xC93B38, 0.20 * game.flash));
    }
}

fn draw_scene_menu_chrome(fonts: &Fonts) {
    // Верхняя плашка меню: заголовок на угольном фоне.
    fill(0.0, 0.0, LOGICAL_W, 166.0, rgb(0x050608));
    // Тонкие технические линейки по краям.
    fill(24.0, 36.0, 1.0, 96.0, rgba(0x2C3540, 0.9));
    fill(515.0, 36.0, 1.0, 96.0, rgba(0x2C3540, 0.9));
    fill(24.0, 36.0, 14.0, 1.0, C_BRASS);
    fill(501.0, 36.0, 14.0, 1.0, C_BRASS);
    fill(24.0, 131.0, 14.0, 1.0, C_BRASS);
    fill(501.0, 131.0, 14.0, 1.0, C_BRASS);
    text_center(fonts, "FROSTLINE 09", 270.0, 104.0, Face::Head, 50.0, C_SNOW);
    // Латунная черта и подзаголовок.
    fill(96.0, 116.0, 348.0, 1.0, rgba(0xE29A3B, 0.70));
    fill(246.0, 114.0, 48.0, 2.0, C_BRASS);
    text_center(fonts, "L A S T   E X P R E S S", 270.0, 139.0, Face::Bold, 12.5, C_FROST);
    text_center(fonts, "5000 М · 5 СЕКТОРОВ · 4 СТАНЦИИ · ОДИН ШАНС", 270.0, 157.0, Face::Body, 9.5, rgba(0x9FB8C4, 0.72));
    // Лёгкая граница сцены без декоративных засечек.
    fill(0.0, 166.0, LOGICAL_W, 1.0, rgba(0xFFFFFF, 0.06));
    // Лёгкое затемнение низа сцены перед панелью кнопок.
    for i in 0..10 {
        let t = i as f32 / 10.0;
        fill(0.0, 636.0 + t * 60.0, LOGICAL_W, 6.5, rgba(0x050608, t * 0.92));
    }
}

fn draw_toast(game: &Game, fonts: &Fonts) {
    let Some(t) = &game.toast else { return };
    let fade_in = (t.t / 0.18).clamp(0.0, 1.0);
    let fade_out = ((t.dur - t.t) / 0.4).clamp(0.0, 1.0);
    let a = fade_in * fade_out;
    if a <= 0.01 {
        return;
    }
    let accent = match t.tone {
        Tone::Neutral => C_FRAME,
        Tone::Frost => C_FROST,
        Tone::Brass => C_BRASS,
        Tone::Alarm => C_ALARM,
    };
    let r = Rect::new(56.0, 174.0, 428.0, 54.0);
    fill(r.x, r.y, r.w, r.h, rgba(0x0A0E14, 0.86 * a));
    fill(r.x, r.y, 2.0, r.h, with_a(accent, a));
    fill(r.x + 16.0, r.y + 14.0, 5.0, 5.0, with_a(accent, a));
    // Заголовок и подзаголовок (подзаголовок обрезаем по ширине).
    text(fonts, &t.title, r.x + 28.0, r.y + 24.0, Face::Bold, 13.0, with_a(C_SNOW, a));
    let mut sub = t.sub.clone();
    while text_w(fonts, &sub, Face::Body, 10.0) > r.w - 44.0 && sub.len() > 4 {
        sub.pop();
    }
    if sub != t.sub {
        if sub.len() >= 3 {
            sub.truncate(sub.len() - 2);
            sub.push_str("..");
        }
    }
    text(fonts, &sub, r.x + 28.0, r.y + 41.0, Face::Body, 10.0, with_a(accent, 0.92 * a));
    // Тонкая полоска времени.
    let remain = (1.0 - t.t / t.dur).clamp(0.0, 1.0);
    fill(r.x, r.y + r.h - 2.0, r.w * remain, 2.0, with_a(accent, 0.65 * a));
}

// ---------------------------------------------------------------------------
// Заглушки, реализация ниже
// ---------------------------------------------------------------------------

struct EventLayout {
    card: Rect,
    title_y: f32,
    body_y: f32,
    choices: Vec<Rect>,
    footer_y: f32,
}

/// Размер и межстрочный интервал строки последствий на кнопке выбора.
const PREV_SIZE: f32 = 9.8;
const PREV_LINE_H: f32 = 13.0;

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
                rgba(0xC93B38, 0.82)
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
    8.0 + label_lines as f32 * 18.0
        + 2.0
        + hint_lines as f32 * 13.0
        + 3.5
        + if need { 12.5 } else { 0.0 }
        + preview_lines as f32 * 13.0
        + 9.0
}

fn event_layout(fonts: &Fonts, game: &Game, ev_idx: usize) -> EventLayout {
    let ev = &EVENTS[ev_idx.min(EVENTS.len() - 1)];
    let card_x = 24.0;
    let card_w = 492.0;
    let inner_x = card_x + 22.0;
    let inner_w = card_w - 44.0;

    let body_lines = wrap_text(fonts, ev.body, Face::Body, 11.2, inner_w);
    let body_h = body_lines.len() as f32 * 16.4;

    let tw = inner_w - 48.0;
    let mut metas: Vec<(f32, usize, usize, usize, bool)> = Vec::new();
    for ch in ev.choices.iter() {
        let ll = wrap_text(fonts, ch.label, Face::Bold, 13.5, tw).len().max(1);
        let hl = wrap_text(fonts, ch.hint, Face::Body, 10.0, tw).len().max(1);
        let blocked = ch.need.map_or(false, |req| !req.met(&game.run));
        let pl = preview_lines(fonts, &ch.effect, blocked, tw).len().max(1);
        let need = ch.need.is_some();
        let h = event_choice_height(need, ll, hl, pl);
        metas.push((h, ll, hl, pl, need));
    }
    let choices_h: f32 = metas.iter().map(|m| m.0).sum::<f32>() + 7.0 * (metas.len().saturating_sub(1)) as f32;

    // Относительная раскладка от верха карточки.
    let title_rel = 72.0;
    let body_rel = 106.0;
    let choices_rel = body_rel + body_h + 7.0;
    let choices_end = choices_rel + choices_h;
    let footer_rel = choices_end + 31.0;
    let total_h = footer_rel + 15.0;

    let card_y = ((HUD_H + 10.0 + (LOGICAL_H - 14.0)) * 0.5 - total_h * 0.5)
        .max(HUD_H + 10.0)
        .min(LOGICAL_H - 14.0 - total_h);

    let mut choices = Vec::new();
    let mut cy = card_y + choices_rel;
    for m in &metas {
        choices.push(Rect::new(inner_x, cy, inner_w, m.0));
        cy += m.0 + 7.0;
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
    let mut bg = rgba(0x0A0E14, 0.82);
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
        rgba(0x8A9AA5, 0.42)
    } else if hovered {
        WHITE
    } else {
        C_SNOW
    };
    let dy = if pressed { 1.0 } else { 0.0 };
    match sub {
        Some(s) => {
            text_center(fonts, label, r.x + r.w * 0.5, r.y + r.h * 0.5 - 1.0 + dy, Face::Head, 13.5, col);
            text_center(
                fonts,
                s,
                r.x + r.w * 0.5,
                r.y + r.h * 0.5 + 13.0 + dy,
                Face::Body,
                8.6,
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

fn gfx_short(mode: GfxMode) -> &'static str {
    match mode {
        GfxMode::Eco => "30 FPS · рендер 0.6x · без постобработки",
        GfxMode::Med => "45-60 FPS · прожектор · тёплый свет",
        GfxMode::Ultra => "60+ FPS · постпроцесс · метель и искры",
    }
}

fn draw_menu(game: &Game, fonts: &Fonts, input: &InputFrame) {
    // Нижняя панель меню: мягкий переход в тёмную подложку без рамок и засечек.
    for i in 0..8 {
        let t = i as f32 / 8.0;
        fill(
            0.0,
            676.0 + t * 5.0,
            LOGICAL_W,
            5.5,
            rgba(0x05080B, 0.94 * t),
        );
    }
    fill(0.0, 716.0, LOGICAL_W, 244.0, rgba(0x05080B, 0.94));
    fill(0.0, 692.0, LOGICAL_W, 1.0, rgba(0xFFFFFF, 0.06));
    fill(24.0, 692.0, 84.0, 2.0, C_BRASS);
    fill(432.0, 692.0, 84.0, 2.0, C_FROST);

    button(
        fonts,
        MENU_START,
        "НАЧАТЬ РЕЙС",
        Some("5000 м до Последнего Купола · Enter"),
        BtnKind::Primary,
        C_BRASS,
        BtnStyle::new(input, MENU_START, false),
    );
    button(
        fonts,
        MENU_HELP,
        "КАК ИГРАТЬ",
        None,
        BtnKind::Secondary,
        C_FROST,
        BtnStyle::new(input, MENU_HELP, false),
    );
    let sound_label = format!("[ЗВУК: {}]", if game.sound_on { "ВКЛ" } else { "ВЫКЛ" });
    button(
        fonts,
        MENU_SOUND,
        &sound_label,
        None,
        BtnKind::Secondary,
        if game.sound_on { C_FROST } else { rgb(0x6C7D89) },
        BtnStyle::new(input, MENU_SOUND, false),
    );
    button(
        fonts,
        MENU_GFX,
        &format!("ГРАФИКА: {}", game.gfx.label()),
        Some(gfx_short(game.gfx)),
        BtnKind::Secondary,
        C_BRASS,
        BtnStyle::new(input, MENU_GFX, false),
    );

    // Рекорды и подсказки.
    fill(44.0, 880.0, 452.0, 1.0, rgba(0xFFFFFF, 0.07));
    let best_txt = if game.best_m < 1.0 {
        "РЕКОРД: ПОКА НЕТ".to_string()
    } else {
        format!("РЕКОРД: {:.0} М", game.best_m)
    };
    text(fonts, &best_txt, 44.0, 899.0, Face::Bold, 10.5, C_BRASS);
    text_right(fonts, &format!("ПОБЕД: {}", game.wins), 496.0, 899.0, Face::Bold, 10.5, C_FROST);
    text_center(
        fonts,
        "W / D — ТЯГА · S / A — ТОРМОЗ · G — ГРАФИКА · M — ЗВУК · P — ПАУЗА",
        270.0,
        919.0,
        Face::Body,
        9.0,
        rgba(0x9FB8C4, 0.75),
    );
    text_center(
        fonts,
        "СНАЧАЛА РАЗГОН, ПОТОМ ТОРМОЗ. МОСТЫ И ПЕРРОНЫ НЕ ПРОЩАЮТ СПЕШКИ.",
        270.0,
        938.0,
        Face::Bold,
        8.5,
        rgba(0x52A5B8, 0.72),
    );
}

// ---------------------------------------------------------------------------
// Справка «Как играть»
// ---------------------------------------------------------------------------

fn help_title(fonts: &Fonts, title: &str, y: f32) -> f32 {
    text(fonts, title, 40.0, y, Face::Bold, 11.5, C_BRASS);
    fill(40.0, y + 5.0, 456.0, 1.0, rgba(0xFFFFFF, 0.07));
    fill(40.0, y + 4.0, 34.0, 2.0, rgba(0xE29A3B, 0.9));
    y + 20.0
}

fn draw_help(fonts: &Fonts, input: &InputFrame, _from: Screen) {
    fill(0.0, 0.0, LOGICAL_W, LOGICAL_H, rgb(0x050709));
    // Едва заметная техническая сетка.
    for i in 0..18 {
        fill(0.0, 40.0 + i as f32 * 52.0, LOGICAL_W, 1.0, rgba(0x2C3540, 0.10));
    }
    panel(18.0, 18.0, 504.0, 924.0, rgb(0x070B10), rgba(0x2C3540, 0.95), C_BRASS);
    text(fonts, "КАК ИГРАТЬ", 40.0, 62.0, Face::Head, 28.0, C_SNOW);
    text_right(fonts, "FROSTLINE 09 // СПРАВКА", 500.0, 60.0, Face::Bold, 9.0, C_FROST);
    fill(40.0, 76.0, 460.0, 1.0, rgba(0xFFFFFF, 0.08));
    fill(40.0, 75.0, 72.0, 2.0, C_BRASS);

    let x = 40.0;
    let w = 460.0;
    let body_col = rgba(0xD3E0E7, 0.88);
    let mut y = 102.0;

    y = help_title(fonts, "ЦЕЛЬ РЕЙСА", y);
    y = draw_wrapped(
        fonts,
        "Провести состав из четырёх вагонов через пять секторов до Последнего Купола на отметке 5000 м. Управляй котлом, теплом и моралью экипажа: доехать нужно живыми, а не просто быстро.",
        x, y, Face::Body, 10.5, body_col, w, 15.0,
    ) + 11.0;

    y = help_title(fonts, "УПРАВЛЕНИЕ", y);
    let rows: [(&[&str], &str); 4] = [
        (&["W", "D"], "— ТЯГА (удерживать). На телефоне — педаль ТЯГА."),
        (&["S", "A", "ПРОБЕЛ"], "— ТОРМОЗ (удерживать). Тормоз приоритетнее тяги."),
        (&["G"], "— графика ECO / MED / ULTRA;  [M] — звук ВКЛ / ВЫКЛ."),
        (&["P", "ESC"], "— пауза;  [1] [2] [3] — выбор в событиях."),
    ];
    for (keys, desc) in rows {
        let mut kx = x;
        for key in keys {
            kx += keycap(fonts, key, kx, y - 1.0, 16.0, C_FROST) + 4.0;
        }
        text(fonts, desc, kx + 5.0, y + 11.0, Face::Body, 10.5, body_col);
        y += 22.0;
    }
    y = draw_wrapped(
        fonts,
        "На телефоне удерживай педали ТЯГА и ТОРМОЗ — можно двумя пальцами одновременно.",
        x, y + 1.0, Face::Body, 10.0, rgba(0x9FB8C4, 0.8), w, 14.0,
    ) + 11.0;

    y = help_title(fonts, "РЕСУРСЫ", y);
    y = draw_wrapped(
        fonts,
        "• УГОЛЬ — топливо котла. Расход растёт с тягой. На станциях +28, обогрев вагонов стоит 10 угля (+26 тепла).\n• ЗАПЧАСТИ — ремонт корпуса (1 запчасть -> +30) и улучшения. На станциях +2.\n• ТЕПЛО — расход выше в поздних секторах и на скорости. Ниже 20 падает мораль, при нуле — быстро.\n• ДАВЛЕНИЕ — растёт на малом газу и без угля; выше 94 сбрасывается клапаном. На полной тяге падает.\n• МОРАЛЬ — при нуле бунт. Растёт от стоянок, находок и праздника; падает от холода, аварий и пропущенных перронов.",
        x, y, Face::Body, 10.5, body_col, w, 14.8,
    ) + 11.0;

    y = help_title(fonts, "ОПАСНОСТИ", y);
    y = draw_wrapped(
        fonts,
        "• ЛЕДЯНОЙ ЗАВАЛ: таран на 40 км/ч и выше — корпус -10, тепло -8, мораль -3. На малой скорости состав встанет на 3 с расчистки: тепло -7, мораль -5.\n• ВЕТХИЙ МОСТ: держи скорость не выше лимита. Превышение дольше 0.5 с — авария: корпус -24, тепло -10, мораль -8.",
        x, y, Face::Body, 10.5, body_col, w, 14.8,
    ) + 11.0;

    y = help_title(fonts, "СТАНЦИИ И ФИНАЛ", y);
    y = draw_wrapped(
        fonts,
        "• Тормози в зоне перрона (начинается за 90 м до станции) до 1 км/ч — откроется меню ремонта, обогрева и улучшений. Снабжение сразу: +28 угля, +2 запчасти, +6 морали.\n• Проехал перрон — мораль -6. С отметки 4910 м у финального перрона скорость не выше 40 км/ч, иначе Купол не примет. На 5000 м — победа.",
        x, y, Face::Body, 10.5, body_col, w, 14.8,
    ) + 11.0;

    y = help_title(fonts, "СОВЕТЫ", y);
    let _ = draw_wrapped(
        fonts,
        "• Бросай тягу и начинай тормозить заранее: состав тяжёлый. Перед мостом сбрось скорость до лимита, перед станцией — до нуля в зоне перрона.\n• Следи за давлением: на малом газу котёл перегревается и травит пар, а без угля давление и тепло падают разом.",
        x, y, Face::Body, 10.0, rgba(0xBFD2DC, 0.84), w, 14.2,
    );

    button(
        fonts,
        HELP_CLOSE,
        "ПОНЯТНО",
        None,
        BtnKind::Primary,
        C_BRASS,
        BtnStyle::new(input, HELP_CLOSE, false),
    );
    text_center(fonts, "ESC / P — НАЗАД", 270.0, 882.0, Face::Bold, 8.5, rgba(0x8FA8B5, 0.65));
}

// ---------------------------------------------------------------------------
// HUD (верхние 166 px)
// ---------------------------------------------------------------------------

fn tone_color(tone: Tone) -> Color {
    match tone {
        Tone::Neutral => rgba(0x9FB8C4, 0.9),
        Tone::Frost => C_FROST,
        Tone::Brass => C_BRASS,
        Tone::Alarm => C_ALARM,
    }
}

fn draw_hud(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let t = game.time;

    // Фон HUD: тёмная подложка без рамок и засечек.
    fill(0.0, 0.0, LOGICAL_W, HUD_H, rgb(0x06090D));
    fill(0.0, 0.0, LOGICAL_W, 36.0, rgb(0x070B10));
    fill(0.0, 36.0, LOGICAL_W, 1.0, rgba(0xFFFFFF, 0.06));

    // Логотип: три вертикальных штриха + название.
    fill(12.0, 10.0, 2.0, 19.0, C_BRASS);
    fill(16.0, 15.0, 2.0, 14.0, rgba(0xE29A3B, 0.62));
    fill(20.0, 20.0, 2.0, 9.0, rgba(0xE29A3B, 0.32));
    text(fonts, "FROSTLINE 09", 30.0, 25.5, Face::Head, 17.5, C_SNOW);
    text(fonts, "LAST EXPRESS", 132.0, 24.5, Face::Bold, 8.0, C_FROST);

    // Чип звука [ЗВУК: ВКЛ/ВЫКЛ].
    let sound_hover = input.hover_in(HUD_SOUND)
        && matches!(game.screen, Screen::Driving | Screen::Station | Screen::Paused);
    let snd_bg = if sound_hover { rgb(0x121A22) } else { rgba(0x0A0E14, 0.82) };
    let snd_accent = if game.sound_on { C_FROST } else { rgb(0x6C7D89) };
    chip(HUD_SOUND.x, HUD_SOUND.y, HUD_SOUND.w, HUD_SOUND.h, snd_bg, snd_accent, true);
    if sound_hover {
        fill(HUD_SOUND.x, HUD_SOUND.y, HUD_SOUND.w, 1.0, with_a(snd_accent, 0.5));
    }
    let snd_label = format!("[ЗВУК: {}]", if game.sound_on { "ВКЛ" } else { "ВЫКЛ" });
    text_center_rect(
        fonts,
        &snd_label,
        Rect::new(HUD_SOUND.x + 2.0, HUD_SOUND.y, HUD_SOUND.w - 2.0, HUD_SOUND.h),
        Face::Bold,
        9.5,
        if sound_hover { WHITE } else { snd_accent },
    );

    // Чип графики.
    let gfx_hover = input.hover_in(HUD_GFX) && matches!(game.screen, Screen::Driving | Screen::Station | Screen::Paused);
    chip(
        HUD_GFX.x,
        HUD_GFX.y,
        HUD_GFX.w,
        HUD_GFX.h,
        if gfx_hover { rgb(0x121A22) } else { rgba(0x0A0E14, 0.82) },
        C_BRASS,
        true,
    );
    if gfx_hover {
        fill(HUD_GFX.x, HUD_GFX.y, HUD_GFX.w, 1.0, with_a(C_BRASS, 0.5));
    }
    text(fonts, &format!("GFX: {}", game.gfx.label()), HUD_GFX.x + 10.0, HUD_GFX.y + 18.0, Face::Bold, 10.0, C_BRASS);
    // Три лаконичных индикатора пресета справа в чипе.
    for k in 0..3 {
        let active = match game.gfx {
            GfxMode::Eco => k == 0,
            GfxMode::Med => k == 1,
            GfxMode::Ultra => k == 2,
        };
        fill(
            HUD_GFX.x + HUD_GFX.w - 22.0 + k as f32 * 5.0,
            HUD_GFX.y + 11.0,
            3.0,
            6.0,
            if active { C_BRASS } else { rgba(0x3A4854, 0.85) },
        );
    }

    // Кнопка паузы.
    let pause_hover = input.hover_in(HUD_PAUSE) && game.screen == Screen::Driving && run.active_event.is_none();
    chip(
        HUD_PAUSE.x,
        HUD_PAUSE.y,
        HUD_PAUSE.w,
        HUD_PAUSE.h,
        if pause_hover { rgb(0x121A22) } else { rgba(0x0A0E14, 0.82) },
        C_FROST,
        true,
    );
    if pause_hover {
        fill(HUD_PAUSE.x, HUD_PAUSE.y, HUD_PAUSE.w, 1.0, with_a(C_FROST, 0.5));
    }
    fill(HUD_PAUSE.x + 19.0, HUD_PAUSE.y + 8.0, 4.0, 12.0, C_SNOW);
    fill(HUD_PAUSE.x + 26.0, HUD_PAUSE.y + 8.0, 4.0, 12.0, C_SNOW);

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
        let y = 42.0;
        let w = 99.0;
        let h = 52.0;
        let blink = if tile.danger { 0.65 + 0.35 * (t * 6.0).sin().abs() } else { 1.0 };
        // Полупрозрачная подложка + левый акцент 2px вместо рамки со всех сторон.
        fill(x, y, w, h, rgba(0x0A0E14, 0.82));
        fill(x, y, 2.0, h, with_a(tile.color, 0.88 * blink));
        if tile.danger {
            fill(x, y, w, 1.0, with_a(C_ALARM, 0.50 * blink));
        }
        text(fonts, tile.label, x + 9.0, y + 15.0, Face::Bold, 7.6, rgba(0x9FB8C4, 0.84));
        let val_s = format!("{:.0}", tile.value.max(0.0));
        text_right(fonts, &val_s, x + w - 8.0, y + 32.0, Face::Head, 19.5, with_a(tile.color, blink));
        // Лаконичный непрерывный прогресс-бар ресурса.
        pbar(
            x + 9.0,
            y + 41.0,
            w - 18.0,
            5.0,
            tile.ratio,
            with_a(tile.color, 0.92 * blink),
            rgba(0x151E26, 0.96),
        );
    }

    // ---- Маршрут ----
    text(fonts, "МАРШРУТ", 12.0, 110.0, Face::Bold, 8.2, C_FROST);
    text(
        fonts,
        &format!("{:.0} / 5000 М", run.pos.clamp(0.0, TRACK_END)),
        68.0,
        110.0,
        Face::Head,
        12.0,
        C_SNOW,
    );
    let target_s = if run.next_station < 4 {
        format!("ПЕРРОН: {:.0} М", run.distance_to_target())
    } else {
        format!("КУПОЛ: {:.0} М", run.distance_to_target())
    };
    text_right(fonts, &target_s, 528.0, 110.0, Face::Bold, 9.5, C_BRASS);

    let bar_x = 12.0;
    let bar_y = 116.0;
    let bar_w = 516.0;
    let bar_h = 7.0;
    let prog = (run.pos / TRACK_END).clamp(0.0, 1.0);
    pbar(
        bar_x,
        bar_y,
        bar_w,
        bar_h,
        prog,
        rgba(0x52A5B8, 0.84),
        rgba(0x111921, 0.96),
    );
    // Отметки станций и активных опасностей.
    for (idx, &st) in STATION_POS.iter().enumerate() {
        let sx = bar_x + bar_w * (st / TRACK_END);
        let passed = idx < run.next_station;
        let is_next = idx == run.next_station;
        fill(
            sx - 0.8,
            bar_y - 3.0,
            1.6,
            bar_h + 5.0,
            if passed { C_BRASS } else if is_next { C_FROST } else { rgba(0x4B5C69, 0.9) },
        );
        fill(
            sx - 2.6,
            bar_y - 5.0,
            5.2,
            2.5,
            if passed { C_BRASS } else if is_next { C_FROST } else { rgba(0x33424D, 0.95) },
        );
    }
    for h in &run.hazards {
        if h.state != crate::state::HazardState::Active {
            continue;
        }
        if h.kind == crate::state::HazardKind::IceDrift && h.pos > run.pos - 5.0 {
            let hx = bar_x + bar_w * (h.pos / TRACK_END);
            fill(hx - 1.2, bar_y + bar_h + 1.0, 2.4, 2.4, rgba(0x52A5B8, 0.75));
        }
    }
    // Маркер состава.
    let tx = bar_x + bar_w * prog;
    fill(tx - 1.0, bar_y - 1.5, 2.0, bar_h + 3.0, C_WARM);
    draw_triangle(vec2(tx, bar_y + bar_h + 6.0), vec2(tx - 4.5, bar_y + bar_h + 12.0), vec2(tx + 4.5, bar_y + bar_h + 12.0), C_WARM);

    // ---- Корпус ----
    let max_hull = run.max_hull().max(1.0);
    let hull_r = (run.hull / max_hull).clamp(0.0, 1.0);
    let hull_col = if hull_r <= 0.25 { C_ALARM } else if hull_r <= 0.5 { C_BRASS } else { C_FROST };
    text(fonts, "КОРПУС", 12.0, 148.0, Face::Bold, 8.2, C_FROST);
    let hbx = 62.0;
    let hbw = 368.0;
    pbar(
        hbx,
        140.0,
        hbw,
        7.0,
        hull_r,
        with_a(hull_col, 0.90),
        rgba(0x111921, 0.96),
    );
    text_right(
        fonts,
        &format!("{:.0} / {:.0}", run.hull.max(0.0), max_hull),
        528.0,
        148.0,
        Face::Head,
        11.0,
        hull_col,
    );

    // ---- Строка тревоги ----
    let alert = game.alert();
    fill(0.0, 151.0, LOGICAL_W, 15.0, rgb(0x080D12));
    fill(0.0, 151.0, LOGICAL_W, 1.0, rgba(0xFFFFFF, 0.05));
    let ac = tone_color(alert.tone);
    let blink = if alert.blink { 0.58 + 0.42 * (t * 9.0).sin().abs() } else { 1.0 };
    fill(12.0, 156.0, 5.0, 5.0, with_a(ac, blink));
    let mut asize = 9.8;
    if text_w(fonts, &alert.text, Face::Bold, asize) > 498.0 {
        asize = 8.8;
    }
    text(fonts, &alert.text, 24.0, 162.0, Face::Bold, asize, with_a(ac, 0.95 * blink));
    let _ = &run.upgrades;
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
    let mut bg = rgba(0x0A0E14, 0.82);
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
    text(fonts, label, r.x + 20.0, r.y + 40.0 + dy, Face::Head, 25.0, label_col);
    text(fonts, sub, r.x + 21.0, r.y + 56.0 + dy, Face::Body, 8.8, with_a(accent, 0.88 * dim));
    // Чип с клавишами.
    let kw = text_w(fonts, key, Face::Bold, 8.5) + 12.0;
    let kr = Rect::new(r.x + r.w - kw - 14.0, r.y + 12.0, kw, 18.0);
    fill(kr.x, kr.y, kr.w, kr.h, rgba(0x06090D, 0.88));
    fill(kr.x, kr.y, 2.0, kr.h, with_a(accent, 0.65));
    text_center_rect(
        fonts,
        key,
        Rect::new(kr.x + 2.0, kr.y, kr.w - 2.0, kr.h),
        Face::Bold,
        8.5,
        with_a(C_SNOW, 0.85 * dim),
    );
    // Цифровой процент рядом с полосой.
    text_right(
        fonts,
        &format!("{:.0}%", value.clamp(0.0, 1.0) * 100.0),
        r.x + r.w - 14.0,
        r.y + 58.0,
        Face::Head,
        15.0,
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

fn draw_controls(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let driving = game.screen == Screen::Driving && run.active_event.is_none();
    let pedals_enabled = driving && run.clearing.is_none();

    // Фон панели без рамок и засечек.
    fill(0.0, PANEL_Y, LOGICAL_W, 960.0 - PANEL_Y, rgb(0x070B10));
    fill(0.0, PANEL_Y, LOGICAL_W, 1.0, rgba(0xFFFFFF, 0.06));
    fill(12.0, PANEL_Y - 1.0, 86.0, 2.0, C_FROST);
    fill(442.0, PANEL_Y - 1.0, 86.0, 2.0, C_BRASS);

    // Приборная панель.
    panel(12.0, 740.0, 256.0, 210.0, rgb(0x0A1015), rgba(0x2C3540, 0.95), C_FROST);

    // Спидометр-дуга.
    let cx = 140.0;
    let cy = 795.0;
    let r = 51.0;
    let a0 = 2.45f32;
    let a1 = 2.45 + 4.45;
    let speed_max = 100.0f32;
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
    for k in 0..=10 {
        let f = k as f32 / 10.0;
        let a = a0 + (a1 - a0) * f;
        let major = k % 2 == 0;
        let r0 = if major { r - 10.0 } else { r - 6.5 };
        let r1 = r - 3.2;
        draw_line(cx + r0 * a.cos(), cy + r0 * a.sin(), cx + r1 * a.cos(), cy + r1 * a.sin(), if major { 1.6 } else { 1.0 }, if f <= v01 { rgba(0xDCEBF2, 0.85) } else { rgba(0x6D8593, 0.65) });
        if major {
            let lr = r - 17.5;
            let label = format!("{}", k * 10);
            let lx = cx + lr * a.cos();
            let ly = cy + lr * a.sin() + 2.6;
            text_center(fonts, &label, lx, ly, Face::Bold, 7.5, rgba(0x93ACB9, 0.8));
        }
    }
    // Стрелка.
    let na = a0 + (a1 - a0) * v01;
    let nx = cx + (r - 13.0) * na.cos();
    let ny = cy + (r - 13.0) * na.sin();
    draw_line(cx, cy, nx, ny, 2.2, if v01 > 0.72 { C_BRASS } else { C_WARM });
    draw_circle(cx, cy, 5.0, rgb(0x0B1116));
    draw_circle(cx, cy, 3.2, rgb(0x2C3D48));
    draw_circle(cx, cy, 1.6, if v01 > 0.72 { C_BRASS } else { C_WARM });

    // Цифровая скорость.
    let spd_col = if v01 > 0.72 { C_BRASS } else { C_SNOW };
    let spd_s = format!("{:.0}", run.speed.max(0.0));
    text_center(fonts, &spd_s, 140.0, 888.0, Face::Head, 36.0, spd_col);
    text_center(fonts, "КМ/Ч", 140.0, 900.0, Face::Bold, 8.0, C_FROST);

    // Уклон.
    let grade = game.track.grade(run.pos);
    let (slope_txt, slope_col) = if grade > 0.006 {
        (format!("ПОДЪЁМ +{:.1}%", grade * 100.0), C_BRASS)
    } else if grade < -0.006 {
        (format!("СПУСК -{:.1}%", -grade * 100.0), C_FROST)
    } else {
        ("РОВНО".to_string(), rgba(0xBFD2DC, 0.9))
    };
    text(fonts, "УКЛОН", 24.0, 918.0, Face::Bold, 8.0, rgba(0x7F99A7, 0.95));
    text_right(fonts, &slope_txt, 256.0, 918.0, Face::Bold, 9.0, slope_col);

    // Впереди.
    let (ahead_txt, ahead_col) = match game.ahead_info() {
        AheadInfo::OnBridge { limit, over, .. } => {
            if run.speed > limit + 0.5 || over > 0.0 {
                (format!("МОСТ · ЛИМИТ {:.0} КМ/Ч", limit), C_ALARM)
            } else {
                (format!("НА МОСТУ · ЛИМИТ {:.0}", limit), C_FROST)
            }
        }
        AheadInfo::Ice { dist } => {
            if run.speed >= crate::state::ICE_SMASH_SPEED {
                (format!("ЗАВАЛ {:.0} М · ТАРАН", dist), C_BRASS)
            } else if dist <= 50.0 {
                (format!("ЗАВАЛ {:.0} М · ТОРМОЗ!", dist), C_ALARM)
            } else {
                (format!("ЗАВАЛ {:.0} М", dist), C_FROST)
            }
        }
        AheadInfo::Bridge { dist, limit } => {
            if run.speed > limit + 0.5 {
                (format!("МОСТ {:.0} М · ЛИМИТ {:.0}!", dist, limit, ), C_ALARM)
            } else {
                (format!("МОСТ {:.0} М · ЛИМИТ {:.0}", dist, limit), C_FROST)
            }
        }
        AheadInfo::Station { dist, name, .. } => (format!("{} · {:.0} М", name, dist), C_FROST),
        AheadInfo::Dome { dist } => {
            if dist <= crate::state::ZONE_BEFORE && run.speed > crate::state::FINAL_SAFE_SPEED {
                (format!("КУПОЛ {:.0} М · <= 40 КМ/Ч", dist), C_ALARM)
            } else {
                (format!("КУПОЛ {:.0} М", dist), C_BRASS)
            }
        }
        AheadInfo::Clear => ("—".to_string(), rgba(0x9FB8C4, 0.8)),
    };
    text(fonts, "ВПЕРЕДИ", 24.0, 935.0, Face::Bold, 8.0, rgba(0x7F99A7, 0.95));
    let mut ahead_size = 9.0;
    if text_w(fonts, &ahead_txt, Face::Bold, ahead_size) > 158.0 {
        ahead_size = 8.2;
    }
    text_right(fonts, &ahead_txt, 256.0, 935.0, Face::Bold, ahead_size, ahead_col);

    // Педали.
    let boost_down = pedals_enabled && (input.down_in(BOOST_RECT) || game.pedal_boost);
    let brake_down = pedals_enabled && (input.down_in(BRAKE_RECT) || game.pedal_brake);
    let boost_hover = pedals_enabled && input.hover_in(BOOST_RECT);
    let brake_hover = pedals_enabled && input.hover_in(BRAKE_RECT);
    draw_pedal(
        fonts,
        BOOST_RECT,
        "ТЯГА",
        "УДЕРЖИВАЙ · РАЗГОН И ДАВЛЕНИЕ",
        "W / D",
        run.throttle,
        C_BRASS,
        boost_down,
        boost_hover,
        pedals_enabled,
    );
    draw_pedal(
        fonts,
        BRAKE_RECT,
        "ТОРМОЗ",
        "УДЕРЖИВАЙ · ПРИОРИТЕТ НАД ТЯГОЙ",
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
        fill(278.0, 818.0, 250.0, 64.0, rgba(0x0A0E14, 0.88));
        fill(278.0, 818.0, 2.0, 64.0, C_BRASS);
        text_center(fonts, "РАСЧИСТКА ЗАВАЛА", 403.0, 840.0, Face::Head, 15.0, C_BRASS);
        pbar(296.0, 854.0, 214.0, 6.0, prog, C_BRASS, rgba(0x161F27, 0.96));
    }
}
// ---------------------------------------------------------------------------
// Станция: ремонт, обогрев, улучшения, отправление
// ---------------------------------------------------------------------------

fn section_label(fonts: &Fonts, label: &str, x: f32, y: f32, x_end: f32, color: Color) {
    text(fonts, label, x, y, Face::Bold, 9.0, color);
    let w = text_w(fonts, label, Face::Bold, 9.0);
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

    // Затемнение сцены под панелями (сама станция видна в просветах).
    fill(0.0, HUD_H, LOGICAL_W, LOGICAL_H - HUD_H, rgba(0x030608, 0.82));

    // --- Шапка станции ---
    let info = ST_INFO;
    panel(info.x, info.y, info.w, info.h, rgb(0x080D12), rgba(0x2C3540, 0.95), C_FROST);

    // Левая колонка: станция, название, прогресс.
    let left_x = info.x + 18.0;
    let left_w = 246.0;
    let head = format!("СТАНЦИЯ {} / 5 · СЕКТОР «{}»", idx + 1, SECTOR_NAMES[idx]);
    let mut head_size = 8.8;
    if text_w(fonts, &head, Face::Bold, head_size) > left_w {
        head_size = 8.0;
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
        format!(
            "ПРОЙДЕНО {:.0} М · ОСТАЛОСЬ {:.0} М",
            run.pos.clamp(0.0, TRACK_END),
            (TRACK_END - run.pos).max(0.0)
        )
    };
    text(fonts, &sub_left, left_x, info.y + 76.0, Face::Bold, 8.6, rgba(0x9FB8C4, 0.85));
    let cap = if idx == 4 {
        "ФИНАЛЬНАЯ СТОЯНКА · ПОСЛЕДНИЙ КУПОЛ"
    } else {
        "ПЕРРОН · РЕМОНТ · УЛУЧШЕНИЯ"
    };
    text(fonts, cap, left_x, info.y + 93.0, Face::Body, 8.8, rgba(0x7F99A7, 0.85));

    // Правая колонка: снабжение, корпус, следующая станция, предупреждение.
    let rx = info.x + info.w - 16.0;
    let lx = info.x + 284.0;
    fill(lx - 10.0, info.y + 10.0, 1.0, info.h - 20.0, rgba(0x2C3540, 0.75));
    text(fonts, "СНАБЖЕНИЕ", lx, info.y + 21.0, Face::Bold, 8.0, rgba(0x8FA8B5, 0.85));
    text_right(fonts, "+28 УГЛЯ · +2 ЗАПЧ. · +6 МОРАЛИ", rx, info.y + 21.0, Face::Bold, 7.6, C_BRASS);
    let max_hull = run.max_hull().max(1.0);
    let hull_r = (run.hull / max_hull).clamp(0.0, 1.0);
    let hull_col = if hull_r <= 0.35 { C_ALARM } else if hull_r <= 0.6 { C_BRASS } else { C_FROST };
    text(fonts, "КОРПУС", lx, info.y + 43.0, Face::Bold, 8.5, rgba(0xBFD2DC, 0.85));
    text_right(fonts, &format!("{:.0} / {:.0}", run.hull.max(0.0), max_hull), rx, info.y + 43.0, Face::Head, 11.0, hull_col);
    pbar(lx, info.y + 49.0, rx - lx, 6.0, hull_r, with_a(hull_col, 0.9), rgba(0x151E25, 0.96));
    let next_txt = if idx < 4 {
        format!("«{}» · {:.0} М", STATION_NAMES[idx + 1], (STATION_POS[idx + 1] - STATION_POS[idx]).max(0.0))
    } else {
        "ПОСЛЕДНИЙ КУПОЛ".to_string()
    };
    text(fonts, "ДАЛЕЕ", lx, info.y + 76.0, Face::Bold, 8.5, rgba(0x8FA8B5, 0.85));
    text_right(fonts, &next_txt, rx, info.y + 76.0, Face::Bold, 9.0, C_SNOW);
    let warn_txt = if idx < 4 {
        "ПРОПУСК ПЕРРОНА: МОРАЛЬ -6"
    } else {
        "НА ПЕРРОНЕ НЕ БЫСТРЕЕ 40 КМ/Ч"
    };
    text_right(fonts, warn_txt, rx, info.y + 93.0, Face::Body, 8.6, rgba(0xC93B38, 0.82));

    // --- Обслуживание ---
    section_label(fonts, "ОБСЛУЖИВАНИЕ", 24.0, 306.0, 516.0, C_BRASS);

    let repair_block = game.repair_block();
    let repair_sub = repair_block
        .map(|s| s.to_string())
        .unwrap_or_else(|| "1 ЗАПЧАСТЬ -> КОРПУС +30".to_string());
    button(
        fonts,
        ST_REPAIR,
        "РЕМОНТ КОРПУСА",
        Some(&repair_sub),
        BtnKind::Secondary,
        C_FROST,
        BtnStyle::new(input, ST_REPAIR, repair_block.is_some()),
    );

    let warm_block = game.warm_block();
    let warm_sub = warm_block
        .map(|s| s.to_string())
        .unwrap_or_else(|| "10 УГЛЯ -> ТЕПЛО +26".to_string());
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
            &format!("УР. {}/{}", level, def.max_level),
            pips_x + def.max_level as f32 * 17.0 + 4.0,
            row.y + 26.0,
            Face::Bold,
            8.8,
            if maxed { C_FROST } else { rgba(0xBFD2DC, 0.85) },
        );

        // Эффект.
        let fx = row.x + 18.0;
        let fx_size = if text_w(fonts, def.effect, Face::Body, 10.0) > 326.0 { 9.2 } else { 10.0 };
        text(fonts, def.effect, fx, row.y + 46.0, Face::Body, fx_size, rgba(0xC6D6DE, 0.88));

        // Цена.
        let cost_txt = format!("ЦЕНА: {} ЗАПЧ. + {} УГЛЯ", def.parts as i32, def.coal as i32);
        let cost_col = if maxed {
            rgba(0x7F95A3, 0.55)
        } else if can {
            C_BRASS
        } else {
            rgba(0xC93B38, 0.85)
        };
        text(fonts, &cost_txt, fx, row.y + 63.0, Face::Bold, 9.6, cost_col);

        // Статус.
        let (status_txt, status_col) = match block {
            Some(b) if maxed => (b, rgba(0x52A5B8, 0.75)),
            Some(b) => (b, rgba(0xC93B38, 0.9)),
            None => ("ДОСТУПНО К УСТАНОВКЕ", rgba(0x52A5B8, 0.95)),
        };
        fill(fx, row.y + 73.0, 4.0, 4.0, with_a(status_col, 0.95));
        text(fonts, status_txt, fx + 9.0, row.y + 79.5, Face::Bold, 9.0, status_col);

        // Кнопка.
        let br = station_upgrade_btn(i);
        let st = BtnStyle::new(input, br, block.is_some());
        let sub = if can {
            Some(format!("УР. {} -> {}", level, level + 1))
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
        let _ = i;
    }

    // --- Отправление ---
    text_center(
        fonts,
        "УЛУЧШЕНИЯ И РЕМОНТ ПРИМЕНЯЮТСЯ СРАЗУ · НОВЫЙ ПЕРРОН — НОВЫЕ ПРИПАСЫ",
        270.0,
        846.0,
        Face::Bold,
        8.2,
        rgba(0x7F99A7, 0.82),
    );
    button(
        fonts,
        ST_DEPART,
        "ОТПРАВИТЬСЯ В ПУТЬ",
        Some("Педали снова активны · Enter / Esc"),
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

    // Затемнение всего экрана.
    fill(0.0, 0.0, LOGICAL_W, LOGICAL_H, rgba(0x020406, 0.80));
    // Карточка: полупрозрачная подложка rgba(10,14,20,0.82) + тонкий акцент.
    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), accent);
    fill(card.x, card.y, card.w, 2.0, with_a(accent, 0.85));

    // Бейдж типа события: лёгкая подложка с левым акцентом 2px.
    let badge_label = ev.kind.label();
    let bw = text_w(fonts, badge_label, Face::Bold, 9.0) + 22.0;
    let badge = Rect::new(inner_x, card.y + 20.0, bw, 20.0);
    fill(badge.x, badge.y, badge.w, badge.h, with_a(accent, 0.14));
    fill(badge.x, badge.y, 2.0, badge.h, accent);
    text_center_rect(
        fonts,
        badge_label,
        Rect::new(badge.x + 4.0, badge.y, badge.w - 4.0, badge.h),
        Face::Bold,
        9.0,
        accent,
    );
    text_right(
        fonts,
        &format!("{} · {:.0} М", ev.kind.tag(), ev.trigger_m),
        card.x + card.w - 22.0,
        card.y + 34.0,
        Face::Bold,
        8.6,
        rgba(0x8FA8B5, 0.85),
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
    let _ = draw_para(fonts, ev.body, inner_x, layout.body_y - 11.2, Face::Body, 11.2, 16.4, rgba(0xD5E2E9, 0.90), inner_w);

    // Варианты ответа: крупные тактильные блоки с откликом на hover/press.
    let tw = inner_w - 48.0;
    for (i, ch) in ev.choices.iter().enumerate() {
        let r = layout.choices[i];
        let blocked = ch.need.map_or(false, |req| !req.met(&game.run));
        let hovered = !blocked && input.hover_in(r);
        let pressed = !blocked && input.down_in(r);
        let ch_accent = if blocked { rgba(0x56646F, 0.9) } else { accent };

        // Фон варианта: полупрозрачная подложка + цветовой код типа события.
        let mut bg = rgba(0x0A0E14, 0.82);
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

        // Клавиша-чип.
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

        // Тексты варианта.
        let tx = r.x + 46.0;
        let label_col = if blocked {
            rgba(0x93A5B0, 0.50)
        } else if hovered {
            WHITE
        } else {
            C_SNOW
        };
        let mut top = r.y + 8.0 + dy;
        top = draw_para(fonts, ch.label, tx, top, Face::Bold, 13.5, 18.0, label_col, tw);
        top += 2.0;
        top = draw_para(
            fonts,
            ch.hint,
            tx,
            top,
            Face::Body,
            10.0,
            13.0,
            if blocked { rgba(0x8A9AA5, 0.42) } else { rgba(0xA9BFCA, 0.86) },
            tw,
        );
        top += 3.5;
        if let Some(req) = ch.need {
            let req_col = if blocked { C_ALARM } else { mixc(C_FROST, WHITE, 0.1) };
            let req_txt = if blocked {
                format!("УСЛОВИЕ: {} · НЕ ВЫПОЛНЕНО", req.label().to_uppercase())
            } else {
                format!("УСЛОВИЕ: {} · ВЫПОЛНЕНО", req.label().to_uppercase())
            };
            text(fonts, &req_txt, tx, top + 9.4, Face::Bold, 9.2, req_col);
            top += 12.5;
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
        "1 · 2 · 3 ИЛИ КЛИК — ВЫБРАТЬ ВАРИАНТ",
        card.x + card.w * 0.5,
        layout.footer_y,
        Face::Bold,
        8.6,
        rgba(0x8FA8B5, 0.72),
    );
}

// ---------------------------------------------------------------------------
// Пауза
// ---------------------------------------------------------------------------

fn draw_pause(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    // Затемнение.
    fill(0.0, 0.0, LOGICAL_W, LOGICAL_H, rgba(0x020406, 0.74));
    let card = Rect::new(60.0, 286.0, 420.0, 330.0);
    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), C_FROST);
    fill(card.x, card.y, card.w, 2.0, C_FROST);

    // Заголовок.
    text_center(fonts, "ПАУЗА", 270.0, 344.0, Face::Head, 34.0, C_SNOW);
    fill(140.0, 356.0, 260.0, 1.0, rgba(0xFFFFFF, 0.07));
    fill(248.0, 355.0, 44.0, 2.0, C_FROST);
    text_center(
        fonts,
        &format!("РЕЙС ПРИОСТАНОВЛЕН · {:.0} М · СЕКТОР «{}»", run.pos.clamp(0.0, TRACK_END), SECTOR_NAMES[run.sector()]),
        270.0,
        373.0,
        Face::Bold,
        8.8,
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
        "НАЧАТЬ ЗАНОВО",
        None,
        BtnKind::Secondary,
        C_BRASS,
        BtnStyle::new(input, PAUSE_RESTART, false),
    );
    button(
        fonts,
        PAUSE_MENU,
        "ВЫЙТИ В МЕНЮ",
        None,
        BtnKind::Danger,
        C_ALARM,
        BtnStyle::new(input, PAUSE_MENU, false),
    );
    text_center(fonts, "ESC / P — ПРОДОЛЖИТЬ · G — ГРАФИКА", 270.0, 603.0, Face::Bold, 8.2, rgba(0x7F99A7, 0.78));
}

// ---------------------------------------------------------------------------
// Итоги рейса
// ---------------------------------------------------------------------------

fn fmt_time(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn outcome_tile(fonts: &Fonts, r: Rect, label: &str, value: &str, accent: Color) {
    // Полупрозрачная плитка с левым акцентом 2px, без рамки.
    fill(r.x, r.y, r.w, r.h, rgba(0x0A0E14, 0.82));
    fill(r.x, r.y, 2.0, r.h, with_a(accent, 0.85));
    fill(r.x, r.y, r.w, 1.0, rgba(0xFFFFFF, 0.04));
    text(fonts, label, r.x + 11.0, r.y + 16.0, Face::Bold, 7.6, rgba(0x8FA8B5, 0.88));
    let mut vsize = 19.0;
    while text_w(fonts, value, Face::Head, vsize) > r.w - 20.0 && vsize > 10.0 {
        vsize -= 0.5;
    }
    text(fonts, value, r.x + 11.0, r.y + 40.0, Face::Head, vsize, accent);
}

fn draw_outcome(game: &Game, fonts: &Fonts, input: &InputFrame) {
    let run = &game.run;
    let outcome = run.outcome.unwrap_or(Outcome::Defeat(DefeatReason::Hull));
    let victory = outcome.is_victory();
    let accent = if victory { C_BRASS } else { C_ALARM };
    let t = game.time;

    // Затемнение.
    fill(0.0, 0.0, LOGICAL_W, LOGICAL_H, rgba(0x020406, 0.80));
    let card = Rect::new(32.0, 214.0, 476.0, 652.0);
    let inner_x = card.x + 24.0;
    let inner_w = card.w - 48.0;

    fill(card.x + 6.0, card.y + 8.0, card.w, card.h, rgba(0x000000, 0.38));
    panel(card.x, card.y, card.w, card.h, rgb(0x080D12), rgba(0x2C3540, 0.95), accent);
    fill(card.x, card.y, card.w, 2.0, with_a(accent, 0.85));

    // Верхняя строка.
    let tag = if victory { "РЕЙС ЗАВЕРШЁН · ПОБЕДА" } else { "РЕЙС ЗАВЕРШЁН · ПОРАЖЕНИЕ" };
    text(fonts, tag, inner_x, card.y + 32.0, Face::Bold, 9.2, accent);
    text_right(fonts, "FROSTLINE 09 // LAST EXPRESS", card.x + card.w - 24.0, card.y + 32.0, Face::Bold, 8.0, rgba(0x7F99A7, 0.85));

    // Заголовок.
    let title = outcome.title().to_uppercase();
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
        outcome.body(),
        inner_x,
        card.y + 100.0,
        Face::Body,
        11.2,
        16.4,
        rgba(0xD3E0E7, 0.90),
        inner_w,
    );

    // ---- Плитки статистики ----
    let stats_y = (card.y + 206.0).max(body_end + 14.0);
    let gap = 7.0;
    let tile_w = (inner_w - gap * 2.0) / 3.0;
    let tile_h = 52.0;
    let max_hull = run.max_hull().max(1.0);
    let tiles_top: [(&str, String, Color); 3] = [
        ("ПРОЙДЕНО", format!("{:.0} М", run.pos.clamp(0.0, TRACK_END)), C_FROST),
        ("ВРЕМЯ В ПУТИ", fmt_time(run.time), C_SNOW),
        ("СТЫКОВКИ", format!("{}/5", run.stations_docked.min(5)), C_FROST),
    ];
    let tiles_bot: [(&str, String, Color); 3] = [
        ("КОРПУС", format!("{:.0}/{:.0}", run.hull.max(0.0), max_hull), if run.hull / max_hull <= 0.35 { C_ALARM } else { C_FROST }),
        ("МОРАЛЬ", format!("{:.0}", run.morale.clamp(0.0, MORALE_MAX)), if run.morale <= 28.0 { C_ALARM } else { C_BRASS }),
        ("РЕКОРД", format!("{:.0} М", game.best_m.max(0.0)), C_BRASS),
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
    text(fonts, "МАРШРУТ", inner_x, route_y - 12.0, Face::Bold, 8.2, rgba(0x8FA8B5, 0.85));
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
        let lbl = if is_dome { "КУПОЛ".to_string() } else { format!("{}", (i + 1) * 1000) };
        let lbl_col = if reached { with_a(accent, 0.95) } else { rgba(0x708896, 0.8) };
        text_center(fonts, &lbl, sx, line_y + 25.0, Face::Bold, 7.8, lbl_col);
    }
    let mx = line_x0 + (line_x1 - line_x0) * pos01;
    fill(mx - 1.0, line_y - 7.0, 2.0, 14.0, C_WARM);
    draw_triangle(vec2(mx, line_y - 12.0), vec2(mx - 4.0, line_y - 18.0), vec2(mx + 4.0, line_y - 18.0), C_WARM);

    // ---- Новый рекорд / победы ----
    let note_y = route_y + 38.0;
    if run.new_record && run.pos > game.best_m - 0.5 && run.pos > 1.0 {
        let pulse = 0.72 + 0.28 * (t * 4.0).sin().abs();
        let nr = Rect::new(inner_x, note_y, inner_w, 26.0);
        fill(nr.x, nr.y, nr.w, nr.h, rgba(0x0A0E14, 0.82));
        fill(nr.x, nr.y, 2.0, nr.h, with_a(C_BRASS, pulse));
        fill(nr.x, nr.y, nr.w, 1.0, rgba(0xE29A3B, 0.22 * pulse));
        text_center_rect(fonts, &format!("НОВЫЙ РЕКОРД ДАЛЬНОСТИ · {:.0} М", run.pos.clamp(0.0, TRACK_END)), nr, Face::Bold, 9.8, C_BRASS);
    } else {
        text_center(
            fonts,
            &format!("ЛУЧШИЙ РЕЗУЛЬТАТ: {:.0} М · ПОБЕД ВСЕГО: {}", game.best_m.max(0.0), game.wins),
            card.x + card.w * 0.5,
            note_y + 17.0,
            Face::Bold,
            9.0,
            rgba(0x8FA8B5, 0.85),
        );
    }

    // ---- Кнопки ----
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
