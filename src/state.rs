//! FROSTLINE 09: LAST EXPRESS — игровое состояние, физика состава, экономика, сохранения.
//!
//! Модуль не зависит от рендера и UI: здесь только данные, правила и таймеры.
//! Координатная сетка логического экрана: 540 x 960 (9:16).

use macroquad::prelude::*;
use nanorand::{Rng, WyRand};
use quad_storage::STORAGE;

use crate::events;
use crate::voyage::{Book, Page};
use crate::consist::Fault;
use crate::i18n::{distance, tr};
use serde::{Serialize, Deserialize};

// ---------------------------------------------------------------------------
// Логическая сетка экрана
// ---------------------------------------------------------------------------

/// Логическая ширина кадра (9:16).
pub const LOGICAL_W: f32 = 540.0;
/// Логическая высота кадра (9:16).
pub const LOGICAL_H: f32 = 960.0;
/// Высота верхней панели HUD.
pub const HUD_H: f32 = 220.0;
/// Начало основного слоя снега.
pub const SCENE_Y: f32 = 166.0;
/// Верх нижней панели на базовом экране.
pub const PANEL_Y: f32 = 710.0;

// ---------------------------------------------------------------------------
// Маршрут и поезд
// ---------------------------------------------------------------------------

/// Дистанция до Последнего Купола, м.
pub const TRACK_END: f32 = 20000.0;
/// Шаг дискретизации профиля пути, м.
pub const TRACK_STEP: f32 = 5.0;
/// Максимальная длина профиля пути, м.
pub const TRACK_MAX: f32 = 20500.0;

/// Пикселей на метр при прокрутке сцены.
pub const PX_PER_M: f32 = 3.25;
/// Экранная X-координата носа локомотива.
pub const TRAIN_X: f32 = 404.0;
/// Длина вагона в пикселях.
pub const CAR_W: f32 = 74.0;
/// Зазор между вагонами в пикселях.
pub const CAR_GAP: f32 = 5.0;
/// Количество вагонов (Локомотив, Реактор, Жилой, Грузовой).
pub const CAR_COUNT: usize = 4;
/// Полная длина состава в пикселях.
#[allow(dead_code)]
pub const TRAIN_PX: f32 = CAR_COUNT as f32 * CAR_W + (CAR_COUNT as f32 - 1.0) * CAR_GAP;

/// Позиции станций по маршруту (последняя — Последний Купол).
pub const STATION_POS: [f32; 5] = [4000.0, 8000.0, 12000.0, 16000.0, TRACK_END];
/// Названия станций.
pub const STATION_NAMES: [&str; 5] = [
    "УГОЛЬНАЯ ЗАСТАВА",
    "МОСТОВАЯ",
    "БЕЛЫЙ ЛЕС",
    "КУПОЛЬНЫЙ ТРАКТ",
    "ПОСЛЕДНИЙ КУПОЛ",
];
/// Названия пяти секторов.
pub const SECTOR_NAMES: [&str; 5] = [
    "ПРОМЗОНА",
    "СУХОЕ РУСЛО",
    "ПЕРЕВАЛ",
    "БЕЛЫЙ ЛЕС",
    "ПОСЛЕДНИЙ КУПОЛ",
];
/// Множитель потерь тепла по секторам.
pub const SECTOR_WEATHER: [f32; 5] = [1.0, 1.08, 1.16, 1.27, 1.4];

/// Начало зоны перрона относительно станции (метр до).
pub const ZONE_BEFORE: f32 = 90.0;
/// Конец зоны перрона относительно станции (метр после).
pub const ZONE_AFTER: f32 = 55.0;
/// Максимальная скорость докировки на перроне, км/ч.
pub const DOCK_SPEED: f32 = 1.2;

/// Минимальная скорость тарана ледяного завала, км/ч.
pub const ICE_SMASH_SPEED: f32 = 40.0;
/// Время расчистки завала вручную, с.
pub const CLEAR_TIME: f32 = 3.0;
/// Допустимое превышение лимита на мосту, с.
pub const BRIDGE_GRACE: f32 = 2.0;
/// Безопасная скорость входа на финальный перрон, км/ч.
pub const FINAL_SAFE_SPEED: f32 = 40.0;

// ---------------------------------------------------------------------------
// Экономика
// ---------------------------------------------------------------------------

pub const COAL_START: f32 = 62.0;
pub const PARTS_START: f32 = 5.0;
pub const HEAT_START: f32 = 78.0;
pub const PRESSURE_START: f32 = 52.0;
pub const MORALE_START: f32 = 70.0;
pub const HULL_START: f32 = 100.0;

pub const COAL_MAX: f32 = 100.0;
pub const PARTS_MAX: f32 = 12.0;
pub const HEAT_MAX: f32 = 100.0;
pub const PRESSURE_MAX: f32 = 100.0;
pub const MORALE_MAX: f32 = 100.0;

pub const STATION_SUPPLY_COAL: f32 = 28.0;
pub const STATION_SUPPLY_PARTS: f32 = 2.0;
pub const STATION_SUPPLY_MORALE: f32 = 6.0;

pub const REPAIR_COST: f32 = 1.0;
pub const REPAIR_AMOUNT: f32 = 30.0;
pub const WARM_COST: f32 = 10.0;
pub const WARM_AMOUNT: f32 = 26.0;

// ---------------------------------------------------------------------------
// Временные эффекты путевых событий
// ---------------------------------------------------------------------------

/// Крио-шторм (-65°C): множитель и плоская добавка к потерям тепла, ед/с.
pub const CRYO_DRAIN_MULT: f32 = 2.1;
pub const CRYO_DRAIN_FLAT: f32 = 0.38;
/// Северное сияние: прирост давления реактора, ед/с.
pub const AURORA_PRESSURE_RATE: f32 = 4.5;
/// «Праздничный пунш»: потери тепла умножаются, мораль медленно растёт.
pub const PUNCH_DRAIN_MULT: f32 = 0.70;
pub const PUNCH_MORALE_RATE: f32 = 0.10;
/// Спасённые инженеры: штраф к тяге за голову и ремонт корпуса на станции.
pub const ENGINEER_POWER_PENALTY: f32 = 0.04;
pub const ENGINEER_REPAIR: f32 = 6.0;
/// Максимум инженеров на борту (больше в вагон не влезает).
pub const ENGINEERS_MAX: u8 = 4;

// ---------------------------------------------------------------------------
// Сохранения (quad-storage)
// ---------------------------------------------------------------------------

const KEY_GFX: &str = "frostline.gfx";
const KEY_BEST: &str = "frostline.best";
const KEY_WINS: &str = "frostline.wins";
const KEY_SOUND: &str = "frostline.sound";

pub(crate) fn storage_get(key: &str) -> Option<String> {
    if cfg!(test) { return None; }
    let guard = STORAGE.lock().ok()?;
    guard.get(key)
}

pub(crate) fn storage_set(key: &str, value: &str) {
    // Тестовые рейсы не должны попадать в статистику игрока.
    if cfg!(test) {
        return;
    }
    if let Ok(mut guard) = STORAGE.lock() {
        guard.set(key, value);
    }
}

// ---------------------------------------------------------------------------
// Настройки графики
// ---------------------------------------------------------------------------

/// Пресеты качества из ТЗ: `[GFX: ECO / MED / ULTRA]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GfxMode {
    Eco,
    Med,
    Ultra,
}

impl GfxMode {
    #[allow(dead_code)]
    pub const ALL: [GfxMode; 3] = [GfxMode::Eco, GfxMode::Med, GfxMode::Ultra];

    /// Пресет по умолчанию: ECO на мобильных и в вебе, MED на ПК.
    pub fn platform_default() -> GfxMode {
        #[cfg(any(target_os = "android", target_os = "ios", target_arch = "wasm32"))]
        {
            GfxMode::Eco
        }
        #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
        {
            GfxMode::Med
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GfxMode::Eco => "ECO",
            GfxMode::Med => "MED",
            GfxMode::Ultra => "ULTRA",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            GfxMode::Eco => "eco",
            GfxMode::Med => "med",
            GfxMode::Ultra => "ultra",
        }
    }

    pub fn from_key(s: &str) -> Option<GfxMode> {
        match s.trim() {
            "eco" => Some(GfxMode::Eco),
            "med" => Some(GfxMode::Med),
            "ultra" => Some(GfxMode::Ultra),
            _ => None,
        }
    }

    pub fn next(self) -> GfxMode {
        match self {
            GfxMode::Eco => GfxMode::Med,
            GfxMode::Med => GfxMode::Ultra,
            GfxMode::Ultra => GfxMode::Eco,
        }
    }

    /// Краткое описание пресета для меню и HUD.
    pub fn desc(self) -> &'static str {
        match self {
            GfxMode::Eco => "Экономия энергии, меньше снежинок и эффектов",
            GfxMode::Med => "Свет прожектора и мягкое свечение окон",
            GfxMode::Ultra => "Метель, искры и отражения света на снегу",
        }
    }

    /// Множитель плотности частиц для рендера.
    #[allow(dead_code)]
    pub fn fx_density(self) -> f32 {
        match self {
            GfxMode::Eco => 0.25,
            GfxMode::Med => 0.6,
            GfxMode::Ultra => 1.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Вспомогательные функции
// ---------------------------------------------------------------------------

/// Классический smoothstep для f32.
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < f32::EPSILON {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Индекс сектора (0..=4) по позиции носа локомотива.
pub fn sector_index(pos: f32) -> usize {
    ((pos / 4000.0).floor() as i32).clamp(0, 4) as usize
}

// ---------------------------------------------------------------------------
// Профиль пути: 5 секторов по 4000 м, детерминированные сэмплы каждые 5 м
// ---------------------------------------------------------------------------

/// Профиль железнодорожного полотна.
#[derive(Clone)]
pub struct Track {
    heights: Vec<f32>,
}

impl Track {
    /// Генерация детерминированного профиля 0..TRACK_MAX.
    pub fn generate() -> Self {
        Self::from_seed(0)
    }

    pub fn from_seed(seed: u32) -> Self {
        let phase = (seed % 4096) as f32 / 4096.0 * std::f32::consts::TAU;
        let n = (TRACK_MAX / TRACK_STEP) as usize + 1;
        let mut heights = Vec::with_capacity(n);
        let mut h = 0.0f32;
        for i in 0..n {
            heights.push(h);
            let mid = i as f32 * TRACK_STEP + TRACK_STEP * 0.5;
            h += Self::grade_fn(mid, phase) * TRACK_STEP;
        }
        Track { heights }
    }

    /// Аналитический уклон (dh/ds) в точке s с учётом полок станций и старта.
    fn grade_fn(s: f32, phase: f32) -> f32 {
        let s = s.clamp(0.0, TRACK_MAX);
        // Плавные "американские горки" высотой до ~6% уклона.
        let rolling = 0.020 * (s / 252.0 + 0.45 + phase).sin()
            + 0.011 * (s / 124.0 + 1.35 - phase).sin()
            + 0.005 * (s / 64.0 + 2.4 + phase).sin();
        // Финальный подъём к Последнему Куполу.
        let climb =
            0.012 * smoothstep(16040.0, 16800.0, s) * (1.0 - smoothstep(19000.0, 19750.0, s));
        let mut g = rolling + climb;
        // Ровная стартовая площадка.
        g *= smoothstep(0.0, 70.0, s);
        // Полки станций (чтобы перрон всегда был горизонтальным).
        let mut flat: f32 = 0.0;
        for &st in STATION_POS.iter() {
            let d = s - st;
            let w = if d < 0.0 { 122.0 } else { 100.0 };
            let a = d.abs();
            let f = if a <= w {
                1.0
            } else if a < w + 70.0 {
                1.0 - smoothstep(w, w + 70.0, a)
            } else {
                0.0
            };
            flat = flat.max(f);
        }
        g * (1.0 - flat)
    }

    /// Уклон в точке s (dh/ds).
    pub fn grade(&self, s: f32) -> f32 {
        // Высоты уже получены интегрированием уклона при создании рейса.
        // Берём тот же уклон, по которому нарисовано полотно под колёсами.
        let i = ((s.max(0.0) / TRACK_STEP) as usize).min(self.heights.len()-2);
        (self.heights[i+1] - self.heights[i]) / TRACK_STEP
    }

    /// Высота полотна в метрах относительно старта.
    pub fn height(&self, s: f32) -> f32 {
        let s = s.clamp(0.0, TRACK_MAX);
        let f = s / TRACK_STEP;
        let i = (f.floor() as usize).min(self.heights.len().saturating_sub(2));
        let t = (f - i as f32).clamp(0.0, 1.0);
        let a = self.heights[i];
        let b = self.heights[i + 1];
        a + (b - a) * t
    }
}

// ---------------------------------------------------------------------------
// Опасности на пути: ледяные завалы и ветхие мосты
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[derive(Serialize, Deserialize)]
pub enum HazardKind {
    IceDrift,
    Bridge,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[derive(Serialize, Deserialize)]
pub enum HazardState {
    /// Опасность активна.
    Active,
    /// Завал протаранен или расчищен.
    Cleared,
    /// Авария на мосту уже произошла (повторно не срабатывает).
    Crashed,
    Collapsed,
}

#[derive(Clone, Debug)]
#[derive(Serialize, Deserialize)]
pub struct Hazard {
    pub kind: HazardKind,
    /// Начало опасности по маршруту (метр).
    pub pos: f32,
    /// Протяжённость (метр).
    pub len: f32,
    /// Лимит скорости для моста, км/ч (у завалов не используется).
    pub limit: f32,
    pub state: HazardState,
    /// Накопленное время превышения лимита на мосту, с.
    pub over: f32,
}

impl Hazard {
    #[allow(dead_code)]
    pub fn title(&self) -> &'static str {
        match self.kind {
            HazardKind::IceDrift => "ЛЕДЯНОЙ ЗАВАЛ",
            HazardKind::Bridge => "ВЕТХИЙ МОСТ",
        }
    }
}

/// Детерминированный список опасностей по пяти секторам.
pub fn build_hazards() -> Vec<Hazard> {
    let raw: [(HazardKind, f32, f32, f32); 10] = [
        (HazardKind::IceDrift, 1640.0, 26.0, 0.0),
        (HazardKind::Bridge, 2750.0, 230.0, 115.0),
        (HazardKind::IceDrift, 4970.0, 28.0, 0.0),
        (HazardKind::Bridge, 6210.0, 255.0, 100.0),
        (HazardKind::Bridge, 9160.0, 240.0, 75.0),
        (HazardKind::IceDrift, 10440.0, 30.0, 0.0),
        (HazardKind::IceDrift, 12840.0, 32.0, 0.0),
        (HazardKind::Bridge, 14130.0, 300.0, 110.0),
        (HazardKind::Bridge, 17150.0, 260.0, 55.0),
        (HazardKind::IceDrift, 18480.0, 34.0, 0.0),
    ];
    raw.iter()
        .map(|&(kind, pos, len, limit)| Hazard {
            kind,
            pos,
            len,
            limit,
            state: HazardState::Active,
            over: 0.0,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Улучшения
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpgradeId {
    Engine,
    Insulation,
    Hull,
    Reactor,
}

/// Порядок отображения улучшений в меню станции.
pub const UPGRADE_ORDER: [UpgradeId; 4] = [
    UpgradeId::Engine,
    UpgradeId::Insulation,
    UpgradeId::Hull,
    UpgradeId::Reactor,
];

/// Описание улучшения.
pub struct UpgradeDef {
    pub id: UpgradeId,
    pub name: &'static str,
    pub effect: &'static str,
    pub parts: f32,
    pub coal: f32,
    pub max_level: u8,
}

pub const UPGRADE_DEFS: [UpgradeDef; 4] = [
    UpgradeDef {
        id: UpgradeId::Engine,
        name: "ДВИГАТЕЛЬ",
        effect: "За уровень +12% тяги, +2 км/ч к пределу",
        parts: 2.0,
        coal: 12.0,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::Insulation,
        name: "ИЗОЛЯЦИЯ",
        effect: "Потери тепла -14% за уровень",
        parts: 2.0,
        coal: 8.0,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::Hull,
        name: "КОРПУС",
        effect: "Запас прочности +20 за уровень",
        parts: 2.0,
        coal: 9.0,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::Reactor,
        name: "РЕАКТОР",
        effect: "Рост давления +18%, расход угля -9% за уровень",
        parts: 3.0,
        coal: 14.0,
        max_level: 3,
    },
];

/// Описание улучшения по идентификатору.
pub fn upgrade_def(id: UpgradeId) -> &'static UpgradeDef {
    UPGRADE_DEFS
        .iter()
        .find(|d| d.id == id)
        .expect("upgrade def")
}

/// Название улучшения по идентификатору.
pub fn upgrade_name(id: UpgradeId) -> &'static str {
    upgrade_def(id).name
}

#[derive(Clone, Copy, Default, Debug)]
#[derive(Serialize, Deserialize)]
pub struct Upgrades {
    pub engine: u8,
    pub insulation: u8,
    pub hull: u8,
    pub reactor: u8,
}

impl Upgrades {
    pub fn get(&self, id: UpgradeId) -> u8 {
        match id {
            UpgradeId::Engine => self.engine,
            UpgradeId::Insulation => self.insulation,
            UpgradeId::Hull => self.hull,
            UpgradeId::Reactor => self.reactor,
        }
    }

    pub fn get_mut(&mut self, id: UpgradeId) -> &mut u8 {
        match id {
            UpgradeId::Engine => &mut self.engine,
            UpgradeId::Insulation => &mut self.insulation,
            UpgradeId::Hull => &mut self.hull,
            UpgradeId::Reactor => &mut self.reactor,
        }
    }
}

// ---------------------------------------------------------------------------
// Исходы рейса
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefeatReason {
    /// Мораль упала до нуля — бунт или гибель экипажа.
    Mutiny,
    /// Корпус разрушен завалом или аварией.
    Hull,
    /// Мост не выдержал скорости.
    Bridge,
    Fuel,
    /// Состав не успел затормозить у Последнего Купола.
    FinalOverrun,
}

impl DefeatReason {
    pub fn title(self) -> &'static str {
        match self {
            DefeatReason::Mutiny => "БУНТ НА БОРТУ",
            DefeatReason::Hull => "КОРПУС РАЗРУШЕН",
            DefeatReason::Bridge => "МОСТ ОБРУШИЛСЯ",
            DefeatReason::Fuel => "ТОПЛИВО КОНЧИЛОСЬ",
            DefeatReason::FinalOverrun => "КУПОЛ НЕ ПРИНЯЛ",
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            DefeatReason::Mutiny => {
                "Холод и отчаяние сделали своё дело: экипаж заглушил котёл и заперся в жилом вагоне. Состав остался стоять в белой пустоте."
            }
            DefeatReason::Hull => {
                "Корпус не выдержал удара: обшивка лопнула, магистрали разорвало. Ремонтировать уже нечего — только хоронить."
            }
            DefeatReason::Fuel => "В топке осталась зола. Давление упало до нуля, поезд встал вдали от станции. Береги уголь для перегонов.",
            DefeatReason::Bridge => {
                "Ветхие фермы не выдержали скорости. Мост сложился, и хвост состава ушёл в замёрзшее русло."
            }
            DefeatReason::FinalOverrun => {
                "Тормоза не успели погасить ход. Состав врезался в буферы последнего перрона — Купол так и не открыл шлюзы."
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Victory,
    Defeat(DefeatReason),
}

impl Outcome {
    pub fn is_victory(self) -> bool {
        matches!(self, Outcome::Victory)
    }

    pub fn title(self) -> &'static str {
        match self {
            Outcome::Victory => "КУПОЛ ВЗЯТ",
            Outcome::Defeat(r) => r.title(),
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            Outcome::Victory => {
                "Шлюзы Последнего Купола открылись, и тёплый свет лёг на заиндевелую обшивку. Двадцать километров льда позади. Экипаж дошёл."
            }
            Outcome::Defeat(r) => r.body(),
        }
    }
}

// ---------------------------------------------------------------------------
// Тон уведомлений / тревог
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Neutral,
    Frost,
    Brass,
    Alarm,
}

// ---------------------------------------------------------------------------
// Состояние одного рейса
// ---------------------------------------------------------------------------

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Run {
    #[serde(default)]
    pub route_version: u8,
    #[serde(default)]
    pub cruise: Option<f32>,
    #[serde(default)]
    pub emergency: bool,
    #[serde(skip)]
    elapsed_remainder: f32,
    #[serde(skip)]
    pub remainder: f32,
    #[serde(default)]
    pub faults: [bool; 5],
    #[serde(default)]
    pub paint: u8,
    pub plan: Vec<usize>,
    pub seed: u32,
    pub loco: u8,
    pub crew: u8,
    pub difficulty: u8,
    pub endless: bool,
    pub laps: u32,
    pub branches: [u8; 2],
    pub lesson: u8,
    pub crashes: u32,
    /// Позиция носа локомотива, м.
    pub pos: f32,
    /// Скорость, км/ч.
    pub speed: f32,
    /// Тяга 0..1.
    pub throttle: f32,
    /// Тормоз 0..1.
    pub brake: f32,

    pub coal: f32,
    pub parts: f32,
    pub heat: f32,
    pub pressure: f32,
    pub morale: f32,
    pub hull: f32,

    pub upgrades: Upgrades,

    /// Клапан сбрасывает давление.
    pub valve_blow: bool,

    /// Индекс следующей цели (0..=4 — станции и финальный Купол).
    pub next_station: usize,
    pub missed_stations: u32,
    pub stations_docked: u32,
    #[serde(default)]
    pub leg_stations: u8,

    /// id уже сработавших ивентов.
    #[serde(deserialize_with = "crate::voyage::read_fired")]
    pub fired_events: Vec<&'static str>,
    /// Индекс ивента, чья модалка открыта.
    pub active_event: Option<usize>,
    /// Индекс станции, где состав пристыкован.
    pub docked_at: Option<usize>,

    #[serde(skip)]
    pub outcome: Option<Outcome>,

    /// Оставшееся время ручной расчистки завала, с.
    pub clearing: Option<f32>,
    pub clearing_total: f32,

    /// Время в пути, с.
    pub time: f32,

    pub hazards: Vec<Hazard>,

    /// Таймеры визуальных эффектов (время с момента события, затухают к нулю).
    pub fx_smash: f32,
    pub fx_crash: f32,
    pub fx_vent: f32,

    /// Остаточные эффекты путевых событий, с (тикают только в движении).
    /// Крио-шторм: видимость вниз, расход тепла вверх.
    pub cryo_time: f32,
    /// Северное сияние: реактор сам набирает давление, небо переливается.
    pub aurora_time: f32,
    /// Попутный ветер: движение без расхода угля.
    pub tailwind_time: f32,
    /// «Праздничный пунш»: тепло бережётся, мораль подрастает.
    pub punch_time: f32,
    /// Спасённые инженеры: утяжеляют состав, но чинят корпус на станциях.
    pub engineers: u8,

    /// Установлен ли новый рекорд дальности в этом рейсе.
    pub new_record: bool,
}

impl Run {
    /// Новый рейс в начальном состоянии.
    pub fn new() -> Self {
        Run {
            plan: Vec::new(),
            route_version: 2,
            cruise: None,
            emergency: false,
            elapsed_remainder: 0.0,
            remainder: 0.0,
            faults: [false; 5],
            paint: 0,
            seed: 0,
            loco: 0,
            crew: 0,
            difficulty: 1,
            endless: false,
            laps: 0,
            branches: [0; 2],
            lesson: 0,
            crashes: 0,
            pos: 0.0,
            speed: 0.0,
            throttle: 0.0,
            brake: 0.0,
            coal: COAL_START,
            parts: PARTS_START,
            heat: HEAT_START,
            pressure: PRESSURE_START,
            morale: MORALE_START,
            hull: HULL_START,
            upgrades: Upgrades::default(),
            valve_blow: false,
            next_station: 0,
            missed_stations: 0,
            stations_docked: 0,
            leg_stations: 0,
            fired_events: Vec::new(),
            active_event: None,
            docked_at: None,
            outcome: None,
            clearing: None,
            clearing_total: CLEAR_TIME,
            time: 0.0,
            hazards: build_hazards(),
            fx_smash: 0.0,
            fx_crash: 0.0,
            fx_vent: 0.0,
            cryo_time: 0.0,
            aurora_time: 0.0,
            tailwind_time: 0.0,
            punch_time: 0.0,
            engineers: 0,
            new_record: false,
        }
    }

    // ---- Производные характеристики ----

    pub fn max_hull(&self) -> f32 {
        [100.0, 130.0, 100.0, 90.0, 115.0][self.loco as usize] + 20.0 * self.upgrades.hull as f32
    }

    /// Множитель тяги от улучшений двигателя (спасённые инженеры утяжеляют состав).
    pub fn engine_mult(&self) -> f32 {
        (1.0 + 0.12 * self.upgrades.engine as f32)
            * [1.0, 0.91, 1.18, 1.0, 1.0][self.loco as usize]
            * if self.broken(Fault::Engine) { 0.86 } else { 1.0 }
            * (1.0 - ENGINEER_POWER_PENALTY * self.engineers.min(ENGINEERS_MAX) as f32)
    }

    /// Множитель теплопотерь от изоляции.
    pub fn insulation_mult(&self) -> f32 {
        (1.0 - 0.14 * self.upgrades.insulation as f32)
            * if self.loco == 3 { 0.82 } else { 1.0 }
            * if self.broken(Fault::Coach) { 1.15 } else { 1.0 }
    }

    /// Множитель скорости набора давления.
    pub fn reactor_mult(&self) -> f32 {
        (1.0 + 0.18 * self.upgrades.reactor as f32)
            * if self.loco == 4 { 1.14 } else { 1.0 }
            * if self.broken(Fault::Boiler) { 0.88 } else { 1.0 }
    }

    /// Множитель расхода угля.
    pub fn coal_mult(&self) -> f32 {
        (1.0 - 0.09 * self.upgrades.reactor as f32)
            * [1.0, 1.0, 1.12, 1.0, 1.09][self.loco as usize]
            * if self.broken(Fault::Freight) { 1.12 } else { 1.0 }
            * if self.crew == 1 { 0.88 } else { 1.0 }
            * [0.80, 1.0, 1.16][self.difficulty as usize]
    }

    pub fn upgrade_level(&self, id: UpgradeId) -> u8 {
        self.upgrades.get(id)
    }

    pub fn sector(&self) -> usize {
        sector_index(self.pos)
    }

    pub fn weather(&self) -> f32 {
        SECTOR_WEATHER[self.sector()]
            * [0.74, 1.0, 1.14][self.difficulty as usize]
            * (1.0 + self.laps.min(8) as f32 * 0.045)
    }

    /// Текущий расход угля, ед/с (попутный ветер обнуляет расход).
    pub fn coal_rate(&self) -> f32 {
        if self.tailwind_time > 0.0 {
            return 0.0;
        }
        (0.028 + 0.117 * self.throttle) * self.coal_mult()
    }

    /// Текущие потери тепла, ед/с (с учётом крио-шторма и праздничного пунша).
    pub fn heat_rate(&self) -> f32 {
        let speed_factor = 1.0 + 0.32 * (self.speed / 80.0);
        let mut drain = 0.064 * self.weather() * speed_factor * self.insulation_mult();
        if self.cryo_time > 0.0 {
            drain = drain * CRYO_DRAIN_MULT + CRYO_DRAIN_FLAT;
        }
        if self.punch_time > 0.0 {
            drain *= PUNCH_DRAIN_MULT;
        }
        if self.coal <= 0.0 {
            drain += 0.45;
        }
        drain
    }

    /// Бесплатно выдать улучшение (контейнер с апгрейдом из события).
    /// Если уровень уже максимальный — возвращает false и компенсирует 3 запчастями.
    pub fn grant_upgrade(&mut self, id: UpgradeId) -> bool {
        let def = upgrade_def(id);
        if self.upgrade_level(id) >= def.max_level {
            self.parts = (self.parts + 3.0).min(PARTS_MAX);
            return false;
        }
        *self.upgrades.get_mut(id) += 1;
        if id == UpgradeId::Hull {
            self.hull = (self.hull + 20.0).min(self.max_hull());
        }
        true
    }

    /// Оставшееся расстояние до текущей цели (м).
    pub fn distance_to_target(&self) -> f32 {
        let idx = self.next_station.min(4);
        (STATION_POS[idx] - self.pos).max(0.0)
    }
}

// ---------------------------------------------------------------------------
// Ввод кадра (логические координаты)
// ---------------------------------------------------------------------------

/// Снимок ввода за кадр, уже переведённый в логические координаты 540x960.
#[derive(Clone, Debug, Default)]
pub struct InputFrame {
    /// Все активные точки нажатия (мышь + касания).
    pub pointers: Vec<Vec2>,
    /// Новые нажатия в этом кадре.
    pub presses: Vec<Vec2>,
    /// Позиция курсора для hover (если есть).
    pub hover: Vec2,
    pub hover_valid: bool,

    pub boost_key: bool,
    pub brake_key: bool,
    pub cruise_key: bool,
    pub emergency_key: bool,
    pub toggle_gfx: bool,
    pub pause: bool,
    pub back: bool,
    pub confirm: bool,
    /// Клавиши 1/2/3 для быстрого выбора в модалке событий.
    pub choice_keys: [bool; 3],
}

impl InputFrame {
    /// Было ли новое нажатие внутри прямоугольника.
    pub fn press_in(&self, r: Rect) -> bool {
        self.presses.iter().any(|p| rect_contains(r, *p))
    }

    /// Удерживается ли хотя бы одна точка внутри прямоугольника.
    pub fn down_in(&self, r: Rect) -> bool {
        self.pointers.iter().any(|p| rect_contains(r, *p))
    }

    /// Находится ли курсор над прямоугольником.
    pub fn hover_in(&self, r: Rect) -> bool {
        self.hover_valid && rect_contains(r, self.hover)
    }
}

fn rect_contains(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

// ---------------------------------------------------------------------------
// Тост-уведомление
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub sub: String,
    pub tone: Tone,
    pub t: f32,
    pub dur: f32,
}

// ---------------------------------------------------------------------------
// Экраны
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Menu,
    Help,
    Driving,
    Station,
    Paused,
    Outcome,
}

// ---------------------------------------------------------------------------
// Подсказки для HUD
// ---------------------------------------------------------------------------

/// Ближайшая значимая цель впереди.
#[allow(dead_code)] // Clear и remaining — запасные ветки для расширения HUD.
#[derive(Clone, Debug)]
pub enum AheadInfo {
    OnBridge {
        limit: f32,
        /// Прогресс превышения лимита 0..1.
        over: f32,
        remaining: f32,
    },
    Ice {
        dist: f32,
    },
    Bridge {
        dist: f32,
        limit: f32,
    },
    Station {
        dist: f32,
        name: &'static str,
        idx: usize,
    },
    Dome {
        dist: f32,
    },
    Clear,
}

/// Строка тревоги/подсказки в HUD.
#[derive(Clone, Debug)]
pub struct AlertInfo {
    pub text: String,
    pub tone: Tone,
    pub blink: bool,
}

/// Интенсивность снегопада и плотность тумана. Между опорными
/// точками фронта плавно меняются и картинка, и громкость ветра.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    pub snow: f32,
    pub fog: f32,
}

impl Run {
    pub fn front(&self) -> Front {
        const PROFILE: [(f32, f32); 6] = [
            (0.18, 0.04), (0.02, 0.88), (0.44, 0.21),
            (1.00, 0.40), (0.29, 0.15), (0.00, 0.00),
        ];
        let seed = self.leg_seed();
        let phase = self.pos / 970.0 + ((seed >> 8) % 100) as f32 * 0.01;
        let idx = (phase as usize + seed as usize % PROFILE.len()) % PROFILE.len();
        let (snow, fog) = PROFILE[idx];
        let (s2, f2) = PROFILE[(idx + 1) % PROFILE.len()];
        let k = smoothstep(0.18, 0.84, phase.fract());
        let fade = smoothstep(0.0, 180.0, self.pos) * (1.0 - smoothstep(19500.0, TRACK_END, self.pos));
        Front {
            snow: 0.26 + (snow + (s2 - snow) * k - 0.26) * fade,
            fog: (fog + (f2 - fog) * k) * fade,
        }
    }
}

/// Параметры сцены для рендера (в меню — демо-прогулка, иначе — текущий рейс).
#[derive(Clone, Copy, Debug)]
pub struct SceneVals {
    pub pos: f32,
    pub speed: f32,
    pub throttle: f32,
    pub brake: f32,
    pub heat: f32,
    pub pressure: f32,
    pub demo: bool,
    pub front: Front,
    /// 0..1: сила крио-шторма (белая мгла, падение видимости).
    pub cryo01: f32,
    /// 0..1: северное сияние переливается изумрудно-бирюзовым.
    pub aurora01: f32,
    /// 0..1: близость новогоднего салюта (цветной свет на снегу).
    pub fireworks01: f32,
    /// 0..1: активен ли бафф «Праздничный пунш».
    pub punch01: f32,
}

// ---------------------------------------------------------------------------
// Игра целиком
// ---------------------------------------------------------------------------

pub struct Game {
    accumulator: f64,
    pub book: Book,
    pub screen: Screen,
    pub help_from: Screen,
    pub run: Run,
    pub track: Track,
    pub gfx: GfxMode,
    pub best_m: f32,
    pub wins: u32,

    /// Глобальное время для анимаций, с.
    pub time: f32,
    /// Позиция демо-состава в меню, м.
    pub menu_pos: f32,
    storm_opacity: f32,
    /// Активное уведомление.
    pub toast: Option<Toast>,
    /// Сила тряски экрана (затухает).
    pub shake: f32,
    /// Сила красной вспышки урона 0..1 (затухает).
    pub flash: f32,

    /// Удержание педалей на экране (выставляется UI).
    pub pedal_boost: bool,
    pub pedal_brake: bool,

    /// Звуковая атмосфера включена (сохраняется в quad-storage).
    pub sound_on: bool,

    /// Сид вариации погоды (nanorand WyRand).
    pub wind_seed: u32,
    rng: WyRand,
}

impl Game {
    pub fn new() -> Self {
        let gfx = storage_get(KEY_GFX)
            .and_then(|s| GfxMode::from_key(&s))
            .unwrap_or_else(GfxMode::platform_default);
        let best_m = storage_get(KEY_BEST)
            .and_then(|s| s.trim().parse::<f32>().ok())
            .unwrap_or(0.0);
        let wins = storage_get(KEY_WINS)
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let sound_on = storage_get(KEY_SOUND)
            .map(|s| {
                let v = s.trim().to_ascii_lowercase();
                v != "0" && v != "off" && v != "false"
            })
            .unwrap_or(true);
        // WyRand::new() берёт системную энтропию, которой нет на wasm32-unknown-unknown
        // (nanorand паникует «Failed to source any entropy!»), поэтому сеем вручную:
        // в вебе — от часов macroquad, на ПК/в тестах — от системного времени.
        let seed: u64 = {
            #[cfg(target_arch = "wasm32")]
            {
                get_time().to_bits() ^ 0x9E37_79B9_7F4A_7C15
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x9E37_79B9_7F4A_7C15)
            }
        };
        let mut rng = WyRand::new_seed(seed);
        let wind_seed = (rng.generate::<u64>() & 0xFFFF_FFFF) as u32;
        Game {
            accumulator: 0.0,
            book: Book::load(),
            screen: Screen::Menu,
            help_from: Screen::Menu,
            run: Run::new(),
            track: Track::generate(),
            gfx,
            best_m,
            wins,
            time: 0.0,
            menu_pos: 15960.0,
            storm_opacity: 0.0,
            toast: None,
            shake: 0.0,
            flash: 0.0,
            pedal_boost: false,
            pedal_brake: false,
            sound_on,
            wind_seed,
            rng,
        }
    }

    // ---- Навигация ----

    pub fn route_seed(&mut self) -> u32 {
        self.rng.generate::<u32>().max(1)
    }

    pub fn start_run(&mut self) {
        self.accumulator = 0.0;
        self.run = Run::new();
        self.wind_seed = (self.rng.generate::<u64>() & 0xFFFF_FFFF) as u32;
        self.screen = Screen::Driving;
        self.toast = None;
        self.shake = 0.0;
        self.flash = 0.0;
        self.toast(
            "РЕЙС НАЧАТ",
            "До Последнего Купола 20 км. Держи котёл под парами.",
            Tone::Frost,
        );
    }

    pub fn go_menu(&mut self) {
        self.checkpoint();
        self.book.page = Page::None;
        self.accumulator = 0.0;
        self.run = Run::new();
        self.run.loco = self.book.preferences.loco;
        self.track = Track::generate();
        self.screen = Screen::Menu;
        self.toast = None;
        self.shake = 0.0;
        self.flash = 0.0;
        self.menu_pos = 15960.0;
        self.storm_opacity = 0.0;
    }

    pub fn pause(&mut self) {
        if self.screen == Screen::Driving && self.run.active_event.is_none() {
            self.pedal_boost = false;
            self.pedal_brake = false;
            self.screen = Screen::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.screen == Screen::Paused {
            self.screen = Screen::Driving;
        }
    }

    pub fn open_help(&mut self) {
        self.help_from = self.screen;
        self.screen = Screen::Help;
    }

    pub fn close_help(&mut self) {
        if self.screen == Screen::Help {
            self.screen = self.help_from;
        }
    }

    pub fn cycle_gfx(&mut self) {
        self.set_gfx(self.gfx.next());
    }

    pub fn set_gfx(&mut self, mode: GfxMode) {
        self.book.preferences.auto = false;
        self.book.persist_preferences();
        self.gfx = mode;
        storage_set(KEY_GFX, self.gfx.key());
        self.toast(
            crate::i18n::loc!("ГРАФИКА: {}", "GRAPHICS · {}", self.gfx.label()),
            self.gfx.desc(),
            Tone::Neutral,
        );
    }

    /// Переключить звук и сохранить настройку в quad-storage.
    pub fn toggle_sound(&mut self) {
        self.sound_on = !self.sound_on;
        storage_set(KEY_SOUND, if self.sound_on { "1" } else { "0" });
        if self.sound_on {
            self.toast(
                "ЗВУК: ВКЛ",
                "Гудок, стук колёс и метель снова слышны.",
                Tone::Frost,
            );
        } else {
            self.toast("ЗВУК: ВЫКЛ", "Звуковая атмосфера отключена.", Tone::Neutral);
        }
    }

    // ---- Уведомления ----

    pub fn toast(&mut self, title: impl Into<String>, sub: impl Into<String>, tone: Tone) {
        self.toast = Some(Toast {
            title: title.into(),
            sub: sub.into(),
            tone,
            t: 0.0,
            dur: 3.6,
        });
    }

    // ---- Главный апдейт (без UI) ----

    pub fn update(&mut self, dt: f32, input: &InputFrame) {
        let dt = dt.clamp(0.0, 0.25);
        self.time += dt;
        let in_storm = self.run.cryo_time > 0.0 || self.run.active_event.is_some_and(|id| {
            matches!(events::EVENTS[id].id, "cryo_storm" | "blind_cut" | "ice_needles")
        });
        self.storm_opacity = (self.storm_opacity + if in_storm { dt * 0.9 } else { -dt * 0.68 }).clamp(0.0, 1.0);

        if let Some(t) = &mut self.toast {
            t.t += dt;
            if t.t >= t.dur {
                self.toast = None;
            }
        }

        {
            let run = &mut self.run;
            run.fx_smash = (run.fx_smash - dt).max(0.0);
            run.fx_crash = (run.fx_crash - dt).max(0.0);
            run.fx_vent = (run.fx_vent - dt).max(0.0);
        }

        self.shake *= (-dt * 5.2).exp();
        if self.shake < 0.05 {
            self.shake = 0.0;
        }
        self.flash *= (-dt * 3.6).exp();
        if self.flash < 0.01 {
            self.flash = 0.0;
        }

        match self.screen {
            Screen::Menu => {
                // Демо-фон: состав идёт к Куполу по мосту в 4-м секторе.
                self.menu_pos += (46.0 / 3.6) * dt;
                if self.menu_pos > 17450.0 {
                    self.menu_pos = 15960.0;
        self.storm_opacity = 0.0;
                }
            }
            Screen::Driving if self.book.page == Page::None => {
                if self.run.lesson == 1 && self.run.time == 0.0 && !input.boost_key && !self.pedal_boost && self.run.cruise.is_none() {
                    return;
                }
                if self.run.active_event.is_some() { return; }
                // Частота отрисовки и ECO не влияют на прошедшее игровое время.
                const STEP: f64 = 1.0 / 120.0;
                self.accumulator += dt as f64;
                while self.accumulator + 1e-9 >= STEP {
                    self.accumulator -= STEP;
                    self.step_driving(STEP as f32, input);
                    self.guide(input);
                    if self.screen != Screen::Driving || self.run.active_event.is_some()
                        || self.book.page != Page::None {
                        self.accumulator = 0.0;
                        break;
                    }
                }
            }
            Screen::Driving => {}
            Screen::Help | Screen::Station | Screen::Paused | Screen::Outcome => {}
        }
    }

    // ---- Физика и правила рейса ----

    fn step_driving(&mut self, dt: f32, input: &InputFrame) {
        if self.run.outcome.is_some()
            || self.run.active_event.is_some()
            || self.screen != Screen::Driving
        {
            return;
        }

        // --- Таймеры эффектов событий (идут только в движении) ---
        {
            let run = &mut self.run;
            run.cryo_time = (run.cryo_time - dt).max(0.0);
            run.aurora_time = (run.aurora_time - dt).max(0.0);
            run.tailwind_time = (run.tailwind_time - dt).max(0.0);
            run.punch_time = (run.punch_time - dt).max(0.0);
        }

        let clearing = self.run.clearing.is_some();
        let boosting = !clearing && (input.boost_key || self.pedal_boost);
        let braking = !clearing && (input.brake_key || self.pedal_brake);

        // --- Органы управления ---
        if clearing {
            self.run.throttle = (self.run.throttle - 6.0 * dt).max(0.0);
            self.run.brake = (self.run.brake - 6.0 * dt).max(0.0);
            self.run.speed = 0.0;
        } else {
            self.run.update_pedals(dt, boosting, braking);
        }

        // --- Топка и давление котла ---
        let no_coal = self.run.coal <= 0.0;
        let burn = self.run.coal_rate() * dt;
        self.run.coal = (self.run.coal - burn).max(0.0);

        let p_old = self.run.pressure;
        // Северное сияние подпитывает контур: реактор сам набирает давление.
        let aurora_feed = if self.run.aurora_time > 0.0 {
            AURORA_PRESSURE_RATE
        } else {
            0.0
        };
        let build = if no_coal { aurora_feed } else { 4.35 * self.run.reactor_mult() * (1.04 - p_old * 0.006) + aurora_feed };
        let draw = 3.55 * self.run.throttle + if no_coal { 2.0 } else { 0.0 };
        let mut p = self.run.pressure + (build - draw) * dt;
        let mut valve = false;
        if p > 96.0 || (self.run.valve_blow && p > 88.0) {
            p -= 8.0 * dt;
            valve = true;
            self.run.fx_vent = self.run.fx_vent.max(0.3);
            // Сброс пара слегка потряхивает камеру (в MED/ULTRA).
            self.shake = self.shake.max(2.2);
        }
        p = p.clamp(0.0, PRESSURE_MAX);
        self.run.pressure = p;
        self.run.valve_blow = valve;

        // --- Ожидание расчистки завала ---
        if let Some(rem) = self.run.clearing {
            let nr = rem - dt;
            self.run.speed = 0.0;
            if nr <= 0.0 {
                self.run.clearing = None;
                let pos = self.run.pos;
                for h in self.run.hazards.iter_mut() {
                    if h.kind == HazardKind::IceDrift
                        && h.state == HazardState::Active
                        && pos >= h.pos - 1.0
                        && pos <= h.pos + h.len
                    {
                        h.state = HazardState::Cleared;
                        break;
                    }
                }
                let loss = [5.0, 7.0, 7.0][self.run.difficulty as usize];
                self.run.heat = (self.run.heat - loss).max(0.0);
                self.run.morale = (self.run.morale - 5.0).max(0.0);
                self.run.fx_smash = 0.7;
                self.toast(
                    "ЗАВАЛ РАСЧИЩЕН",
                    crate::i18n::loc!("Тепло −{loss:.0}   /   Мораль −5", "Heat −{loss:.0}   /   Morale −5"),
                    Tone::Frost,
                );
            } else {
                self.run.clearing = Some(nr);
            }
        } else {
            // --- Тяга, сопротивление, уклон, тормоз ---
            let p01 = (p_old + p) * 0.005;
            self.run.move_train(self.track.grade(self.run.pos), p01, dt);
        }
        let step = dt + self.run.elapsed_remainder;
        let end = self.run.time + step;
        self.run.elapsed_remainder = step - (end - self.run.time);
        self.run.time = end;

        // --- Тепло и мораль ---
        let drain = self.run.heat_rate();
        self.run.heat = (self.run.heat - drain * dt).clamp(0.0, HEAT_MAX);
        let cold_pen = if self.run.heat <= 0.0 {
            2.3
        } else if self.run.heat < 20.0 {
            0.22
        } else {
            0.0
        };
        // «Праздничный пунш» понемногу поднимает настроение, пока действует.
        let punch_up = if self.run.punch_time > 0.0 {
            PUNCH_MORALE_RATE
        } else {
            0.0
        };
        self.run.morale = (self.run.morale + (punch_up - cold_pen) * dt).clamp(0.0, MORALE_MAX);

        // --- Опасности на пути ---
        if self.check_vitals() { return; }
        self.step_hazards(dt);
        if self.screen != Screen::Driving || self.run.outcome.is_some() || self.check_vitals() {
            return;
        }

        // --- Сюжетные ивенты ---
        if self.run.clearing.is_none()
            && self.run.active_event.is_none()
            && self.screen == Screen::Driving
        {
            if let Some(idx) = events::poll(&mut self.run) {
                if let Some(choice) = events::ambient(&self.run, idx) {
                    if let Some(result) = events::choose(&mut self.run, idx, choice) {
                        self.toast(events::EVENTS[idx].title, result, Tone::Frost);
                    } else { self.run.active_event = Some(idx); }
                } else { self.run.active_event = Some(idx); }
                // Утечка пара в контуре реактора: лёгкая тряска камеры при открытии.
                if events::EVENTS[idx].id == "steam_leak" {
                    self.shake = self.shake.max(6.0);
                }
            }
        }

        // --- Станции и финальный Купол ---
        let pos = self.run.pos;
        let v = self.run.speed;
        if self.run.next_station < 4 {
            let idx = self.run.next_station;
            let st = STATION_POS[idx];
            if pos > st + ZONE_AFTER {
                self.run.next_station += 1;
                self.run.missed_stations += 1;
                self.run.morale = (self.run.morale - 6.0).max(0.0);
                self.toast(
                    "ПЕРРОН ПРОЙДЕН",
                    crate::i18n::loc!("Станция «{}» осталась позади. Мораль -6.", "You passed {}. Morale −6.",
                        tr(STATION_NAMES[idx])
                    ),
                    Tone::Alarm,
                );
            } else if pos >= st - ZONE_BEFORE
                && pos <= st + ZONE_AFTER
                && v <= DOCK_SPEED
                && self.run.clearing.is_none()
                && self.run.active_event.is_none()
            {
                self.dock(idx);
                return;
            }
        } else if self.run.next_station == 4 {
            if pos >= TRACK_END - ZONE_BEFORE && v > FINAL_SAFE_SPEED {
                self.run.fx_crash = 1.5;
                self.shake = self.shake.max(20.0);
                self.flash = 0.9;
                self.finish(Outcome::Defeat(DefeatReason::FinalOverrun));
                return;
            }
            if pos >= TRACK_END {
                if self.run.endless {
                    self.next_leg();
                } else {
                    self.finish(Outcome::Victory);
                }
                return;
            }
        }
        if self.run.coal <= 0.0 && self.run.pressure <= 0.0 && self.run.speed < 0.05
            && self.run.aurora_time <= 0.0 && self.run.active_event.is_none() {
            self.finish(Outcome::Defeat(DefeatReason::Fuel));
        }
    }

    fn step_hazards(&mut self, dt: f32) {
        let pos = self.run.pos;
        let speed = self.run.speed;
        let clearing_now = self.run.clearing.is_some();

        let mut hit_ice: Option<usize> = None;
        let mut bridge_crash: Option<(usize, f32)> = None;
        // Гул ветхого моста на высокой скорости: лёгкая тряска камеры (MED/ULTRA).
        let mut bridge_rumble = 0.0f32;
        let mass = self.run.mass();

        for (i, h) in self.run.hazards.iter_mut().enumerate() {
            match h.kind {
                HazardKind::IceDrift => {
                    if h.state == HazardState::Active
                        && !clearing_now
                        && hit_ice.is_none()
                        && pos >= h.pos
                        && pos <= h.pos + h.len
                    {
                        hit_ice = Some(i);
                    }
                }
                HazardKind::Bridge => {
                    if h.state == HazardState::Active {
                        let tail = pos - TRAIN_PX / PX_PER_M;
                        if pos >= h.pos && tail <= h.pos + h.len {
                            // Доля состава на пролёте. Незначительное превышение даёт
                            // предупреждение, но не накапливает повреждения.
                            let overlap = pos.min(h.pos + h.len) - tail.max(h.pos);
                            let load = mass * (0.32 + 0.68 * overlap / (TRAIN_PX / PX_PER_M));
                            let excess = (speed - h.limit - 6.0).max(0.0);
                            if speed > h.limit {
                                bridge_rumble = bridge_rumble.max((0.4 + excess * 0.09).min(4.0));
                            }
                            if excess > 0.0 {
                                h.over += dt * load * (excess / (h.limit * 0.12 + 5.0)).powi(2);
                                if h.over >= BRIDGE_GRACE { bridge_crash = Some((i, h.limit)); }
                            } else {
                                h.over = (h.over - dt * 0.6).max(0.0);
                            }
                        } else {
                            h.over = 0.0;
                        }
                    }
                }
            }
        }
        if bridge_rumble > 0.0 && bridge_crash.is_none() {
            self.shake = self.shake.max(bridge_rumble);
        }

        if let Some(i) = hit_ice {
            self.run.cruise = None;
            self.run.emergency = false;
            if speed >= ICE_SMASH_SPEED {
                self.run.hazards[i].state = HazardState::Cleared;
                self.run.speed *= 0.55;
                self.run.heat = (self.run.heat - 8.0).max(0.0);
                self.run.hull = (self.run.hull - 10.0).max(0.0);
                self.run.morale = (self.run.morale - 3.0).max(0.0);
                let car = self.run.impact(Fault::Engine, i);
                self.run.fx_smash = 1.35;
                self.shake = self.shake.max(11.0);
                self.flash = 0.55;
                self.toast(
                    "ЗАВАЛ ПРОТАРАНЕН",
                    crate::i18n::loc!("Повреждены двигатель и {}. Корпус −10, тепло −8, мораль −3.", "Engine and {} damaged. Hull −10, heat −8, morale −3.", tr(car.label()).to_lowercase()),
                    Tone::Brass,
                );
                if self.run.hull <= 0.0 {
                    self.finish(Outcome::Defeat(DefeatReason::Hull));
                    return;
                }
            } else {
                self.run.speed = 0.0;
                self.run.throttle = 0.0;
                self.run.brake = 0.0;
                self.run.clearing = Some(CLEAR_TIME);
                self.run.clearing_total = CLEAR_TIME;
                self.shake = self.shake.max(5.0);
                self.toast(
                    "ЛЕДЯНОЙ ЗАВАЛ",
                    "Скорости мало для тарана. Состав остановлен, идёт расчистка...",
                    Tone::Alarm,
                );
            }
        }

        if let Some((i, limit)) = bridge_crash {
            let car = self.run.impact(Fault::Brakes, i);
            self.run.crashes += 1;
            self.run.hazards[i].state = HazardState::Crashed;
            self.run.hazards[i].over = 0.0;
            self.run.emergency_stop();
            if speed - limit >= 34.0 && speed > limit * 1.6 {
                self.run.hazards[i].state = HazardState::Collapsed;
                self.run.speed = 0.0;
                self.run.hull = 0.0;
                self.run.fx_crash = 1.5;
                self.finish(Outcome::Defeat(DefeatReason::Bridge));
                return;
            }
            self.run.hull = (self.run.hull - 24.0).max(0.0);
            self.run.heat = (self.run.heat - 10.0).max(0.0);
            self.run.morale = (self.run.morale - 8.0).max(0.0);
            self.run.fx_crash = 1.45;
            self.shake = self.shake.max(15.0);
            self.flash = 0.75;
            self.toast(
                "АВАРИЯ НА МОСТУ",
                crate::i18n::loc!("Лимит {:.0} км/ч. Тормоза и {}. Корпус −24, тепло −10, мораль −8.", "Limit {:.0} km/h. Brakes and {} hit. Hull −24, heat −10, morale −8.",
                    limit, tr(car.label()).to_lowercase()
                ),
                Tone::Alarm,
            );
            if self.run.hull <= 0.0 {
                self.finish(Outcome::Defeat(DefeatReason::Hull));
            }
        }
    }

    fn check_vitals(&mut self) -> bool {
        if self.run.outcome.is_some() {
            return true;
        }
        if self.run.morale <= 0.0 {
            self.finish(Outcome::Defeat(DefeatReason::Mutiny));
            return true;
        }
        if self.run.hull <= 0.0 {
            self.finish(Outcome::Defeat(DefeatReason::Hull));
            return true;
        }
        false
    }

    /// Докировка на станции idx (0..3).
    fn dock(&mut self, idx: usize) {
        {
            let run = &mut self.run;
            run.next_station = idx + 1;
            run.docked_at = Some(idx);
            run.cruise = None;
            run.emergency = false;
            run.stations_docked += 1;
            run.leg_stations += 1;
            run.speed = 0.0;
            run.throttle = 0.0;
            run.brake = 0.0;
            run.clearing = None;
            run.pressure = run.pressure.min(94.0);
        }
        // Спасённые инженеры бесплатно латают корпус на каждой станции.
        let eng = self.run.engineers.min(ENGINEERS_MAX) as f32;
        let hull_before = self.run.hull;
        if eng > 0.0 {
            let max_h = self.run.max_hull();
            self.run.hull = (self.run.hull + ENGINEER_REPAIR * eng).min(max_h);
        }
        let dh = (self.run.hull - hull_before).round() as i32;
        let before_coal = self.run.coal;
        let before_parts = self.run.parts;
        let before_morale = self.run.morale;
        self.run.coal = (self.run.coal + STATION_SUPPLY_COAL).min(COAL_MAX);
        self.run.parts = (self.run.parts + STATION_SUPPLY_PARTS).min(PARTS_MAX);
        self.run.morale = (self.run.morale + STATION_SUPPLY_MORALE).min(MORALE_MAX);
        match idx {
            0 => self.run.coal = (self.run.coal + 8.0).min(COAL_MAX),
            1 => self.run.hull = (self.run.hull + 15.0).min(self.run.max_hull()),
            2 => self.run.heat = (self.run.heat + 15.0).min(HEAT_MAX),
            _ => self.run.morale = (self.run.morale + 10.0).min(MORALE_MAX),
        }
        let dc = (self.run.coal - before_coal).round() as i32;
        let dp = (self.run.parts - before_parts).round() as i32;
        let dm = (self.run.morale - before_morale).round() as i32;
        self.screen = Screen::Station;
        self.shake = 0.0;
        let sub = if dh > 0 {
            crate::i18n::loc!("+{} угля · +{} запч. · +{} морали · инженеры: корпус +{}", "+{} coal · +{} parts · +{} morale · engineers repaired {} hull",
                dc, dp, dm, dh
            )
        } else {
            crate::i18n::loc!("Снабжение: +{} угля, +{} запч., +{} морали", "Supplies received. +{} coal, +{} parts, +{} morale",
                dc, dp, dm
            )
        };
        self.toast(crate::i18n::loc!("СТАНЦИЯ «{}»", "{} STATION", tr(STATION_NAMES[idx])), sub, Tone::Frost);
    }

    /// Завершение рейса (победа или поражение).
    pub fn finish(&mut self, outcome: Outcome) {
        self.run.outcome = Some(outcome);
        self.run.active_event = None;
        self.run.clearing = None;
        self.run.docked_at = None;
        self.run.throttle = 0.0;
        self.run.brake = 0.0;
        self.run.speed = 0.0;
        if outcome == Outcome::Victory {
            self.run.pos = TRACK_END;
        }
        let dist = self.run.distance();
        let mut record = false;
        if dist > self.best_m + 0.5 {
            self.best_m = dist;
            record = true;
            storage_set(KEY_BEST, &format!("{:.0}", self.best_m));
        }
        self.run.new_record = record;
        if outcome == Outcome::Victory {
            self.wins += 1;
            storage_set(KEY_WINS, &self.wins.to_string());
        }
        self.screen = Screen::Outcome;
        self.record_finish(outcome);
        self.shake = 0.0;
    }

    // ---- Действия на станции ----

    pub fn repair_block(&self) -> Option<&'static str> {
        if self.run.hull >= self.run.max_hull() - 0.5 && self.run.faults_count() == 0 {
            Some("КОРПУС В НОРМЕ")
        } else if self.run.parts < REPAIR_COST {
            Some("НУЖНА 1 ЗАПЧАСТЬ")
        } else {
            None
        }
    }

    pub fn warm_block(&self) -> Option<&'static str> {
        if self.run.heat >= HEAT_MAX - 0.5 {
            Some("ТЕПЛО В НОРМЕ")
        } else if self.run.coal < WARM_COST {
            Some("НУЖНО 10 УГЛЯ")
        } else {
            None
        }
    }

    pub fn upgrade_block(&self, id: UpgradeId) -> Option<&'static str> {
        let def = upgrade_def(id);
        if self.run.upgrade_level(id) >= def.max_level {
            Some("МАКС. УРОВЕНЬ")
        } else if self.run.parts + 1e-3 < def.parts {
            Some("НЕ ХВАТАЕТ ЗАПЧАСТЕЙ")
        } else if self.run.coal + 1e-3 < def.coal {
            Some("НЕ ХВАТАЕТ УГЛЯ")
        } else {
            None
        }
    }

    /// Ремонт корпуса: 1 запчасть -> +30 корпуса.
    pub fn station_repair(&mut self) -> bool {
        if self.repair_block().is_some() || self.run.hull >= self.run.max_hull() - 0.5 {
            return false;
        }
        self.run.parts -= REPAIR_COST;
        let before = self.run.hull;
        self.run.hull = (self.run.hull + REPAIR_AMOUNT).min(self.run.max_hull());
        let gained = (self.run.hull - before).round() as i32;
        self.toast(
            "РЕМОНТ КОРПУСА",
            crate::i18n::loc!("Заплаты наложены. Корпус +{}.", "Plating patched. Hull +{}.", gained),
            Tone::Frost,
        );
        true
    }

    /// Обогрев вагонов: 10 угля -> +26 тепла.
    pub fn station_warm(&mut self) -> bool {
        if self.warm_block().is_some() {
            return false;
        }
        self.run.coal -= WARM_COST;
        let before = self.run.heat;
        self.run.heat = (self.run.heat + WARM_AMOUNT).min(HEAT_MAX);
        let gained = (self.run.heat - before).round() as i32;
        self.toast(
            "ОБОГРЕВ ВАГОНОВ",
            crate::i18n::loc!("Батареи раскалены. Тепло +{}.", "Radiators are hot. Heat +{}.", gained),
            Tone::Brass,
        );
        true
    }

    /// Покупка улучшения за запчасти и уголь.
    pub fn station_upgrade(&mut self, id: UpgradeId) -> bool {
        if self.upgrade_block(id).is_some() {
            return false;
        }
        let def = upgrade_def(id);
        self.run.parts -= def.parts;
        self.run.coal -= def.coal;
        *self.run.upgrades.get_mut(id) += 1;
        let lvl = self.run.upgrade_level(id);
        if id == UpgradeId::Hull {
            self.run.hull = (self.run.hull + 20.0).min(self.run.max_hull());
        }
        self.toast(
            crate::i18n::loc!("МОДЕРНИЗАЦИЯ · {}", "UPGRADE · {}", tr(def.name)),
            crate::i18n::loc!("Уровень {}. {}", "Level {}. {}", lvl, tr(def.effect)),
            Tone::Frost,
        );
        true
    }

    /// Отправление со станции.
    pub fn station_depart(&mut self) {
        if self.screen != Screen::Station {
            return;
        }
        self.screen = Screen::Driving;
        self.run.docked_at = None;
        let next = self.run.next_station.min(4);
        let d = (STATION_POS[next] - self.run.pos).max(0.0).round() as i32;
        if next == 4 {
            self.toast(
                "КУРС НА КУПОЛ",
                crate::i18n::loc!("До Купола {}. На последних 90 м держи до 40 км/ч.", "{} to the Dome. Keep below 40 km/h for the final 90 m.", distance(d as f32)),
                Tone::Brass,
            );
        } else {
            self.toast(
                "В ПУТЬ",
                crate::i18n::loc!("Следующая станция «{}» через {}.", "Next stop, {} in {}.", tr(STATION_NAMES[next]), distance(d as f32)),
                Tone::Frost,
            );
        }
    }

    // ---- Ивенты ----

    /// Применить выбор в модалке активного ивента.
    pub fn apply_event_choice(&mut self, choice_idx: usize) -> bool {
        let Some(ev_idx) = self.run.active_event else {
            return false;
        };
        let Some(result) = events::choose(&mut self.run, ev_idx, choice_idx) else {
            return false;
        };
        self.run.active_event = None;
        let kind = events::EVENTS[ev_idx].kind;
        self.toast(
            events::EVENTS[ev_idx].title,
            result,
            events::tone_of(kind),
        );
        self.check_vitals();
        true
    }

    // ---- Подсказки HUD ----

    /// Ближайшая значимая цель впереди.
    pub fn ahead_info(&self) -> AheadInfo {
        let run = &self.run;
        for h in &run.hazards {
            if h.kind == HazardKind::Bridge
                && h.state == HazardState::Active
                && run.pos >= h.pos
                && run.pos <= h.pos + h.len + TRAIN_PX / PX_PER_M
            {
                return AheadInfo::OnBridge {
                    limit: h.limit,
                    over: (h.over / BRIDGE_GRACE).clamp(0.0, 1.0),
                    remaining: (h.pos + h.len + TRAIN_PX / PX_PER_M - run.pos).max(0.0),
                };
            }
        }

        let st_idx = run.next_station.min(4);
        let st_pos = STATION_POS[st_idx];
        let st_dist = (st_pos - run.pos).max(0.0);
        let st_info = if st_idx == 4 {
            AheadInfo::Dome { dist: st_dist }
        } else {
            AheadInfo::Station {
                dist: st_dist,
                name: STATION_NAMES[st_idx],
                idx: st_idx,
            }
        };

        let mut best: Option<(f32, AheadInfo)> = None;
        for h in &run.hazards {
            if h.state != HazardState::Active {
                continue;
            }
            // Мост, который уже позади, перестаёт быть целью (но остаётся Active).
            if h.kind == HazardKind::Bridge && run.pos > h.pos + h.len {
                continue;
            }
            let d_start = h.pos - run.pos;
            if d_start < -0.01 {
                continue;
            }
            let d = d_start.max(0.0);
            let info = match h.kind {
                HazardKind::IceDrift => AheadInfo::Ice { dist: d },
                HazardKind::Bridge => AheadInfo::Bridge {
                    dist: d,
                    limit: h.limit,
                },
            };
            if best.as_ref().map_or(true, |(bd, _)| d < *bd) {
                best = Some((d, info));
            }
        }

        if let Some((d, info)) = best {
            if d <= st_dist {
                return info;
            }
        }
        st_info
    }

    fn weather_alert(&self) -> AlertInfo {
        let run = &self.run;
        // Активные эффекты событий важнее сводки о секторе.
        if run.cryo_time > 0.0 {
            let vis = (1.0 - 0.62 * (run.cryo_time / 1.2).clamp(0.0, 1.0)) * 100.0;
            return AlertInfo {
                text: crate::i18n::loc!("КРИО-ШТОРМ -65°C · ВИДИМОСТЬ {:.0}% · ТЕПЛО ГОРИТ · {:.0} С", "DEEP FREEZE −65°C · VISIBILITY {:.0}% · HEAT LOSS · {:.0} S",
                    vis,
                    run.cryo_time.ceil()
                ),
                tone: Tone::Alarm,
                blink: run.cryo_time < 4.0,
            };
        }
        if run.aurora_time > 0.0 {
            return AlertInfo {
                text: crate::i18n::loc!("СЕВЕРНОЕ СИЯНИЕ · РЕАКТОР ЗАРЯЖАЕТСЯ · {:.0} С", "AURORA · REACTOR CHARGING · {:.0} S",
                    run.aurora_time.ceil()
                ),
                tone: Tone::Frost,
                blink: false,
            };
        }
        if run.tailwind_time > 0.0 {
            return AlertInfo {
                text: crate::i18n::loc!("ПОПУТНЫЙ ВЕТЕР · УГОЛЬ НЕ РАСХОДУЕТСЯ · {:.0} С", "TAILWIND · NO COAL USE · {:.0} S",
                    run.tailwind_time.ceil()
                ),
                tone: Tone::Frost,
                blink: false,
            };
        }
        if run.punch_time > 0.0 {
            return AlertInfo {
                text: crate::i18n::loc!("ПРАЗДНИЧНЫЙ ПУНШ · ТЕПЛО БЕРЕЖЁТСЯ · {:.0} С", "WINTER PUNCH · REDUCED HEAT LOSS · {:.0} S",
                    run.punch_time.ceil()
                ),
                tone: Tone::Brass,
                blink: false,
            };
        }
        let s = run.sector();
        let front = run.front();
        let weather = if front.snow > 0.72 { "МЕТЕЛЬ" }
            else if front.fog > 0.48 { "ТУМАН" }
            else if front.snow < 0.14 { "ЗАТИШЬЕ" }
            else { "СНЕГ" };
        let base = crate::i18n::loc!("{}/5 · {} · {} · ТЕПЛО ×{:.2}", "{}/5 · {} · {} · HEAT LOSS ×{:.2}", s + 1, tr(SECTOR_NAMES[s]), tr(weather), run.weather());
        let text = if run.engineers > 0 {
            crate::i18n::loc!("{} · ИНЖ. {}", "{} · ENG. {}", base, run.engineers)
        } else {
            base
        };
        AlertInfo {
            text,
            tone: Tone::Neutral,
            blink: false,
        }
    }

    // Показываем ориентир заранее. На красный переходим, когда до начала
    // штатного торможения остаётся меньше 2,5 секунд реакции машиниста.
    pub fn alert(&self) -> AlertInfo {
        let r = &self.run;
        let notice = |text, tone| AlertInfo { text, tone, blink: matches!(tone, Tone::Alarm) };
        if let Some(rem) = r.clearing {
            return notice(crate::i18n::loc!("РАСЧИСТКА ЗАВАЛА · {:.1} С", "CLEARING ICE · {:.1} S", rem), Tone::Brass);
        }
        if r.emergency { return notice("ЭКСТРЕННОЕ ТОРМОЖЕНИЕ".into(), Tone::Alarm); }
        let (name, dist, target, margin) = match self.ahead_info() {
            AheadInfo::OnBridge { limit, remaining, over } => {
                let label = if over > 0.0 { "ПЕРЕГРУЗКА" } else { "МОСТ" };
                return notice(crate::i18n::loc!("{} · {:.0} КМ/Ч · ДО СХОДА ХВОСТА {}", "{} · {:.0} KM/H · REAR CLEARS IN {}", tr(label), limit, distance(remaining)),
                    if r.speed > limit { Tone::Alarm } else { Tone::Frost });
            }
            AheadInfo::Ice { dist } => ("ЗАВАЛ", dist, 35.0, 12.0),
            AheadInfo::Bridge { dist, limit } => (
                if limit >= 90.0 { "МОСТ" } else if limit >= 65.0 { "СТАРЫЙ МОСТ" }
                else if limit >= 40.0 { "СЛАБЫЙ МОСТ" } else { "АВАРИЙНЫЙ МОСТ" }, dist, limit, 8.0),
            AheadInfo::Station { dist, name, .. } => {
                if dist <= ZONE_BEFORE {
                    return notice("ПЕРРОН · ОСТАНОВИСЬ ДЛЯ СНАБЖЕНИЯ".into(), Tone::Brass);
                }
                (name, dist, 0.0, 16.0)
            }
            AheadInfo::Dome { dist } => ("КУПОЛ", dist, FINAL_SAFE_SPEED, ZONE_BEFORE + 10.0),
            AheadInfo::Clear => return self.weather_alert(),
        };
        if dist < 1050.0 {
            let reaction = (r.speed * 2.5 / 3.6).min(if target == 0.0 { 64.0 } else { 120.0 });
            let brake = self.braking_distance(target);
            let danger = r.speed > target + 0.4 && dist <= brake + reaction + margin;
            if danger || dist < 430.0 + brake + margin {
                let action = if danger { "ТОРМОЗИ" } else if target == 0.0 { "СТОП" } else { "ЛИМИТ" };
                let goal = if target > 0.0 { format!("{target:.0} {}",tr("КМ/Ч")) } else { String::new() };
                return notice(format!("{} · {} · {} {}", tr(name), distance(dist), tr(action), goal),
                    if danger { Tone::Alarm } else { Tone::Brass });
            }
        }
        let warning = if r.coal < 10.0 { "МАЛО УГЛЯ · СБРОСЬ ТЯГУ" }
            else if r.heat < 20.0 { "ХОЛОД · ПАДАЕТ МОРАЛЬ" }
            else if r.pressure < 20.0 { "НИЗКОЕ ДАВЛЕНИЕ · СБРОСЬ ТЯГУ" }
            else { return self.weather_alert(); };
        notice(warning.into(), Tone::Alarm)
    }

    /// Параметры сцены для рендера.
    pub fn scene_vals(&self) -> SceneVals {
        match self.screen {
            Screen::Menu | Screen::Help => SceneVals {
                pos: self.menu_pos,
                speed: 46.0,
                throttle: 0.72,
                brake: 0.0,
                heat: 72.0,
                pressure: 60.0,
                demo: true,
                front: Front { snow: 0.32, fog: 0.08 },
                cryo01: 0.0,
                aurora01: 0.0,
                fireworks01: 0.0,
                punch01: 0.0,
            },
            _ => {
                let run = &self.run;
                let active_id = run.active_event.map(|i| events::EVENTS[i].id);
                // Пока модалка открыта, погодный/небесный эффект уже виден на фоне.
                let cryo01 = self.storm_opacity;
                let aurora01 = if matches!(active_id, Some("aurora" | "green_signal" | "polar_camera")) {
                    1.0
                } else {
                    (run.aurora_time / 1.2).clamp(0.0, 1.0)
                };
                let fireworks01 = events::fx_proximity(run, "new_year_salute", 70.0, 240.0);
                let punch01 = (run.punch_time / 1.2).clamp(0.0, 1.0);
                SceneVals {
                    pos: run.pos,
                    speed: run.speed,
                    throttle: run.throttle,
                    brake: run.brake,
                    heat: run.heat,
                    pressure: run.pressure,
                    demo: false,
                    front: run.front(),
                    cryo01,
                    aurora01,
                    fireworks01,
                    punch01,
                }
            }
        }
    }

    /// Вспомогательный тик демо-сцены для тестов/скриншотов.
    #[allow(dead_code)]
    pub fn set_menu_demo_pos(&mut self, pos: f32) {
        self.menu_pos = pos;
    }
}

// ---------------------------------------------------------------------------
// Тесты правил
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(game: &mut Game, seconds: f32, boost: bool, brake: bool) {
        let input = InputFrame {
            boost_key: boost,
            brake_key: brake,
            ..Default::default()
        };
        let dt = 1.0 / 60.0;
        let steps = (seconds / dt) as usize;
        for _ in 0..steps {
            if game.screen != Screen::Driving {
                break;
            }
            game.update(dt, &input);
        }
    }

    /// Тесты телепортируют состав вперёд, поэтому ивенты, чьи отметки остались
    /// позади, помечаем сработавшими (в реальном рейсе их не объехать).
    fn mark_events_before(game: &mut Game, pos: f32) {
        game.run.fired_events = events::EVENTS
            .iter()
            .filter(|e| e.trigger_m < pos)
            .map(|e| e.id)
            .collect();
    }

    #[test]
    fn track_is_flat_on_station_perrons() {
        let track = Track::generate();
        for &st in STATION_POS.iter() {
            for d in [-80.0f32, -40.0, 0.0, 40.0] {
                let g = track.grade(st + d);
                assert!(g.abs() < 1e-4, "station {} offset {} grade {}", st, d, g);
            }
        }
        // Профиль не должен уходить в бесконечность.
        for i in 0..=(TRACK_MAX as usize / 50) {
            let h = track.height(i as f32 * 50.0);
            assert!(h.abs() < 60.0, "height at {} = {}", i * 50, h);
        }
    }

    #[test]
    fn track_has_five_sectors_and_hazards_fit() {
        assert_eq!(sector_index(0.0), 0);
        assert_eq!(sector_index(3999.0), 0);
        assert_eq!(sector_index(4000.0), 1);
        assert_eq!(sector_index(20000.0), 4);
        let hazards = build_hazards();
        assert_eq!(hazards.len(), 10);
        for s in 0..5 {
            let lo = s as f32 * 4000.0;
            let hi = lo + 4000.0;
            assert!(
                hazards.iter().any(|h| h.pos >= lo && h.pos < hi),
                "sector {} has no hazards",
                s
            );
        }
    }

    #[test]
    fn train_accelerates_builds_pressure_and_burns_coal() {
        let mut game = Game::new();
        game.start_run();
        let coal0 = game.run.coal;
        drive(&mut game, 5.0, true, false);
        assert!(game.run.speed > 20.0, "speed {}", game.run.speed);
        assert!(game.run.pos > 5.0, "pos {}", game.run.pos);
        assert!(game.run.coal < coal0);
        assert!(game.run.pressure <= PRESSURE_MAX);
    }

    #[test]
    fn braking_stops_the_train() {
        let mut game = Game::new();
        game.start_run();
        // Разгоняемся на свободном участке перед первым событием.
        drive(&mut game, 6.0, true, false);
        let v = game.run.speed;
        assert!(v > 22.0, "speed {}", v);
        drive(&mut game, 10.0, false, true);
        assert!(game.run.speed <= 0.01, "speed after brake {}", game.run.speed);
    }

    #[test]
    fn ice_drift_smash_and_clearing() {
        // Таран на скорости.
        let mut game = Game::new();
        game.start_run();
        game.run.pos = 1618.0;
        game.run.speed = 48.0;
        game.run.pressure = 80.0;
        mark_events_before(&mut game, 1618.0);
        drive(&mut game, 3.0, true, false);
        let ice0 = game.run.hazards[0].clone();
        assert_eq!(ice0.kind, HazardKind::IceDrift);
        assert_eq!(ice0.state, HazardState::Cleared);
        assert!(game.run.hull < 100.0);

        // Медленный подход: остановка и расчистка.
        let mut game = Game::new();
        game.start_run();
        game.run.pos = 1632.0;
        game.run.speed = 12.0;
        game.run.throttle = 0.0;
        game.run.pressure = 0.0;
        mark_events_before(&mut game, 1632.0);
        let input = InputFrame::default();
        let mut guard = 0;
        while game.run.speed > 5.0 && guard < 600 {
            game.update(1.0 / 60.0, &input);
            guard += 1;
        }
        // Толкаемся на малой скорости, пока не упрёмся в завал.
        let push = InputFrame {
            boost_key: true,
            ..Default::default()
        };
        let mut guard = 0;
        while game.run.clearing.is_none() && game.run.clearing == None && guard < 900 {
            if game.run.hazards[0].state != HazardState::Active {
                break;
            }
            // Не даём разогнаться выше 25 км/ч.
            let f = if game.run.speed > 18.0 {
                InputFrame::default()
            } else {
                push.clone()
            };
            game.update(1.0 / 60.0, &f);
            guard += 1;
        }
        assert!(game.run.clearing.is_some() || game.run.hazards[0].state != HazardState::Active);
    }

    #[test]
    fn events_fire_once_and_choices_apply() {
        let mut game = Game::new();
        game.start_run();
        game.run.pos = 2240.0;
        mark_events_before(&mut game, 2240.0);
        // Один шаг физики должен поднять модалку утечки пара.
        game.update(1.0 / 60.0, &InputFrame::default());
        let ev_idx = game.run.active_event.expect("event fired");
        assert_eq!(events::EVENTS[ev_idx].id, "steam_leak");
        assert_eq!(events::EVENTS[ev_idx].kind, events::EventKind::Bad);
        let parts0 = game.run.parts;
        assert!(game.apply_event_choice(0));
        assert!(game.run.parts < parts0);
        assert!(game.run.active_event.is_none());
        // Повторно не срабатывает.
        game.update(1.0 / 60.0, &InputFrame::default());
        assert!(game.run.active_event.is_none());
    }

    #[test]
    fn cryo_storm_accelerates_heat_loss() {
        let mut run = Run::new();
        let base = run.heat_rate();
        run.cryo_time = 10.0;
        let storm = run.heat_rate();
        assert!(storm > base * 2.0, "base {} storm {}", base, storm);
    }

    #[test]
    fn tailwind_stops_coal_burn_while_driving() {
        let mut game = Game::new();
        game.start_run();
        game.run.tailwind_time = 20.0;
        game.run.throttle = 1.0;
        let coal0 = game.run.coal;
        drive(&mut game, 1.0, true, false);
        assert!(
            (game.run.coal - coal0).abs() < 1e-4,
            "coal {} -> {}",
            coal0,
            game.run.coal
        );
        // Ветер стих — уголь снова расходуется.
        game.run.tailwind_time = 0.0;
        drive(&mut game, 1.0, true, false);
        assert!(game.run.coal < coal0, "coal {}", game.run.coal);
    }

    #[test]
    fn aurora_charges_reactor_pressure() {
        let mut with = Game::new();
        with.start_run();
        with.run.pos = 100.0;
        with.run.coal = 80.0;
        with.run.pressure = 20.0;
        with.run.aurora_time = 3.0;
        drive(&mut with, 1.0, false, false);
        let gain_with = with.run.pressure - 20.0;

        let mut without = Game::new();
        without.start_run();
        without.run.pos = 100.0;
        without.run.coal = 80.0;
        without.run.pressure = 20.0;
        drive(&mut without, 1.0, false, false);
        let gain_without = without.run.pressure - 20.0;

        assert!(
            gain_with > gain_without + 3.0,
            "with {} without {}",
            gain_with,
            gain_without
        );
    }

    #[test]
    fn punch_cuts_heat_loss_and_lifts_morale() {
        let mut run = Run::new();
        let base = run.heat_rate();
        run.punch_time = 10.0;
        let with = run.heat_rate();
        assert!(
            (with - base * PUNCH_DRAIN_MULT).abs() < 1e-4,
            "base {} with {}",
            base,
            with
        );

        let mut game = Game::new();
        game.start_run();
        game.run.pos = 100.0;
        game.run.morale = 50.0;
        game.run.heat = 90.0;
        game.run.coal = 80.0;
        game.run.punch_time = 5.0;
        drive(&mut game, 2.0, false, false);
        assert!(game.run.morale > 50.0, "morale {}", game.run.morale);
    }

    #[test]
    fn engineers_weigh_train_and_repair_at_station() {
        let mut game = Game::new();
        game.start_run();
        let base_mult = game.run.engine_mult();
        game.run.engineers = 2;
        assert!(game.run.engine_mult() < base_mult);
        assert!((game.run.engine_mult() - base_mult * 0.92).abs() < 1e-4);
        // На станции инженеры бесплатно ремонтируют корпус.
        game.run.pos = 3914.0;
        game.run.speed = 0.5;
        game.run.hull = 40.0;
        mark_events_before(&mut game, 3914.0);
        game.update(1.0 / 60.0, &InputFrame::default());
        assert_eq!(game.screen, Screen::Station);
        assert!((game.run.hull - 52.0).abs() < 0.6, "hull {}", game.run.hull);

        // Без инженеров корпус на станции не ремонтируется сам.
        let mut g2 = Game::new();
        g2.start_run();
        g2.run.pos = 3914.0;
        g2.run.speed = 0.5;
        g2.run.hull = 40.0;
        mark_events_before(&mut g2, 3914.0);
        g2.update(1.0 / 60.0, &InputFrame::default());
        assert_eq!(g2.screen, Screen::Station);
        assert!((g2.run.hull - 40.0).abs() < 0.01, "hull {}", g2.run.hull);
    }

    #[test]
    fn salute_gives_free_upgrade_and_falls_back_to_parts_at_max() {
        let mut game = Game::new();
        game.start_run();
        let idx = events::EVENTS
            .iter()
            .position(|e| e.id == "new_year_salute")
            .unwrap();
        game.run.fired_events = events::EVENTS
            .iter()
            .filter(|e| e.trigger_m < 15040.0)
            .map(|e| e.id)
            .collect();
        game.run.pos = 15040.0;
        game.update(1.0 / 60.0, &InputFrame::default());
        assert_eq!(game.run.active_event, Some(idx));
        let lvl0 = game.run.upgrade_level(UpgradeId::Hull);
        let max_hull0 = game.run.max_hull();
        assert!(game.apply_event_choice(0));
        assert_eq!(game.run.upgrade_level(UpgradeId::Hull), lvl0 + 1);
        assert!(game.run.max_hull() > max_hull0);
        // На максимальном уровне апгрейд заменяется запчастями.
        game.run.upgrades.hull = 3;
        game.run.parts = 2.0;
        assert!(!game.run.grant_upgrade(UpgradeId::Hull));
        assert!((game.run.parts - 5.0).abs() < 1e-3);
    }

    #[test]
    fn upgrades_cost_and_apply() {
        let mut game = Game::new();
        game.start_run();
        game.run.parts = 10.0;
        game.run.coal = 80.0;
        let h0 = game.run.max_hull();
        assert!(game.station_upgrade(UpgradeId::Hull));
        assert!(game.run.max_hull() > h0);
        assert_eq!(game.run.upgrade_level(UpgradeId::Hull), 1);
        assert!(game.run.parts < 10.0);
        // Доводим до максимума и проверяем блокировку.
        game.run.parts = 20.0;
        game.run.coal = 100.0;
        assert!(game.station_upgrade(UpgradeId::Hull));
        assert!(game.station_upgrade(UpgradeId::Hull));
        assert_eq!(game.upgrade_block(UpgradeId::Hull), Some("МАКС. УРОВЕНЬ"));
        assert!(!game.station_upgrade(UpgradeId::Hull));
    }

    #[test]
    fn docking_requires_stopping_in_perron_zone() {
        let mut game = Game::new();
        game.start_run();
        game.run.pos = 3914.0; // зона перрона начинается с 3910 м
        game.run.speed = 0.5;
        mark_events_before(&mut game, 3914.0);
        game.update(1.0 / 60.0, &InputFrame::default());
        assert_eq!(game.screen, Screen::Station);
        assert_eq!(game.run.docked_at, Some(0));
        assert_eq!(game.run.next_station, 1);
        let coal0 = game.run.coal;
        assert!(coal0 > COAL_START);
        game.station_depart();
        assert_eq!(game.screen, Screen::Driving);
        assert!(game.run.docked_at.is_none());
    }

    #[test]
    fn missing_station_advances_target_and_hurts_morale() {
        let mut game = Game::new();
        game.start_run();
        game.run.pos = 4050.0;
        game.run.speed = 30.0;
        game.run.morale = 70.0;
        mark_events_before(&mut game, 4050.0);
        for _ in 0..40 {
            game.update(1.0 / 60.0, &InputFrame::default());
            if game.run.next_station > 0 {
                break;
            }
        }
        assert_eq!(game.run.next_station, 1);
        assert_eq!(game.run.missed_stations, 1);
        assert!(game.run.morale < 70.0);
    }

    #[test]
    fn final_overrun_and_victory() {
        let mut game = Game::new();
        game.start_run();
        game.run.next_station = 4;
        game.run.pos = 19925.0; // финальная зона торможения начинается с 19910 м
        game.run.speed = 50.0;
        mark_events_before(&mut game, 19925.0);
        game.update(1.0 / 60.0, &InputFrame::default());
        assert_eq!(
            game.run.outcome,
            Some(Outcome::Defeat(DefeatReason::FinalOverrun))
        );

        let mut game = Game::new();
        game.start_run();
        game.run.next_station = 4;
        game.run.pos = 19998.0;
        game.run.speed = 25.0;
        mark_events_before(&mut game, 19998.0);
        for _ in 0..30 {
            game.update(1.0 / 60.0, &InputFrame::default());
            if game.run.outcome.is_some() {
                break;
            }
        }
        assert_eq!(game.run.outcome, Some(Outcome::Victory));
        assert_eq!(game.screen, Screen::Outcome);
    }
}

#[cfg(test)]
mod simulation {
    use super::*;
    #[test]
    fn speed_and_time_are_independent_of_render_rate() {
        let mut reference = None;
        for fps in [15, 30, 60, 90, 120] {
            let mut g = Game::new();
            g.start_run();
            let drive = InputFrame { boost_key: true, ..Default::default() };
            g.run.fired_events = events::EVENTS.iter().map(|e| e.id).collect();
            for _ in 0..45 * fps { g.update(1.0 / fps as f32, &drive); }
            println!("{fps} FPS: {:.2}s, {:.2}m, {:.2} km/h", g.run.time, g.run.pos, g.run.speed);
            assert!((g.run.time - 45.0).abs() < 0.01);
            assert!(g.run.speed > 95.0);
            assert_eq!(*reference.get_or_insert(g.run.pos), g.run.pos);
            for (v, seconds) in [(36.0, 10), (72.0, 5)] {
                g.start_run();
                g.run.speed = v;
                g.run.cruise = Some(v);
                // Разрешаем регулятору установить тягу до начала отсчёта.
                for _ in 0..fps * 5 { g.update(1.0 / fps as f32, &InputFrame::default()); }
                let start = g.run.pos;
                for _ in 0..fps * seconds { g.update(1.0 / fps as f32, &InputFrame::default()); }
                assert!((g.run.pos - start - 100.0).abs() < 0.1);
            }
        }
    }

    #[test]
    fn cruise_cancellation_emergency_and_exhausted_fuel() {
        let mut g = Game::new();
        g.start_run();
        g.run.toggle_cruise();
        assert_eq!(g.run.cruise, Some(85.0));
        g.run.speed = 85.0;
        g.update(0.05, &InputFrame { brake_key: true, ..Default::default() });
        assert!(g.run.cruise.is_none());
        g.run.toggle_cruise();
        let normal = g.stopping_distance();
        g.run.emergency_stop();
        let emergency = g.stopping_distance();
        assert!(emergency < normal * 0.8 && g.run.cruise.is_none());
        for _ in 0..160 {
            g.update(0.05, &InputFrame::default());
            if !g.run.emergency { break; }
        }
        assert_eq!(g.run.speed, 0.0);
        assert!((g.run.pos - emergency).abs() < 2.0);
        g.start_run();
        g.run.coal = 0.0;
        g.run.pressure = 0.0;
        g.update(0.05, &InputFrame { boost_key: true, ..Default::default() });
        assert_eq!(g.run.outcome, Some(Outcome::Defeat(DefeatReason::Fuel)));
    }

    #[test]
    fn bridge_load_tail_damage_and_collapse() {
        let mut g = Game::new();
        g.start_run();
        let h = g.run.hazards[8].clone();
        g.run.pos = h.pos + h.len + 10.0;
        g.run.speed = h.limit + 5.0;
        g.step_hazards(15.0);
        assert!(matches!(g.ahead_info(), AheadInfo::OnBridge {..}));
        assert_eq!(g.run.hazards[8].over, 0.0);
        g.run.speed = h.limit + 23.0;
        g.step_hazards(0.1);
        assert_eq!(g.run.crashes, 0);
        g.step_hazards(3.0);
        assert_eq!(g.run.hazards[8].state, HazardState::Crashed);
        assert!(g.run.emergency && g.run.hull < 100.0 && g.run.outcome.is_none());
        g.start_run();
        g.run.pos = h.pos + 80.0;
        g.run.speed = 100.0;
        g.step_hazards(1.0);
        assert_eq!(g.run.hazards[8].state, HazardState::Collapsed);
        assert_eq!(g.run.outcome, Some(Outcome::Defeat(DefeatReason::Bridge)));
        assert_eq!(g.run.speed, 0.0);
    }
}
