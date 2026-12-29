//! Звуковая атмосфера FROSTLINE 09: LAST EXPRESS.
//!
//! Все WAV-файлы (16-bit PCM, 22050 Hz) сгенерированы `scripts/gen_sfx.py`
//! и вшиты в бинарник через `include_bytes!`. Загрузка и первый звук
//! выполняются строго после первого клика/тапа игрока — это обходит
//! WebAudio Autoplay Policy в мобильных и десктопных браузерах.

use macroquad::audio::{
    load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams, Sound,
};

use crate::state::{Game, Screen};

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
}

pub struct Sfx {
    /// Пользователь уже сделал первый клик/тап — можно трогать WebAudio.
    pub unlocked: bool,
    loaded: bool,
    wheels: Option<Sound>,
    horn: Option<Sound>,
    steam: Option<Sound>,
    impact: Option<Sound>,
    click: Option<Sound>,
    chime: Option<Sound>,
    /// Очередь звуков, накопленных до завершения загрузки.
    pending: Vec<Cue>,
    /// Таймер до следующего «перезапуска» цикла колёс (темп зависит от скорости).
    wheel_t: f32,
    /// Играет ли сейчас фоновый цикл колёс.
    wheel_active: bool,
}

impl Sfx {
    pub fn new() -> Self {
        Sfx {
            unlocked: false,
            loaded: false,
            wheels: None,
            horn: None,
            steam: None,
            impact: None,
            click: None,
            chime: None,
            pending: Vec::new(),
            wheel_t: 0.0,
            wheel_active: false,
        }
    }

    /// Инициализировать звук после первого жеста игрока и загрузить вшитые WAV.
    pub async fn unlock(&mut self) {
        if self.unlocked {
            return;
        }
        self.unlocked = true;
        self.loaded = true;
        self.wheels = load_sound_from_bytes(include_bytes!("../assets/sfx/wheels.wav"))
            .await
            .ok();
        self.horn = load_sound_from_bytes(include_bytes!("../assets/sfx/horn.wav"))
            .await
            .ok();
        self.steam = load_sound_from_bytes(include_bytes!("../assets/sfx/steam.wav"))
            .await
            .ok();
        self.impact = load_sound_from_bytes(include_bytes!("../assets/sfx/impact.wav"))
            .await
            .ok();
        self.click = load_sound_from_bytes(include_bytes!("../assets/sfx/click.wav"))
            .await
            .ok();
        self.chime = load_sound_from_bytes(include_bytes!("../assets/sfx/chime.wav"))
            .await
            .ok();
    }

    pub fn queue(&mut self, cue: Cue) {
        if self.pending.len() < 12 {
            self.pending.push(cue);
        }
    }

    /// Проиграть накопленные события (если звук включён).
    pub fn flush_pending(&mut self, enabled: bool) {
        let cues = std::mem::take(&mut self.pending);
        if !enabled {
            return;
        }
        for cue in cues {
            self.play(cue, true);
        }
    }

    pub fn play(&mut self, cue: Cue, enabled: bool) {
        if !enabled || !self.loaded {
            return;
        }
        let (sound, volume) = match cue {
            Cue::Click => (&self.click, 0.70),
            Cue::Horn => (&self.horn, 0.92),
            Cue::Steam => (&self.steam, 0.78),
            Cue::Impact => (&self.impact, 0.88),
            Cue::Chime => (&self.chime, 0.82),
        };
        if let Some(s) = sound {
            play_sound(
                s,
                PlaySoundParams {
                    looped: false,
                    volume,
                },
            );
        }
    }

    fn stop_wheels(&mut self) {
        if self.wheel_active {
            if let Some(s) = &self.wheels {
                stop_sound(s);
            }
            self.wheel_active = false;
        }
        self.wheel_t = 0.0;
    }

    /// Каждый кадр: фоновый стук колёс, темп и громкость зависят от скорости.
    pub fn update(&mut self, game: &Game, dt: f32) {
        if !self.loaded || !game.sound_on {
            self.stop_wheels();
            return;
        }
        let driving = game.screen == Screen::Driving
            && game.run.active_event.is_none()
            && game.run.outcome.is_none()
            && game.run.clearing.is_none();
        let speed = game.run.speed.max(0.0);
        if driving && speed > 1.5 {
            let speed01 = (speed / 80.0).clamp(0.0, 1.0);
            // Цикл wheels.wav длится 0.60 с и заканчивается тишиной: на малом ходу
            // он звучит как есть, на высокой скорости перезапускается чаще.
            let interval = 0.60 - 0.34 * speed01;
            let volume = (0.09 + 0.31 * speed01) * (0.78 + 0.22 * game.run.throttle);
            if !self.wheel_active {
                self.wheel_active = true;
                self.wheel_t = interval;
                if let Some(s) = &self.wheels {
                    play_sound(
                        s,
                        PlaySoundParams {
                            looped: false,
                            volume: volume.clamp(0.0, 0.6),
                        },
                    );
                }
            } else {
                self.wheel_t -= dt;
                if self.wheel_t <= 0.0 {
                    self.wheel_t = interval;
                    if let Some(s) = &self.wheels {
                        stop_sound(s);
                        play_sound(
                            s,
                            PlaySoundParams {
                                looped: false,
                                volume: volume.clamp(0.0, 0.6),
                            },
                        );
                    }
                }
            }
        } else {
            // Даём текущему удару дозвучать естественно, без резкого обрыва.
            self.wheel_active = false;
            self.wheel_t = 0.0;
        }
    }
}
