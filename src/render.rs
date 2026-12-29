//! FROSTLINE 09: LAST EXPRESS — процедурный 2.5D-рендер без внешних PNG.
//!
//! Вся сцена собирается из треугольников (`Painter` -> `draw_mesh`) в
//! логическом кадре 540x960 и рендерится в `RenderTarget`:
//!   ECO   — 324x576 (0.6x), `FilterMode::Nearest`, без шейдеров;
//!   MED   — 540x960, шейдер с прожектором, тёплым светом и лёгким bloom;
//!   ULTRA — 540x960, полный постпроцесс (рефлексы, марево, метель, искры).
//!
//! После сцены `present` выводит RenderTarget в окно с letterbox 9:16 и
//! оставляет активной камеру логических координат для UI-слоя.

use macroquad::miniquad::{UniformDesc, UniformType};
use macroquad::prelude::*;

use crate::state::{
    HazardKind, HazardState, Game, GfxMode, SceneVals, Track, CAR_COUNT, CAR_GAP, CAR_W,
    ICE_SMASH_SPEED, LOGICAL_H, LOGICAL_W, PANEL_Y, PX_PER_M, SCENE_Y, STATION_POS, TRAIN_X,
};

// ---------------------------------------------------------------------------
// Палитра
// ---------------------------------------------------------------------------

pub const C_BG: Color = Color::new(0.0196, 0.0235, 0.0314, 1.0); // #050608
#[allow(dead_code)]
pub const C_STEEL: Color = Color::new(0.0667, 0.0784, 0.0980, 1.0); // #111419
pub const C_FRAME: Color = Color::new(0.1725, 0.2078, 0.2510, 1.0); // #2C3540
pub const C_BRASS: Color = Color::new(0.8863, 0.6039, 0.2314, 1.0); // #E29A3B
pub const C_FROST: Color = Color::new(0.3216, 0.6471, 0.7216, 1.0); // #52A5B8
pub const C_ALARM: Color = Color::new(0.7882, 0.2314, 0.2196, 1.0); // #C93B38
pub const C_SNOW: Color = Color::new(0.7412, 0.8392, 0.8824, 1.0);
#[allow(dead_code)]
pub const C_SNOW_DIM: Color = Color::new(0.4902, 0.6039, 0.6667, 1.0);
#[allow(dead_code)]
pub const C_INK: Color = Color::new(0.0196, 0.0275, 0.0392, 1.0);
pub const C_WARM: Color = Color::new(0.9569, 0.7020, 0.3529, 1.0);

pub fn rgb(hex: u32) -> Color {
    Color::from_rgba(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
        255,
    )
}

pub fn rgba(hex: u32, a: f32) -> Color {
    Color::from_rgba(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn with_a(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, (c.a * a).clamp(0.0, 1.0))
}

pub fn mixc(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

// ---------------------------------------------------------------------------
// Композиция сцены (логические координаты 540x960)
// ---------------------------------------------------------------------------

/// Линия горизонта.
pub const HORIZON: f32 = 392.0;
/// Экранная Y-координата рельса под поездом.
pub const RAIL_Y: f32 = 584.0;
/// Вертикальное преувеличение профиля пути, px на метр.
const TRACK_ELEV: f32 = 13.0;
/// Позиция центра состава (середина между вагонами).
const TRAIN_MID_X: f32 = TRAIN_X - (CAR_COUNT as f32 * CAR_W + (CAR_COUNT as f32 - 1.0) * CAR_GAP) * 0.5;

// ---------------------------------------------------------------------------
// Детерминированный шум
// ---------------------------------------------------------------------------

#[inline]
pub fn hash01(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn hash2(a: u32, b: u32) -> f32 {
    hash01(a.wrapping_mul(7919).wrapping_add(b.wrapping_mul(104_729)).wrapping_add(17))
}

#[inline]
fn wrap(v: f32, m: f32) -> f32 {
    let r = v % m;
    if r < 0.0 {
        r + m
    } else {
        r
    }
}

// ---------------------------------------------------------------------------
// Аффинное преобразование (для наклона поезда и деталей)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub ox: f32,
    pub oy: f32,
    pub c: f32,
    pub s: f32,
}

impl Xf {
    #[allow(dead_code)]
    pub fn identity() -> Self {
        Xf {
            ox: 0.0,
            oy: 0.0,
            c: 1.0,
            s: 0.0,
        }
    }

    pub fn new(ox: f32, oy: f32, rot: f32) -> Self {
        Xf {
            ox,
            oy,
            c: rot.cos(),
            s: rot.sin(),
        }
    }

    #[inline]
    pub fn map(&self, x: f32, y: f32) -> Vec2 {
        vec2(self.ox + x * self.c - y * self.s, self.oy + x * self.s + y * self.c)
    }

    #[inline]
    #[allow(dead_code)]
    pub fn mapv(&self, p: Vec2) -> Vec2 {
        self.map(p.x, p.y)
    }
}

// ---------------------------------------------------------------------------
// Painter: накопление треугольников в один Mesh
// ---------------------------------------------------------------------------

/// Максимум вершин в одном mesh. Держим заметно ниже лимитов батчера macroquad
/// (10000 вершин / 5000 индексов на draw call), чтобы ничего не обрезалось.
const MAX_VERTS: usize = 2_400;

pub struct Painter {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    batches: usize,
}

impl Painter {
    pub fn new() -> Self {
        Painter {
            vertices: Vec::with_capacity(4096),
            indices: Vec::with_capacity(6144),
            batches: 0,
        }
    }

    fn flush(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let mesh = Mesh {
            vertices: std::mem::take(&mut self.vertices),
            indices: std::mem::take(&mut self.indices),
            texture: None,
        };
        draw_mesh(&mesh);
        self.batches += 1;
        // Возвращаем аллокации для переиспользования.
        self.vertices = mesh.vertices;
        self.indices = mesh.indices;
        self.vertices.clear();
        self.indices.clear();
    }

    #[inline]
    fn ensure(&mut self, extra_verts: usize) {
        if self.vertices.len() + extra_verts >= MAX_VERTS {
            self.flush();
        }
    }

    #[inline]
    fn push_vertex(&mut self, p: Vec2, color: Color) -> u16 {
        let idx = self.vertices.len() as u16;
        self.vertices.push(Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, color));
        idx
    }

    /// Треугольник с цветами вершин.
    pub fn tri4(&mut self, a: Vec2, b: Vec2, c: Vec2, ca: Color, cb: Color, cc: Color) {
        self.ensure(3);
        let i = self.vertices.len() as u16;
        self.push_vertex(a, ca);
        self.push_vertex(b, cb);
        self.push_vertex(c, cc);
        self.indices.extend_from_slice(&[i, i + 1, i + 2]);
    }

    pub fn tri(&mut self, a: Vec2, b: Vec2, c: Vec2, color: Color) {
        self.tri4(a, b, c, color, color, color);
    }

    /// Четырёхугольник a->b->c->d (по часовой или против — не важно, culling выключен).
    pub fn quad4(&mut self, a: Vec2, b: Vec2, c: Vec2, d: Vec2, colors: [Color; 4]) {
        self.ensure(4);
        let i = self.vertices.len() as u16;
        self.push_vertex(a, colors[0]);
        self.push_vertex(b, colors[1]);
        self.push_vertex(c, colors[2]);
        self.push_vertex(d, colors[3]);
        self.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    pub fn quad(&mut self, a: Vec2, b: Vec2, c: Vec2, d: Vec2, color: Color) {
        self.quad4(a, b, c, d, [color, color, color, color]);
    }

    /// Прямоугольник с вертикальным градиентом (top -> bottom).
    pub fn rect_grad_v(&mut self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.quad4(
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
            [top, top, bottom, bottom],
        );
    }

    /// Прямоугольник с горизонтальным градиентом (left -> right).
    #[allow(dead_code)]
    pub fn rect_grad_h(&mut self, x: f32, y: f32, w: f32, h: f32, left: Color, right: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.quad4(
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
            [left, right, right, left],
        );
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.rect_grad_v(x, y, w, h, color, color);
    }

    /// Выпуклый многоугольник (веером из первой вершины).
    pub fn poly(&mut self, pts: &[Vec2], color: Color) {
        if pts.len() < 3 {
            return;
        }
        for i in 1..pts.len() - 1 {
            self.tri(pts[0], pts[i], pts[i + 1], color);
        }
    }

    /// Многоугольник с цветами по вершинам (тот же веер).
    #[allow(dead_code)]
    pub fn poly4(&mut self, pts: &[Vec2], cols: &[Color]) {
        if pts.len() < 3 || cols.len() != pts.len() {
            return;
        }
        for i in 1..pts.len() - 1 {
            self.tri4(pts[0], pts[i], pts[i + 1], cols[0], cols[i], cols[i + 1]);
        }
    }

    /// Круг (или эллипс) со сглаживанием цветом.
    pub fn circle(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: Color, seg: usize) {
        if rx <= 0.0 || ry <= 0.0 || seg < 3 {
            return;
        }
        let center = vec2(cx, cy);
        let mut prev = vec2(cx + rx, cy);
        for i in 1..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let cur = vec2(cx + rx * a.cos(), cy + ry * a.sin());
            self.tri(center, prev, cur, color);
            prev = cur;
        }
    }

    /// Круг с радиальным градиентом (центр c0 -> край c1).
    pub fn circle_grad(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        c0: Color,
        c1: Color,
        seg: usize,
    ) {
        if rx <= 0.0 || ry <= 0.0 || seg < 3 {
            return;
        }
        let center = vec2(cx, cy);
        let mut prev = vec2(cx + rx, cy);
        for i in 1..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let cur = vec2(cx + rx * a.cos(), cy + ry * a.sin());
            self.tri4(center, prev, cur, c0, c1, c1);
            prev = cur;
        }
    }

    /// Кольцо (arc) между углами a0..a1 (радианы).
    #[allow(dead_code)]
    pub fn arc_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r0: f32,
        r1: f32,
        a0: f32,
        a1: f32,
        color: Color,
        seg: usize,
    ) {
        if seg < 1 {
            return;
        }
        for i in 0..seg {
            let t0 = i as f32 / seg as f32;
            let t1 = (i + 1) as f32 / seg as f32;
            let b0 = a0 + (a1 - a0) * t0;
            let b1 = a0 + (a1 - a0) * t1;
            let p0 = vec2(cx + r0 * b0.cos(), cy + r0 * b0.sin());
            let p1 = vec2(cx + r1 * b0.cos(), cy + r1 * b0.sin());
            let p2 = vec2(cx + r1 * b1.cos(), cy + r1 * b1.sin());
            let p3 = vec2(cx + r0 * b1.cos(), cy + r0 * b1.sin());
            self.quad(p0, p1, p2, p3, color);
        }
    }

    /// Отрезок постоянной толщины.
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        let a = vec2(x1, y1);
        let b = vec2(x2, y2);
        let d = b - a;
        let len = d.length();
        if len < 1e-4 || width <= 0.0 {
            return;
        }
        let n = vec2(-d.y, d.x) / len * (width * 0.5);
        self.quad(a + n, b + n, b - n, a - n, color);
    }

    pub fn polyline(&mut self, pts: &[Vec2], width: f32, color: Color) {
        for w in pts.windows(2) {
            self.line(w[0].x, w[0].y, w[1].x, w[1].y, width, color);
        }
    }

    // ---- Варианты с трансформацией ----

    pub fn rect_xf(&mut self, xf: &Xf, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.quad(
            xf.map(x, y),
            xf.map(x + w, y),
            xf.map(x + w, y + h),
            xf.map(x, y + h),
            color,
        );
    }

    pub fn rect_xf_grad_v(
        &mut self,
        xf: &Xf,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top: Color,
        bottom: Color,
    ) {
        self.quad4(
            xf.map(x, y),
            xf.map(x + w, y),
            xf.map(x + w, y + h),
            xf.map(x, y + h),
            [top, top, bottom, bottom],
        );
    }

    pub fn poly_xf(&mut self, xf: &Xf, pts: &[(f32, f32)], color: Color) {
        if pts.len() < 3 {
            return;
        }
        let p0 = xf.map(pts[0].0, pts[0].1);
        for i in 1..pts.len() - 1 {
            let p1 = xf.map(pts[i].0, pts[i].1);
            let p2 = xf.map(pts[i + 1].0, pts[i + 1].1);
            self.tri(p0, p1, p2, color);
        }
    }

    pub fn circle_xf(&mut self, xf: &Xf, cx: f32, cy: f32, rx: f32, ry: f32, color: Color, seg: usize) {
        if rx <= 0.0 || ry <= 0.0 || seg < 3 {
            return;
        }
        let c = xf.map(cx, cy);
        let mut prev = xf.map(cx + rx, cy);
        for i in 1..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let cur = xf.map(cx + rx * a.cos(), cy + ry * a.sin());
            self.tri(c, prev, cur, color);
            prev = cur;
        }
    }

    #[allow(dead_code)]
    pub fn circle_xf_grad(
        &mut self,
        xf: &Xf,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        c0: Color,
        c1: Color,
        seg: usize,
    ) {
        if rx <= 0.0 || ry <= 0.0 || seg < 3 {
            return;
        }
        let c = xf.map(cx, cy);
        let mut prev = xf.map(cx + rx, cy);
        for i in 1..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let cur = xf.map(cx + rx * a.cos(), cy + ry * a.sin());
            self.tri4(c, prev, cur, c0, c1, c1);
            prev = cur;
        }
    }
}

// ---------------------------------------------------------------------------
// Шейдеры постобработки (MED / ULTRA)
// ---------------------------------------------------------------------------

const POST_VERT: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model;
uniform mat4 Projection;
varying vec2 v_uv;
varying vec2 v_screen;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    v_uv = texcoord;
    v_screen = position.xy;
}
"#;

const POST_MED_FRAG: &str = r#"#version 100
precision mediump float;
varying vec2 v_uv;
varying vec2 v_screen;
uniform sampler2D Texture;
uniform float u_time;
uniform vec4 u_beam;
uniform vec4 u_train;
uniform vec4 u_glow;
// x — крио-шторм, y — аврора, z — салют, w — праздничный пунш (0..1).
uniform vec4 u_fx;

// Хэш без sin() и больших произведений: безопасен для mediump (fp16) на мобильных.
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    vec2 uv = v_uv;
    vec2 sp = v_screen;
    vec2 px = vec2(1.0 / 540.0, 1.0 / 960.0);
    float in_scene = step(166.0, sp.y) * step(sp.y, 728.0);

    vec3 base = texture2D(Texture, uv).rgb;

    // Мягкий 4-tap bloom по ярким участкам.
    vec3 b = vec3(0.0);
    b += texture2D(Texture, uv + vec2( 2.0 * px.x, 0.0)).rgb;
    b += texture2D(Texture, uv + vec2(-2.0 * px.x, 0.0)).rgb;
    b += texture2D(Texture, uv + vec2(0.0,  2.5 * px.y)).rgb;
    b += texture2D(Texture, uv + vec2(0.0, -2.5 * px.y)).rgb;
    b *= 0.25;
    float lum = max(b.r, max(b.g, b.b));
    vec3 col = base + b * smoothstep(0.42, 0.95, lum) * 0.38;

    // Процедурный объёмный конус прожектора.
    vec2 origin = vec2(u_beam.x * 540.0, u_beam.y * 960.0);
    vec2 d = sp - origin;
    float ahead = d.x;
    if (ahead > 0.0 && u_beam.z > 0.01) {
        float spread = 8.0 + ahead * 0.44;
        float axis = -ahead * 0.045;
        float band = 1.0 - smoothstep(0.0, spread, abs(d.y - axis));
        float fall = (1.0 - smoothstep(u_beam.w * 0.15, u_beam.w, ahead)) * smoothstep(0.0, 20.0, ahead);
        float dust = 0.84 + 0.16 * sin(d.y * 0.23 + u_time * 0.8 + ahead * 0.02);
        float beam = band * fall * dust * u_beam.z;
        col += vec3(1.0, 0.78, 0.46) * beam * 0.26 * in_scene;
        // Пылинки в луче.
        float spk = step(0.9975, hash21(mod(floor(sp * 0.5) + floor(u_time * 6.0), vec2(97.0))));
        col += vec3(1.0, 0.86, 0.62) * beam * spk * 0.55 * in_scene;
    }

    // Тёплый ореол окон и топки вокруг состава (пунш делает его чуть теплее).
    vec2 tc = (sp - vec2(u_train.x * 540.0, u_train.y * 960.0)) / vec2(180.0, 90.0);
    float halo = exp(-dot(tc, tc) * 1.35) * u_glow.x;
    col += vec3(1.0, 0.58, 0.24) * halo * 0.16 * (1.0 + 0.22 * u_fx.w) * in_scene;

    // --- Крио-шторм: белая мгла, падение контраста и видимости ---
    if (u_fx.x > 0.01) {
        float fog_n = 0.55 + 0.45 * vnoise(vec2(sp.x * 0.018 + u_time * 0.45, sp.y * 0.035 - u_time * 0.9));
        float depth = 0.42 + 0.58 * smoothstep(166.0, 580.0, sp.y);
        float fog = fog_n * depth * u_fx.x;
        col = mix(col, vec3(0.60, 0.71, 0.78), clamp(fog * 0.74, 0.0, 0.82) * in_scene);
        float grey = dot(col, vec3(0.30, 0.59, 0.11));
        col = mix(col, vec3(grey), 0.32 * u_fx.x * in_scene);
    }

    // --- Северное сияние: изумрудно-бирюзовые полотна поверх неба ---
    if (u_fx.y > 0.01) {
        float wav = 0.5 + 0.5 * sin(sp.x * 0.016 + sp.y * 0.028 + u_time * 0.5);
        float rays = 0.55 + 0.45 * sin(sp.x * 0.19 + sin(sp.x * 0.027) * 2.4 - u_time * 0.7);
        float band = smoothstep(166.0, 205.0, sp.y) * (1.0 - smoothstep(380.0, 520.0, sp.y));
        vec3 ac = mix(vec3(0.16, 0.90, 0.62), vec3(0.20, 0.80, 0.95), wav);
        col += ac * (0.13 + 0.18 * wav) * rays * band * u_fx.y * in_scene;
        // Бирюзовый отблеск на снегу.
        float refl = smoothstep(440.0, 690.0, sp.y);
        col += vec3(0.18, 0.82, 0.72) * refl * (0.08 + 0.08 * rays) * u_fx.y * in_scene;
    }

    // --- Новогодний салют: цветные блики на снегу и рельсах ---
    if (u_fx.z > 0.01) {
        float pulse = 0.62 + 0.38 * sin(u_time * 7.0) * sin(u_time * 3.1 + 1.3);
        float wav = 0.5 + 0.5 * sin(sp.x * 0.021 + u_time * 1.1);
        vec3 fc = mix(vec3(1.0, 0.74, 0.36), vec3(0.30, 0.86, 0.84), wav);
        float pool = smoothstep(440.0, 700.0, sp.y);
        col += fc * pool * u_fx.z * (0.08 + 0.08 * pulse) * in_scene;
    }

    // Виньетка и лёгкое зерно.
    vec2 vg = (sp / vec2(540.0, 960.0) - 0.5) * vec2(1.05, 0.9);
    float vig = 1.0 - 0.34 * smoothstep(0.28, 0.82, length(vg));
    col *= mix(1.0, vig, in_scene);
    float grain = (hash21(mod(floor(sp) + vec2(fract(u_time) * 13.0), vec2(97.0))) - 0.5) * 0.028;
    col += grain * in_scene;

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
"#;

const POST_ULTRA_FRAG: &str = r#"#version 100
precision mediump float;
varying vec2 v_uv;
varying vec2 v_screen;
uniform sampler2D Texture;
uniform float u_time;
uniform vec4 u_beam;
uniform vec4 u_train;
uniform vec4 u_glow;
// x — крио-шторм, y — аврора, z — салют, w — праздничный пунш (0..1).
uniform vec4 u_fx;

// Хэш без sin() и больших произведений: безопасен для mediump (fp16) на мобильных.
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    vec2 uv = v_uv;
    vec2 sp = v_screen;
    vec2 px = vec2(1.0 / 540.0, 1.0 / 960.0);
    float in_scene = step(166.0, sp.y) * step(sp.y, 728.0);

    // Тепловое марево у котла реакторного вагона (искажение uv).
    vec2 reactor = vec2(u_train.x * 540.0 - 67.0, u_train.y * 960.0);
    vec2 hd = (sp - reactor) / vec2(56.0, 86.0);
    float hot = exp(-dot(hd, hd) * 1.4) * (0.35 + u_glow.z) * in_scene;
    vec2 wobble = vec2(
        sin(sp.y * 0.16 + u_time * 3.4) + 0.5 * sin(sp.y * 0.37 - u_time * 2.1),
        cos(sp.x * 0.19 + u_time * 2.6)
    ) * 0.0022 * hot;
    vec2 suv = uv + wobble;

    vec3 base = texture2D(Texture, suv).rgb;

    // Двухрадиусный bloom (5 отсчётов).
    vec3 b1 = vec3(0.0);
    b1 += texture2D(Texture, suv + vec2( 2.0 * px.x, 0.0)).rgb;
    b1 += texture2D(Texture, suv + vec2(-2.0 * px.x, 0.0)).rgb;
    b1 += texture2D(Texture, suv + vec2(0.0,  2.0 * px.y)).rgb;
    b1 += texture2D(Texture, suv + vec2(0.0, -2.0 * px.y)).rgb;
    b1 *= 0.25;
    vec3 b2 = texture2D(Texture, suv + vec2(7.0 * px.x, 0.0)).rgb
            + texture2D(Texture, suv + vec2(-7.0 * px.x, 0.0)).rgb
            + texture2D(Texture, suv + vec2(0.0, 7.0 * px.y)).rgb
            + texture2D(Texture, suv + vec2(0.0, -7.0 * px.y)).rgb;
    b2 *= 0.25;
    float lum1 = max(b1.r, max(b1.g, b1.b));
    float lum2 = max(b2.r, max(b2.g, b2.b));
    vec3 col = base
        + b1 * smoothstep(0.40, 0.92, lum1) * 0.42
        + b2 * smoothstep(0.30, 0.85, lum2) * 0.38;

    // Холодные рефлексы северного сияния на снегу (нижняя часть сцены).
    float aur = u_glow.y * smoothstep(430.0, 700.0, sp.y) * in_scene;
    float streak = 0.5 + 0.5 * sin(sp.x * 0.035 + sin(sp.x * 0.011) * 3.0 + u_time * 0.35);
    float frost_reflex = aur * (0.18 + 0.22 * streak) * (0.55 + 0.45 * vnoise(vec2(sp.x * 0.04, sp.y * 0.09 + u_time * 0.12)));
    col += vec3(0.20, 0.62, 0.66) * frost_reflex * 0.32;

    // Событие «Северное сияние»: изумрудно-бирюзовые полотна поверх неба и блики на снегу.
    if (u_fx.y > 0.01) {
        float aWav = 0.5 + 0.5 * sin(sp.x * 0.016 + sp.y * 0.03 + u_time * 0.55);
        float aWav2 = 0.5 + 0.5 * sin(sp.x * 0.041 - sp.y * 0.021 - u_time * 0.8 + 1.9);
        float aRays = 0.58 + 0.42 * sin(sp.x * 0.21 + sin(sp.x * 0.028) * 2.6 - u_time * 0.9 + sp.y * 0.012);
        float aBand = smoothstep(166.0, 200.0, sp.y) * (1.0 - smoothstep(390.0, 540.0, sp.y));
        vec3 aCol = mix(vec3(0.14, 0.92, 0.62), vec3(0.18, 0.82, 0.98), aWav2);
        float curtain = (0.35 + 0.45 * aWav + 0.20 * aWav2) * aRays;
        col += aCol * curtain * aBand * u_fx.y * 0.27 * in_scene;
        float aRefl = smoothstep(470.0, 690.0, sp.y) * in_scene;
        col += mix(vec3(0.16, 0.82, 0.62), vec3(0.20, 0.78, 0.92), aWav) * aRefl * (0.12 + 0.10 * aRays) * u_fx.y;
    }

    // Тёплые рефлексы от фар и окон на снегу перед составом.
    float wr = (sp.x - 430.0) / 150.0;
    float warm_pool = smoothstep(540.0, 690.0, sp.y) * exp(-wr * wr);
    col += vec3(1.0, 0.62, 0.28) * warm_pool * in_scene * (0.08 + 0.16 * u_beam.z);

    // Объёмный луч прожектора с пылью и лёгкими лучами.
    vec2 origin = vec2(u_beam.x * 540.0, u_beam.y * 960.0);
    vec2 d = sp - origin;
    float ahead = d.x;
    if (ahead > 0.0 && u_beam.z > 0.01) {
        float spread = 9.0 + ahead * 0.46;
        float axis = -ahead * 0.05;
        float band = 1.0 - smoothstep(0.0, spread, abs(d.y - axis));
        float band2 = 1.0 - smoothstep(0.0, spread * 0.55, abs(d.y - axis));
        float fall = (1.0 - smoothstep(u_beam.w * 0.12, u_beam.w, ahead)) * smoothstep(0.0, 18.0, ahead);
        float ray = 0.72 + 0.28 * sin(d.y * 0.21 + u_time * 0.6) * sin(d.y * 0.07 - u_time * 0.4 + ahead * 0.015);
        float n1 = vnoise(vec2(ahead * 0.025 - u_time * 0.55, d.y * 0.04));
        float n2 = vnoise(vec2(ahead * 0.06 - u_time * 1.1, d.y * 0.08 + 13.0));
        float dust = 0.68 + 0.32 * n1 * (0.6 + 0.4 * n2);
        float beam = band * fall * ray * dust * u_beam.z;
        col += vec3(1.0, 0.80, 0.48) * beam * 0.30 * in_scene;
        col += vec3(1.0, 0.92, 0.74) * band2 * fall * dust * u_beam.z * 0.16 * in_scene;
        // Кружащиеся в луче снежинки.
        vec2 gp = mod(floor(sp * 0.62 + vec2(-u_time * 18.0, u_time * 26.0)), vec2(97.0));
        float spk = step(0.992, hash21(gp));
        col += vec3(1.0, 0.9, 0.72) * beam * spk * 1.1 * in_scene;
    }

    // Тёплый ореол состава + мерцание топки.
    vec2 tc = (sp - vec2(u_train.x * 540.0, u_train.y * 960.0)) / vec2(190.0, 95.0);
    float halo = exp(-dot(tc, tc) * 1.3) * u_glow.x;
    float flick = 0.86 + 0.14 * sin(u_time * 11.0) * sin(u_time * 6.3);
    col += vec3(1.0, 0.56, 0.22) * halo * 0.17 * (1.0 + 0.22 * u_fx.w) * flick * in_scene;

    // Мерцание инея на стекле / холодная дымка у горизонта.
    float hy = (sp.y - 392.0) / 70.0;
    float haze = exp(-hy * hy) * in_scene;
    col += vec3(0.16, 0.34, 0.40) * haze * 0.10;

    // --- Крио-шторм: плотная белая мгла, теряется контраст и дальний план ---
    if (u_fx.x > 0.01) {
        float fn = vnoise(vec2(sp.x * 0.014 + u_time * 0.42, sp.y * 0.03 - u_time * 0.85));
        float fn2 = vnoise(vec2(sp.x * 0.035 - u_time * 0.7, sp.y * 0.06 + 7.0));
        float depth = 0.40 + 0.60 * smoothstep(166.0, 590.0, sp.y);
        float fog = (0.50 + 0.35 * fn + 0.15 * fn2) * depth;
        col = mix(col, vec3(0.58, 0.69, 0.76), clamp(fog * u_fx.x * 0.82, 0.0, 0.86) * in_scene);
        float grey = dot(col, vec3(0.30, 0.59, 0.11));
        col = mix(col, vec3(grey), 0.38 * u_fx.x * in_scene);
        col *= 1.0 - 0.14 * u_fx.x * in_scene;
    }

    // --- Новогодний салют: праздничные блики на снегу и рельсах ---
    if (u_fx.z > 0.01) {
        float fPulse = 0.60 + 0.40 * sin(u_time * 7.5) * sin(u_time * 3.3 + 1.1);
        float fWav = 0.5 + 0.5 * sin(sp.x * 0.023 + u_time * 1.3);
        vec3 fCol = mix(vec3(1.0, 0.72, 0.34), vec3(0.26, 0.86, 0.82), fWav);
        float pool = smoothstep(430.0, 700.0, sp.y);
        col += fCol * pool * u_fx.z * (0.10 + 0.11 * fPulse) * in_scene;
        float rail = smoothstep(540.0, 592.0, sp.y) * (1.0 - smoothstep(592.0, 640.0, sp.y));
        col += fCol * rail * u_fx.z * 0.10 * fPulse * in_scene;
    }

    // Виньетка, зерно, хроматическая кромка по краям.
    vec2 vg = (sp / vec2(540.0, 960.0) - 0.5) * vec2(1.05, 0.9);
    float vig = 1.0 - 0.38 * smoothstep(0.26, 0.84, length(vg));
    col *= mix(1.0, vig, in_scene);
    float edge = smoothstep(0.35, 0.72, length(vg));
    col.r += (texture2D(Texture, suv + vec2(px.x * 1.6, 0.0)).r - base.r) * edge * 0.6 * in_scene;
    col.b += (texture2D(Texture, suv - vec2(px.x * 1.6, 0.0)).b - base.b) * edge * 0.6 * in_scene;
    float grain = (hash21(mod(floor(sp) + vec2(fract(u_time) * 13.0), vec2(97.0))) - 0.5) * 0.032;
    col += grain * in_scene;

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
"#;

// ---------------------------------------------------------------------------
// Renderer
// ---------------------------------------------------------------------------

pub struct Renderer {
    rt: RenderTarget,
    rt_w: u32,
    rt_h: u32,
    gfx: GfxMode,
    mat_med: Option<Material>,
    mat_ultra: Option<Material>,
    /// Активная камера вывода (логические координаты 540x960).
    pub view: (f32, f32, f32, f32), // x, y, w, h в пикселях окна
    pub scale: f32,
}

impl Renderer {
    pub fn new(gfx: GfxMode) -> Self {
        let (w, h) = rt_size(gfx);
        let rt = render_target(w, h);
        rt.texture.set_filter(FilterMode::Nearest);
        let mat_med = if gfx == GfxMode::Med {
            make_post_material(false)
        } else {
            None
        };
        let mat_ultra = if gfx == GfxMode::Ultra {
            make_post_material(true)
        } else {
            None
        };
        Renderer {
            rt,
            rt_w: w,
            rt_h: h,
            gfx,
            mat_med,
            mat_ultra,
            view: (0.0, 0.0, LOGICAL_W, LOGICAL_H),
            scale: 1.0,
        }
    }

    /// Пересоздать RenderTarget и материалы при смене пресета.
    pub fn sync(&mut self, gfx: GfxMode) {
        if gfx == self.gfx {
            return;
        }
        self.gfx = gfx;
        let (w, h) = rt_size(gfx);
        if w != self.rt_w || h != self.rt_h {
            let rt = render_target(w, h);
            rt.texture.set_filter(FilterMode::Nearest);
            self.rt = rt;
            self.rt_w = w;
            self.rt_h = h;
        }
        self.mat_med = None;
        self.mat_ultra = None;
        match gfx {
            GfxMode::Med => self.mat_med = make_post_material(false),
            GfxMode::Ultra => self.mat_ultra = make_post_material(true),
            GfxMode::Eco => {}
        }
    }

    /// Отрисовать сцену в RenderTarget.
    pub fn draw_scene(&mut self, game: &Game) {
        let sv = game.scene_vals();
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, LOGICAL_W, LOGICAL_H));
        cam.render_target = Some(self.rt.clone());
        // Тряска камеры: в ULTRA — полная, в MED — половина, в ECO — нет.
        let shake_mul = match self.gfx {
            GfxMode::Eco => 0.0,
            GfxMode::Med => 0.45,
            GfxMode::Ultra => 1.0,
        };
        let sh = game.shake * shake_mul;
        cam.target = vec2(
            270.0 + (game.time * 53.0).sin() * sh * 0.7,
            480.0 + (game.time * 67.0).cos() * sh * 0.55,
        );
        set_camera(&cam);

        let mut p = Painter::new();
        draw_scene_inner(&mut p, game, &sv, self.gfx);
        p.flush();

        set_default_camera();
    }

    /// Вывести RenderTarget в окно (letterbox 9:16) с постобработкой,
    /// затем активировать камеру логических координат для UI.
    pub fn present(&mut self, game: &Game) {
        let sw = screen_width();
        let sh = screen_height();
        clear_background(C_BG);

        let scale = (sw / LOGICAL_W).min(sh / LOGICAL_H).max(0.0001);
        let vw = LOGICAL_W * scale;
        let vh = LOGICAL_H * scale;
        let vx = (sw - vw) * 0.5;
        let vy = (sh - vh) * 0.5;
        self.scale = scale;
        self.view = (vx, vy, vw, vh);

        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, LOGICAL_W, LOGICAL_H));
        cam.target = vec2(270.0, 480.0);
        cam.zoom = vec2(2.0 * scale / sw, 2.0 * scale / sh);
        cam.offset = vec2(
            2.0 * (vx + vw * 0.5) / sw - 1.0,
            1.0 - 2.0 * (vy + vh * 0.5) / sh,
        );
        cam.render_target = None;
        set_camera(&cam);

        let sv = game.scene_vals();
        let beam = scene_beam_params(&sv, &game.track, game.shake);
        let train = scene_train_params(&sv, &game.track);
        let glow = scene_glow_params(game, &sv);

        let material = match self.gfx {
            GfxMode::Med => self.mat_med.as_ref(),
            GfxMode::Ultra => self.mat_ultra.as_ref(),
            GfxMode::Eco => None,
        };
        let drawn_shader = if let Some(mat) = material {
            mat.set_uniform("u_time", game.time);
            mat.set_uniform("u_view", vec4(SCENE_Y / 960.0, PANEL_Y / 960.0, HORIZON / 960.0, 0.0));
            mat.set_uniform("u_beam", beam);
            mat.set_uniform("u_train", train);
            mat.set_uniform("u_glow", glow);
            mat.set_uniform(
                "u_fx",
                vec4(sv.cryo01, sv.aurora01, sv.fireworks01, sv.punch01),
            );
            gl_use_material(mat);
            true
        } else {
            false
        };

        let params = DrawTextureParams {
            dest_size: Some(vec2(LOGICAL_W, LOGICAL_H)),
            flip_y: true,
            ..Default::default()
        };
        draw_texture_ex(&self.rt.texture, 0.0, 0.0, WHITE, params);
        if drawn_shader {
            gl_use_default_material();
        }

        // Камера остаётся активной: UI рисуется поверх в координатах 540x960.
    }
}

fn rt_size(gfx: GfxMode) -> (u32, u32) {
    match gfx {
        GfxMode::Eco => (324, 576),
        GfxMode::Med | GfxMode::Ultra => (540, 960),
    }
}

fn make_post_material(ultra: bool) -> Option<Material> {
    let params = MaterialParams {
        uniforms: vec![
            UniformDesc::new("u_time", UniformType::Float1),
            UniformDesc::new("u_view", UniformType::Float4),
            UniformDesc::new("u_beam", UniformType::Float4),
            UniformDesc::new("u_train", UniformType::Float4),
            UniformDesc::new("u_glow", UniformType::Float4),
            UniformDesc::new("u_fx", UniformType::Float4),
        ],
        ..Default::default()
    };
    let frag = if ultra { POST_ULTRA_FRAG } else { POST_MED_FRAG };
    match load_material(
        ShaderSource::Glsl {
            vertex: POST_VERT,
            fragment: frag,
        },
        params,
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "[frostline] Post shader compile failed ({}), falling back to direct blit: {}",
                if ultra { "ULTRA" } else { "MED" },
                e
            );
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Параметры для шейдеров
// ---------------------------------------------------------------------------

/// Экранная Y-координата полотна в точке s с учётом высоты относительно pos.
fn rail_y(track: &Track, s: f32, pos: f32) -> f32 {
    let dh = (track.height(s) - track.height(pos)).clamp(-6.0, 6.0);
    RAIL_Y - dh * TRACK_ELEV
}

/// Визуальный наклон полотна (dy/dx) в точке s.
fn rail_slope(track: &Track, s: f32) -> f32 {
    track.grade(s) * (TRACK_ELEV / PX_PER_M)
}

/// Экранная X-координата точки маршрута s (нос локомотива — TRAIN_X).
fn world_x(s: f32, pos: f32) -> f32 {
    TRAIN_X + (s - pos) * PX_PER_M
}

/// Позиция фар/прожектора локомотива и параметры луча.
fn scene_beam_params(sv: &SceneVals, track: &Track, _shake: f32) -> Vec4 {
    let nose_s = sv.pos;
    let head_x = TRAIN_X - 10.0;
    let head_y = rail_y(track, nose_s, sv.pos) - 46.0;
    let intensity = clamp01(0.55 + 0.45 * sv.throttle.max(if sv.demo { 0.6 } else { 0.0 }) - 0.25 * sv.brake);
    // Дальность луча в долях ширины кадра (1.0 = 540 px).
    let len = 0.62 + 0.18 * (sv.speed / 80.0).clamp(0.0, 1.0);
    vec4(head_x / LOGICAL_W, head_y / LOGICAL_H, intensity, len)
}

fn scene_train_params(sv: &SceneVals, track: &Track) -> Vec4 {
    let mid_s = sv.pos - (TRAIN_X - TRAIN_MID_X) / PX_PER_M;
    let y = rail_y(track, mid_s, sv.pos) - 34.0;
    vec4(
        TRAIN_MID_X / LOGICAL_W,
        y / LOGICAL_H,
        (CAR_COUNT as f32 * (CAR_W + CAR_GAP)) / LOGICAL_W,
        70.0 / LOGICAL_H,
    )
}

fn scene_glow_params(game: &Game, sv: &SceneVals) -> Vec4 {
    let window_glow = (0.55 + 0.45 * (sv.heat / 100.0) + 0.10 * sv.punch01).clamp(0.0, 1.0);
    let p = ((sv.pos - 3500.0) / 1400.0).clamp(0.0, 1.0);
    // Во время события «Северное сияние» небесные рефлексы на снегу ярче.
    let aurora = 0.35 + 0.65 * p + 0.55 * sv.aurora01;
    let heat01 = (sv.heat / 100.0).clamp(0.0, 1.0).max((sv.pressure / 100.0) * 0.7);
    let shake01 = (game.shake / 18.0).clamp(0.0, 1.0);
    vec4(window_glow, aurora, heat01, shake01)
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Сцена (реализация ниже)
// ---------------------------------------------------------------------------

fn draw_scene_inner(p: &mut Painter, game: &Game, sv: &SceneVals, gfx: GfxMode) {
    let pos = sv.pos;
    let t = game.time;
    let track = &game.track;
    let demo = sv.demo;

    draw_sky(p, t, pos, gfx, sv);
    draw_dome(p, t, pos, gfx);
    draw_mountains(p, t, pos);
    draw_ground(p, t, pos, gfx);
    draw_poles_and_wires(p, track, pos);
    draw_scenery(p, track, game, sv, gfx);
    draw_stations(p, track, pos, t, gfx);
    if !demo {
        // Праздничные объекты у путей: ель «Полярной Звезды», ящик с пуншем.
        draw_event_props(p, track, game, sv, gfx, t);
    }
    draw_bridges(p, track, pos, game, gfx, t);
    draw_track(p, track, pos, sv, gfx, t);
    draw_ice_drifts(p, track, pos, game, gfx, t);
    draw_foreground_back(p, track, pos, t, gfx);
    if !demo {
        // Цветные пятна света от новогоднего салюта на снегу и полотне.
        draw_event_light(p, sv, t, gfx);
    }
    draw_train(p, track, game, sv, gfx, t, demo);
    draw_snow(p, game, sv, pos, t, gfx);
    draw_foreground_front(p, track, pos, t, gfx);
    let _ = HazardKind::Bridge;
    let _ = ICE_SMASH_SPEED;
}

// ---------------------------------------------------------------------------
// Небо, сияние, звёзды
// ---------------------------------------------------------------------------

fn draw_sky(p: &mut Painter, t: f32, pos: f32, gfx: GfxMode, sv: &SceneVals) {
    // Северное сияние: 0 — обычный фон, 1 — событие «Аврора» (изумрудно-бирюзовое).
    let aur = sv.aurora01.clamp(0.0, 1.0);
    // Основной градиент ночного неба: угольный верх -> холодная дымка у горизонта.
    p.rect_grad_v(0.0, SCENE_Y, LOGICAL_W, 150.0, rgb(0x04060A), rgb(0x091118));
    p.rect_grad_v(0.0, SCENE_Y + 150.0, LOGICAL_W, HORIZON - SCENE_Y - 150.0 + 16.0, rgba(0x091118, 1.0), rgb(0x172A33));
    // Тёплая/холодная полоса у самого горизонта.
    p.rect_grad_v(0.0, HORIZON - 54.0, LOGICAL_W, 70.0, rgba(0x52A5B8, 0.0), rgba(0x3C7C8B, 0.20));
    p.rect_grad_v(0.0, HORIZON - 14.0, LOGICAL_W, 30.0, rgba(0xE29A3B, 0.0), rgba(0xE29A3B, 0.07));
    // Верхняя угольная вуаль, чтобы сцена не сливалась с HUD.
    p.rect_grad_v(0.0, SCENE_Y, LOGICAL_W, 34.0, rgba(0x050608, 0.85), rgba(0x050608, 0.0));

    // Звёзды (детерминированные, с мерцанием).
    let stars = match gfx {
        GfxMode::Eco => 34,
        GfxMode::Med => 56,
        GfxMode::Ultra => 76,
    };
    for i in 0..stars {
        let hx = hash2(i as u32, 11);
        let hy = hash2(i as u32, 23);
        let x = hx * LOGICAL_W;
        let y = SCENE_Y + 10.0 + hy * hy * 185.0;
        let tw = 0.55 + 0.45 * (t * (0.6 + hash2(i as u32, 31)) + hx * 9.0).sin();
        let fade = 1.0 - ((y - SCENE_Y) / 210.0).clamp(0.0, 1.0) * 0.65;
        let a = (0.25 + 0.6 * hash2(i as u32, 41)) * tw * fade;
        let s = 0.7 + hash2(i as u32, 53) * 1.1;
        let col = if i % 7 == 0 {
            rgba(0xBFE3EA, a)
        } else if i % 11 == 0 {
            rgba(0xE9C48C, a * 0.85)
        } else {
            rgba(0xD5E4EC, a)
        };
        p.rect(x, y, s, s, col);
        if i % 13 == 0 {
            p.rect(x - 2.0, y + s * 0.5 - 0.3, 5.0, 0.7, rgba(0xBFE3EA, a * 0.45));
            p.rect(x + s * 0.5 - 0.3, y - 2.0, 0.7, 5.0, rgba(0xBFE3EA, a * 0.45));
        }
    }

    // Северное сияние: полосы только в холодной гамме (teal/frost/emerald), без пурпура.
    // Во время события «Аврора» полотна ярче, гуще и переливаются изумрудом и бирюзой.
    let base_ribbons = match gfx {
        GfxMode::Eco => 2,
        GfxMode::Med => 3,
        GfxMode::Ultra => 4,
    };
    let ribbons = base_ribbons
        + if aur > 0.02 {
            match gfx {
                GfxMode::Eco => 1,
                GfxMode::Med => 2,
                GfxMode::Ultra => 3,
            }
        } else {
            0
        };
    let dome_progress = ((pos - 3400.0) / 1500.0).clamp(0.0, 1.0);
    let strength = 0.65 + 0.35 * dome_progress + aur * 0.95;
    let boost = 1.0 + 0.60 * aur;
    // Палитра: обычная (teal/frost) или праздничная аврора (emerald/turquoise).
    let pal_emerald = (0.18f32, 0.90f32, 0.65f32); // #2EE6A6
    let pal_turq = (0.24f32, 0.84f32, 0.92f32); // #3DD6EB
    let pal_mint = (0.62f32, 0.96f32, 0.84f32); // #9EF5D6
    let mix3 = |a: (f32, f32, f32), b: (f32, f32, f32), k: f32| -> (f32, f32, f32) {
        (
            a.0 + (b.0 - a.0) * k,
            a.1 + (b.1 - a.1) * k,
            a.2 + (b.2 - a.2) * k,
        )
    };
    let tint = |c: (f32, f32, f32), a: f32| -> Color { Color::new(c.0, c.1, c.2, a.clamp(0.0, 1.0)) };
    for r in 0..ribbons {
        let rf = r as f32;
        let base_y = 238.0 + rf * 17.0 + dome_progress * 14.0 - aur * 8.0;
        let phase = rf * 1.93 + t * (0.07 + 0.05 * aur);
        let alpha_scale = strength * (1.0 - rf * 0.11).max(0.35);
        let step = 18.0;
        let mut x = -24.0;
        while x < LOGICAL_W + 24.0 {
            let x2 = x + step + 2.0;
            let curve = |xx: f32| -> f32 {
                base_y
                    + (xx * 0.011 + phase).sin() * (16.0 + 6.0 * aur)
                    + (xx * 0.027 - phase * 1.7).sin() * 7.0
            };
            let height = |xx: f32| -> f32 {
                (62.0 + 26.0 * (xx * 0.017 + phase * 2.1 + rf).sin()
                    + 12.0 * (t * (0.33 + 0.22 * aur) + xx * 0.03 + rf).sin())
                    * (1.0 + 0.28 * aur)
            };
            let yb1 = curve(x);
            let yb2 = curve(x2);
            let yt1 = yb1 - height(x);
            let yt2 = yb2 - height(x2);
            // Вертикальные "лучи" полосы: 3 слоя с разной прозрачностью.
            let flick = 0.72 + 0.28 * (t * (0.5 + 0.35 * aur) + x * 0.04 + rf * 2.0).sin();
            let a_hi = (0.085 * alpha_scale * flick * boost).min(0.62);
            let a_lo = (0.16 * alpha_scale * flick * boost).min(0.70);
            // Обычные цвета полос.
            let (n_top, n_mid, n_bot) = if r % 2 == 0 {
                (
                    rgba(0x52A5B8, 0.0),
                    with_a(rgb(0x3D8FA0), a_hi),
                    with_a(rgb(0x52A5B8), a_lo),
                )
            } else {
                (
                    rgba(0x7CC7C4, 0.0),
                    with_a(rgb(0x8FD6CF), a_hi * 0.9),
                    with_a(rgb(0x9BE2D8), a_lo * 0.8),
                )
            };
            // Цвета авроры: чередование изумруда и бирюзы с плавным переливом по X.
            let shimmer = 0.5 + 0.5 * (x * 0.022 + t * 0.55 + rf).sin();
            let c_a = if r % 2 == 0 { pal_emerald } else { pal_turq };
            let c_b = if r % 2 == 0 { pal_turq } else { pal_emerald };
            let mid_rgb = mix3(c_a, c_b, shimmer);
            let bot_rgb = mix3(mid_rgb, pal_mint, 0.35 * shimmer);
            let (c_top, c_mid, c_bot) = if aur > 0.02 {
                (
                    tint(mid_rgb, 0.0),
                    tint(mid_rgb, (a_hi * (1.05 + 0.50 * shimmer)).min(0.68)),
                    tint(bot_rgb, (a_lo * (1.00 + 0.32 * shimmer)).min(0.72)),
                )
            } else {
                (n_top, n_mid, n_bot)
            };
            // Нижняя половина ленты.
            p.quad4(
                vec2(x, yt1),
                vec2(x2, yt2),
                vec2(x2, yb2),
                vec2(x, yb1),
                [c_top, c_top, c_bot, c_bot],
            );
            // Средняя более яркая полоса.
            let ym1 = yt1 + (yb1 - yt1) * 0.42;
            let ym2 = yt2 + (yb2 - yt2) * 0.42;
            p.quad4(
                vec2(x, ym1),
                vec2(x2, ym2),
                vec2(x2, yb2),
                vec2(x, yb1),
                [c_mid, c_mid, c_bot, c_bot],
            );
            // Тонкая нижняя кромка.
            let edge_col = if aur > 0.02 {
                tint(pal_mint, (0.10 * alpha_scale * flick * boost * 1.5).min(0.8))
            } else {
                rgba(0xA6E4DE, 0.10 * alpha_scale * flick)
            };
            p.line(x, yb1, x2, yb2, 1.0, edge_col);
            x = x2;
        }
    }

    // Новогодний салют: разноцветные частицы в тёмном небе поверх сияния.
    if sv.fireworks01 > 0.01 {
        draw_fireworks(p, t, sv.fireworks01, gfx);
    }
}

// ---------------------------------------------------------------------------
// Праздничные эффекты событий: салют, ель с гирляндами, ящик с пуншем
// ---------------------------------------------------------------------------

/// Новогодний салют в тёмном небе: 4 залпа, каждый — расширяющийся веер
/// разноцветных частиц с затухающими искрами. Палитра тёплая/холодная, без пурпура.
fn draw_fireworks(p: &mut Painter, t: f32, fx: f32, gfx: GfxMode) {
    let fx = fx.clamp(0.0, 1.0);
    if fx <= 0.01 {
        return;
    }
    let bursts = if gfx == GfxMode::Eco { 4usize } else { 5 };
    let rays = match gfx {
        GfxMode::Eco => 8usize,
        GfxMode::Med => 12,
        GfxMode::Ultra => 18,
    };
    let palette: [u32; 6] = [0xFFC46A, 0xE8554C, 0x5FD8E6, 0x52E6B0, 0xFFF0C8, 0xE29A3B];
    for b in 0..bursts {
        let ub = b as u32;
        let phase = hash2(ub, 601) * 0.95;
        let speed = 0.44 + hash2(ub, 602) * 0.20;
        let cycle = wrap(t * speed + phase, 1.0);
        let life = 0.78;
        if cycle > life {
            continue;
        }
        let q = (cycle / life).clamp(0.0, 1.0);
        let cx = 70.0 + hash2(ub, 603) * 400.0;
        let cy = 202.0 + hash2(ub, 604) * 96.0;
        let rmax = 36.0 + hash2(ub, 605) * 36.0;
        let ease = 1.0 - (1.0 - q) * (1.0 - q);
        let r = 4.0 + rmax * ease;
        let alpha = ((1.0 - q) * (1.0 - q * 0.28) * fx).clamp(0.0, 1.0);
        let hex = palette[(b * 2 + (hash2(ub, 606) * 2.99) as usize) % palette.len()];
        let col = rgb(hex);
        // Вспышка в центре в начале залпа.
        if q < 0.35 {
            let fl = (1.0 - q / 0.35) * fx;
            p.circle_grad(
                cx,
                cy,
                rmax * 0.85,
                rmax * 0.85,
                with_a(col, 0.20 * fl),
                with_a(col, 0.0),
                10,
            );
            p.circle(cx, cy, rmax * 0.16 * (0.4 + fl), rmax * 0.16 * (0.4 + fl), with_a(mixc(col, WHITE, 0.6), 0.75 * fl), 8);
        }
        for i in 0..rays {
            let ui = i as u32;
            let ang = (i as f32 / rays as f32) * std::f32::consts::TAU
                + hash2(ub * 31 + ui, 607) * 0.35
                + q * 0.22;
            let rr = r * (0.72 + 0.28 * hash2(ub * 17 + ui, 608));
            let (dx, dy) = (ang.cos(), ang.sin());
            let px = cx + dx * rr;
            let py = cy + dy * rr + 24.0 * q * q;
            let trail = 0.28 + 0.22 * (1.0 - q);
            let sx = cx + dx * rr * (1.0 - trail);
            let sy = cy + dy * rr * (1.0 - trail) + 18.0 * q * q * (1.0 - trail);
            let ray_col = if i % 3 == 0 {
                mixc(col, WHITE, 0.45)
            } else {
                col
            };
            p.line(
                sx,
                sy,
                px,
                py,
                if gfx == GfxMode::Ultra { 1.8 } else { 1.3 },
                with_a(ray_col, alpha),
            );
            if i % 3 == 0 {
                p.circle(
                    px,
                    py,
                    1.9,
                    1.9,
                    with_a(mixc(col, WHITE, 0.55), (alpha * 0.95).min(1.0)),
                    6,
                );
            } else if gfx != GfxMode::Eco {
                p.rect(px - 0.9, py - 0.9, 1.8, 1.8, with_a(ray_col, (alpha * 0.9).min(1.0)));
            }
            // Падающие искры после раскрытия залпа.
            if q > 0.45 && i % 3 == 1 {
                let fall = (q - 0.45) * (34.0 + hash2(ub * 13 + ui, 609) * 34.0);
                let fx2 = px - dx * 4.0;
                let fy2 = py + fall;
                p.rect(fx2 - 0.8, fy2 - 0.8, 1.6, 1.6, with_a(col, (alpha * 0.7).clamp(0.0, 1.0)));
            }
        }
    }
}

/// Праздничная ель 2.5D у полустанка «Полярная Звезда»: обычная ель плюс
/// разноцветные гирлянды по ярусам, витая спираль огоньков и звезда на макушке.
#[allow(clippy::too_many_arguments)]
fn draw_festive_fir(
    p: &mut Painter,
    x: f32,
    base_y: f32,
    h: f32,
    dim: f32,
    snow: f32,
    seed: f32,
    t: f32,
    rich: bool,
    fx: f32,
) {
    // Тёплый ореол праздника вокруг ели.
    if rich {
        p.circle_grad(
            x,
            base_y - h * 0.45,
            h * 0.72,
            h * 0.6,
            rgba(0xE29A3B, 0.10 * fx),
            rgba(0xE29A3B, 0.0),
            14,
        );
    }
    draw_fir(p, x, base_y, h, dim, snow, seed);

    let palette: [u32; 5] = [0xFFD27A, 0xE8554C, 0x52C7E0, 0x5FE0A8, 0xFFF1D0];
    // Лампочки по скатам каждого яруса.
    let tiers = 4;
    let lights = if rich { 5 } else { 3 };
    for j in 0..tiers {
        let f = j as f32;
        let yb = base_y - h * 0.09 - f * h * 0.185;
        let yt = yb - h * 0.335;
        let hw = h * (0.265 - f * 0.052);
        for k in 0..lights {
            let u = (k as f32 + 0.5) / lights as f32;
            let frac = 0.12 + 0.68 * u;
            let yy = yb - (yb - yt) * frac;
            let halfw = hw * (1.0 - frac) + 2.0;
            for side in [-1.0f32, 1.0] {
                let ui = (j * 17 + k * 5 + if side > 0.0 { 2 } else { 0 }) as u32;
                let tw = 0.62 + 0.38 * (t * (1.6 + hash2(ui, 703) * 1.8) + ui as f32 * 0.7).sin().abs();
                let col = rgb(palette[(ui as usize + j as usize * 2) % palette.len()]);
                let lx = x + side * halfw;
                let a = ((0.55 + 0.45 * fx) * tw).clamp(0.0, 1.0);
                if rich {
                    p.circle_grad(lx, yy, 8.0, 8.0, with_a(col, 0.26 * a), with_a(col, 0.0), 8);
                }
                p.circle(lx, yy, 2.1, 2.1, with_a(col, a), 6);
                p.circle(lx - 0.5, yy - 0.6, 0.9, 0.9, with_a(mixc(col, WHITE, 0.65), a), 5);
            }
        }
    }
    // Витая гирлянда-спираль по кроне.
    let spiral_n = if rich { 26 } else { 16 };
    let mut prev: Option<Vec2> = None;
    for i in 0..spiral_n {
        let u = i as f32 / (spiral_n - 1) as f32;
        let yy = base_y - h * (0.12 + 0.80 * u);
        let halfw = h * 0.27 * (1.0 - u * 0.92) + 2.0;
        let ang = u * std::f32::consts::TAU * 2.6 + t * 0.35;
        let sx = x + halfw * ang.sin() * 0.9;
        let sy = yy + ang.cos() * 4.0;
        if let Some(pv) = prev {
            p.line(pv.x, pv.y, sx, sy, 1.1, rgba(0x1A2A2F, 0.75));
        }
        prev = Some(vec2(sx, sy));
        if i % 3 == 1 {
            let ui = i as u32 + 40;
            let tw = 0.55 + 0.45 * (t * (2.0 + hash2(ui, 705) * 1.5) + i as f32).sin().abs();
            let col = rgb(palette[(i as usize + 1) % palette.len()]);
            let a = (tw * (0.5 + 0.5 * fx)).clamp(0.0, 1.0);
            if rich {
                p.circle_grad(sx, sy, 6.0, 6.0, with_a(col, 0.22 * a), with_a(col, 0.0), 8);
            }
            p.circle(sx, sy, 1.8, 1.8, with_a(col, a), 6);
        }
    }
    // Звезда на макушке.
    let top_y = base_y - h * 1.04;
    let star_a = (0.55 + 0.45 * fx).clamp(0.0, 1.0);
    p.line(x - 7.0, top_y, x + 7.0, top_y, 2.0, rgba(0xFFE6A8, 0.95 * star_a));
    p.line(x, top_y - 8.0, x, top_y + 8.0, 2.0, rgba(0xFFE6A8, 0.95 * star_a));
    p.line(x - 4.0, top_y - 4.0, x + 4.0, top_y + 4.0, 1.2, rgba(0xE29A3B, 0.85 * star_a));
    p.line(x + 4.0, top_y - 4.0, x - 4.0, top_y + 4.0, 1.2, rgba(0xE29A3B, 0.85 * star_a));
    if rich {
        p.circle_grad(x, top_y, 16.0, 16.0, rgba(0xFFD98A, 0.28 * star_a), rgba(0xFFD98A, 0.0), 10);
    }
}

/// Ящик с праздничным пуншем на рельсах: тёмный корпус, латунные ленты, снег на крышке.
fn draw_punch_crate(p: &mut Painter, x: f32, base_y: f32, t: f32, rich: bool, fx: f32) {
    let pulse = 0.75 + 0.25 * (t * 3.0).sin();
    let fx = fx.clamp(0.0, 1.0);
    if rich {
        p.circle_grad(
            x,
            base_y - 10.0,
            34.0,
            26.0,
            rgba(0xE29A3B, 0.16 * fx * pulse),
            rgba(0xE29A3B, 0.0),
            10,
        );
    }
    let w = 26.0;
    let h = 18.0;
    // Тень на полотне.
    p.circle(x, base_y + 1.0, 18.0, 4.0, rgba(0x020507, 0.45), 10);
    // Корпус ящика.
    p.poly(
        &[
            vec2(x - w * 0.5, base_y),
            vec2(x - w * 0.42, base_y - h),
            vec2(x + w * 0.42, base_y - h),
            vec2(x + w * 0.5, base_y),
        ],
        rgb(0x2A2018),
    );
    // Боковая грань и латунные ленты.
    p.poly(
        &[
            vec2(x + w * 0.28, base_y),
            vec2(x + w * 0.24, base_y - h),
            vec2(x + w * 0.42, base_y - h),
            vec2(x + w * 0.5, base_y),
        ],
        rgb(0x1B140F),
    );
    p.rect(x - 4.5, base_y - h, 3.0, h, rgb(0xE29A3B));
    p.rect(x + 2.0, base_y - h, 2.4, h, rgba(0xE29A3B, 0.68));
    // Снег на крышке.
    p.quad4(
        vec2(x - w * 0.42, base_y - h),
        vec2(x + w * 0.42, base_y - h),
        vec2(x + w * 0.36, base_y - h - 4.0),
        vec2(x - w * 0.36, base_y - h - 4.0),
        [rgb(0xC7DDE6), rgb(0x9FBDCA), rgb(0xE1F0F5), rgb(0xD5E8EE)],
    );
    // Огоньки гирлянды на крышке.
    for k in 0..3usize {
        let lx = x - 8.0 + k as f32 * 8.0;
        let col = rgb([0xFFD27Au32, 0xE8554C, 0x5FE0A8][k % 3]);
        p.circle(lx, base_y - h - 5.0, 1.6, 1.6, with_a(col, 0.8 * pulse * fx), 6);
    }
}

/// Праздничные объекты у путей (рисуются позади полотна и состава).
fn draw_event_props(
    p: &mut Painter,
    track: &Track,
    game: &Game,
    sv: &SceneVals,
    gfx: GfxMode,
    t: f32,
) {
    let pos = sv.pos;
    let rich = gfx != GfxMode::Eco;

    // «Полярная Звезда»: большая украшенная ель у путей.
    let polar_fx = crate::events::fx_proximity(&game.run, "polar_star", 80.0, 250.0);
    if polar_fx > 0.01 {
        if let Some(ev) = crate::events::EVENTS.iter().find(|e| e.id == "polar_star") {
            let s = ev.trigger_m + 38.0;
            let x = world_x(s, pos);
            if x > -90.0 && x < 640.0 {
                let by = 556.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.4;
                draw_festive_fir(p, x, by, 136.0, 0.95, 0.9, 0.37, t, rich, polar_fx);
            }
        }
    }

    // Ящик с праздничным пуншем на рельсах.
    let crate_fx = crate::events::fx_proximity(&game.run, "punch_crate", 70.0, 220.0);
    if crate_fx > 0.01 {
        if let Some(ev) = crate::events::EVENTS.iter().find(|e| e.id == "punch_crate") {
            let s = ev.trigger_m + 26.0;
            let x = world_x(s, pos);
            if x > -40.0 && x < 590.0 {
                let y = rail_y(track, s, pos) - 3.0;
                draw_punch_crate(p, x, y, t, rich, crate_fx);
            }
        }
    }
}

/// Цветные пятна света от новогоднего салюта на снегу и полотне (поверх снега,
/// под составом). В MED/ULTRA к ним добавляется шейдерный свет в u_fx.z.
fn draw_event_light(p: &mut Painter, sv: &SceneVals, t: f32, gfx: GfxMode) {
    let fw = sv.fireworks01.clamp(0.0, 1.0);
    if fw <= 0.01 {
        return;
    }
    let gscale = match gfx {
        GfxMode::Eco => 0.9,
        GfxMode::Med => 0.75,
        GfxMode::Ultra => 0.45,
    };
    let pools: [(u32, f32, f32); 3] = [
        (0xE29A3B, 0.10, 0.0),
        (0x52A5B8, 0.085, 1.9),
        (0xE8554C, 0.05, 3.4),
    ];
    for (i, &(hex, base, phase)) in pools.iter().enumerate() {
        let ph = t * (1.7 + i as f32 * 0.5) + phase;
        let pulse = 0.55 + 0.45 * (ph * 2.0).sin().abs();
        let cx = 110.0 + i as f32 * 150.0 + 22.0 * (ph * 0.6).sin();
        let a = base * fw * gscale * pulse;
        // Свет на переднем снегу.
        p.circle_grad(cx, 696.0, 132.0, 46.0, rgba(hex, a), rgba(hex, 0.0), 12);
        // Отблеск на полотне и насыпи.
        p.circle_grad(cx, 604.0, 84.0, 24.0, rgba(hex, a * 0.7), rgba(hex, 0.0), 10);
    }
}

// ---------------------------------------------------------------------------
// Последний Купол на горизонте
// ---------------------------------------------------------------------------

fn draw_dome(p: &mut Painter, t: f32, pos: f32, gfx: GfxMode) {
    let prog = ((pos - 3500.0) / 1400.0).clamp(0.0, 1.0);
    if prog <= 0.001 {
        return;
    }
    let eased = prog * prog * (3.0 - 2.0 * prog);
    let r = 70.0 + 130.0 * eased;
    let cx = 410.0 + 100.0 * eased;
    let base_y = HORIZON + 14.0;
    let cy = base_y - r * 0.06;
    let seg = if gfx == GfxMode::Eco { 18 } else { 30 };

    // Внешнее свечение над куполом.
    p.circle_grad(cx, cy - r * 0.25, r * 1.9, r * 1.6, rgba(0x3F97A6, 0.13 + 0.07 * eased), rgba(0x3F97A6, 0.0), 26);
    p.circle_grad(cx, cy - r * 0.1, r * 1.36, r * 1.25, rgba(0x52A5B8, 0.12), rgba(0x52A5B8, 0.0), 24);

    // Основание-скала под куполом.
    p.poly(
        &[
            vec2(cx - r * 1.04, base_y + 10.0),
            vec2(cx - r * 0.86, base_y - r * 0.08),
            vec2(cx + r * 0.86, base_y - r * 0.08),
            vec2(cx + r * 1.04, base_y + 10.0),
        ],
        rgb(0x0B141A),
    );

    // Тело полусферы: [-PI..0] даёт верхнюю дугу (y вверх = меньше).
    let mut body: Vec<Vec2> = Vec::with_capacity(seg + 2);
    for i in 0..=seg {
        let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / seg as f32);
        body.push(vec2(cx + r * a.cos(), cy + r * a.sin() * 1.04));
    }
    // низ полусферы.
    let flat_y = cy + r * 0.05;
    body.push(vec2(cx + r, flat_y));
    body.push(vec2(cx - r, flat_y));
    p.poly(&body, rgb(0x13232C));

    // Внутреннее освещённое тело (градиент из трёх вложенных сфер).
    for (k, col) in [
        (0.86, rgba(0x1D3640, 0.95)),
        (0.68, rgba(0x244651, 0.55)),
        (0.46, rgba(0x3A6A76, 0.24)),
    ] {
        let mut pts: Vec<Vec2> = Vec::new();
        for i in 0..=seg {
            let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / seg as f32);
            pts.push(vec2(cx + r * k * a.cos(), cy + r * k * a.sin() * 1.04));
        }
        p.poly(&pts, col);
    }

    // Рёбра и кольца купола.
    let rib_col = rgba(0x5B93A2, 0.34 + 0.25 * eased);
    for j in 0..=6 {
        let a = std::f32::consts::PI + std::f32::consts::PI * (j as f32 / 6.0);
        let ex = cx + r * a.cos();
        let ey = cy + r * a.sin();
        p.line(cx, cy - r * 0.02, ex, ey, 1.3, rib_col);
    }
    for k in [0.34f32, 0.56, 0.76, 0.93] {
        let pts: Vec<Vec2> = (0..=seg)
            .map(|i| {
                let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / seg as f32);
                vec2(cx + r * k * a.cos(), cy + r * k * a.sin() * 1.04)
            })
            .collect();
        p.polyline(&pts, 1.0, rgba(0x6CA6B3, 0.20 + 0.18 * eased));
    }
    // Внешний контур.
    let rim: Vec<Vec2> = (0..=seg)
        .map(|i| {
            let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / seg as f32);
            vec2(cx + r * a.cos(), cy + r * a.sin() * 1.04)
        })
        .collect();
    p.polyline(&rim, 1.6, rgba(0x9AD3DD, 0.45 + 0.3 * eased));

    // Светящиеся окна: несколько дуговых ярусов.
    let rows = if gfx == GfxMode::Eco { 3 } else { 4 };
    let cols = if gfx == GfxMode::Eco { 6 } else { 9 };
    for row in 0..rows {
        let rr = 0.30 + row as f32 * 0.19;
        let n = (cols as f32 * (1.0 - (rr - 0.3) * 0.55)).round() as usize;
        for c in 0..=n {
            let a = std::f32::consts::PI + std::f32::consts::PI * (0.14 + 0.72 * c as f32 / n as f32);
            let wx = cx + r * rr * a.cos();
            let wy = cy + r * rr * a.sin() * 1.04;
            let seed = hash2((row as u32) * 31 + c as u32 + 7, (prog * 50.0) as u32);
            let lit = seed < (0.35 + 0.55 * eased);
            if lit {
                let flick = 0.8 + 0.2 * (t * (1.3 + seed * 2.0) + seed * 20.0).sin();
                let wcol = mixc(C_WARM, rgb(0xFFF0CC), 0.35 + 0.5 * seed);
                p.rect(wx - 1.7, wy - 2.1, 3.4, 4.2, with_a(wcol, 0.55 + 0.42 * eased * flick));
                if gfx != GfxMode::Eco {
                    p.circle_grad(wx, wy, 6.5, 6.5, rgba(0xF2B45C, 0.20 * eased), rgba(0xF2B45C, 0.0), 8);
                }
            } else {
                p.rect(wx - 1.7, wy - 2.1, 3.4, 4.2, rgba(0x081116, 0.75));
            }
        }
    }

    // Шпиль и маяк на вершине.
    let top_y = cy - r * 1.04;
    p.line(cx, top_y, cx, top_y - 24.0 - 18.0 * eased, 2.0, rgb(0x243B45));
    p.line(cx, top_y - 22.0, cx, top_y - 30.0, 1.0, rgba(0x9AD3DD, 0.5));
    let blink = 0.55 + 0.45 * (t * 3.0).sin();
    p.circle_grad(cx, top_y - 28.0, 12.0, 12.0, rgba(0xE29A3B, 0.35 * blink), rgba(0xE29A3B, 0.0), 10);
    p.circle(cx, top_y - 28.0, 2.6, 2.6, mixc(C_ALARM, C_BRASS, 0.35), 10);

    // Шлюзы у основания: тёплые ворота.
    let gate_w = r * 0.34;
    p.rect(cx - gate_w * 0.5, flat_y - 16.0, gate_w, 18.0, rgba(0x080D11, 0.9));
    p.rect(cx - gate_w * 0.5 + 2.0, flat_y - 14.0, gate_w - 4.0, 14.0, rgba(0xE29A3B, 0.25 + 0.5 * eased));
    p.line(cx, flat_y - 14.0, cx, flat_y, 1.0, rgba(0x1A1208, 0.7));
    p.circle_grad(cx, flat_y - 2.0, gate_w * 1.5, 16.0, rgba(0xE29A3B, 0.22 * eased), rgba(0xE29A3B, 0.0), 14);
}

// ---------------------------------------------------------------------------
// Горы, горизонт, снежное поле
// ---------------------------------------------------------------------------

fn ridge_y(x: f32, base: f32, amp: f32, freq: f32, off: f32, phase: f32) -> f32 {
    let n = 0.46
        + 0.24 * (x * freq + off + phase).sin()
        + 0.17 * (x * freq * 2.17 + off * 1.43 + phase * 1.7 + 1.3).sin()
        + 0.10 * (x * freq * 4.31 + off * 0.71 + phase * 0.6 + 2.1).sin()
        + 0.05 * (x * freq * 8.3 + off * 1.9 + phase).sin();
    base - amp * n.clamp(0.06, 1.05)
}

fn draw_mountains(p: &mut Painter, _t: f32, pos: f32) {
    // Дальний хребет.
    let base = HORIZON + 8.0;
    let amp = 132.0;
    let off = pos * 0.0012;
    let mut pts: Vec<Vec2> = Vec::new();
    let mut x = -36.0;
    while x <= LOGICAL_W + 36.0 {
        let y = ridge_y(x, base, amp, 0.0125, off, 1.1);
        pts.push(vec2(x, y));
        x += 12.0;
    }
    let mut poly = pts.clone();
    poly.push(vec2(LOGICAL_W + 36.0, base + 26.0));
    poly.push(vec2(-36.0, base + 26.0));
    p.poly(&poly, rgb(0x0C1820));
    // Снежные шапки и светлые грани дальнего хребта.
    for i in 1..pts.len().saturating_sub(1) {
        let cur = pts[i];
        let prev = pts[i - 1];
        let next = pts[i + 1];
        if cur.y < prev.y && cur.y <= next.y {
            let depth = base - cur.y;
            if depth > amp * 0.52 {
                let s = (depth / amp).clamp(0.0, 1.0);
                let cap = 14.0 + s * 22.0;
                p.tri(
                    cur,
                    vec2(cur.x - cap * 0.72, cur.y + cap),
                    vec2(cur.x + cap * 0.14, cur.y + cap * 1.24),
                    rgba(0x7FA6B5, 0.20 + 0.20 * s),
                );
                p.tri(
                    cur,
                    vec2(cur.x + cap * 0.14, cur.y + cap * 1.24),
                    vec2(cur.x + cap * 0.78, cur.y + cap * 0.86),
                    rgba(0x04090D, 0.30),
                );
            }
        }
    }

    // Средний хребет (темнее и ниже, с более плотными снежными шапками).
    let base2 = HORIZON + 16.0;
    let amp2 = 76.0;
    let off2 = pos * 0.0065;
    let mut pts2: Vec<Vec2> = Vec::new();
    let mut x2 = -36.0;
    while x2 <= LOGICAL_W + 36.0 {
        let y = ridge_y(x2, base2, amp2, 0.019, off2, 4.2);
        pts2.push(vec2(x2, y));
        x2 += 13.0;
    }
    let mut poly2 = pts2.clone();
    poly2.push(vec2(LOGICAL_W + 36.0, base2 + 26.0));
    poly2.push(vec2(-36.0, base2 + 26.0));
    p.poly(&poly2, rgb(0x081016));
    // Снег по кромке среднего хребта.
    for w in pts2.windows(2) {
        let a = w[0];
        let b = w[1];
        p.quad4(
            a,
            b,
            vec2(b.x, b.y + 5.0),
            vec2(a.x, a.y + 5.0),
            [
                rgba(0xB8D5DE, 0.34),
                rgba(0xB8D5DE, 0.34),
                rgba(0x7FA2B0, 0.0),
                rgba(0x7FA2B0, 0.0),
            ],
        );
    }
    // Тонкая линия тумана на стыке гор и равнины.
    p.rect_grad_v(0.0, HORIZON - 6.0, LOGICAL_W, 26.0, rgba(0x16303A, 0.0), rgba(0x1B3B46, 0.55));
}

// ---------------------------------------------------------------------------
// Проверки соседства со станциями и мостами
// ---------------------------------------------------------------------------

fn station_near(s: f32, margin: f32) -> bool {
    STATION_POS
        .iter()
        .any(|&st| s >= st - 112.0 - margin && s <= st + 72.0 + margin)
}

fn bridge_near(hazards: &[crate::state::Hazard], s: f32, pad: f32) -> bool {
    hazards.iter().any(|h| {
        h.kind == HazardKind::Bridge && s >= h.pos - pad && s <= h.pos + h.len + pad
    })
}

fn draw_ground(p: &mut Painter, t: f32, pos: f32, gfx: GfxMode) {
    // Снежное поле: холодный сумрак, без яркого белого.
    p.rect_grad_v(0.0, HORIZON + 8.0, LOGICAL_W, 150.0, rgb(0x0D1920), rgb(0x172730));
    p.rect_grad_v(0.0, HORIZON + 158.0, LOGICAL_W, 122.0, rgb(0x172730), rgb(0x1C2E37));
    p.rect_grad_v(0.0, HORIZON + 280.0, LOGICAL_W, PANEL_Y - HORIZON - 272.0, rgb(0x1C2E37), rgb(0x0C161C));
    // Дальняя дымка над снегом.
    p.rect_grad_v(0.0, HORIZON + 6.0, LOGICAL_W, 60.0, rgba(0x52A5B8, 0.12), rgba(0x52A5B8, 0.0));

    // Пологие снежные гряды с параллаксом.
    let layers = if gfx == GfxMode::Eco { 5 } else { 8 };
    for i in 0..layers {
        let fi = i as f32;
        let y0 = 432.0 + fi * 23.0 + fi * fi * 0.9;
        let alpha = 0.035 + 0.02 * ((i * 37) % 5) as f32 / 4.0;
        let scroll = pos * PX_PER_M * (0.08 + fi * 0.035);
        let mut x = -20.0;
        let amp = 4.0 + fi * 1.6;
        while x < LOGICAL_W + 20.0 {
            let x2 = x + 26.0;
            let wave = |xx: f32| -> f32 {
                let wx = xx + scroll;
                y0 + (wx * 0.014 + fi * 1.9).sin() * amp + (wx * 0.037 + fi).sin() * amp * 0.4
            };
            let y1 = wave(x);
            let y2 = wave(x2);
            let col = if i % 3 == 0 {
                rgba(0x9BC2D0, alpha * 0.9)
            } else {
                rgba(0x3F7283, alpha)
            };
            let clear = with_a(col, 0.0);
            p.quad4(
                vec2(x, y1),
                vec2(x2, y2),
                vec2(x2, y2 + 7.0 + fi * 1.2),
                vec2(x, y1 + 7.0 + fi * 1.2),
                [col, col, clear, clear],
            );
            x = x2;
        }
    }

    // Светлая «лыжня» вдоль полотна (отражение неба на утоптанном снегу).
    p.rect_grad_v(0.0, 548.0, LOGICAL_W, 74.0, rgba(0x52A5B8, 0.0), rgba(0x4D8795, 0.10));
    p.rect_grad_v(0.0, 622.0, LOGICAL_W, 106.0, rgba(0x4D8795, 0.10), rgba(0x05090C, 0.0));

    // Заметённые ориентиры на дальнем плане (столбы, развалины) — редкие силуэты.
    for i in 0..5u32 {
        let mx = wrap(hash2(i, 77) * 760.0 - pos * PX_PER_M * 0.16, 700.0) - 80.0;
        let hy = HORIZON + 22.0 + hash2(i, 78) * 26.0;
        let hh = 12.0 + hash2(i, 79) * 26.0;
        let w = 3.0 + hash2(i, 80) * 4.0;
        p.rect(mx, hy - hh, w, hh, rgba(0x060C11, 0.75));
        if i % 2 == 0 {
            p.rect(mx - w * 0.8, hy - hh, w * 2.6, 2.4, rgba(0x060C11, 0.75));
        }
        if (i + (t * 0.2) as u32) % 3 == 0 {
            p.circle_grad(mx + w * 0.5, hy - hh - 1.0, 5.0, 5.0, rgba(0xC93B38, 0.30), rgba(0xC93B38, 0.0), 8);
            p.rect(mx + w * 0.5 - 0.8, hy - hh - 2.0, 1.6, 1.6, rgba(0xC93B38, 0.85));
        }
    }
}

// ---------------------------------------------------------------------------
// Поезд: 4 вагона в 2.5D (Локомотив, Реактор, Жилой, Грузовой)
// ---------------------------------------------------------------------------

fn draw_wheel(
    p: &mut Painter,
    xf: &Xf,
    cx: f32,
    r: f32,
    angle: f32,
    spoked: bool,
    gfx: GfxMode,
) {
    let cy = -r - 0.1;
    p.circle_xf(xf, cx, cy, r, r, rgb(0x070B0E), 14);
    p.circle_xf(xf, cx, cy, r * 0.74, r * 0.74, rgb(0x17232A), 12);
    p.circle_xf(xf, cx, cy, r * 0.56, r * 0.56, rgb(0x0C1318), 10);
    if spoked {
        for k in 0..3 {
            let a = angle + k as f32 * std::f32::consts::PI / 3.0;
            let dx = a.cos() * r * 0.54;
            let dy = a.sin() * r * 0.54;
            let p1 = xf.map(cx - dx, cy - dy);
            let p2 = xf.map(cx + dx, cy + dy);
            p.line(p1.x, p1.y, p2.x, p2.y, 1.15, rgba(0x8C7A5E, 0.70));
        }
        // Противовес.
        let a2 = angle + 0.8;
        let p3 = xf.map(cx + a2.cos() * r * 0.42, cy + a2.sin() * r * 0.42);
        p.circle(p3.x, p3.y, 1.25, 1.25, rgba(0xE29A3B, 0.75), 6);
    }
    // Обод и ступица.
    p.circle_xf(xf, cx, cy, r * 0.24, r * 0.24, if spoked { rgb(0x9B7A44) } else { rgb(0x40525E) }, 8);
    if gfx != GfxMode::Eco {
        let p1 = xf.map(cx - r * 0.9, cy - r * 0.36);
        let p2 = xf.map(cx - r * 0.25, cy - r * 0.93);
        p.line(p1.x, p1.y, p2.x, p2.y, 1.0, rgba(0x8FB0BF, 0.4));
    }
}

fn draw_wheels_and_bogies(
    p: &mut Painter,
    xf: &Xf,
    left: f32,
    right: f32,
    idx: usize,
    angle: f32,
    gfx: GfxMode,
) {
    // Тележки.
    p.rect_xf(xf, left + 5.0, -15.0, right - left - 10.0, 5.5, rgb(0x070B0E));
    p.rect_xf(xf, left + 4.0, -17.0, 27.0, 3.4, rgb(0x111A20));
    p.rect_xf(xf, right - 31.0, -17.0, 27.0, 3.4, rgb(0x111A20));
    if idx == 0 {
        // Колёсные пары локомотива: малое поддерживающее колесо и две
        // большие движущие пары со спицами. Углы кратны линейной скорости:
        // w = v / R, поэтому малое колесо крутится быстрее большого.
        draw_wheel(p, xf, left + 13.0, 5.4, angle * 1.55, true, gfx);
        let dr = 8.4f32;
        let cy = -dr - 0.1;
        let d1x = right - 31.0;
        let d2x = right - 13.0;
        draw_wheel(p, xf, d1x, dr, angle, true, gfx);
        draw_wheel(p, xf, d2x, dr, angle, true, gfx);

        // --- Кривошипно-шатунный механизм ---
        // Палец кривошипа на ободе каждой движущей пары (радиус 0.44R).
        let cr = dr * 0.44;
        let pin1 = (d1x + angle.cos() * cr, cy + angle.sin() * cr);
        let pin2 = (d2x + angle.cos() * cr, cy + angle.sin() * cr);
        let a = xf.map(pin1.0, pin1.1);
        let b = xf.map(pin2.0, pin2.1);

        // Сцепной (параллельный) шатун между двумя движущими колёсами.
        p.line(a.x, a.y, b.x, b.y, 3.0, rgb(0x2B2318));
        p.line(a.x, a.y, b.x, b.y, 1.8, rgb(0x9C7C48));
        p.line(a.x, a.y - 0.5, b.x, b.y - 0.5, 0.6, rgba(0xE6C284, 0.65));

        // Главный шатун от переднего пальца к ползуну (крейцкопфу),
        // скользящему по горизонтальной направляющей.
        let rod_len = 12.2f32;
        let dy = pin2.1 - cy;
        let dx = (rod_len * rod_len - dy * dy).max(4.0).sqrt();
        let cross_x = pin2.0 + dx;
        let c = xf.map(cross_x, cy);
        p.line(b.x, b.y, c.x, c.y, 3.0, rgb(0x24282B));
        p.line(b.x, b.y, c.x, c.y, 1.7, rgb(0xB8C6CF));
        p.line(b.x, b.y - 0.5, c.x, c.y - 0.5, 0.6, rgba(0xEEF6FA, 0.55));

        // Направляющая ползуна, шток поршня и цилиндр.
        p.rect_xf(xf, right - 12.0, cy - 4.4, 11.5, 1.2, rgb(0x2C3B45));
        p.rect_xf(xf, right - 12.0, cy + 3.2, 11.5, 1.2, rgb(0x2C3B45));
        p.rect_xf(xf, cross_x - 2.4, cy - 2.6, 4.8, 5.2, rgb(0x1E2D36));
        p.line_xf_helper(xf, cross_x + 2.4, cy, right - 1.5, cy, 1.8, rgba(0xD3E0E7, 0.82));
        p.rect_xf(xf, right - 3.0, cy - 4.6, 4.5, 9.2, rgb(0x16252D));

        // Латунные пальцы кривошипов и ползуна.
        p.circle(a.x, a.y, 2.2, 2.2, rgb(0x2A2014), 8);
        p.circle(a.x, a.y, 1.5, 1.5, rgb(0xE2B56C), 8);
        p.circle(b.x, b.y, 2.2, 2.2, rgb(0x2A2014), 8);
        p.circle(b.x, b.y, 1.5, 1.5, rgb(0xE2B56C), 8);
        p.circle(c.x, c.y, 1.6, 1.6, rgb(0xF0E4CC), 6);
    } else {
        // Вагонные колёсные пары: вращающиеся спицы и противовесы.
        draw_wheel(p, xf, left + 15.0, 7.2, angle * 1.17, true, gfx);
        draw_wheel(p, xf, left + 28.0, 7.2, angle * 1.17, true, gfx);
        draw_wheel(p, xf, right - 28.0, 7.2, angle * 1.17, true, gfx);
        draw_wheel(p, xf, right - 15.0, 7.2, angle * 1.17, true, gfx);
    }
    // Рессоры.
    for x in [left + 19.0, right - 19.0] {
        p.rect_xf(xf, x - 6.0, -13.0, 12.0, 2.4, rgb(0x24323B));
    }
    // Сосульки под вагоном.
    if gfx != GfxMode::Eco {
        for k in 0..4 {
            let fx = left + 10.0 + k as f32 * 16.0 + (idx as f32 * 3.1 + k as f32).sin() * 3.0;
            let fl = 4.0 + ((idx * 7 + k) as f32 * 1.7).sin().abs() * 6.0;
            p.poly_xf(
                xf,
                &[(fx, -15.0), (fx + 2.8, -15.0), (fx + 1.2, -15.0 + fl)],
                rgba(0x9AC4D3, 0.6),
            );
        }
    }
}

fn draw_roof(
    p: &mut Painter,
    xf: &Xf,
    left: f32,
    right: f32,
    top: f32,
    roof_col: Color,
    gfx: GfxMode,
) {
    // Верхняя плоскость крыши со сдвигом вправо-вверх (2.5D).
    p.poly_xf(
        xf,
        &[
            (left + 1.0, top + 0.4),
            (right - 1.0, top + 0.4),
            (right + 4.0, top - 8.8),
            (left + 6.0, top - 8.8),
        ],
        roof_col,
    );
    // Снежный покров на крыше.
    let snow_top = rgba(0xCFE3EB, 0.90);
    let snow_mid = rgba(0xB3D0DC, 0.86);
    p.poly_xf(
        xf,
        &[
            (left + 5.2, top - 8.9),
            (left + 22.0, top - 10.6),
            (left + 43.0, top - 9.2),
            (right + 4.4, top - 8.9),
            (right + 1.0, top - 4.2),
            (right - 12.0, top - 5.2),
            (left + 29.0, top - 4.6),
            (left + 1.8, top - 4.2),
        ],
        snow_top,
    );
    p.poly_xf(
        xf,
        &[
            (left + 1.8, top - 4.2),
            (left + 29.0, top - 4.6),
            (right - 12.0, top - 5.2),
            (right + 1.0, top - 4.2),
            (right - 1.0, top - 1.8),
            (left + 1.0, top - 1.8),
        ],
        snow_mid,
    );
    // Тонкая тень под снежным карнизом.
    p.line_xf_helper(xf, left + 1.0, top + 0.6, right - 1.0, top + 0.6, 1.2, rgba(0x05090C, 0.55));
    if gfx == GfxMode::Ultra {
        // Лёгкий холодный блик на снегу.
        let a = xf.map(left + 14.0, top - 9.4);
        let b = xf.map(left + 36.0, top - 9.9);
        p.line(a.x, a.y, b.x, b.y, 1.0, rgba(0xF2FBFF, 0.55));
    }
}

impl Painter {
    fn line_xf_helper(&mut self, xf: &Xf, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, c: Color) {
        let a = xf.map(x1, y1);
        let b = xf.map(x2, y2);
        self.line(a.x, a.y, b.x, b.y, w, c);
    }
}

fn draw_window_glow(
    p: &mut Painter,
    xf: &Xf,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    color: Color,
    alpha: f32,
    gfx: GfxMode,
) {
    if alpha <= 0.005 {
        return;
    }
    let c = xf.map(cx, cy);
    let r = rx.max(ry);
    p.circle_grad(c.x, c.y, r, r * 0.92, with_a(color, alpha), with_a(color, 0.0), if gfx == GfxMode::Eco { 10 } else { 16 });
}

fn draw_car(
    p: &mut Painter,
    xf: &Xf,
    left: f32,
    right: f32,
    idx: usize,
    game: &Game,
    sv: &SceneVals,
    gfx: GfxMode,
    t: f32,
    wheel_angle: f32,
) {
    let top = -65.0f32;
    let bot = -17.0f32;
    let hull01 = if sv.demo {
        1.0
    } else {
        (game.run.hull / game.run.max_hull().max(1.0)).clamp(0.0, 1.0)
    };
    let heat01 = if sv.demo { 0.72 } else { (game.run.heat / 100.0).clamp(0.0, 1.0) };
    let press01 = if sv.demo { 0.6 } else { (game.run.pressure / 100.0).clamp(0.0, 1.0) };
    let speed01 = (sv.speed / 80.0).clamp(0.0, 1.0);

    // Колёса и тележки (позади корпуса).
    draw_wheels_and_bogies(p, xf, left, right, idx, wheel_angle, gfx);

    // Цвета корпуса по типу вагона.
    let (top_col, bot_col, roof_col) = match idx {
        0 => (rgb(0x344955), rgb(0x17252D), rgb(0x1F303A)),
        1 => (rgb(0x32383C), rgb(0x171C20), rgb(0x1D252A)),
        2 => (rgb(0x243943), rgb(0x101D24), rgb(0x192A33)),
        _ => (rgb(0x28363E), rgb(0x121B21), rgb(0x1A262D)),
    };

    // Боковая стенка (справа — небольшая торцевая грань для объёма).
    p.poly_xf(
        xf,
        &[
            (right - 1.0, top),
            (right + 4.0, top - 8.8),
            (right + 4.0, bot - 4.0),
            (right - 1.0, bot),
        ],
        mixc(bot_col, rgb(0x060B0F), 0.35),
    );
    p.rect_xf_grad_v(xf, left + 1.0, top, right - left - 2.0, bot - top, top_col, bot_col);

    // Общие детали: нижняя рама, поручни, заклёпки.
    p.rect_xf(xf, left + 1.0, bot - 2.4, right - left - 2.0, 3.6, rgb(0x070B0F));
    p.line_xf_helper(xf, left + 1.0, top + 1.2, right - 1.0, top + 1.2, 1.2, rgba(0x8CA7B5, 0.30));
    p.line_xf_helper(xf, left + 2.0, bot - 4.2, right - 2.0, bot - 4.2, 1.4, rgba(0xE29A3B, 0.55));

    // Вертикальные швы обшивки.
    let seams = if gfx == GfxMode::Eco { 4 } else { 6 };
    for k in 1..seams {
        let sx = left + 1.0 + k as f32 * (right - left - 2.0) / seams as f32;
        p.line_xf_helper(xf, sx, top + 2.0, sx, bot - 3.0, 1.0, rgba(0x03070A, 0.42));
        if gfx != GfxMode::Eco {
            p.circle_xf(xf, sx + 3.0, top + 6.0, 0.9, 0.9, rgba(0xCBDDE5, 0.45), 5);
            p.circle_xf(xf, sx + 3.0, bot - 8.0, 0.9, 0.9, rgba(0xCBDDE5, 0.28), 5);
        }
    }

    match idx {
        0 => {
            // --- Локомотив ---
            // Будка слева.
            p.rect_xf(xf, left + 1.5, top + 1.0, 35.0, bot - top - 3.0, rgba(0x04080C, 0.22));
            p.line_xf_helper(xf, left + 37.0, top + 2.0, left + 37.0, bot - 4.0, 1.6, rgb(0x0E1A21));
            // Паровой котёл.
            let bx0 = left + 37.0;
            let bx1 = right - 2.0;
            p.poly_xf(
                xf,
                &[
                    (bx0, top + 11.0),
                    (bx0 + 5.0, top + 6.0),
                    (bx1 - 4.0, top + 6.0),
                    (bx1, top + 12.0),
                    (bx1, bot - 8.0),
                    (bx0, bot - 8.0),
                ],
                rgb(0x1B2A32),
            );
            p.rect_xf_grad_v(xf, bx0 + 2.0, top + 7.0, bx1 - bx0 - 2.0, 30.0, rgb(0x3A4E59), rgb(0x1A2830));
            // Латунные бандажи котла.
            for fx in [bx0 + 11.0, bx0 + 25.0] {
                p.rect_xf(xf, fx, top + 6.8, 2.6, 33.0, rgba(0xE29A3B, 0.72));
                p.rect_xf(xf, fx, top + 6.8, 0.9, 33.0, rgba(0xFFE1A6, 0.6));
            }
            // Сухопарник.
            p.poly_xf(
                xf,
                &[
                    (left + 45.0, top + 7.0),
                    (left + 47.0, top - 2.0),
                    (left + 54.0, top - 2.0),
                    (left + 56.0, top + 7.0),
                ],
                rgb(0x273942),
            );
            p.rect_xf(xf, left + 46.5, top - 4.5, 8.0, 3.0, rgb(0xB5853F));
            // Дымовая труба.
            let chx = right - 25.0;
            p.poly_xf(
                xf,
                &[
                    (chx, top + 8.0),
                    (chx + 2.5, top - 14.0),
                    (chx + 10.5, top - 14.0),
                    (chx + 13.0, top + 8.0),
                ],
                rgb(0x101B21),
            );
            p.rect_xf(xf, chx + 1.2, top - 16.0, 11.6, 3.0, rgb(0x2E414B));
            p.rect_xf(xf, chx + 2.0, top - 18.0, 10.0, 2.2, rgba(0xCFE3EB, 0.8));
            // Кабина: окно.
            let win_on = 0.60 + 0.35 * heat01;
            let wx = left + 8.0;
            let wy = top + 10.0;
            p.rect_xf(xf, wx - 1.8, wy - 1.8, 19.6, 19.6, rgb(0x0A1115));
            p.rect_xf(xf, wx, wy, 16.0, 16.0, mixc(rgb(0x2A404B), C_WARM, win_on * 0.55 + 0.15 * ((t * 1.7).sin() * 0.5 + 0.5)));
            p.line_xf_helper(xf, wx + 8.0, wy, wx + 8.0, wy + 16.0, 1.4, rgb(0x0A1115));
            p.line_xf_helper(xf, wx, wy + 8.0, wx + 16.0, wy + 8.0, 1.2, rgb(0x0A1115));
            p.poly_xf(xf, &[(wx + 1.0, wy + 1.0), (wx + 6.5, wy + 1.0), (wx + 1.0, wy + 6.5)], rgba(0xCBE4EC, 0.22));
            draw_window_glow(p, xf, wx + 8.0, wy + 8.0, 28.0, 26.0, C_WARM, 0.17 * win_on, gfx);
            // Передняя решётка/обшивка смоки-бокса.
            p.rect_xf(xf, right - 11.0, top + 11.0, 8.0, 30.0, rgb(0x101B21));
            p.line_xf_helper(xf, right - 7.0, top + 13.0, right - 7.0, top + 39.0, 1.0, rgba(0xE29A3B, 0.5));
            // Фара.
            let lx = right - 4.5;
            let ly = -51.0;
            p.rect_xf(xf, lx - 3.5, ly - 6.0, 8.0, 12.0, rgb(0x0F171C));
            p.circle_xf(xf, lx + 0.5, ly, 4.0, 4.0, rgb(0xFFE9BC), 10);
            p.circle_xf(xf, lx + 0.5, ly, 2.0, 2.0, WHITE, 8);
            draw_window_glow(p, xf, lx + 2.0, ly, 34.0, 30.0, rgb(0xFFD796), 0.55, gfx);
            // Отбойник и метельник.
            p.poly_xf(
                xf,
                &[
                    (right, -20.0),
                    (right + 9.0, -13.0),
                    (right + 7.0, -5.0),
                    (right - 1.0, -7.0),
                    (right - 1.0, -20.0),
                ],
                rgb(0x141E24),
            );
            p.line_xf_helper(xf, right, -20.0, right + 9.0, -13.0, 1.4, rgba(0xE29A3B, 0.65));
            p.line_xf_helper(xf, right + 3.0, -15.5, right + 3.0, -6.5, 1.2, rgba(0xB7CDD9, 0.4));
            p.rect_xf(xf, right - 1.0, -30.0, 5.0, 5.0, rgb(0x2A343A));
            // Подножка и поручень.
            p.line_xf_helper(xf, left + 2.0, -28.0, right - 3.0, -28.0, 1.6, rgba(0xE29A3B, 0.55));
            p.line_xf_helper(xf, left + 6.0, top + 5.0, left + 6.0, -25.0, 1.4, rgba(0x102027, 0.9));
        }
        1 => {
            // --- Реактор ---
            // Магистрали вдоль стенки.
            p.line_xf_helper(xf, left + 5.0, top + 4.0, left + 5.0, bot - 5.0, 2.6, rgb(0x10181D));
            p.line_xf_helper(xf, left + 6.2, top + 4.0, left + 6.2, bot - 5.0, 0.9, rgba(0x7C97A3, 0.45));
            p.line_xf_helper(xf, left + 3.0, top + 14.0, right - 6.0, top + 14.0, 2.4, rgb(0x0E161B));
            // Котёл-реактор.
            let tx0 = left + 10.0;
            let tx1 = right - 30.0;
            p.rect_xf(xf, tx0 - 1.5, top + 12.0, tx1 - tx0 + 3.0, 35.0, rgb(0x0A1014));
            p.rect_xf_grad_v(xf, tx0, top + 13.5, tx1 - tx0, 32.0, rgb(0x3B474D), rgb(0x151D22));
            // Скруглённая крышка котла.
            p.poly_xf(xf, &[(tx0, top + 14.0), (tx0 + 5.0, top + 10.5), (tx1 - 5.0, top + 10.5), (tx1, top + 14.0)], rgb(0x44545C));
            for fx in [tx0 + 4.0, tx0 + 20.0] {
                p.rect_xf(xf, fx, top + 11.0, 2.4, 34.0, rgba(0xE29A3B, 0.62));
            }
            // Манометр.
            let gx = left + 20.0;
            let gy = -41.0;
            p.circle_xf(xf, gx, gy, 7.6, 7.6, rgb(0xB98B48), 12);
            p.circle_xf(xf, gx, gy, 6.0, 6.0, rgb(0x0B1115), 12);
            let na = -2.2 + press01 * 3.8 + (t * 1.5).sin() * 0.06;
            let n1 = xf.map(gx + na.cos() * 1.2, gy + na.sin() * 1.2);
            let n2 = xf.map(gx + na.cos() * 5.2, gy + na.sin() * 5.2);
            p.line(n1.x, n1.y, n2.x, n2.y, 1.3, rgb(0xFFE1A6));
            // Топка.
            let fx0 = right - 27.0;
            let fx1 = right - 6.0;
            let fy0 = top + 16.0;
            let fy1 = bot - 6.0;
            p.rect_xf(xf, fx0 - 2.0, fy0 - 2.0, fx1 - fx0 + 4.0, fy1 - fy0 + 4.0, rgb(0x080C0F));
            let flick = 0.82 + 0.18 * (t * 9.0 + idx as f32).sin() * (t * 5.3).cos();
            let fire_col = mixc(rgb(0x3A1C0C), C_WARM, (0.35 + 0.65 * press01) * flick);
            p.rect_xf_grad_v(xf, fx0, fy0, fx1 - fx0, fy1 - fy0, rgb(0x2A1308), fire_col);
            p.rect_xf_grad_v(xf, fx0 + 2.0, fy0 + 4.0, fx1 - fx0 - 4.0, (fy1 - fy0) - 8.0, rgba(0xFFE2A6, 0.72), rgba(0xE29A3B, 0.25));
            for k in 0..4 {
                let bx = fx0 + (fx1 - fx0) * (k as f32 + 0.5) / 4.0;
                p.line_xf_helper(xf, bx, fy0, bx, fy1, 1.6, rgb(0x0A0E11));
            }
            draw_window_glow(p, xf, (fx0 + fx1) * 0.5, (fy0 + fy1) * 0.5, 36.0, 34.0, rgb(0xF2A14A), (0.22 + 0.26 * press01) * flick, gfx);
            // Выхлопная труба.
            p.rect_xf(xf, right - 23.0, top - 7.0, 9.0, 17.0, rgb(0x151F24));
            p.rect_xf(xf, right - 24.5, top - 9.0, 12.0, 3.0, rgb(0x334750));
            p.rect_xf(xf, right - 23.5, top - 11.2, 10.0, 2.2, rgba(0xCFE3EB, 0.8));
            // Предупреждающая полоса.
            for k in 0..5 {
                p.rect_xf(xf, left + 3.0 + k as f32 * 7.0, bot - 8.2, 4.2, 2.2, rgba(0xE29A3B, 0.55));
            }
        }
        2 => {
            // --- Жилой вагон ---
            // Тёплая линия под окнами.
            p.line_xf_helper(xf, left + 3.0, -27.0, right - 3.0, -27.0, 1.6, rgba(0xE29A3B, 0.45));
            // Тамбур.
            p.rect_xf(xf, left + 2.5, top + 3.0, 9.0, bot - top - 6.0, rgba(0x050A0D, 0.35));
            p.line_xf_helper(xf, left + 12.0, top + 3.0, left + 12.0, bot - 4.0, 1.2, rgba(0x050A0D, 0.45));
            // Окна с тёплым светом.
            let n_win = 3;
            for k in 0..n_win {
                let ww = 14.0;
                let wh = 17.0;
                let wx = left + 18.0 + k as f32 * 17.0;
                let wy = top + 11.0 + if k == 1 { 1.0 } else { 0.0 };
                let lit = (0.30 + 0.60 * heat01).clamp(0.0, 1.0);
                let flick = 0.90 + 0.10 * (t * (2.1 + k as f32 * 0.7) + k as f32 * 2.0).sin();
                p.rect_xf(xf, wx - 1.8, wy - 1.8, ww + 3.6, wh + 3.6, rgb(0x081014));
                p.rect_xf(xf, wx, wy, ww, wh, mixc(rgb(0x2B4A57), mixc(C_WARM, rgb(0xFFE9C0), 0.3), lit * flick));
                // Шторка и переплёт.
                p.rect_xf(xf, wx, wy, ww, 3.2, rgba(0x3A2415, 0.65));
                p.line_xf_helper(xf, wx + ww * 0.5, wy, wx + ww * 0.5, wy + wh, 1.3, rgb(0x0B1216));
                p.line_xf_helper(xf, wx, wy + wh * 0.5, wx + ww, wy + wh * 0.5, 1.1, rgb(0x0B1216));
                draw_window_glow(p, xf, wx + ww * 0.5, wy + wh * 0.5, 24.0, 24.0, C_WARM, 0.28 * lit, gfx);
            }
            // Дверь в тамбуре.
            p.rect_xf(xf, left + 3.8, top + 12.0, 6.4, 26.0, rgb(0x0C161B));
            p.rect_xf(xf, left + 5.2, top + 15.0, 3.6, 7.0, with_a(C_WARM, 0.6 * heat01 + 0.15));
            p.circle_xf(xf, left + 9.0, -30.0, 0.9, 0.9, C_BRASS, 6);
            // Багажная полка / ящик снаружи.
            p.rect_xf(xf, left + 14.0, bot - 11.0, 45.0, 5.2, rgb(0x151F25));
            p.line_xf_helper(xf, left + 15.0, bot - 9.6, left + 58.0, bot - 9.6, 0.9, rgba(0xC7DCE4, 0.35));
            // Морозный узор на стыках.
            for k in 0..3 {
                let fx = left + 14.0 + k as f32 * 21.0;
                p.poly_xf(
                    xf,
                    &[(fx, bot - 5.0), (fx + 2.2, bot - 5.0), (fx + 0.9, bot + 0.6)],
                    rgba(0xA7CDDB, 0.55),
                );
            }
        }
        _ => {
            // --- Грузовой вагон ---
            // Рёбра жёсткости.
            let ribs = if gfx == GfxMode::Eco { 5 } else { 8 };
            for k in 0..=ribs {
                let rx = left + 3.0 + k as f32 * (right - left - 6.0) / ribs as f32;
                p.line_xf_helper(xf, rx, top + 3.0, rx, bot - 4.5, 1.3, rgba(0x050A0D, 0.36));
                p.line_xf_helper(xf, rx + 1.2, top + 3.0, rx + 1.2, bot - 4.5, 0.8, rgba(0x8FADB9, 0.14));
            }
            // Сдвижная дверь.
            let dx0 = left + 17.0;
            let dx1 = right - 17.0;
            let dy0 = top + 9.0;
            let dy1 = bot - 8.0;
            p.rect_xf(xf, dx0 - 1.6, dy0 - 1.6, dx1 - dx0 + 3.2, dy1 - dy0 + 3.2, rgb(0x080D11));
            p.rect_xf_grad_v(xf, dx0, dy0, dx1 - dx0, dy1 - dy0, rgb(0x31434C), rgb(0x1A272E));
            // Диагональные накладки двери.
            p.line_xf_helper(xf, dx0 + 1.0, dy0 + 1.0, dx1 - 1.0, dy0 + 1.0, 1.4, rgba(0x9AB6C2, 0.35));
            p.line_xf_helper(xf, dx0, dy1, dx1, dy0, 1.3, rgba(0x050A0D, 0.4));
            p.line_xf_helper(xf, dx0, dy0, dx1, dy1, 1.3, rgba(0x050A0D, 0.4));
            // Замок-пломба.
            p.rect_xf(xf, (dx0 + dx1) * 0.5 - 3.0, -36.0, 6.0, 7.0, rgb(0x0B1115));
            p.circle_xf(xf, (dx0 + dx1) * 0.5, -32.5, 1.8, 1.8, C_BRASS, 8);
            // Вентиляционные щели.
            for k in 0..3 {
                p.rect_xf(xf, left + 7.0, top + 10.0 + k as f32 * 4.0, 7.0, 1.8, rgb(0x070C0F));
            }
            // Иней и наледь на стенке.
            p.poly_xf(
                xf,
                &[
                    (left + 4.0, bot - 5.0),
                    (left + 13.0, -42.0),
                    (left + 17.0, bot - 5.0),
                ],
                rgba(0x8FB9C9, 0.18),
            );
            p.poly_xf(
                xf,
                &[
                    (right - 16.0, bot - 5.0),
                    (right - 8.0, -47.0),
                    (right - 3.0, bot - 5.0),
                ],
                rgba(0x8FB9C9, 0.14),
            );
            // Крепёжные ремни.
            p.line_xf_helper(xf, left + 11.0, top + 3.0, left + 11.0, bot - 4.0, 1.6, rgba(0xE29A3B, 0.35));
            p.line_xf_helper(xf, right - 11.0, top + 3.0, right - 11.0, bot - 4.0, 1.6, rgba(0xE29A3B, 0.35));
        }
    }

    // Крыша со снегом (общая для всех вагонов).
    draw_roof(p, xf, left, right, top, roof_col, gfx);

    // Морозный иней по верхней кромке борта.
    if gfx != GfxMode::Eco {
        for k in 0..3 {
            let fx = left + 16.0 + k as f32 * 21.0;
            p.poly_xf(xf, &[(fx, top + 1.0), (fx + 5.0, top + 1.0), (fx + 2.5, top + 5.2)], rgba(0xC7E1EA, 0.42));
        }
    }

    // Повреждения корпуса (царапины, пробоины) при низкой прочности.
    if hull01 < 0.72 {
        let dmg = ((0.72 - hull01) / 0.72).clamp(0.0, 1.0);
        let count = 2 + (dmg * 4.0) as usize;
        for k in 0..count {
            let sx = left + 10.0 + hash2((idx as u32) * 13 + k as u32, 251) * (right - left - 22.0);
            let sy = top + 12.0 + hash2((idx as u32) * 13 + k as u32, 252) * 26.0;
            let a = rgba(0x05080A, 0.55 + 0.35 * dmg);
            p.line_xf_helper(xf, sx, sy, sx + 7.0, sy + 5.0, 1.8, a);
            p.line_xf_helper(xf, sx + 7.0, sy + 5.0, sx + 3.0, sy + 11.0, 1.5, a);
            if dmg > 0.55 && k == 0 {
                p.poly_xf(xf, &[(sx + 2.0, sy + 2.0), (sx + 9.0, sy + 5.0), (sx + 6.0, sy + 11.0), (sx + 1.0, sy + 8.0)], rgba(0xC93B38, 0.35));
            }
        }
    }

    // Сцепка с соседним вагоном слева (вагоны сзади).
    if idx < 3 {
        let gx = left - CAR_GAP - 1.0;
        p.rect_xf(xf, gx, -25.0, CAR_GAP + 2.5, 5.0, rgb(0x070B0F));
        p.circle_xf(xf, left - CAR_GAP * 0.5, -22.5, 2.0, 2.0, rgb(0x8C744B), 8);
        p.line_xf_helper(xf, gx, -25.0, gx + CAR_GAP + 2.5, -25.0, 0.9, rgba(0xB7CDD9, 0.25));
    }
    let _ = speed01;
}

fn draw_train(
    p: &mut Painter,
    track: &Track,
    game: &Game,
    sv: &SceneVals,
    gfx: GfxMode,
    t: f32,
    demo: bool,
) {
    let pos = sv.pos;
    let nose_x = TRAIN_X - TRAIN_MID_X;
    let mid_s = pos - nose_x / PX_PER_M;
    let ymid = rail_y(track, mid_s, pos);
    let slope = (RAIL_Y - ymid) / nose_x;
    let rot = slope.atan();
    let xf = Xf::new(TRAIN_MID_X, ymid, rot);
    // Угол поворота колёс синхронизирован со скоростью: dθ/dt = -1.35 * v / 3.6.
    let angle = -pos * 1.35;

    // --- Падающая тень состава на снег ---
    p.poly(
        &[
            vec2(TRAIN_MID_X - nose_x - 62.0, ymid + 3.0),
            vec2(TRAIN_MID_X + nose_x + 12.0, ymid + 9.0 + slope * nose_x),
            vec2(TRAIN_MID_X + nose_x + 34.0, ymid + 23.0 + slope * nose_x),
            vec2(TRAIN_MID_X - nose_x - 80.0, ymid + 21.0),
        ],
        rgba(0x010305, 0.44),
    );
    for i in 0..CAR_COUNT {
        let right = nose_x - i as f32 * (CAR_W + CAR_GAP);
        let left = right - CAR_W;
        let c = xf.map((left + right) * 0.5, 4.0);
        p.circle(c.x - 5.0, c.y + 7.0, 38.0, 5.2, rgba(0x010305, 0.42), 12);
    }

    // --- Вагоны (сзади вперёд: Грузовой -> Жилой -> Реактор -> Локомотив) ---
    for i in (0..CAR_COUNT).rev() {
        let right = nose_x - i as f32 * (CAR_W + CAR_GAP);
        let left = right - CAR_W;
        draw_car(p, &xf, left, right, i, game, sv, gfx, t, angle);
    }

    // --- Дым из трубы локомотива ---
    let stack = xf.map(nose_x - 20.5, -83.0 + 1.0);
    let boost = if demo { 0.7 } else { sv.throttle };
    let puffs = match gfx {
        GfxMode::Eco => 5usize,
        GfxMode::Med => 8,
        GfxMode::Ultra => 11,
    };
    for k in 0..puffs {
        let fk = k as f32;
        let ph = wrap(t * (0.34 + 0.22 * boost) + fk / puffs as f32, 1.0);
        let drift = 30.0 + 70.0 * ph;
        let px = stack.x - drift + (t * 1.3 + fk * 2.1).sin() * (3.0 + ph * 8.0);
        let py = stack.y - ph * (46.0 + 26.0 * boost) - ph * ph * 16.0;
        let r = 5.0 + ph * 18.0;
        let alpha = (1.0 - ph) * (0.20 + 0.14 * boost) + 0.02;
        let col = mixc(rgb(0x8CA3AE), rgb(0x303C43), if demo { 0.35 } else { 0.75 - 0.45 * boost });
        p.circle_grad(px, py, r, r * 0.86, with_a(col, alpha), with_a(col, 0.0), 10);
    }

    // --- Пар из выхлопной трубы реактора при высоком давлении ---
    let venting = if demo {
        (t % 5.0) < 1.2
    } else {
        game.run.valve_blow || game.run.fx_vent > 0.0 || sv.pressure > 86.0
    };
    if venting {
        let reactor_vent = xf.map(nose_x - (CAR_W + CAR_GAP) - 18.5, -74.0);
        let n = if gfx == GfxMode::Eco { 3 } else { 6 };
        for k in 0..n {
            let fk = k as f32;
            let ph = wrap(t * 0.95 + fk / n as f32, 1.0);
            let px = reactor_vent.x - ph * 34.0 + (t * 2.2 + fk).sin() * 4.0;
            let py = reactor_vent.y - ph * 38.0 + ph * ph * 10.0;
            let r = 3.5 + ph * 10.0;
            let alpha = (1.0 - ph) * 0.44;
            p.circle_grad(px, py, r, r, rgba(0xD5E7EE, alpha), rgba(0xD5E7EE, 0.0), 8);
            if gfx == GfxMode::Ultra && k % 2 == 0 {
                p.circle(px + 2.0, py + 2.0, r * 0.5, r * 0.5, rgba(0xFFD28C, alpha * 0.6), 8);
            }
        }
    }

    // --- Луч прожектора (геометрия; в MED/ULTRA усиливается шейдером) ---
    let beam_int = if demo {
        0.75
    } else {
        (0.55 + 0.45 * sv.throttle).clamp(0.0, 1.0)
    };
    let bx = nose_x - 2.0;
    let by = -51.0;
    let beam_scale = match gfx {
        GfxMode::Eco => 1.0,
        GfxMode::Med => 0.62,
        GfxMode::Ultra => 0.46,
    };
    let o1 = xf.map(bx, by - 3.0);
    let o2 = xf.map(bx, by + 3.0);
    let f1 = xf.map(bx + 175.0, by - 84.0);
    let f2 = xf.map(bx + 175.0, by + 86.0);
    p.quad4(
        o1,
        f1,
        f2,
        o2,
        [
            rgba(0xFFD696, 0.26 * beam_int * beam_scale),
            rgba(0xFFD696, 0.0),
            rgba(0xFFD696, 0.0),
            rgba(0xFFD696, 0.26 * beam_int * beam_scale),
        ],
    );
    let i1 = xf.map(bx, by - 1.2);
    let i2 = xf.map(bx, by + 1.2);
    let g1 = xf.map(bx + 130.0, by - 34.0);
    let g2 = xf.map(bx + 130.0, by + 36.0);
    p.quad4(
        i1,
        g1,
        g2,
        i2,
        [
            rgba(0xFFEBC6, 0.30 * beam_int * beam_scale),
            rgba(0xFFEBC6, 0.0),
            rgba(0xFFEBC6, 0.0),
            rgba(0xFFEBC6, 0.30 * beam_int * beam_scale),
        ],
    );

    // --- Оранжевые искры из трубы при высокой тяге (> 75%) ---
    draw_stack_sparks(p, &xf, nose_x, sv, gfx, t);

    // --- Искры и эффекты ударов ---
    draw_sparks(p, &xf, nose_x, game, sv, gfx, t);
}

/// Оранжевые искры и жаркое свечение из дымовой трубы при тяге выше 75%.
/// Работает в MED и ULTRA (в ECO — без лишних частиц ради 30 FPS).
fn draw_stack_sparks(
    p: &mut Painter,
    xf: &Xf,
    nose_x: f32,
    sv: &SceneVals,
    gfx: GfxMode,
    t: f32,
) {
    if gfx == GfxMode::Eco {
        return;
    }
    let high = ((sv.throttle - 0.75) / 0.25).clamp(0.0, 1.0);
    if high <= 0.01 {
        return;
    }
    let stack = xf.map(nose_x - 20.5, -84.0);
    // Тёплое свечение у среза трубы.
    p.circle_grad(
        stack.x,
        stack.y - 2.0,
        20.0,
        14.0,
        rgba(0xFF8A2E, 0.22 * high),
        rgba(0xFF8A2E, 0.0),
        10,
    );
    let n = if gfx == GfxMode::Med { 7usize } else { 14 };
    for k in 0..n {
        let uk = k as u32 + 600;
        let h1 = hash2(uk, 341);
        let h2 = hash2(uk, 342);
        let h3 = hash2(uk, 343);
        let rate = 1.35 + h1 * 1.35;
        let ph = wrap(t * rate + h2, 1.0);
        // Искры поднимаются вместе с дымом и сносит назад, к хвосту состава.
        let rise = 34.0 + 26.0 * h2;
        let drift = 14.0 + 38.0 * h3;
        let x = stack.x - ph * drift + (t * 9.0 + k as f32 * 2.1).sin() * 3.2 * ph;
        let y = stack.y - ph * rise - ph * ph * 9.0;
        let alpha = ((1.0 - ph).powf(1.15) * (0.55 + 0.45 * high)).clamp(0.0, 1.0);
        let col = mixc(rgb(0xFFC15A), rgb(0xFF6B1A), h1);
        let len = (3.2 + 5.5 * h3) * (0.45 + 0.55 * (1.0 - ph));
        p.line(
            x,
            y,
            x - len,
            y + len * 0.55,
            if gfx == GfxMode::Ultra { 1.5 } else { 1.2 },
            with_a(col, alpha),
        );
        if gfx == GfxMode::Ultra || k % 2 == 0 {
            p.circle(
                x,
                y,
                if gfx == GfxMode::Ultra { 1.4 } else { 1.15 },
                if gfx == GfxMode::Ultra { 1.4 } else { 1.15 },
                with_a(mixc(col, rgb(0xFFE2A8), 0.55), (alpha * 1.1).min(1.0)),
                6,
            );
        }
    }
}

fn draw_sparks(
    p: &mut Painter,
    xf: &Xf,
    nose_x: f32,
    game: &Game,
    sv: &SceneVals,
    gfx: GfxMode,
    t: f32,
) {
    let spark_count = match gfx {
        GfxMode::Eco => 0,
        GfxMode::Med => 7,
        GfxMode::Ultra => 16,
    };
    // Искры из-под колёс на скорости.
    let speed01 = (sv.speed / 80.0).clamp(0.0, 1.0);
    if spark_count > 0 && (speed01 > 0.12 || gfx == GfxMode::Ultra) {
        for k in 0..spark_count {
            let h1 = hash2(k as u32, 281);
            let h2 = hash2(k as u32, 282);
            let h3 = hash2(k as u32, 283);
            let rate = 1.9 + h1 * 2.2;
            let ph = wrap(t * rate + h2, 1.0);
            let start = xf.map(nose_x - 26.0 - h3 * 12.0, -3.0);
            let vx = -(30.0 + h1 * 90.0) * (0.4 + speed01) * ph;
            let vy = (-14.0 + h2 * 28.0) * ph + 64.0 * ph * ph;
            let x = start.x + vx;
            let y = start.y + vy;
            if y > PANEL_Y - 20.0 || x < 20.0 || x > 540.0 {
                continue;
            }
            let alpha = (1.0 - ph) * (0.4 + 0.5 * speed01) * if gfx == GfxMode::Ultra { 0.9 } else { 0.65 };
            let len = 3.0 + h3 * 6.0;
            let col = mixc(rgb(0xFFE9B8), C_BRASS, h2 * 0.8);
            p.line(x, y, x - len, y + len * 0.35, 1.2, with_a(col, alpha));
            if gfx == GfxMode::Ultra && k % 4 == 0 {
                p.circle(x, y, 1.5, 1.5, with_a(col, alpha), 6);
            }
        }
    }

    // Всплеск при таране завала.
    if game.run.fx_smash > 0.0 && !sv.demo {
        let k = (game.run.fx_smash / 1.35).clamp(0.0, 1.0);
        let n = match gfx {
            GfxMode::Eco => 6,
            GfxMode::Med => 14,
            GfxMode::Ultra => 26,
        };
        let ox = TRAIN_X - 4.0;
        let oy = RAIL_Y - 24.0;
        p.circle_grad(ox, oy, 90.0 * (1.2 - k * 0.5), 70.0 * (1.2 - k * 0.5), rgba(0xD5EEF4, 0.20 * k), rgba(0xD5EEF4, 0.0), 14);
        for i in 0..n {
            let u = i as u32;
            let a = -std::f32::consts::PI * (0.15 + hash2(u, 291) * 0.85);
            let sp = 30.0 + hash2(u, 292) * 110.0;
            let prog = 1.0 - k;
            let x = ox + a.cos() * sp * prog * 1.1;
            let y = oy + a.sin() * sp * prog * 0.8 + 50.0 * prog * prog;
            let sz = (1.6 + hash2(u, 293) * 3.6) * (0.5 + k * 0.5);
            let col = if i % 3 == 0 { rgba(0xFFE8B4, k) } else { rgba(0xB9E1EC, k * 0.9) };
            let p1 = xf.map(0.0, 0.0); // не используется, оставлено для единообразия
            let _ = p1;
            if i % 2 == 0 {
                p.poly(&[vec2(x, y - sz), vec2(x - sz, y + sz * 0.7), vec2(x + sz, y + sz * 0.6)], col);
            } else {
                p.rect(x, y, sz, sz, col);
            }
        }
    }

    // Всплеск при аварии на мосту.
    if game.run.fx_crash > 0.0 && !sv.demo {
        let k = (game.run.fx_crash / 1.45).clamp(0.0, 1.0);
        let n = match gfx {
            GfxMode::Eco => 5,
            GfxMode::Med => 12,
            GfxMode::Ultra => 22,
        };
        let ox = TRAIN_MID_X + 20.0;
        let oy = RAIL_Y - 36.0;
        for i in 0..n {
            let u = i as u32;
            let a = -std::f32::consts::PI * hash2(u, 295);
            let sp = 24.0 + hash2(u, 296) * 95.0;
            let prog = 1.0 - k;
            let x = ox + a.cos() * sp * prog;
            let y = oy + a.sin() * sp * prog * 0.9 + 42.0 * prog * prog;
            let sz = 2.0 + hash2(u, 297) * 4.0;
            let col = if i % 3 == 0 { rgba(0xC93B38, k) } else if i % 3 == 1 { rgba(0xFFD28C, k * 0.85) } else { rgba(0x9AAAB4, k * 0.7) };
            p.rect(x, y, sz, sz * 0.8, col);
        }
    }
}

// ---------------------------------------------------------------------------
// Снегопад, позёмка, передний план
// ---------------------------------------------------------------------------

fn draw_snow(p: &mut Painter, _game: &Game, sv: &SceneVals, pos: f32, t: f32, gfx: GfxMode) {
    // Крио-шторм: плотнее снег, сильнее ветер, ниже видимость.
    let cryo = sv.cryo01.clamp(0.0, 1.0);
    let (base_count, base_wind) = match gfx {
        GfxMode::Eco => (26usize, 1.0f32),
        GfxMode::Med => (70, 1.45),
        GfxMode::Ultra => (176, 2.05),
    };
    let count = base_count + (base_count as f32 * 0.55 * cryo) as usize;
    let wind_mul = base_wind * (1.0 + 0.75 * cryo);
    let fall_mul = 1.0 + 0.5 * cryo;
    // Порывы метели в ULTRA: полупрозрачные полосы позёмки.
    if gfx == GfxMode::Ultra {
        for k in 0..4 {
            let fk = k as f32;
            let y = 540.0 + fk * 42.0 + (t * 0.5 + fk * 2.2).sin() * 8.0;
            let x = wrap(t * (110.0 + fk * 34.0) + fk * 180.0, 900.0) - 260.0;
            p.quad4(
                vec2(x, y - 5.0),
                vec2(x + 260.0, y - 10.0),
                vec2(x + 260.0, y + 4.0),
                vec2(x, y + 6.0),
                [rgba(0xBFDCE6, 0.0), rgba(0xBFDCE6, 0.07), rgba(0xBFDCE6, 0.07), rgba(0xBFDCE6, 0.0)],
            );
        }
    }
    for i in 0..count {
        let u = i as u32;
        let bx = hash2(u, 301);
        let by = hash2(u, 302);
        let sp = 0.55 + hash2(u, 303) * 0.95;
        let sway = 18.0 * (t * (0.6 + sp * 0.5) + i as f32 * 1.37).sin();
        let x = wrap(bx * 640.0 - t * (52.0 + sp * 72.0) * wind_mul - pos * 1.7 * sp + sway, 640.0) - 50.0;
        let y = SCENE_Y + wrap(by * 562.0 + t * fall_mul * (22.0 + 62.0 * sp) + 8.0 * (t + i as f32 * 0.7).sin(), 562.0);
        if x < -14.0 || x > LOGICAL_W + 14.0 {
            continue;
        }
        let size_mul = match gfx {
            GfxMode::Eco => 0.82,
            GfxMode::Med => 1.0,
            GfxMode::Ultra => 1.16,
        };
        let r = (0.65 + hash2(u, 304) * 1.45) * size_mul;
        let alpha = 0.20 + 0.62 * hash2(u, 305);
        let col = with_a(mixc(C_SNOW, C_FROST, hash2(u, 306) * 0.55), alpha);
        let gust = 0.75 + 0.25 * (t * (1.2 + sp) + i as f32).sin();
        match gfx {
            GfxMode::Eco => {
                p.rect(x, y, r, r, with_a(col, alpha * gust));
            }
            GfxMode::Med => {
                if i % 7 == 0 {
                    p.line(x, y, x - 5.0 - sp * 4.0, y + 2.0 + sp, r * 0.8, with_a(col, alpha * 0.72));
                } else {
                    p.circle(x, y, r, r * 0.9, with_a(col, alpha * gust), 6);
                }
            }
            GfxMode::Ultra => {
                if i % 3 == 0 {
                    let len = 8.0 + sp * 14.0;
                    p.line(x, y, x - len, y + len * 0.32, r * 0.95, with_a(col, alpha * 0.72 * gust));
                    p.circle(x, y, r * 0.75, r * 0.75, with_a(col, alpha * 0.8), 6);
                } else {
                    p.circle(x, y, r, r * 0.92, with_a(col, alpha * gust), 6);
                }
            }
        }
    }
    // В ULTRA — редкие крупные снежинки на переднем плане (боке).
    if gfx == GfxMode::Ultra {
        for i in 0..10u32 {
            let bx = hash2(i, 321);
            let by = hash2(i, 322);
            let x = wrap(bx * 600.0 - t * (78.0 + i as f32 * 5.0) - pos * 2.6 + 16.0 * (t + i as f32).sin(), 600.0) - 30.0;
            let y = SCENE_Y + wrap(by * 562.0 + t * (72.0 + i as f32 * 4.0), 562.0);
            let r = 2.2 + hash2(i, 323) * 2.0;
            p.circle_grad(x, y, r * 2.4, r * 2.4, rgba(0xCFE8F0, 0.40), rgba(0xCFE8F0, 0.0), 8);
            p.circle(x, y, r * 0.8, r * 0.8, rgba(0xECF7FB, 0.6), 6);
        }
    }

    // --- Крио-шторм: белая мгла, порывы и снежные струи, скрывающие путь ---
    if cryo > 0.02 {
        // Сплошная дымка по всей сцене (гуще к земле).
        p.rect_grad_v(
            0.0,
            SCENE_Y,
            LOGICAL_W,
            280.0,
            rgba(0xB9CED8, 0.09 * cryo),
            rgba(0xB9CED8, 0.26 * cryo),
        );
        p.rect_grad_v(
            0.0,
            SCENE_Y + 280.0,
            LOGICAL_W,
            282.0,
            rgba(0xB9CED8, 0.26 * cryo),
            rgba(0xB9CED8, 0.12 * cryo),
        );
        // Порывы белой мглы: мягкие радиальные облака без жёстких краёв.
        for k in 0..4 {
            let fk = k as f32;
            let y = 270.0 + fk * 104.0 + (t * 0.7 + fk * 1.9).sin() * 14.0;
            let x = wrap(t * (120.0 + fk * 34.0) + fk * 190.0, 900.0) - 180.0;
            p.circle_grad(
                x + 120.0,
                y,
                190.0,
                80.0,
                rgba(0xC7DAE2, 0.24 * cryo),
                rgba(0xC7DAE2, 0.0),
                14,
            );
        }
        // Быстрые снежные струи.
        let streaks = match gfx {
            GfxMode::Eco => 5usize,
            GfxMode::Med => 9,
            GfxMode::Ultra => 14,
        };
        for k in 0..streaks {
            let uk = k as u32 + 900;
            let yy = SCENE_Y + wrap(hash2(uk, 331) * 562.0 + t * 40.0, 562.0);
            let xx = wrap(hash2(uk, 332) * 760.0 - t * (360.0 + k as f32 * 40.0) + pos * 3.0, 760.0) - 80.0;
            let len = 34.0 + hash2(uk, 333) * 46.0;
            p.line(xx, yy, xx - len, yy + len * 0.22, 1.4, rgba(0xE3F1F6, 0.28 * cryo));
        }
    }
}

fn draw_foreground_back(p: &mut Painter, _track: &Track, pos: f32, t: f32, gfx: GfxMode) {
    let scroll = pos * PX_PER_M * 0.62;
    let steps = if gfx == GfxMode::Eco { 14 } else { 20 };
    let mut prev: Option<Vec2> = None;
    for i in 0..=steps {
        let x = -30.0 + i as f32 * (600.0 / steps as f32);
        let wx = x + scroll;
        let y = 684.0 + (wx * 0.021).sin() * 5.0 + (wx * 0.047 + 1.3).sin() * 2.6;
        if let Some(pv) = prev {
            p.quad4(
                pv,
                vec2(x, y),
                vec2(x, PANEL_Y + 14.0),
                vec2(pv.x, PANEL_Y + 14.0),
                [rgb(0x15242C), rgb(0x15242C), rgb(0x070D11), rgb(0x070D11)],
            );
            p.line(pv.x, pv.y, x, y, 1.5, rgba(0x9FBDCA, 0.32));
        }
        prev = Some(vec2(x, y));
    }
    // Тёмные кустики и сухая трава на дальнем краю сугроба.
    for k in 0..8u32 {
        let wx = hash2(k, 401) * 640.0;
        let x = wrap(wx - scroll * 0.9, 620.0) - 40.0;
        let y = 692.0 + hash2(k, 402) * 7.0;
        for b in 0..3 {
            let ang = -0.35 + b as f32 * 0.32 + (t * 0.7 + k as f32).sin() * 0.05;
            let len = 10.0 + hash2(k * 3 + b, 403) * 13.0;
            p.line(x, y, x + ang.sin() * len, y - ang.cos() * len, 1.2, rgba(0x060B0F, 0.85));
        }
    }
}

fn draw_foreground_front(p: &mut Painter, _track: &Track, pos: f32, t: f32, gfx: GfxMode) {
    let scroll = pos * PX_PER_M * 1.05;
    let steps = if gfx == GfxMode::Eco { 10 } else { 16 };
    let mut prev: Option<Vec2> = None;
    for i in 0..=steps {
        let x = -30.0 + i as f32 * (600.0 / steps as f32);
        let wx = x + scroll;
        let y = 709.0 + (wx * 0.028 + 0.7).sin() * 5.5 + (wx * 0.061).sin() * 2.2;
        if let Some(pv) = prev {
            p.quad4(
                pv,
                vec2(x, y),
                vec2(x, PANEL_Y + 16.0),
                vec2(pv.x, PANEL_Y + 16.0),
                [rgb(0x101C23), rgb(0x101C23), rgb(0x04080B), rgb(0x04080B)],
            );
            p.line(pv.x, pv.y, x, y, 1.8, rgba(0xB4D0DB, 0.34));
        }
        prev = Some(vec2(x, y));
    }
    // Искры снега на переднем сугробе.
    if gfx != GfxMode::Eco {
        for k in 0..14u32 {
            let wx = hash2(k, 411) * 600.0;
            let x = wrap(wx - scroll, 600.0) - 30.0;
            let y = 715.0 + hash2(k, 412) * 11.0;
            let tw = 0.4 + 0.6 * (t * (1.5 + hash2(k, 413) * 2.0) + k as f32).sin().abs();
            p.rect(x, y, 1.4, 1.4, rgba(0xD7EDF5, 0.55 * tw));
        }
    }
}

// ---------------------------------------------------------------------------
// Столбы и провода вдоль насыпи
// ---------------------------------------------------------------------------

fn draw_poles_and_wires(p: &mut Painter, track: &Track, pos: f32) {
    let i0 = ((pos - 220.0) / 82.0).floor() as i32;
    let i1 = ((pos + 100.0) / 82.0).ceil() as i32;
    let mut poles: Vec<(i32, f32, f32)> = Vec::new();
    for i in i0..=i1 {
        let s = i as f32 * 82.0 + 12.0;
        if s < 0.0 || s > 5030.0 || station_near(s, 46.0) {
            continue;
        }
        let x = world_x(s, pos);
        if x < -40.0 || x > 590.0 {
            continue;
        }
        let by = 564.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.45;
        poles.push((i, x, by));
    }
    // Провода с провисанием (сначала — позади столбов).
    for w in poles.windows(2) {
        if w[1].0 != w[0].0 + 1 {
            continue;
        }
        let (_, xa, ya) = w[0];
        let (_, xb, yb) = w[1];
        for wire in 0..2 {
            let off = if wire == 0 { 120.0 } else { 133.0 };
            let sag = 15.0 + wire as f32 * 4.0;
            let segs = 4;
            let mut prev = vec2(xa, ya - off);
            for k in 1..=segs {
                let u = k as f32 / segs as f32;
                let xx = xa + (xb - xa) * u;
                let yy = ya + (yb - ya) * u - off - sag * 4.0 * u * (1.0 - u);
                let cur = vec2(xx, yy);
                p.line(prev.x, prev.y, cur.x, cur.y, 1.05, rgba(0x182830, 0.9));
                prev = cur;
            }
        }
    }
    // Мачты.
    for &(_, x, by) in &poles {
        let h = 142.0;
        p.circle( x, by + 1.5, 9.0, 2.4, rgba(0x030608, 0.45), 10);
        p.rect_grad_v(x - 2.3, by - h, 4.6, h, rgb(0x24323A), rgb(0x0A1014));
        p.line(x + 1.2, by - h + 4.0, x + 1.2, by - 2.0, 0.8, rgba(0x4E6572, 0.55));
        // Траверсы.
        p.rect(x - 15.0, by - 121.0, 30.0, 3.2, rgb(0x1B262D));
        p.rect(x - 10.0, by - 135.0, 20.0, 2.8, rgb(0x1B262D));
        p.rect(x - 15.0, by - 122.4, 30.0, 1.0, rgba(0xC7DCE4, 0.55));
        p.rect(x - 10.0, by - 136.2, 20.0, 0.9, rgba(0xC7DCE4, 0.5));
        for sx in [-13.0f32, -4.0, 4.0, 13.0] {
            p.rect(x + sx - 1.1, by - 125.0, 2.2, 4.0, rgb(0x6F8B96));
        }
        for sx in [-8.5f32, 8.5] {
            p.rect(x + sx - 1.0, by - 138.5, 2.0, 3.6, rgb(0x6F8B96));
        }
        p.line(x - 10.0, by - 122.0, x - 1.5, by - 112.0, 1.2, rgb(0x141D23));
        p.line(x + 10.0, by - 122.0, x + 1.5, by - 112.0, 1.2, rgb(0x141D23));
        // Снежная шапка.
        p.poly(&[vec2(x - 15.0, by - 122.0), vec2(x - 8.0, by - 126.0), vec2(x + 4.0, by - 124.5), vec2(x + 15.0, by - 122.0)], rgba(0xC7DCE4, 0.55));
    }
}

// ---------------------------------------------------------------------------
// Заснеженные ели и объёмные скалы
// ---------------------------------------------------------------------------

fn draw_fir(p: &mut Painter, x: f32, base_y: f32, h: f32, dim: f32, snow: f32, seed: f32) {
    let d = dim.clamp(0.0, 1.0);
    let dark = mixc(rgb(0x0C1B1F), rgb(0x122329), d * 0.55);
    let lit = mixc(rgb(0x122A2F), rgb(0x1B3A3F), d * 0.6);
    let snow_c = rgba(0xBBD5DE, (0.45 + 0.45 * d) * snow);
    // Тень у основания.
    p.circle(x - h * 0.05, base_y + 1.0, h * 0.26, h * 0.05, rgba(0x020507, 0.42), 12);
    // Ствол.
    p.poly(
        &[
            vec2(x - h * 0.032, base_y),
            vec2(x - h * 0.018, base_y - h * 0.26),
            vec2(x + h * 0.018, base_y - h * 0.26),
            vec2(x + h * 0.035, base_y),
        ],
        rgb(0x080D10),
    );
    let tiers = 4;
    for j in 0..tiers {
        let f = j as f32;
        let yb = base_y - h * 0.09 - f * h * 0.185;
        let yt = yb - h * 0.335;
        let hw = h * (0.265 - f * 0.052);
        let notch = h * 0.035;
        // Левая (тёмная) половина яруса.
        p.poly(
            &[
                vec2(x, yt),
                vec2(x - hw, yb),
                vec2(x - hw * 0.62, yb - notch),
                vec2(x - hw * 0.2, yb + h * 0.01),
                vec2(x, yb + h * 0.02),
            ],
            dark,
        );
        // Правая (освещённая) половина.
        p.poly(
            &[
                vec2(x, yt),
                vec2(x + hw, yb),
                vec2(x + hw * 0.62, yb - notch),
                vec2(x + hw * 0.2, yb + h * 0.01),
                vec2(x, yb + h * 0.02),
            ],
            lit,
        );
        // Снег на левой половине яруса (объём).
        let sv = (seed + f * 0.37).fract();
        let sw = 0.62 + sv * 0.22;
        p.quad4(
            vec2(x, yt),
            vec2(x - hw * sw, yb - (1.0 - sw) * h * 0.1),
            vec2(x - hw * sw * 0.62, yb - (1.0 - sw) * h * 0.1 - notch * 0.73),
            vec2(x - hw * 0.12, yt + h * 0.115 + sv * h * 0.02),
            [snow_c, with_a(snow_c, 0.12), with_a(snow_c, 0.06), snow_c],
        );
        // Светлая кромка правого ската.
        p.line(x, yt, x + hw, yb, 1.0, rgba(0x6A97A6, 0.25 * d + 0.08));
        // Макушка.
        if j == tiers - 1 {
            p.tri(
                vec2(x, yt - h * 0.03),
                vec2(x - hw * 0.32, yb - h * 0.2),
                vec2(x + hw * 0.2, yb - h * 0.17),
                with_a(snow_c, snow * 0.9),
            );
        }
    }
}

fn draw_rock(p: &mut Painter, x: f32, base_y: f32, w: f32, h: f32, dim: f32, seed: f32) {
    let d = dim.clamp(0.0, 1.0);
    let body = mixc(rgb(0x0A1318), rgb(0x101D24), d);
    let lit = mixc(rgb(0x12222A), rgb(0x1E3540), d);
    let shade = rgb(0x060B0F);
    let snow = rgba(0xB9D4DE, 0.30 + 0.42 * d);
    p.circle(x, base_y + 2.0, w * 0.62, 5.0, rgba(0x020507, 0.42), 12);
    // Основной массив.
    p.poly(
        &[
            vec2(x - w * 0.5, base_y + 2.0),
            vec2(x - w * 0.4, base_y - h * 0.42),
            vec2(x - w * 0.2, base_y - h * 0.8),
            vec2(x - w * 0.02, base_y - h),
            vec2(x + w * 0.13, base_y - h * 0.78),
            vec2(x + w * 0.31, base_y - h * 0.56),
            vec2(x + w * 0.44, base_y - h * 0.2),
            vec2(x + w * 0.5, base_y + 2.0),
        ],
        body,
    );
    // Освещённая левая грань.
    p.poly(
        &[
            vec2(x - w * 0.4, base_y - h * 0.42),
            vec2(x - w * 0.2, base_y - h * 0.8),
            vec2(x - w * 0.02, base_y - h),
            vec2(x - w * 0.06, base_y - h * 0.45),
            vec2(x - w * 0.22, base_y + 1.0),
            vec2(x - w * 0.5, base_y + 2.0),
        ],
        lit,
    );
    // Тёмная правая грань.
    p.poly(
        &[
            vec2(x - w * 0.02, base_y - h),
            vec2(x + w * 0.13, base_y - h * 0.78),
            vec2(x + w * 0.31, base_y - h * 0.56),
            vec2(x + w * 0.44, base_y - h * 0.2),
            vec2(x + w * 0.5, base_y + 2.0),
            vec2(x + w * 0.12, base_y + 1.0),
            vec2(x - w * 0.06, base_y - h * 0.45),
        ],
        with_a(shade, 0.72),
    );
    // Трещины.
    let c1 = (0.24 + seed * 0.12) * w;
    p.line(x - c1, base_y - h * 0.62, x - c1 + w * 0.08, base_y - h * 0.34, 1.0, rgba(0x03070A, 0.6));
    p.line(x - c1 + w * 0.08, base_y - h * 0.34, x - c1 + w * 0.02, base_y - h * 0.12, 1.0, rgba(0x03070A, 0.5));
    p.line(x + w * 0.06, base_y - h * 0.52, x + w * 0.16, base_y - h * 0.3, 1.0, rgba(0x03070A, 0.55));
    // Снежная шапка.
    p.poly(
        &[
            vec2(x - w * 0.2, base_y - h * 0.8),
            vec2(x - w * 0.02, base_y - h),
            vec2(x + w * 0.13, base_y - h * 0.78),
            vec2(x + w * 0.07, base_y - h * 0.71),
            vec2(x - w * 0.03, base_y - h * 0.84),
            vec2(x - w * 0.12, base_y - h * 0.7),
        ],
        snow,
    );
    p.poly(
        &[
            vec2(x - w * 0.4, base_y - h * 0.42),
            vec2(x - w * 0.29, base_y - h * 0.62),
            vec2(x - w * 0.16, base_y - h * 0.52),
            vec2(x - w * 0.26, base_y - h * 0.36),
        ],
        with_a(snow, 0.35),
    );
    // Заснеженное подножие.
    p.circle(x - w * 0.08, base_y + 1.0, w * 0.58, 4.5 + seed * 2.0, rgba(0xBBD5DE, 0.18 + 0.18 * d), 12);
}

fn draw_scenery(p: &mut Painter, track: &Track, game: &Game, sv: &SceneVals, gfx: GfxMode) {
    let pos = sv.pos;
    let hz = &game.run.hazards;
    let rich = gfx != GfxMode::Eco;

    // Дальние скалы.
    let r0 = ((pos - 225.0) / 39.0).floor() as i32;
    let r1 = ((pos + 95.0) / 39.0).ceil() as i32;
    for i in r0..=r1 {
        let s = i as f32 * 39.0 + hash2(i as u32, 91) * 20.0;
        if s < 6.0 || s > 4990.0 || station_near(s, 130.0) || bridge_near(hz, s, 12.0) {
            continue;
        }
        let x = world_x(s, pos);
        if x < -60.0 || x > 600.0 {
            continue;
        }
        let bw = 26.0 + hash2(i as u32, 92) * 34.0;
        let bh = 20.0 + hash2(i as u32, 93) * 30.0;
        let by = 514.0 + hash2(i as u32, 94) * 28.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.25;
        draw_rock(p, x, by, bw, bh, 0.58, hash2(i as u32, 95));
    }

    // Дальние ели.
    let t0 = ((pos - 225.0) / 15.0).floor() as i32;
    let t1 = ((pos + 95.0) / 15.0).ceil() as i32;
    for i in t0..=t1 {
        let s = i as f32 * 15.0 + hash2(i as u32, 101) * 9.0;
        if s < 6.0 || s > 4992.0 || station_near(s, 125.0) || bridge_near(hz, s, 8.0) {
            continue;
        }
        if hash2(i as u32, 102) > 0.74 {
            continue;
        }
        let x = world_x(s, pos);
        if x < -40.0 || x > 585.0 {
            continue;
        }
        let by = 512.0 + hash2(i as u32, 103) * 30.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.22;
        let th = 58.0 + hash2(i as u32, 104) * 38.0;
        draw_fir(p, x, by, th, 0.55, 0.75, hash2(i as u32, 105));
    }

    // Ближние скалы.
    let n0 = ((pos - 225.0) / 47.0).floor() as i32;
    let n1 = ((pos + 95.0) / 47.0).ceil() as i32;
    for i in n0..=n1 {
        let s = i as f32 * 47.0 + 19.0 + hash2(i as u32, 111) * 22.0;
        if s < 6.0 || s > 4990.0 || station_near(s, 145.0) || bridge_near(hz, s, 16.0) {
            continue;
        }
        if hash2(i as u32, 112) > 0.8 {
            continue;
        }
        let x = world_x(s, pos);
        if x < -76.0 || x > 616.0 {
            continue;
        }
        let bw = 34.0 + hash2(i as u32, 113) * 40.0;
        let bh = 26.0 + hash2(i as u32, 114) * 34.0;
        let by = 545.0 + hash2(i as u32, 115) * 22.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.35;
        draw_rock(p, x, by, bw, bh, 0.86, hash2(i as u32, 116));
    }

    // Ближние ели.
    let q0 = ((pos - 225.0) / 18.0).floor() as i32;
    let q1 = ((pos + 95.0) / 18.0).ceil() as i32;
    for i in q0..=q1 {
        let s = i as f32 * 18.0 + 7.0 + hash2(i as u32, 121) * 8.0;
        if s < 6.0 || s > 4992.0 || station_near(s, 150.0) || bridge_near(hz, s, 12.0) {
            continue;
        }
        if hash2(i as u32, 122) > 0.62 {
            continue;
        }
        let x = world_x(s, pos);
        if x < -68.0 || x > 608.0 {
            continue;
        }
        let by = 550.0 + hash2(i as u32, 123) * 16.0 + (rail_y(track, s, pos) - RAIL_Y) * 0.4;
        let th = 86.0 + hash2(i as u32, 124) * 52.0;
        draw_fir(p, x, by, th, if rich { 0.95 } else { 0.8 }, 0.9, hash2(i as u32, 125));
    }
}

// ---------------------------------------------------------------------------
// Станции: дома, перроны, фонари
// ---------------------------------------------------------------------------

fn draw_stations(p: &mut Painter, track: &Track, pos: f32, t: f32, gfx: GfxMode) {
    let mut smoke_puffs: Vec<(f32, f32, f32)> = Vec::new();
    for (idx, &st) in STATION_POS.iter().enumerate() {
        let x0 = world_x(st - 108.0, pos);
        let x1 = world_x(st + 68.0, pos);
        if x1 < -70.0 || x0 > 610.0 {
            continue;
        }
        let base_rail = rail_y(track, st, pos);
        let plat_top = base_rail - 4.0;
        let plat_bottom = base_rail + 17.0;
        let final_st = idx == 4;

        // --- Дом станции (позади пути) ---
        let hx = world_x(st - 30.0, pos);
        let hy = base_rail - 12.0;
        let hw = 104.0;
        let hh = 54.0;
        if hx + hw > -30.0 && hx - hw < 590.0 {
            // Тёплое зарево от станции.
            p.circle_grad(hx, hy - 20.0, 105.0, 64.0, rgba(0xE29A3B, 0.10), rgba(0xE29A3B, 0.0), 20);
            // Боковая стенка (2.5D).
            p.poly(
                &[
                    vec2(hx - hw * 0.5, hy),
                    vec2(hx - hw * 0.5, hy - hh),
                    vec2(hx - hw * 0.5 - 9.0, hy - hh - 8.0),
                    vec2(hx - hw * 0.5 - 9.0, hy + 3.0),
                ],
                rgb(0x0A1116),
            );
            // Фронтальная стена.
            p.rect_grad_v(hx - hw * 0.5, hy - hh, hw, hh, rgb(0x1D2E37), rgb(0x0F191F));
            // Обшивка досками.
            for k in 1..7 {
                let lx = hx - hw * 0.5 + k as f32 * hw / 7.0;
                p.line(lx, hy - hh + 2.0, lx, hy - 1.0, 1.0, rgba(0x050A0D, 0.35));
            }
            // Крыша: двускатная с снегом.
            let rt = hy - hh;
            p.poly(
                &[
                    vec2(hx - hw * 0.5 - 8.0, rt + 2.0),
                    vec2(hx + hw * 0.5 + 8.0, rt + 2.0),
                    vec2(hx + hw * 0.5 + 2.0, rt - 19.0),
                    vec2(hx - hw * 0.5 - 2.0, rt - 19.0),
                ],
                rgb(0x111E25),
            );
            p.poly(
                &[
                    vec2(hx - hw * 0.5 - 8.0, rt + 2.0),
                    vec2(hx - hw * 0.5 - 2.0, rt - 19.0),
                    vec2(hx + hw * 0.5 + 2.0, rt - 19.0),
                    vec2(hx + hw * 0.5 + 8.0, rt + 2.0),
                ],
                rgba(0xC6DDE6, 0.78),
            );
            p.line(hx - hw * 0.5 - 8.0, rt + 2.0, hx + hw * 0.5 + 8.0, rt + 2.0, 1.6, rgb(0x33444E));
            // Фронтон-табличка.
            p.rect(hx - 20.0, rt - 15.0, 40.0, 11.0, rgb(0x0A1014));
            p.rect(hx - 18.0, rt - 13.0, 36.0, 1.4, rgba(0x52A5B8, 0.7));
            for k in 0..5 {
                p.rect(hx - 15.0 + k as f32 * 6.3, rt - 9.5, 4.0, 3.0, rgba(0xE29A3B, 0.75));
            }
            // Труба и дым.
            let chx = hx + 26.0;
            let chy = rt - 16.0;
            p.rect(chx - 5.0, chy - 16.0, 10.0, 26.0, rgb(0x141E24));
            p.rect(chx - 6.5, chy - 19.0, 13.0, 4.0, rgba(0xC6DDE6, 0.65));
            for k in 0..4 {
                let ph = ((t * 0.22 + k as f32 * 0.25 + idx as f32 * 0.31) % 1.0 + 1.0) % 1.0;
                smoke_puffs.push((
                    chx - ph * 26.0 + (ph * 9.0 + idx as f32).sin() * 5.0,
                    chy - 22.0 - ph * 46.0,
                    4.0 + ph * 11.0,
                ));
            }
            // Окна: тёплый свет.
            let window_col = if final_st {
                mixc(C_WARM, rgb(0xFFF1D0), 0.4)
            } else {
                C_WARM
            };
            for (k, &wx) in [-34.0f32, -14.0, 14.0, 34.0].iter().enumerate() {
                if k == 1 || k == 2 {
                    continue; // место для двери по центру
                }
                let wy = hy - hh + 17.0;
                p.circle_grad(hx + wx, wy + 8.0, 24.0, 23.0, rgba(0xF2B45C, 0.18), rgba(0xF2B45C, 0.0), 12);
                p.rect(hx + wx - 7.0, wy, 14.0, 18.0, rgb(0x1A130C));
                p.rect(hx + wx - 5.5, wy + 1.6, 11.0, 14.8, with_a(window_col, 0.78 + 0.1 * (t * 1.4 + k as f32).sin()));
                p.line(hx + wx, wy + 2.0, hx + wx, wy + 16.0, 1.2, rgb(0x22170E));
                p.line(hx + wx - 5.5, wy + 9.0, hx + wx + 5.5, wy + 9.0, 1.2, rgb(0x22170E));
                p.rect(hx + wx - 8.5, wy + 18.0, 17.0, 2.0, rgba(0xC7DCE4, 0.55));
            }
            // Дверь по центру.
            p.rect(hx - 9.0, hy - 31.0, 18.0, 31.0, rgb(0x0B1115));
            p.rect(hx - 7.0, hy - 29.0, 14.0, 12.0, rgba(0xE29A3B, 0.55));
            p.circle(hx + 4.0, hy - 12.0, 1.4, 1.4, C_BRASS, 8);
            p.rect(hx - 11.0, hy - 1.0, 22.0, 2.4, rgb(0x2C3A43));
            // Снег на карнизе.
            p.rect(hx - hw * 0.5 - 4.0, rt + 1.0, hw + 8.0, 2.2, rgba(0xC7DCE4, 0.6));
        }

        // --- Перрон ---
        let pw = x1 - x0;
        // Задняя стенка перрона.
        p.rect_grad_v(x0, plat_top, pw, plat_bottom - plat_top, rgb(0x26353E), rgb(0x111A20));
        // Верхняя заснеженная кромка.
        p.rect(x0, plat_top, pw, 3.2, rgba(0xBFD8E2, 0.85));
        p.rect(x0, plat_top + 3.2, pw, 1.4, rgba(0x4B6472, 0.8));
        // Тёплая полоса безопасности по краю.
        let stripe_col = if final_st { C_BRASS } else { rgb(0xE29A3B) };
        let mut sx = x0 + 4.0;
        while sx < x1 - 6.0 {
            p.rect(sx, plat_top + 6.2, 9.0, 2.4, with_a(stripe_col, 0.62));
            sx += 16.0;
        }
        // Опоры и панели.
        let mut bx = x0 + 12.0;
        while bx < x1 - 8.0 {
            p.line(bx, plat_top + 10.0, bx, plat_bottom - 1.0, 1.0, rgba(0x050A0D, 0.45));
            bx += 26.0;
        }
        p.rect(x0, plat_bottom - 3.0, pw, 3.0, rgb(0x080D11));

        // Фонари.
        let lamp_positions = if gfx == GfxMode::Eco { 3 } else { 4 };
        for k in 0..lamp_positions {
            let frac = (k as f32 + 0.5) / lamp_positions as f32;
            let ls = st - 108.0 + frac * 176.0;
            let lx = world_x(ls, pos);
            if lx < -24.0 || lx > 570.0 {
                continue;
            }
            let py = rail_y(track, ls, pos) - 4.0;
            // Тёплый пул на перроне.
            p.circle_grad(lx, py + 8.0, 28.0, 9.0, rgba(0xF2B45C, 0.20), rgba(0xF2B45C, 0.0), 12);
            // Столб.
            p.rect(lx - 1.7, py - 52.0, 3.4, 52.0, rgb(0x0B1115));
            p.rect(lx + 0.4, py - 50.0, 0.9, 48.0, rgba(0x516775, 0.5));
            // Кронштейн.
            p.line(lx, py - 50.0, lx + 11.0, py - 54.0, 2.0, rgb(0x19252C));
            p.line(lx, py - 40.0, lx + 8.0, py - 47.0, 1.2, rgb(0x19252C));
            // Плафон.
            p.circle_grad(lx + 11.0, py - 50.0, 25.0, 25.0, rgba(0xF2B45C, 0.28), rgba(0xF2B45C, 0.0), 14);
            p.poly(
                &[
                    vec2(lx + 5.0, py - 54.0),
                    vec2(lx + 17.0, py - 54.0),
                    vec2(lx + 14.0, py - 59.0),
                    vec2(lx + 8.0, py - 59.0),
                ],
                rgb(0x141E24),
            );
            p.rect(lx + 8.0, py - 54.0, 6.0, 3.4, rgb(0xFFE3AD));
            p.rect(lx + 4.0, py - 58.8, 14.0, 1.3, rgba(0xC7DCE4, 0.6));
            // Фонарный блик.
            p.circle(lx + 11.0, py - 52.0, 2.2, 2.2, rgba(0x041014, 0.0), 6);
        }

        // Табличка с названием (текст рисуется в UI-слое, здесь — каркас).
        let sign_x = world_x(st - 82.0, pos);
        if sign_x > -10.0 && sign_x < 560.0 {
            let sy = rail_y(track, st - 82.0, pos) - 4.0;
            p.rect(sign_x - 1.5, sy - 38.0, 3.0, 38.0, rgb(0x0C1217));
            p.rect(sign_x - 28.0, sy - 56.0, 56.0, 20.0, rgb(0x0B1217));
            p.rect(sign_x - 28.0, sy - 56.0, 56.0, 1.4, C_FROST);
            p.rect(sign_x - 28.0, sy - 37.4, 56.0, 1.4, rgba(0xE29A3B, 0.7));
            for k in 0..7 {
                p.rect(sign_x - 22.0 + k as f32 * 6.6, sy - 49.0, if k % 3 == 2 { 2.2 } else { 4.4 }, 5.2, rgba(0xDCEBF1, 0.78));
            }
        }
    }

    // Дым из труб станционных домов (поверх домов, но позади поезда).
    for (sx, sy, sr) in smoke_puffs {
        p.circle_grad(sx, sy, sr, sr * 0.85, rgba(0xA9C2CE, 0.16), rgba(0xA9C2CE, 0.0), 10);
    }
}

// ---------------------------------------------------------------------------
// Ветхие мосты
// ---------------------------------------------------------------------------

fn track_y_at(track: &Track, s: f32, pos: f32) -> f32 {
    rail_y(track, s, pos)
}

fn draw_truss_range(
    p: &mut Painter,
    xa: f32,
    xb: f32,
    ya: f32,
    yb: f32,
    depth: f32,
    tint: Color,
    gfx: GfxMode,
) {
    if xb <= xa + 0.5 {
        return;
    }
    let slope = (yb - ya) / (xb - xa);
    let y_at = |x: f32| -> f32 { ya + (x - xa) * slope };
    // Верхний и нижний пояса.
    p.quad(
        vec2(xa, ya + depth - 2.0),
        vec2(xb, yb + depth - 2.0),
        vec2(xb, yb + depth + 2.0),
        vec2(xa, ya + depth + 2.0),
        tint,
    );
    p.quad(
        vec2(xa, ya + 7.0),
        vec2(xb, yb + 7.0),
        vec2(xb, yb + 11.0),
        vec2(xa, ya + 11.0),
        mixc(tint, rgb(0x52A5B8), 0.18),
    );
    // Панели с раскосами.
    let step = 16.0;
    let n = ((xb - xa) / step).ceil() as i32;
    for i in 0..=n {
        let x = (xa + i as f32 * step).min(xb);
        let y = y_at(x);
        p.line(x, y + 8.0, x, y + depth, 1.8, tint);
    }
    for i in 0..n {
        let x1 = (xa + i as f32 * step).min(xb);
        let x2 = (xa + (i + 1) as f32 * step).min(xb);
        let y1 = y_at(x1);
        let y2 = y_at(x2);
        let col = if (i % 3) == 0 {
            mixc(tint, C_ALARM, 0.22)
        } else {
            mixc(tint, rgb(0x5C7382), 0.18)
        };
        p.line(x1, y1 + 9.0, x2, y2 + depth, 1.7, col);
        p.line(x1, y1 + depth, x2, y2 + 9.0, 1.5, with_a(col, 0.85));
        if gfx != GfxMode::Eco && i % 2 == 0 {
            p.circle(x1, y1 + 9.0, 1.4, 1.4, rgba(0x9DB6C3, 0.6), 6);
            p.circle(x2, y2 + depth - 1.0, 1.4, 1.4, rgba(0x9DB6C3, 0.45), 6);
        }
    }
    // Снег на верхнем поясе.
    p.line(xa, ya - 1.5, xb, yb - 1.5, 2.2, rgba(0xBFD8E2, 0.7));
}

fn draw_bridges(
    p: &mut Painter,
    track: &Track,
    pos: f32,
    game: &Game,
    gfx: GfxMode,
    t: f32,
) {
    for h in &game.run.hazards {
        if h.kind != HazardKind::Bridge {
            continue;
        }
        let x0 = world_x(h.pos, pos);
        let x1 = world_x(h.pos + h.len, pos);
        if x1 < -80.0 || x0 > 620.0 {
            continue;
        }
        let y0 = track_y_at(track, h.pos, pos);
        let y1 = track_y_at(track, h.pos + h.len, pos);
        let depth = 56.0;
        let crashed = h.state == HazardState::Crashed;

        // Тёмное ущелье под мостом.
        let top_y = y0.min(y1) + 30.0;
        p.rect_grad_v(x0, top_y, x1 - x0, PANEL_Y + 30.0 - top_y, rgba(0x050B10, 0.96), rgb(0x070D12));
        // Дальние откосы ущелья.
        p.poly(
            &[
                vec2(x0 - 26.0, top_y - 4.0),
                vec2(x0 + 28.0, top_y + 94.0),
                vec2(x0 + 82.0, PANEL_Y + 34.0),
                vec2(x0 - 40.0, PANEL_Y + 34.0),
            ],
            rgba(0x0A1319, 0.9),
        );
        p.poly(
            &[
                vec2(x1 + 26.0, top_y - 4.0),
                vec2(x1 - 28.0, top_y + 94.0),
                vec2(x1 - 82.0, PANEL_Y + 34.0),
                vec2(x1 + 40.0, PANEL_Y + 34.0),
            ],
            rgba(0x0B151B, 0.9),
        );
        // Ледяные потёки на стенках ущелья.
        p.poly(
            &[
                vec2(x0 - 4.0, top_y),
                vec2(x0 + 12.0, top_y + 3.0),
                vec2(x0 + 30.0, PANEL_Y + 30.0),
                vec2(x0 + 16.0, PANEL_Y + 30.0),
            ],
            rgba(0x3B6D7B, 0.25),
        );
        p.poly(
            &[
                vec2(x1 + 4.0, top_y),
                vec2(x1 - 12.0, top_y + 3.0),
                vec2(x1 - 30.0, PANEL_Y + 30.0),
                vec2(x1 - 16.0, PANEL_Y + 30.0),
            ],
            rgba(0x3B6D7B, 0.20),
        );

        // Опоры моста.
        for (pi, frac) in [0.22f32, 0.5, 0.78].iter().enumerate() {
            let px = x0 + (x1 - x0) * frac;
            if px < -30.0 || px > 570.0 {
                continue;
            }
            let py = y0 + (y1 - y0) * frac;
            let lean = if crashed && pi == 1 { 14.0 } else { 0.0 };
            let top = py + 10.0 + depth;
            // Тело опоры.
            p.poly(
                &[
                    vec2(px - 14.0, PANEL_Y + 30.0),
                    vec2(px - 9.0 + lean, top),
                    vec2(px + 9.0 + lean, top),
                    vec2(px + 14.0, PANEL_Y + 30.0),
                ],
                if pi == 1 { rgb(0x19242C) } else { rgb(0x151F26) },
            );
            p.poly(
                &[
                    vec2(px - 14.0, PANEL_Y + 30.0),
                    vec2(px - 9.0 + lean, top),
                    vec2(px - 2.0 + lean, top),
                    vec2(px - 3.0, PANEL_Y + 30.0),
                ],
                rgba(0x334956, 0.55),
            );
            // Ригель и снег.
            p.rect(px - 15.0 + lean, top - 3.0, 30.0, 5.0, rgb(0x263640));
            p.rect(px - 13.0 + lean, top - 5.5, 26.0, 2.6, rgba(0xC2DAE3, 0.7));
            // Поперечные схватки.
            for k in 0..4 {
                let yy = top + 20.0 + k as f32 * 36.0;
                if yy < PANEL_Y + 20.0 {
                    p.line(px - 11.0, yy, px + 11.0, yy + 22.0, 1.4, rgba(0x060B0F, 0.7));
                    p.line(px + 11.0, yy, px - 11.0, yy + 22.0, 1.4, rgba(0x060B0F, 0.55));
                }
            }
            if crashed && pi == 1 {
                p.poly(
                    &[
                        vec2(px - 20.0, top - 2.0),
                        vec2(px + 18.0 + lean, top - 14.0),
                        vec2(px + 26.0 + lean, top - 3.0),
                        vec2(px + 4.0, top + 24.0),
                    ],
                    rgb(0x10181E),
                );
            }
        }

        // Фермы и настил.
        let truss_col = if crashed { rgb(0x2B2A2D) } else { rgb(0x22303A) };
        if crashed {
            let mid = (x0 + x1) * 0.5;
            let ym = (y0 + y1) * 0.5;
            draw_truss_range(p, x0, mid - 20.0, y0, ym - 2.0, depth, truss_col, gfx);
            draw_truss_range(p, mid + 16.0, x1, ym + 2.0, y1, depth, truss_col, gfx);
            // Обломки на краях разлома.
            p.line(mid - 20.0, ym + 4.0, mid - 6.0, ym + 18.0, 2.4, truss_col);
            p.line(mid - 13.0, ym + 20.0, mid - 2.0, ym + 46.0, 1.8, truss_col);
            p.line(mid + 16.0, ym + 6.0, mid + 4.0, ym + 24.0, 2.4, truss_col);
            // Красная подсветка аварии.
            let pulse = 0.55 + 0.45 * (t * 4.0).sin();
            p.circle_grad(mid, ym + 10.0, 70.0, 46.0, rgba(0xC93B38, 0.20 * pulse), rgba(0xC93B38, 0.0), 14);
        } else {
            draw_truss_range(p, x0, x1, y0, y1, depth, truss_col, gfx);
        }

        // Предупреждающий знак перед въездом на мост.
        let sx = x0 - 18.0;
        if sx > -30.0 && sx < 590.0 {
            let sy = track_y_at(track, h.pos, pos) - 4.0;
            let over = h.over > 0.0;
            p.rect(sx - 1.4, sy - 46.0, 2.8, 46.0, rgb(0x0C1216));
            p.rect(sx - 15.0, sy - 64.0, 30.0, 22.0, rgb(0x0B1014));
            p.rect(sx - 15.0, sy - 64.0, 30.0, 2.0, if over { C_ALARM } else { C_BRASS });
            p.rect(sx - 15.0, sy - 44.0, 30.0, 2.0, if over { C_ALARM } else { C_BRASS });
            // Полосатый указатель.
            for k in 0..4 {
                p.rect(sx - 11.0 + k as f32 * 6.0, sy - 59.0, 3.2, 12.0, if k % 2 == 0 { C_BRASS } else { rgb(0x141A1F) });
            }
            // Мигающий маячок.
            let blink = 0.45 + 0.55 * (t * 5.0).sin().abs();
            let lamp_col = if over || h.over > 0.0 { C_ALARM } else { C_BRASS };
            p.circle_grad(sx, sy - 70.0, 16.0, 16.0, with_a(lamp_col, 0.35 * blink), with_a(lamp_col, 0.0), 10);
            p.circle(sx, sy - 70.0, 2.8, 2.8, mixc(lamp_col, WHITE, 0.25), 10);
        }
    }
}

// ---------------------------------------------------------------------------
// Насыпь, шпалы, рельсы
// ---------------------------------------------------------------------------

fn rail_points(track: &Track, pos: f32) -> Vec<Vec2> {
    let mut pts = Vec::new();
    let mut s = pos - 215.0;
    while s <= pos + 98.0 + 0.01 {
        pts.push(vec2(world_x(s, pos), track_y_at(track, s, pos)));
        s += 5.0;
    }
    pts
}

fn draw_track(p: &mut Painter, track: &Track, pos: f32, sv: &SceneVals, gfx: GfxMode, t: f32) {
    let pts = rail_points(track, pos);
    // 1. Щебёночная подушка (градиентные полосы между сэмплами).
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        p.quad4(
            vec2(a.x, a.y + 9.0),
            vec2(b.x, b.y + 9.0),
            vec2(b.x, b.y + 31.0),
            vec2(a.x, a.y + 31.0),
            [rgb(0x1A232A), rgb(0x1A232A), rgb(0x0A1015), rgb(0x0A1015)],
        );
        // Снежный бруствер по задней кромке насыпи.
        p.line(a.x, a.y + 8.2, b.x, b.y + 8.2, 2.6, rgba(0x9FBDCA, 0.34));
        // Тёмная тень под нижней кромкой.
        p.line(a.x, a.y + 32.0, b.x, b.y + 32.0, 3.0, rgba(0x020508, 0.55));
    }

    // 2. Шпалы.
    let s_start = ((pos - 212.0) / 4.6).ceil() * 4.6;
    let mut s = s_start;
    while s <= pos + 96.0 {
        let x = world_x(s, pos);
        let y = track_y_at(track, s, pos);
        let sl = rail_slope(track, s);
        let inv = 1.0 / (1.0 + sl * sl).sqrt();
        let nx = -sl * inv;
        let ny = inv;
        let cx = x;
        let cy = y + 5.2;
        let hl = 7.2;
        let ht = 2.0;
        let a = vec2(cx - nx * hl - ht, cy - ny * hl);
        let b = vec2(cx + nx * hl - ht, cy + ny * hl);
        let c = vec2(cx + nx * hl + ht, cy + ny * hl + 1.2);
        let d = vec2(cx - nx * hl + ht, cy - ny * hl + 1.2);
        p.quad(a, b, c, d, rgb(0x16191C));
        p.line(a.x, a.y, b.x, b.y, 0.7, rgba(0x3C4B55, 0.6));
        if gfx != GfxMode::Eco && ((s * 10.0) as i32 % 3 == 0) {
            p.line(cx - nx * hl, cy - ny * hl + 0.5, cx - nx * hl * 0.2, cy - ny * hl * 0.2 + 0.5, 1.4, rgba(0xBBD5DE, 0.35));
        }
        s += 4.6;
    }

    // 3. Рельсы (тень, тело, световая кромка).
    let is_gap = |x: f32| -> bool {
        for h in &track_hazards_ref() {
            let _ = h;
        }
        let _ = x;
        false
    };
    let _ = is_gap;
    // Разрыв рельсов на обрушенном мосту.
    let mut gaps: Vec<(f32, f32)> = Vec::new();
    let _ = &mut gaps;

    // 3a. Тень под рельсом.
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        if gfx != GfxMode::Eco {
            p.line(a.x, a.y + 2.4, b.x, b.y + 2.4, 5.0, rgba(0x030608, 0.55));
        }
        // Тело рельса.
        p.line(a.x, a.y + 0.2, b.x, b.y + 0.2, 3.2, rgb(0x2C3B46));
    }
    // 3b. Верхняя грань рельса.
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        p.line(a.x, a.y - 1.4, b.x, b.y - 1.4, 1.5, rgba(0xB7CDD9, 0.72));
    }
    // 3c. Тёплый блик от прожектора на рельсе впереди состава.
    let glow_amt = (0.35 + 0.65 * sv.throttle).clamp(0.0, 1.0);
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        let mid_s = pos + ((a.x + b.x) * 0.5 - TRAIN_X) / PX_PER_M;
        if mid_s > pos - 4.0 && mid_s < pos + 58.0 {
            let fade = 1.0 - (((mid_s - pos - 20.0) / 40.0).abs()).clamp(0.0, 1.0);
            p.line(a.x, a.y - 2.3, b.x, b.y - 2.3, 1.5, rgba(0xFFE0A8, 0.45 * fade * glow_amt));
        }
    }

    // 4. Снежные сугробы вдоль путей.
    let d0 = ((pos - 210.0) / 13.0).floor() as i32;
    let d1 = ((pos + 95.0) / 13.0).ceil() as i32;
    for i in d0..=d1 {
        let s = i as f32 * 13.0 + hash2(i as u32, 141) * 10.0;
        if station_near(s, 90.0) {
            continue;
        }
        let x = world_x(s, pos);
        let y = track_y_at(track, s, pos) + 28.0 + hash2(i as u32, 142) * 9.0;
        let rx = 12.0 + hash2(i as u32, 143) * 18.0;
        let ry = 2.4 + hash2(i as u32, 144) * 2.6;
        p.circle(x, y, rx, ry, rgba(0xB6D0DB, 0.12 + 0.10 * hash2(i as u32, 145)), 10);
    }
    let _ = t;
}

// Заглушка-хелпер, чтобы не тащить ссылку на опасности в сигнатуру draw_track.
fn track_hazards_ref() -> Vec<()> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// Ледяные завалы
// ---------------------------------------------------------------------------

fn draw_ice_drifts(
    p: &mut Painter,
    track: &Track,
    pos: f32,
    game: &Game,
    gfx: GfxMode,
    t: f32,
) {
    for (hi, h) in game.run.hazards.iter().enumerate() {
        if h.kind != HazardKind::IceDrift {
            continue;
        }
        let x0 = world_x(h.pos, pos);
        let x1 = world_x(h.pos + h.len, pos);
        if x1 < -70.0 || x0 > 610.0 {
            continue;
        }
        let mid_s = h.pos + h.len * 0.5;
        let bx = (x0 + x1) * 0.5;
        let by = track_y_at(track, mid_s, pos) + 5.0;
        let w = x1 - x0;
        let u = hi as u32;

        if h.state == HazardState::Active {
            // Холодное свечение вокруг завала.
            p.circle_grad(bx, by - 22.0, w * 0.95, 46.0, rgba(0x52A5B8, 0.11), rgba(0x52A5B8, 0.0), 16);
            // Тень.
            p.circle(bx - 4.0, by + 10.0, w * 0.62, 9.0, rgba(0x020507, 0.55), 14);
            // Задние глыбы.
            let shards = if gfx == GfxMode::Eco { 5 } else { 7 };
            for k in 0..shards {
                let hk = hash2(u * 17 + k, 201);
                let hk2 = hash2(u * 17 + k, 202);
                let hk3 = hash2(u * 17 + k, 203);
                let cx = bx + (k as f32 / (shards - 1) as f32 - 0.5) * w * 0.86 + (hk - 0.5) * 8.0;
                let peak_h = 26.0 + hk2 * 34.0 + (1.0 - ((k as f32 / (shards - 1) as f32) - 0.5).abs() * 2.0) * 10.0;
                let half = 10.0 + hk3 * 9.0;
                let base = by + 7.0;
                // Тёмная грань.
                p.poly(
                    &[
                        vec2(cx - half, base),
                        vec2(cx - half * 0.3, base - peak_h * 0.72),
                        vec2(cx + hk * 8.0 - 2.0, base - peak_h),
                        vec2(cx + half, base + 1.0),
                    ],
                    mixc(rgb(0x1E3E50), rgb(0x2B5468), hk),
                );
                // Светлая грань (слева).
                p.poly(
                    &[
                        vec2(cx - half, base),
                        vec2(cx - half * 0.3, base - peak_h * 0.72),
                        vec2(cx + hk * 8.0 - 2.0, base - peak_h),
                        vec2(cx - half * 0.12, base - peak_h * 0.38),
                        vec2(cx - half * 0.1, base),
                    ],
                    rgba(0x5B95AC, 0.62),
                );
                // Яркий скол.
                p.poly(
                    &[
                        vec2(cx - half * 0.3, base - peak_h * 0.72),
                        vec2(cx + hk * 8.0 - 2.0, base - peak_h),
                        vec2(cx - half * 0.05, base - peak_h * 0.55),
                    ],
                    rgba(0xC2E5EF, 0.55),
                );
                // Снежная шапка.
                p.poly(
                    &[
                        vec2(cx - half * 0.32, base - peak_h * 0.75),
                        vec2(cx + hk * 8.0 - 2.0, base - peak_h),
                        vec2(cx + 5.0, base - peak_h * 0.82),
                        vec2(cx - 2.0, base - peak_h * 0.68),
                    ],
                    rgba(0xD3E8EF, 0.8),
                );
            }
            // Торчащая изо льда балка.
            p.line(bx - w * 0.28, by - 14.0, bx - w * 0.42, by - 46.0, 3.4, rgb(0x2C2622));
            p.line(bx - w * 0.28, by - 14.0, bx - w * 0.42, by - 46.0, 1.0, rgba(0xE29A3B, 0.45));
            // Передние мелкие льдины.
            for k in 0..4 {
                let hk = hash2(u * 23 + k, 211);
                let fx = bx - w * 0.46 + k as f32 * w * 0.3 + (hk - 0.5) * 8.0;
                let fh = 9.0 + hk * 11.0;
                p.poly(
                    &[
                        vec2(fx - 7.0, by + 8.0),
                        vec2(fx - 1.0, by + 8.0 - fh),
                        vec2(fx + 7.0, by + 8.0),
                    ],
                    rgba(0x4F8AA2, 0.78),
                );
                p.line(fx - 1.0, by + 8.0 - fh, fx + 6.0, by + 7.0, 1.0, rgba(0xD3E8EF, 0.55));
            }
        } else {
            // Протараненный/расчищенный завал: низкие обломки и снежная пыль.
            p.circle(bx, by + 8.0, w * 0.52, 6.0, rgba(0x9FBDCA, 0.22), 12);
            for k in 0..6 {
                let hk = hash2(u * 31 + k, 221);
                let hk2 = hash2(u * 31 + k, 222);
                let fx = bx - w * 0.42 + k as f32 * w * 0.17 + (hk - 0.5) * 5.0;
                let fh = 4.0 + hk2 * 9.0;
                let fw = 5.0 + hk * 7.0;
                p.poly(
                    &[
                        vec2(fx - fw, by + 9.0),
                        vec2(fx + (hk - 0.5) * 4.0, by + 9.0 - fh),
                        vec2(fx + fw, by + 9.0),
                    ],
                    rgba(0x3C6C82, 0.72),
                );
                p.line(fx + (hk - 0.5) * 4.0, by + 9.0 - fh, fx + fw * 0.7, by + 8.0, 1.0, rgba(0xBFE1EB, 0.5));
            }
        }
        let _ = t;
    }
}
