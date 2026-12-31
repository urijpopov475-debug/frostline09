//! Рейсы, маршрутные листы и локальный журнал.
use crate::events::{self, EVENTS};
use crate::state::*;
use serde::{Deserialize, Deserializer, Serialize};

const SAVE: &str = "frostline.v1.run";
const LOG: &str = "frostline.v1.log";
const PREF: &str = "frostline.v1.settings";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    None,
    Depot,
    Settings,
    History,
    Fork,
    Workshop,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Preferences {
    pub difficulty: u8,
    pub loco: u8,
    pub crew: u8,
    pub endless: bool,
    pub daily: bool,
    pub paint: u8,
    pub tutorial: bool,
    pub music: u8,
    pub effects: u8,
    pub vibration: bool,
    pub auto: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            difficulty: 1, loco: 0, crew: 0, endless: false, daily: false, paint: 0, tutorial: true,
            music: 2, effects: 4, vibration: true, auto: storage_get("frostline.gfx").is_none(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub distance: u32,
    pub time: u32,
    pub seed: u32,
    pub label: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Log {
    pub count: u32,
    pub meters: u64,
    pub badges: u32,
    pub recent: Vec<Entry>,
}

pub const BADGES: [(&str, &str); 8] = [
    ("На перроне", "Первая остановка открывает окраску «Сигнал»"),
    ("Мастерская", "Узел 3-го уровня открывает окраску «Иней»"),
    ("Четыре огня", "Все станции за этап открывают «Борей»"),
    ("За воротами", "Победа открывает локомотив «Кедр»"),
    ("Бережный ход", "Дойти до Купола без аварий на мостах"),
    ("Ледокол", "Победить на высокой сложности"),
    ("Вторая смена", "Начать второй бесконечный этап"),
    ("Путевой обходчик", "Пройти в сумме 20 км в завершённых рейсах"),
];

#[derive(Default)]
pub struct Book {
    pub page: Page,
    pub preferences: Preferences,
    pub log: Log,
    pub saved: Option<Run>,
    pub retry_seed: Option<u32>,
    pub depot_hint: Option<&'static str>,
    pub save_timer: f32,
    pub new_badges: u32,
    pub storage_error: bool,
}

fn load<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    let data = storage_get(key)?;
    if data.len() > 64000 { return None; }
    serde_json::from_str(&data).ok()
}

pub fn read_fired<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<&'static str>, D::Error> {
    Vec::<String>::deserialize(d)?.iter().map(|id| {
        EVENTS.iter().find(|event| event.id == id).map(|e| e.id)
            .ok_or_else(|| serde::de::Error::custom("Неизвестное событие"))
    }).collect()
}

impl Book {
    pub fn load() -> Self {
        let mut preferences = load::<Preferences>(PREF).unwrap_or_default();
        let log = load::<Log>(LOG).unwrap_or_default();
        if !log.has_loco(preferences.loco) { preferences.loco = 0; }
        if !log.has_paint(preferences.paint) { preferences.paint = 0; }
        preferences.crew = preferences.crew.min(2);
        preferences.difficulty = preferences.difficulty.min(2);
        preferences.music = preferences.music.min(5);
        preferences.effects = preferences.effects.min(5);
        Self {
            preferences,
            log,
            saved: load::<Run>(SAVE).filter(Run::valid).map(Run::migrate),
            ..Self::default()
        }
    }

    pub fn persist_preferences(&self) {
        if let Ok(encoded) = serde_json::to_string(&self.preferences) {
            storage_set(PREF, &encoded);
        }
    }
}

impl Log {
    pub fn has_loco(&self, model: u8) -> bool {
        match model {
            0..=2 => true,
            3 => self.badges & (1 << 2) != 0,
            4 => self.badges & (1 << 3) != 0,
            _ => false,
        }
    }

    pub fn has_paint(&self, paint: u8) -> bool {
        match paint {
            0 => true,
            1 => self.badges & 1 != 0,
            2 => self.badges & (1 << 1) != 0,
            _ => false,
        }
    }
}

/// Метка дня по UTC одинакова для всех часовых поясов и не требует сервера.
pub fn daily_seed(day: u32) -> u32 {
    day.wrapping_mul(0x9e37_79b9).rotate_left(13).max(1)
}

impl Run {
    fn valid(&self) -> bool {
        self.route_version <= 2 && self.loco < 5 && self.paint < 3 && self.crew < 3 && self.difficulty < 3 && self.lesson <= 4
            && self.leg_stations as usize <= self.next_station && self.next_station <= 4 && self.docked_at.is_none_or(|i| i < 4 && i + 1 == self.next_station)
            && self.active_event.is_none_or(|i| self.plan.contains(&i))
            && matches!(self.plan.len(), 10 | 15) && self.plan.iter().all(|&i| i < EVENTS.len())
            && self.fired_events.len() <= 15 && self.hazards.len() == 10
            && self.laps < 1_000_000 && self.crashes < 10_000_000
            && self.stations_docked <= 4 * (self.laps + 1) && self.missed_stations <= 4 * (self.laps + 1)
            && (0.0..=TRACK_END).contains(&self.pos) && (0.0..=300.0).contains(&self.speed)
            && UPGRADE_ORDER.iter().all(|&id| self.upgrade_level(id) <= upgrade_def(id).max_level)
    }

    pub fn distance(&self) -> f32 {
        self.laps as f32 * TRACK_END + self.pos.min(TRACK_END)
    }

    pub fn leg_seed(&self) -> u32 {
        self.seed.wrapping_add(self.laps.wrapping_mul(0x9E3779B9))
    }

    fn generate_leg(&mut self) {
        let seed = self.leg_seed();
        self.plan = events::leg_plan(seed);
        self.route_hazards();
        self.branches = [0; 2];
        self.fired_events.clear();
        self.next_station = 0;
        self.leg_stations = 0;
        self.pos = 0.0;
        self.remainder = 0.0;
    }

    fn route_hazards(&mut self) {
        let seed = self.leg_seed();
        self.hazards = build_hazards();
        // Сдвиги ограничены, чтобы сохранить дистанцию торможения до перрона.
        let mut n = seed;
        for h in &mut self.hazards {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            let offset = (n >> 16) % 141;
            h.pos += offset as f32 - 70.0;
            if h.kind == HazardKind::Bridge {
                if h.pos > 16000.0 && seed % 5 == 1 { h.limit = 35.0; }
                h.limit += [6.0, 0.0, -4.0][self.difficulty as usize];
                h.limit -= self.laps.min(5) as f32;
            }
        }
    }

    // Размер старого участка — 5 км. Не выдаём повторно награды за
    // станции и ветки. Учитываем незавершённую расчистку и окно события.
    fn migrate(mut self) -> Self {
        if self.route_version == 2 { return self; }
        self.route_version = 2;
        let old = std::mem::take(&mut self.hazards);
        let old_pos = self.pos;
        let station = STATION_POS[self.next_station];
        let delta = old_pos - station * 0.25;
        self.pos = if (-ZONE_BEFORE..=ZONE_AFTER).contains(&delta) {
            (station + delta).min(TRACK_END)
        } else { (old_pos * 4.0).min(TRACK_END) };
        if let Some(i) = self.docked_at { self.pos = STATION_POS[i]; }
        let clearing = self.clearing.is_some();
        self.route_hazards();
        for i in 0..2 {
            if self.branches[i] != 0 { self.apply_branch(i, self.branches[i] == 2); }
        }
        for (prev, h) in old.iter().zip(&mut self.hazards) {
            if clearing && h.kind == HazardKind::IceDrift && prev.state == HazardState::Active
                && (prev.pos - 1.0..=prev.pos + prev.len).contains(&old_pos) {
                self.pos = h.pos;
            } else if prev.state != HazardState::Active {
                h.state = prev.state;
            } else if h.pos + h.len < self.pos || prev.pos + prev.len < old_pos {
                h.state = HazardState::Cleared;
            }
        }
        self
    }

    fn apply_branch(&mut self, i: usize, freight: bool) {
        let start = 4000.0 + i as f32 * 8000.0;
        // Грузовая ветка ведёт через более длинный мост. На обходе нет завала.
        for h in &mut self.hazards {
            if h.pos < start || h.pos >= start + 4000.0 { continue; }
            match (freight, h.kind) {
                (false, HazardKind::IceDrift) => h.state = HazardState::Cleared,
                (true, HazardKind::Bridge) => {
                    h.limit -= 5.0;
                    h.len += 48.0;
                }
                _ => {}
            }
        }
    }

    pub fn fork(&self) -> Option<usize> {
        if self.seed == 0 || self.active_event.is_some() || self.clearing.is_some() { return None; }
        [4400.0, 12400.0].iter().enumerate()
            .position(|(i, &m)| self.pos >= m && self.branches[i] == 0)
    }

    pub fn ending(&self) -> (&'static str, &'static str) {
        match self.outcome {
            Some(Outcome::Victory) if self.stations_docked == 4 && self.morale >= 60.0 =>
                ("ОТКРЫТАЯ ЛИНИЯ", "На всех четырёх станциях горят сигналы. Из Купола уже выходит встречный состав. Впервые за зиму линия работает в обе стороны."),
            Some(Outcome::Victory) if self.engineers > 0 =>
                ("НОВАЯ СМЕНА", "Спасённые инженеры запустили резервный генератор. Пока поезд остывает в депо, на окраине Купола загораются окна."),
            Some(Outcome::Victory) if self.hull < 30.0 =>
                ("ПОСЛЕДНИЙ ХОД", "За воротами лопнула рама. Дальше поезд не пойдёт, но все добрались. На перроне экипаж встречает рассвет."),
            other => {
                let result = other.unwrap_or(Outcome::Defeat(DefeatReason::Hull));
                (result.title(), result.body())
            }
        }
    }
}

impl Game {
    pub fn launch(&mut self) {
        let p = self.book.preferences.clone();
        let seed = self.book.retry_seed.take().unwrap_or_else(|| {
            if p.daily { daily_seed(crate::utc_day()) } else { self.route_seed() }
        });
        self.start_run();
        self.book.page = Page::None;
        self.book.new_badges = 0;
        let r = &mut self.run;
        r.seed = seed;
        r.loco = p.loco;
        r.paint = p.paint;
        r.crew = p.crew;
        r.difficulty = p.difficulty;
        r.endless = p.endless && !p.daily;
        r.lesson = u8::from(p.tutorial);
        r.hull = r.max_hull();
        if r.crew == 0 { r.parts += 2.0; }
        if r.difficulty == 0 {
            r.coal += 18.0;
            r.heat += 18.0;
        }
        if r.difficulty == 2 {
            r.coal -= 8.0;
            r.heat -= 4.0;
        }
        r.generate_leg();
        self.wind_seed = seed;
        self.track = Track::from_seed(seed);
        self.book.preferences.tutorial = false;
        self.book.persist_preferences();
        // Первый контрольный снимок записывает основной цикл при смене экрана.
    }

    pub fn continue_trip(&mut self) {
        let Some(run) = self.book.saved.clone() else { return };
        self.wind_seed = run.leg_seed();
        self.track = Track::from_seed(self.wind_seed);
        self.run = run;
        self.screen = if self.run.docked_at.is_some() { Screen::Station } else { Screen::Driving };
        self.book.page = if self.run.fork().is_some() { Page::Fork } else { Page::None };
        self.toast = None;
        self.book.save_timer = 0.0;
    }

    pub fn next_leg(&mut self) {
        let r = &mut self.run;
        r.laps += 1;
        r.generate_leg();
        r.coal = (r.coal + 28.0).min(COAL_MAX);
        r.heat = (r.heat + 24.0).min(HEAT_MAX);
        r.morale = (r.morale + 10.0).min(MORALE_MAX);
        self.wind_seed = r.leg_seed();
        self.track = Track::from_seed(self.wind_seed);
        let stage = r.laps + 1;
        self.toast(crate::i18n::loc!("ЭТАП {}", "LEG {}", stage), "Запасы пополнены. На новом участке холоднее.", Tone::Brass);
    }

    pub fn take_branch(&mut self, freight: bool) {
        let Some(i) = self.run.fork() else { return };
        let r = &mut self.run;
        r.branches[i] = if freight { 2 } else { 1 };
        r.apply_branch(i, freight);
        if freight {
            r.coal = (r.coal + 16.0).min(COAL_MAX);
            r.parts = (r.parts + 2.0).min(PARTS_MAX);
        }
        self.book.page = Page::None;
        self.toast(if freight { "ГРУЗОВАЯ ВЕТКА" } else { "ОБХОД" },
            if freight { "Припасы на борту. Следи за лимитом на мосту." } else { "До следующей станции путь расчищен." }, Tone::Frost);
    }

    pub fn guide(&mut self, input: &InputFrame) {
        if self.screen != Screen::Driving { return; }
        if self.run.fork().is_some() {
            self.book.page = Page::Fork;
            return;
        }
        let r = &mut self.run;
        match r.lesson {
            1 if r.speed >= 20.0 => r.lesson = 2,
            2 if (input.brake_key || self.pedal_brake) && r.speed < 12.0 => r.lesson = 3,
            2 if r.pos > 190.0 => r.lesson = 3,
            3 if r.pos >= 360.0 => r.lesson = 4,
            4 if r.next_station > 0 => r.lesson = 0,
            _ => {}
        }
    }

    fn unlock(&mut self, arrived: bool) {
        let r = &self.run;
        let conditions = [
            r.stations_docked > 0,
            UPGRADE_ORDER.iter().any(|&id| r.upgrade_level(id) >= 3),
            r.leg_stations == 4,
            arrived,
            arrived && r.crashes == 0,
            arrived && r.difficulty == 2,
            r.laps > 0,
            self.book.log.meters >= 20_000,
        ];
        let before = self.book.log.badges;
        for (i, &yes) in conditions.iter().enumerate() {
            if yes { self.book.log.badges |= 1 << i; }
        }
        self.book.new_badges |= self.book.log.badges & !before;
        if arrived || self.screen == Screen::Outcome || before != self.book.log.badges {
            storage_set(LOG, &serde_json::to_string(&self.book.log).unwrap());
        }
    }

    pub fn record_finish(&mut self, outcome: Outcome) {
        let log = &mut self.book.log;
        let distance = self.run.distance() as u32;
        log.count = log.count.saturating_add(1);
        log.meters = log.meters.saturating_add(distance as u64);
        log.recent.insert(0, Entry {
            distance, time: self.run.time as u32, seed: self.run.seed, label: self.run.ending().0.into(),
        });
        log.recent.truncate(5);
        self.unlock(outcome.is_victory());
        self.book.saved = None;
        storage_set(SAVE, "");
    }

    pub fn checkpoint(&mut self) {
        if !matches!(self.screen, Screen::Driving | Screen::Station | Screen::Paused)
            || self.run.outcome.is_some() || self.run.seed == 0 { return; }
        self.unlock(false);
        let encoded = serde_json::to_string(&self.run).unwrap();
        storage_set(SAVE, &encoded);
        self.book.storage_error = !cfg!(test) && storage_get(SAVE).as_ref() != Some(&encoded);
        self.book.saved = Some(self.run.clone());
        self.book.save_timer = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip() -> Game {
        let mut game = Game::new();
        game.book.retry_seed = Some(100);
        game.book.preferences.tutorial = false;
        game.launch();
        game
    }

    fn restore(game: &mut Game) {
        game.go_menu();
        let data = serde_json::to_string(game.book.saved.as_ref().unwrap()).unwrap();
        let run: Run = serde_json::from_str(&data).unwrap();
        assert!(run.valid());
        game.book.saved = Some(run);
        game.continue_trip();
    }

    #[test]
    fn legacy_checkpoint_and_new_damage_round_trip() {
        let mut g = trip();
        g.run.plan = events::event_plan(g.run.seed);
        let first = g.run.plan[0];
        g.run.pos = EVENTS[first].trigger_m;
        g.update(0.016, &InputFrame::default());
        let mut old = serde_json::to_value(&g.run).unwrap();
        for field in ["paint", "faults", "leg_stations"] {
            old.as_object_mut().unwrap().remove(field);
        }
        let restored: Run = serde_json::from_value(old).unwrap();
        assert!(restored.valid());
        assert_eq!(restored.faults_count(), 0);
        assert_eq!(restored.active_event, Some(first));
        assert_eq!(restored.plan.len(), 15);
        g.run.paint = 2;
        g.run.loco = 4;
        g.run.impact(crate::consist::Fault::Engine, 4);
        restore(&mut g);
        assert_eq!((g.run.paint, g.run.loco, g.run.faults_count()), (2, 4, 2));
        let pref: Preferences = serde_json::from_str(r#"{"loco":2,"crew":1,"tutorial":false}"#).unwrap();
        assert!(!pref.daily && !pref.tutorial && pref.paint == 0 && pref.loco == 2);
    }

    #[test]
    fn version_11_migrates_once_without_replaying_rewards() {
        let mut g = trip();
        g.run.next_station = 1;
        g.run.branches = [2,0];
        g.run.pos = 1550.0;
        g.run.hazards[0].state = HazardState::Cleared;
        g.run.hazards[1].state = HazardState::Crashed;
        let mut data = serde_json::to_value(&g.run).unwrap();
        for field in ["route_version","emergency","cruise"] {
            data.as_object_mut().unwrap().remove(field);
        }
        let old: Run = serde_json::from_value(data).unwrap();
        assert!(old.valid());
        let mut at_station = old.clone();
        at_station.pos = 2020.0;
        assert_eq!(at_station.migrate().pos,8020.0);
        let updated = old.migrate().migrate();
        assert!(updated.valid());
        assert_eq!(updated.pos,6200.0);
        assert_eq!(updated.coal,g.run.coal);
        assert_eq!(updated.hazards[1].state,HazardState::Crashed);
        assert_eq!(updated.hazards[3].len,303.0);
        assert_eq!(updated.plan,g.run.plan);
    }

    #[test]
    fn event_and_platform_resume_once() {
        let mut g = trip();
        let first = g.run.plan[0];
        g.run.pos = events::marker(&g.run, first);
        g.update(0.016, &InputFrame::default());
        restore(&mut g);
        assert_eq!(g.run.active_event, Some(first));
        assert!((0..EVENTS[first].choices.len()).any(|i| g.apply_event_choice(i)));
        restore(&mut g);
        assert!(events::poll(&mut g.run).is_none());
        g.run.pos = 4000.0;
        g.run.fired_events = g.run.plan.iter().map(|&i| EVENTS[i].id).collect();
        g.update(0.016, &InputFrame::default());
        restore(&mut g);
        assert_eq!(g.screen, Screen::Station);
        assert_eq!(g.run.docked_at, Some(0));
        assert_eq!(g.run.leg_stations, 1);
    }

    #[test]
    fn branch_survives_reload_and_resets_next_leg() {
        let mut g = trip();
        g.run.endless = true;
        g.run.pos = 4400.0;
        g.run.next_station = 1;
        restore(&mut g);
        assert!(g.book.page == Page::Fork);
        let coal = g.run.coal;
        g.take_branch(true);
        restore(&mut g);
        g.take_branch(true);
        assert_eq!(g.run.coal, coal + 16.0);
        assert_eq!(g.run.branches, [2, 0]);
        g.next_leg();
        restore(&mut g);
        assert_eq!(g.run.distance(), TRACK_END);
        assert_eq!(g.run.branches, [0, 0]);
        assert_eq!(g.run.plan, events::leg_plan(g.run.leg_seed()));
        assert_eq!(g.run.leg_stations, 0);
        assert_ne!(g.book.log.badges & (1 << 6), 0);
    }
}
