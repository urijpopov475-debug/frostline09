//! Отказы, управление и расчёт тормозного пути.
use crate::state::{Game, Run, Screen, REPAIR_AMOUNT, REPAIR_COST};

#[derive(Clone, Copy)]
pub enum Fault {
    Engine,
    Brakes,
    Boiler,
    Coach,
    Freight,
}

impl Fault {
    pub const ALL: [Self; 5] = [Self::Engine, Self::Brakes, Self::Boiler, Self::Coach, Self::Freight];

    pub fn label(self) -> &'static str {
        match self {
            Self::Engine => "Двигатель",
            Self::Brakes => "Тормоза",
            Self::Boiler => "Котельный вагон",
            Self::Coach => "Жилой вагон",
            Self::Freight => "Угольный вагон",
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Self::Engine => "Тяга ниже на 14%",
            Self::Brakes => "Торможение слабее на 20%",
            Self::Boiler => "Набор давления медленнее на 12%",
            Self::Coach => "Потери тепла выше на 15%",
            Self::Freight => "Расход угля выше на 12%",
        }
    }
}

impl Run {
    pub fn broken(&self, part: Fault) -> bool {
        self.faults[part as usize]
    }

    pub fn faults_count(&self) -> usize {
        self.faults.iter().filter(|&&broken| broken).count()
    }

    pub fn impact(&mut self, part: Fault, hazard: usize) -> Fault {
        let car = [Fault::Boiler, Fault::Coach, Fault::Freight]
            [(hazard / 2 + self.leg_seed() as usize % 3) % 3];
        self.faults[part as usize] = true;
        self.faults[car as usize] = true;
        car
    }

    fn brake_force(&self) -> f32 {
        let force = if self.crew == 2 { 14.4 } else { 12.0 };
        if self.broken(Fault::Brakes) { force * 0.8 } else { force }
    }

    pub fn update_pedals(&mut self, dt: f32, thrust: bool, braking: bool) {
        self.brake = pedal(self.brake, braking, 9.0, dt);
        self.throttle = if braking { 0.0 } else { pedal(self.throttle, thrust, 6.5, dt) };
    }

    pub fn move_train(&mut self, grade: f32, pressure: f32, dt: f32) {
        let power = 8.4 * self.engine_mult() * (0.35 + 0.65 * pressure) * self.throttle;
        let force = power - self.brake_force() * self.brake;
        self.speed = velocity(self.speed, grade, force, dt);
        self.pos += self.speed * dt / 3.6;
    }
}

// Одинаковое время отклика при разной частоте кадров. В начале хода
// клапан открывается быстро, у предела изменение давления замедляется.
fn pedal(value: f32, pressed: bool, rate: f32, dt: f32) -> f32 {
    let target = if pressed { 1.0 } else { 0.0 };
    let rate = if pressed { rate } else { 10.0 };
    let next = target + (value - target) * (-rate * dt).exp();
    if (target - next).abs() < 0.015 { target } else { next }
}

fn velocity(speed: f32, grade: f32, force: f32, dt: f32) -> f32 {
    let drag = if speed > 0.05 { 0.00125 * speed * speed + 0.016 * speed + 0.12 } else { 0.0 };
    (speed + (force - grade * 32.5 - drag) * dt).max(0.0)
}

impl Game {
    /// Прогноз полного торможения с текущего положения, без будущих столкновений.
    pub fn stopping_distance(&self) -> f32 {
        let r = &self.run;
        let (mut speed, mut brake, mut distance) = (r.speed, r.brake, 0.0);
        let force = r.brake_force();
        const DT: f32 = 0.05;
        for _ in 0..320 {
            if speed < 0.05 { break; }
            brake = pedal(brake, true, 9.0, DT);
            let grade = self.track.grade(r.pos + distance);
            let next = velocity(speed, grade, -force * brake, DT);
            distance += (speed + next) * (DT / 7.2);
            speed = next;
        }
        distance
    }

    pub fn repair_part(&mut self, part: Fault) -> bool {
        let r = &mut self.run;
        if self.screen != Screen::Station || !r.broken(part) || r.parts < REPAIR_COST {
            return false;
        }
        r.parts -= REPAIR_COST;
        r.faults[part as usize] = false;
        r.hull = (r.hull + REPAIR_AMOUNT).min(r.max_hull());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{self, EVENTS};
    use crate::state::{AheadInfo, HazardKind, InputFrame, Outcome, UpgradeId};
    use crate::voyage::{daily_seed, Page};

    #[test]
    fn prediction_tracks_motion_and_brake_repair() {
        let mut game = Game::new();
        for crew in [0, 2] {
            for pos in [0.0, 120.0, 305.0] {
                game.start_run();
                game.run.pos = pos;
                // Начинаем проверку на свободном участке с уже пройденными событиями.
                game.run.fired_events = EVENTS.iter().filter(|ev| ev.trigger_m < pos)
                    .map(|ev| ev.id).collect();
                game.run.crew = crew;
                game.run.speed = 63.0;
                game.run.throttle = 1.0;
                let normal = game.stopping_distance();
                game.run.impact(Fault::Brakes, 1);
                let estimate = game.stopping_distance();
                assert!(estimate > normal);
                for _ in 0..600 {
                    game.update(1.0/60.0, &InputFrame { boost_key: true, brake_key: true, ..Default::default() });
                    if game.run.speed < 0.05 { break; }
                }
                assert!((game.run.pos - pos - estimate).abs() < 1.0, "pos {pos}, estimated {estimate}, end {}", game.run.pos);
                assert_eq!(game.run.throttle, 0.0);
                assert!(!game.repair_part(Fault::Brakes));
                game.screen = Screen::Station;
                let parts = game.run.parts;
                assert!(game.repair_part(Fault::Brakes));
                assert!(!game.repair_part(Fault::Brakes));
                assert_eq!(game.run.parts, parts - 1.0);
                assert_eq!(game.run.faults_count(), 1);
            }
        }
    }

    #[test]
    fn daily_layout_keeps_all_stories_outside_hazards() {
        let mut seen = [false; 45];
        let mut game = Game::new();
        for day in 20000..20256 {
            let seed = daily_seed(day);
            assert_ne!(seed, daily_seed(day + 1));
            game.book.retry_seed = Some(seed);
            game.launch();
            let r = &game.run;
            assert_eq!(r.plan, events::leg_plan(seed));
            let mut last = -300.0;
            for &i in &r.plan {
                let at = events::marker(r, i);
                seen[i] = true;
                assert!(at - last >= 250.0, "adjacent events at {last} and {at}");
                assert!(r.hazards.iter().all(|h| {
                    let freight = h.kind == HazardKind::Bridge && matches!(h.pos as u32 / 1000, 1 | 3);
                    at < h.pos || at > h.pos + h.len + if freight {48.0} else {0.0}
                }), "conflict at {at}");
                last = at;
            }
        }
        assert!(seen.into_iter().all(|yes| yes));
    }

    #[test]
    fn routes_can_finish_on_each_difficulty() {
        // Водитель держит 46 км/ч, снижает скорость перед мостами и завалами,
        // останавливается у перронов и пользуется только штатными действиями.
        for level in 0..3 {
            let mut min_heat = 100.0_f32;
            for day in 20000..20012 {
                let mut g = Game::new();
                g.book.preferences.difficulty = level;
                g.book.preferences.tutorial = false;
                g.book.retry_seed = Some(daily_seed(day));
                g.launch();
                for _ in 0..18000 {
                    if g.screen == Screen::Outcome { break; }
                    if g.screen == Screen::Station {
                        g.station_upgrade(UpgradeId::Insulation);
                        while g.run.heat < 72.0 && g.station_warm() {}
                        g.station_depart();
                    }
                    if g.book.page == Page::Fork { g.take_branch(day % 2 == 1); }
                    if let Some(i) = g.run.active_event {
                        assert!((0..EVENTS[i].choices.len()).any(|j| g.apply_event_choice(j)));
                    }
                    let target = match g.ahead_info() {
                        AheadInfo::Station { dist, .. } if dist < 40.0 + g.stopping_distance() => 0.0,
                        AheadInfo::Ice { dist } if dist < 55.0 => 32.0,
                        AheadInfo::Bridge { dist, limit } if dist < 52.0 => limit - 2.0,
                        AheadInfo::OnBridge { limit, .. } => limit - 2.0,
                        AheadInfo::Dome { dist } if dist < 160.0 => 36.0,
                        _ => 46.0,
                    };
                    let input = InputFrame {
                        boost_key: g.run.speed < target,
                        brake_key: target == 0.0 || g.run.speed > target + 1.0,
                        ..Default::default()
                    };
                    g.update(0.05, &input);
                    min_heat = min_heat.min(g.run.heat);
                }
                assert_eq!(g.run.outcome, Some(Outcome::Victory), "day {day} level {level} at {} m, heat {}, coal {}", g.run.pos, g.run.heat, g.run.coal);
                assert_eq!(g.run.stations_docked, 4);
                assert_eq!(g.run.crashes, 0);
                assert!(g.book.log.has_loco(3) && g.book.log.has_loco(4));
                assert!(g.book.log.has_paint(1));
                assert!(g.book.saved.is_none());
            }
            println!("difficulty {level}, minimum heat {min_heat:.1}");
        }
    }
}
