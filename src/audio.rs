//! Звуковая атмосфера FROSTLINE 09: LAST EXPRESS.
//!
//! Звуки созданы в gen_sfx.py, gen_ambience.py и gen_music.py
//! и вшиты в бинарник через `include_bytes!`. Загрузка и первый звук
//! выполняются строго после первого клика/тапа игрока — это обходит
//! WebAudio Autoplay Policy в мобильных и десктопных браузерах.

use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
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
    Strain,
    Radio(usize),
}

pub const CALLS: [(f32, &str); 3] = [
    (92.0, "Девятый, приём. Путь свободен."),
    (1860.0, "Мостовая на связи. Ждём вас."),
    (4830.0, "Купол на связи. Не выше сорока."),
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
    strain: Option<Sound>,
    radio: [Option<Sound>; 3],
    radio_time: f32,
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
            strain: None,
            radio: [None, None, None],
            radio_time: 0.0,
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
        self.wind.sound = load_sound_from_bytes(include_bytes!("../assets/sfx/wind.wav")).await.ok();
        self.drive.sound = load_sound_from_bytes(include_bytes!("../assets/sfx/drive.wav")).await.ok();
        self.strain = load_sound_from_bytes(include_bytes!("../assets/sfx/strain.wav")).await.ok();
        for (sound, data) in self.radio.iter_mut().zip([
            include_bytes!("../assets/sfx/dispatch.wav").as_slice(),
            include_bytes!("../assets/sfx/platform.wav").as_slice(),
            include_bytes!("../assets/sfx/dome.wav").as_slice(),
        ]) {
            *sound = load_sound_from_bytes(data).await.ok();
        }
        self.music = load_sound_from_bytes(include_bytes!("../assets/sfx/pass.wav"))
            .await
            .ok();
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
                .into_iter().chain(&self.radio)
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
                    self.radio_time = 2.7;
                    (&self.radio[i], 0.93)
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
        self.radio_time = (self.radio_time - dt).max(0.0);
        self.mix_music(game, dt);
        let driving = game.screen == Screen::Driving
            && game.book.page == crate::voyage::Page::None
            && game.run.active_event.is_none()
            && game.run.outcome.is_none()
            && game.run.clearing.is_none();
        let gain = self.effects_gain * if self.radio_time > 0.0 { 0.35 } else { 1.0 };
        let wind = if driving {
            let front = game.run.front();
            let snow = if game.run.cryo_time > 0.0 { 1.0 } else { front.snow };
            gain * (0.045 + 0.33 * snow + 0.001 * game.run.speed)
        } else { 0.0 };
        self.wind.set(wind, dt);
        self.drive.set(if driving { gain * (0.05 + 0.13 * game.run.throttle) } else { 0.0 }, dt);
        if gain == 0.0 { return; }
        let speed = game.run.speed.max(0.0);
        if driving && speed > 1.5 {
            let speed01 = (speed / 80.0).clamp(0.0, 1.0);
            // Цикл wheels.wav длится 0.60 с и заканчивается тишиной: на малом ходу
            // он звучит как есть, на высокой скорости перезапускается чаще.
            let interval = 0.60 - 0.34 * speed01;
            let volume = gain * (0.09 + 0.31 * speed01) * (0.78 + 0.22 * game.run.throttle);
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
