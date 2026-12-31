//! Звуковая атмосфера FROSTLINE 09: LAST EXPRESS.
//!
//! Звуки созданы в gen_sfx.py, gen_ambience.py и gen_music.py
//! и вшиты в бинарник через `include_bytes!`. Загрузка и первый звук
//! выполняются строго после первого клика/тапа игрока — это обходит
//! WebAudio Autoplay Policy в мобильных и десктопных браузерах.

use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};

use std::future::{poll_fn, Future};
use std::task::Poll;

use crate::state::{AheadInfo, Game, Screen};

/// Короткие звуковые события, которые ставят UI и игровая логика.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Мягкий механический щелчок тумблера (кнопки пульта, выбор в событии).
    Click,
    /// Глубокий низкий гудок локомотива.
    Horn,
    /// Шипение сброса пара и треск метели.
    Steam,
    /// Глухой удар при таране ледяного завала.
    Impact,
    /// Перезвон колокольчиков для новогодних событий и финала.
    Chime,
    Strain,
    Radio(usize),
}

pub const CALLS: [(f32, &str); 3] = [
    (368.0, "Девятый, приём. Путь свободен."),
    (7440.0, "Мостовая на связи. Ждём вас."),
    (19320.0, "Купол на связи. Не выше сорока."),
];

#[derive(Default)]
struct Layer {
    sound: Option<Sound>,
    gain: f32,
}

impl Layer {
    fn set(&mut self, target: f32, dt: f32) {
        let Some(sound) = &self.sound else { return };
        let next = target.clamp(self.gain - 1.6 * dt, self.gain + 0.65 * dt);
        if (next - self.gain).abs() < 0.002 && next > 0.0 { return; }
        if self.gain == 0.0 {
            if next == 0.0 { return; }
            play_sound(sound, PlaySoundParams { looped: true, volume: next });
        } else if next == 0.0 {
            stop_sound(sound);
        } else {
            set_sound_volume(sound, next);
        }
        self.gain = next;
    }
}

pub struct Sfx {
    /// Пользователь уже сделал первый клик/тап — можно трогать WebAudio.
    pub unlocked: bool,
    music: Option<Sound>,
    music_gain: Option<f32>,
    effects_gain: f32,
    wheels: Option<Sound>,
    horn: Option<Sound>,
    steam: Option<Sound>,
    impact: Option<Sound>,
    click: Option<Sound>,
    chime: Option<Sound>,
    wind: Layer,
    drive: Layer,
    turbo: Layer,
    brakes: Layer,
    depot: Layer,
    span: Option<Sound>,
    strain: Option<Sound>,
    radio_ru: [Option<Sound>; 3],
    radio_en: [Option<Sound>; 3],
    radio_time: f32,
    /// Очередь звуков, накопленных до завершения загрузки.
    pending: Vec<Cue>,
    /// Доля периода до следующего стыка.
    wheel_t: f32,
}

impl Sfx {
    pub fn new() -> Self {
        Sfx {
            unlocked: false,
            music: None,
            music_gain: None,
            effects_gain: 0.0,
            wheels: None,
            horn: None,
            steam: None,
            impact: None,
            click: None,
            chime: None,
            wind: Layer::default(),
            drive: Layer::default(),
            turbo: Layer::default(),
            brakes: Layer::default(),
            depot: Layer::default(),
            span: None,
            strain: None,
            radio_ru: [None, None, None],
            radio_en: [None, None, None],
            radio_time: 0.0,
            pending: Vec::new(),
            wheel_t: 0.0,
        }
    }

    /// Инициализировать звук после первого жеста игрока и загрузить вшитые WAV.
    pub async fn unlock(&mut self) {
        if self.unlocked {
            return;
        }
        self.unlocked = true;
        // В браузере каждый вызов load_sound_from_bytes ждёт следующего кадра.
        // Запускаем декодирование всех дорожек сразу после одного жеста.
        let [ru_start, ru_station, ru_end] = &mut self.radio_ru;
        let [en_start, en_station, en_end] = &mut self.radio_en;
        let bank: [(&mut Option<Sound>, &'static [u8]); 20] = [
            (&mut self.wheels, include_bytes!("../assets/sfx/wheels.wav")),
            (&mut self.horn, include_bytes!("../assets/sfx/horn.wav")),
            (&mut self.steam, include_bytes!("../assets/sfx/steam.wav")),
            (&mut self.impact, include_bytes!("../assets/sfx/impact.wav")),
            (&mut self.click, include_bytes!("../assets/sfx/click.wav")),
            (&mut self.chime, include_bytes!("../assets/sfx/chime.wav")),
            (&mut self.wind.sound, include_bytes!("../assets/sfx/wind.wav")),
            (&mut self.drive.sound, include_bytes!("../assets/sfx/drive.wav")),
            (&mut self.turbo.sound, include_bytes!("../assets/sfx/turbo.wav")),
            (&mut self.brakes.sound, include_bytes!("../assets/sfx/brakes.wav")),
            (&mut self.depot.sound, include_bytes!("../assets/sfx/depot.wav")),
            (&mut self.span, include_bytes!("../assets/sfx/span.wav")),
            (&mut self.strain, include_bytes!("../assets/sfx/strain.wav")),
            (ru_start, include_bytes!("../assets/sfx/dispatch.wav")),
            (ru_station, include_bytes!("../assets/sfx/platform.wav")),
            (ru_end, include_bytes!("../assets/sfx/dome.wav")),
            (en_start, include_bytes!("../assets/sfx/dispatch_en.wav")),
            (en_station, include_bytes!("../assets/sfx/platform_en.wav")),
            (en_end, include_bytes!("../assets/sfx/dome_en.wav")),
            (&mut self.music, include_bytes!("../assets/sfx/pass.wav")),
        ];
        let mut jobs: Vec<_> = bank.into_iter()
            .map(|(slot, wav)| (slot, Box::pin(load_sound_from_bytes(wav))))
            .collect();
        let deadline = macroquad::time::get_time() + 4.0;
        poll_fn(|cx| {
            jobs.retain_mut(|(slot, job)| match job.as_mut().poll(cx) {
                Poll::Ready(result) => {
                    **slot = result.ok();
                    false
                }
                Poll::Pending => true,
            });
            if jobs.is_empty() || macroquad::time::get_time() > deadline {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }).await;
    }

    pub fn queue(&mut self, cue: Cue) {
        if self.pending.len() < 12 {
            self.pending.push(cue);
        }
    }

    /// Проиграть накопленные события (если звук включён).
    pub fn flush_pending(&mut self, game: &Game) {
        let gain = if game.sound_on {
            game.book.preferences.effects.min(5) as f32 / 5.0
        } else {
            0.0
        };
        if gain == 0.0 && self.effects_gain > 0.0 {
            for sound in [&self.click, &self.horn, &self.steam, &self.impact, &self.chime, &self.strain]
                .into_iter().chain(&self.radio_ru).chain(&self.radio_en)
                .flatten()
            {
                stop_sound(sound);
            }
            self.radio_time = 0.0;
            self.stop_wheels();
        }
        self.effects_gain = gain;
        for cue in self.pending.drain(..) {
            if gain == 0.0 {
                continue;
            }
            let (sound, volume) = match cue {
                Cue::Click => (&self.click, 0.70),
                Cue::Horn => (&self.horn, 0.92),
                Cue::Steam => (&self.steam, 0.78),
                Cue::Impact => (&self.impact, 0.88),
                Cue::Chime => (&self.chime, 0.82),
                Cue::Strain => (&self.strain, 0.74),
                Cue::Radio(i) => {
                    self.radio_time = 2.8;
                    let radio = if crate::i18n::ru() { &self.radio_ru } else { &self.radio_en };
                    (&radio[i], 0.93)
                }
            };
            if let Some(sound) = sound {
                play_sound(sound, PlaySoundParams { looped: false, volume: volume * gain });
            }
        }
    }

    // Одна петля на всю игру. При смене экранов сохраняем позицию воспроизведения.
    fn mix_music(&mut self, game: &Game, dt: f32) {
        let Some(track) = &self.music else { return };
        let level = if game.sound_on { game.book.preferences.music.min(5) } else { 0 };
        let target = level as f32 * match game.screen {
            Screen::Driving if self.radio_time > 0.0 => 0.025,
            Screen::Driving => 0.085,
            Screen::Paused => 0.045,
            _ => 0.13,
        };
        if self.music_gain.is_none() && target > 0.0 {
            play_sound(track, PlaySoundParams { looped: true, volume: 0.0 });
            self.music_gain = Some(0.0);
        }
        if let Some(gain) = &mut self.music_gain {
            let step = dt * if target > *gain { 0.55 } else { 2.5 };
            let next = target.clamp(*gain - step, *gain + step);
            if next != *gain {
                set_sound_volume(track, next);
                *gain = next;
            }
        }
    }

    fn stop_wheels(&mut self) {
        for sound in [&self.wheels, &self.span].into_iter().flatten() {
            stop_sound(sound);
        }
        self.wheel_t = 0.0;
    }

    /// Нагрузка двигателя зависит от тяги и уклона. Тормозные колодки
    /// слышны только в движении, а на мосту к стуку добавляется звон пролёта.
    pub fn update(&mut self, game: &Game, dt: f32) {
        self.radio_time = (self.radio_time - dt).max(0.0);
        self.mix_music(game, dt);
        let run = &game.run;
        let driving = game.screen == Screen::Driving
            && game.book.page == crate::voyage::Page::None
            && run.active_event.is_none()
            && run.outcome.is_none()
            && run.clearing.is_none();
        let gain = self.effects_gain * if self.radio_time > 0.0 { 0.35 } else { 1.0 };
        let moving = if driving { gain } else { 0.0 };
        let station = if game.screen == Screen::Station { gain } else { 0.0 };
        let speed = run.speed.max(0.0);
        let cruise = (speed / 135.0).min(1.0);
        let load = (run.throttle * (0.85 + 5.0 * game.track.grade(run.pos))).clamp(0.0, 1.0);
        let snow = if run.cryo_time > 0.0 { 1.0 } else { run.front().snow };
        let wind = moving * (0.04 + 0.29 * snow + 0.12 * cruise) + station * 0.075;
        let high = (0.7 * cruise + 0.45 * load).clamp(0.0, 1.0);
        self.wind.set(wind, dt);
        self.drive.set(moving * (0.055 + 0.12 * load) * (1.0 - 0.65 * high), dt);
        self.turbo.set(moving * high * (0.07 + 0.12 * load), dt);
        self.brakes.set(moving * run.brake * (speed / 12.0).min(1.0) * (0.12 + 0.13 * cruise), dt);
        self.depot.set(station * 0.20, dt);

        if moving == 0.0 || speed < 1.5 {
            self.wheel_t = 0.0;
            return;
        }
        // Одна пара ударов примерно каждые 10 метров. Не обрываем
        // послезвучие на коротких интервалах, сохраняем дробную фазу.
        self.wheel_t -= dt * (0.38 + speed / 36.0);
        if self.wheel_t <= 0.0 {
            self.wheel_t += 1.0;
            let bridge = matches!(game.ahead_info(), AheadInfo::OnBridge { .. });
            let level = moving * (0.11 + 0.29 * cruise.sqrt());
            if let Some(wheels) = &self.wheels {
                play_sound(wheels, PlaySoundParams {
                    looped: false,
                    volume: level * if bridge { 0.6 } else { 1.0 },
                });
            }
            if bridge {
                if let Some(span) = &self.span {
                    play_sound(span, PlaySoundParams { looped: false, volume: level });
                }
            }
        }
    }
}
