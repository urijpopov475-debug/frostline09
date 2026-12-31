//! Сюжетные события FROSTLINE 09.
//!
//! На каждой из 15 отметок выбирается одна из трёх историй.
//! Для новых рейсов берём по две встречи на сектор. Старые планы остаются в силе.

use nanorand::{Rng, WyRand};
use crate::i18n::tr;
use crate::state::{upgrade_name, Run, Tone, UpgradeId};

/// Тип события (влияет на цвет и подпись в модалке).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventKind {
    Bad,
    Good,
    NewYear,
}

impl EventKind {
    pub fn label(self) -> &'static str {
        match self {
            EventKind::Bad => "ПЛОХОЕ СОБЫТИЕ",
            EventKind::Good => "ХОРОШЕЕ СОБЫТИЕ",
            EventKind::NewYear => "НОВОГОДНЕЕ СОБЫТИЕ",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            EventKind::Bad => "СОБЫТИЕ В ПУТИ · УГРОЗА",
            EventKind::Good => "СОБЫТИЕ В ПУТИ · НАХОДКА",
            EventKind::NewYear => "СОБЫТИЕ В ПУТИ · ПРАЗДНИК",
        }
    }
}

/// Цветовая тональность события.
pub fn tone_of(kind: EventKind) -> Tone {
    match kind {
        EventKind::Bad => Tone::Alarm,
        EventKind::Good => Tone::Frost,
        EventKind::NewYear => Tone::Brass,
    }
}

/// Требование к состоянию состава для выбора.
#[derive(Clone, Copy, Debug)]
pub enum Requirement {
    Parts(f32),
    Coal(f32),
    Heat(f32),
    Morale(f32),
    /// Нужно улучшение не ниже первого уровня.
    Upgrade(UpgradeId),
}

impl Requirement {
    pub fn met(&self, run: &Run) -> bool {
        match *self {
            Requirement::Parts(n) => run.parts + 1e-3 >= n,
            Requirement::Coal(n) => run.coal + 1e-3 >= n,
            Requirement::Heat(n) => run.heat + 1e-3 >= n,
            Requirement::Morale(n) => run.morale + 1e-3 >= n,
            Requirement::Upgrade(id) => run.upgrade_level(id) >= 1,
        }
    }

    pub fn label(&self) -> String {
        match *self {
            Requirement::Parts(n) => format!("{} {}", tr("Нужно запчастей:"), fmt_num(n)),
            Requirement::Coal(n) => format!("{} {}", tr("Нужно угля:"), fmt_num(n)),
            Requirement::Heat(n) => format!("{} {}", tr("Нужно тепла:"), fmt_num(n)),
            Requirement::Morale(n) => format!("{} {}", tr("Нужна мораль:"), fmt_num(n)),
            Requirement::Upgrade(id) => format!("{} {} {} 1+", tr("Нужно:"), tr(upgrade_name(id)), tr("ур.")),
        }
    }
}

/// Дельты ресурсов, скорости и временные эффекты, применяемые выбором.
#[derive(Clone, Copy, Debug, Default)]
pub struct EventEffect {
    pub coal: f32,
    pub parts: f32,
    pub heat: f32,
    pub pressure: f32,
    pub morale: f32,
    pub hull: f32,
    /// Мгновенная прибавка к скорости, км/ч.
    pub speed_add: f32,
    /// Множитель скорости (0.0 — не применять).
    pub speed_scale: f32,
    /// Длительность крио-шторма (-65°C: видимость вниз, расход тепла вверх), с.
    pub cryo: f32,
    /// Длительность северного сияния (реактор сам набирает давление), с.
    pub aurora: f32,
    /// Длительность попутного ветра (движение без расхода угля), с.
    pub tailwind: f32,
    /// Длительность баффа «Праздничный пунш» (тепло бережётся, мораль растёт), с.
    pub punch: f32,
    /// Спасённые инженеры: утяжеляют состав, но чинят корпус на станциях.
    pub engineers: i32,
    /// Бесплатное улучшение вагона/системы (контейнер с апгрейдом).
    pub upgrade: Option<UpgradeId>,
}

impl EventEffect {
    /// Нулевой эффект (для описания статических ивентов).
    pub const NONE: EventEffect = EventEffect {
        coal: 0.0,
        parts: 0.0,
        heat: 0.0,
        pressure: 0.0,
        morale: 0.0,
        hull: 0.0,
        speed_add: 0.0,
        speed_scale: 0.0,
        cryo: 0.0,
        aurora: 0.0,
        tailwind: 0.0,
        punch: 0.0,
        engineers: 0,
        upgrade: None,
    };

    /// Применить эффект к состоянию рейса (с ограничением ресурсов).
    pub fn apply(&self, run: &mut Run) {
        run.coal = (run.coal + self.coal).clamp(0.0, crate::state::COAL_MAX);
        run.parts = (run.parts + self.parts).clamp(0.0, crate::state::PARTS_MAX);
        run.heat = (run.heat + self.heat).clamp(0.0, crate::state::HEAT_MAX);
        run.pressure = (run.pressure + self.pressure).clamp(0.0, crate::state::PRESSURE_MAX);
        run.morale = (run.morale + self.morale).clamp(0.0, crate::state::MORALE_MAX);
        let max_hull = run.max_hull();
        run.hull = (run.hull + self.hull).clamp(0.0, max_hull);
        if self.speed_scale > 0.0 {
            run.speed *= self.speed_scale;
        }
        run.speed = (run.speed + self.speed_add).max(0.0);

        if self.cryo > 0.0 {
            run.cryo_time = run.cryo_time.max(self.cryo);
        }
        if self.aurora > 0.0 {
            run.aurora_time = run.aurora_time.max(self.aurora);
        }
        if self.tailwind > 0.0 {
            run.tailwind_time = run.tailwind_time.max(self.tailwind);
        }
        if self.punch > 0.0 {
            run.punch_time = run.punch_time.max(self.punch);
        }
        if self.engineers != 0 {
            let next = run.engineers as i32 + self.engineers;
            run.engineers = next.clamp(0, 4) as u8;
        }
        if let Some(id) = self.upgrade {
            run.grant_upgrade(id);
        }
    }

    /// Короткие метки последствий для кнопки выбора: `[-15 УГОЛЬ | +20 ТЕПЛО]`.
    pub fn tags(&self) -> Vec<EffectTag> {
        let mut out: Vec<EffectTag> = Vec::new();
        push_delta(&mut out, self.coal, "УГОЛЬ");
        push_delta(&mut out, self.parts, "ЗАПЧАСТИ");
        push_delta(&mut out, self.heat, "ТЕПЛО");
        push_delta(&mut out, self.pressure, "ДАВЛЕНИЕ");
        push_delta(&mut out, self.morale, "МОРАЛЬ");
        push_delta(&mut out, self.hull, "КОРПУС");
        if let Some(id) = self.upgrade {
            out.push(EffectTag {
                text: format!("+1 {} {}", tr("УР."), tr(upgrade_name(id))),
                sign: 1,
            });
        }
        push_timer(&mut out, self.cryo, "ШТОРМ", -1);
        push_timer(&mut out, self.aurora, "АВРОРА", 1);
        push_timer(&mut out, self.tailwind, "ВЕТЕР", 1);
        push_timer(&mut out, self.punch, "ПУНШ", 1);
        if self.engineers != 0 {
            let sign = if self.engineers > 0 { 1 } else { -1 };
            let s = if self.engineers > 0 { "+" } else { "-" };
            out.push(EffectTag {
                text: format!("{}{} {}", s, self.engineers.abs(), tr("ИНЖЕНЕРА")),
                sign,
            });
        }
        push_delta(&mut out, self.speed_add, "СКОРОСТЬ");
        if self.speed_scale > 0.0 && (self.speed_scale - 1.0).abs() > 0.001 {
            out.push(EffectTag {
                text: format!("x{:.2} {}", self.speed_scale, tr("СКОРОСТЬ")),
                sign: if self.speed_scale < 1.0 { -1 } else { 1 },
            });
        }
        if out.is_empty() {
            out.push(EffectTag {
                text: tr("БЕЗ ПОСЛЕДСТВИЙ").into_owned(),
                sign: 0,
            });
        }
        out
    }

    /// Сводка последствий в квадратных скобках: `[-15 УГОЛЬ | +20 ТЕПЛО]`.
    /// UI собирает цветные строки из `tags()`, а `preview()` используется в тестах
    /// и как текстовое представление для отладки/логов.
    #[allow(dead_code)]
    pub fn preview(&self) -> String {
        let parts: Vec<String> = self.tags().into_iter().map(|t| t.text).collect();
        format!("[{}]", parts.join(" | "))
    }
}

/// Одна метка последствия на кнопке выбора.
#[derive(Clone, Debug)]
pub struct EffectTag {
    pub text: String,
    /// -1 — потеря/штраф, +1 — выгода, 0 — нейтральный статус.
    pub sign: i8,
}

fn push_delta(out: &mut Vec<EffectTag>, v: f32, name: &str) {
    if v.abs() > 0.001 {
        let sign = if v > 0.0 { 1 } else { -1 };
        let s = if v > 0.0 { "+" } else { "-" };
        out.push(EffectTag {
            text: format!("{}{} {}", s, fmt_num(v.abs()), tr(name)),
            sign,
        });
    }
}

fn push_timer(out: &mut Vec<EffectTag>, secs: f32, name: &str, sign: i8) {
    if secs > 0.001 {
        out.push(EffectTag {
            text: format!("{} {:.0} {}", tr(name), secs, tr("С")),
            sign,
        });
    }
}

/// Вариант ответа игрока.
#[derive(Clone, Copy, Debug)]
pub struct EventChoice {
    /// Короткое название кнопки.
    pub label: &'static str,
    /// Пояснение-флавор.
    pub hint: &'static str,
    /// Требование (если не выполнено — выбор заблокирован).
    pub need: Option<Requirement>,
    /// Последствия выбора.
    pub effect: EventEffect,
    /// Текст итога (показывается в тосте после выбора).
    pub result: &'static str,
}

/// Описание события.
#[derive(Clone, Copy, Debug)]
pub struct GameEvent {
    /// Уникальный стабильный id (для сохранения факта срабатывания).
    pub id: &'static str,
    /// Дистанция срабатывания (м).
    pub trigger_m: f32,
    pub kind: EventKind,
    pub title: &'static str,
    /// Текст завязки (переносится автоматически).
    pub body: &'static str,
    pub choices: &'static [EventChoice],
}

const SLOTS: usize = 15;

// Первые 15 индексов сохранены для классического рейса и отладочных сцен.
const BASE: [GameEvent; SLOTS] = [
    // -----------------------------------------------------------------------
    // ПЛОХИЕ (6)
    // -----------------------------------------------------------------------
    GameEvent {
        id: "cryo_storm",
        trigger_m: 880.0,
        kind: EventKind::Bad,
        title: "КРИО-ШТОРМ -65°C",
        body: "Термометр за бортом провалился ниже -65°C. Ветер гонит сплошную стену снега, видимость падает до десятков метров, а котёл пожирает уголь, чтобы удержать тепло в вагонах.",
        choices: &[
            EventChoice {
                label: "Переждать буран в укрытии",
                hint: "Заглушить тягу и пересидеть стену под защитой скалы",
                need: Some(Requirement::Coal(8.0)),
                effect: EventEffect {
                    coal: -8.0,
                    heat: -5.0,
                    speed_scale: 0.35,
                    cryo: 8.0,
                    morale: 1.0,
                    ..EventEffect::NONE
                },
                result: "Состав замирает в укрытии, пока ревущая стена проходит мимо. Часть угля сэкономлена, но вагоны успели остыть.",
            },
            EventChoice {
                label: "Идти напролом сквозь стену",
                hint: "Не сбавлять ход — только так можно успеть до темноты",
                need: None,
                effect: EventEffect {
                    heat: -14.0,
                    morale: -3.0,
                    speed_scale: 0.85,
                    cryo: 16.0,
                    ..EventEffect::NONE
                },
                result: "Локомотив пробивается сквозь белую мглу. Тепло уходит в мороз, зато состав не теряет ход.",
            },
            EventChoice {
                label: "Сжечь уголь в форсунках котла",
                hint: "Поднять жар и переждать бурю с комфортом",
                need: Some(Requirement::Coal(16.0)),
                effect: EventEffect {
                    coal: -16.0,
                    heat: 6.0,
                    cryo: 10.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Форсунки ревут на форсаже. В вагонах тепло, а за окнами всё ещё беснуется -65°C.",
            },
        ],
    },
    GameEvent {
        id: "steam_leak",
        trigger_m: 2240.0,
        kind: EventKind::Bad,
        title: "УТЕЧКА ПАРА В КОНТУРЕ РЕАКТОРА",
        body: "На перегоне лопнул паропровод реакторного контура. Из щели между вагонами бьёт горячий пар, давление в котле садится, а в жилом уже подступает мороз. Механик ждёт приказа, переминаясь с ноги на ногу.",
        choices: &[
            EventChoice {
                label: "Залатать контур хомутом",
                hint: "Две запчасти и десять минут на морозе",
                need: Some(Requirement::Parts(2.0)),
                effect: EventEffect {
                    parts: -2.0,
                    heat: -3.0,
                    pressure: -8.0,
                    morale: 1.0,
                    ..EventEffect::NONE
                },
                result: "Свищ зажат хомутом. Давление удалось удержать, а экипаж поверил в дисциплину.",
            },
            EventChoice {
                label: "Стравить пар в вагоны",
                hint: "Пустить горячий пар в батареи, пока контур не остыл",
                need: None,
                effect: EventEffect {
                    heat: 9.0,
                    pressure: -22.0,
                    morale: 1.0,
                    ..EventEffect::NONE
                },
                result: "Пар уходит в отопительные батареи. В вагонах потеплело, но стрелка давления заметно просела.",
            },
            EventChoice {
                label: "Заглушить контур",
                hint: "Перекрыть ветку и переждать",
                need: None,
                effect: EventEffect {
                    heat: -13.0,
                    pressure: -4.0,
                    morale: -4.0,
                    ..EventEffect::NONE
                },
                result: "Контур заглушён. В хвостовых вагонах стало заметно холоднее.",
            },
        ],
    },
    GameEvent {
        id: "ice_collapse",
        trigger_m: 4560.0,
        kind: EventKind::Bad,
        title: "ЛЕДЯНОЙ ОБВАЛ НА ПУТЯХ",
        body: "Со склона прямо на полотно сошла лавина льда и снега. Впереди — глухая белая пробка. Можно ударить в неё на скорости или встать и расчистить путь.",
        choices: &[
            EventChoice {
                label: "Таран на полном ходу",
                hint: "Пробить завал массой состава",
                need: None,
                effect: EventEffect {
                    hull: -10.0,
                    heat: -5.0,
                    morale: -2.0,
                    speed_scale: 0.65,
                    ..EventEffect::NONE
                },
                result: "Локомотив с хрустом пробивает ледяную стену. Обшивка помята, зато путь свободен.",
            },
            EventChoice {
                label: "Экстренное торможение",
                hint: "Встать перед завалом и расчистить его лопатами",
                need: None,
                effect: EventEffect {
                    speed_scale: 0.3,
                    heat: -4.0,
                    morale: -1.0,
                    ..EventEffect::NONE
                },
                result: "Состав встаёт перед ледяной стеной. Команда берётся за ломы и лопаты.",
            },
            EventChoice {
                label: "Вытянуть глыбы лебёдкой",
                hint: "Нужны две запчасти для троса и блоков",
                need: Some(Requirement::Parts(2.0)),
                effect: EventEffect {
                    parts: -2.0,
                    heat: -6.0,
                    morale: 1.0,
                    speed_scale: 0.55,
                    ..EventEffect::NONE
                },
                result: "Лебёдка вытягивает глыбы с полотна. Медленно, зато без удара по корпусу.",
            },
        ],
    },
    GameEvent {
        id: "bridge_crack",
        trigger_m: 8600.0,
        kind: EventKind::Bad,
        title: "ТРЕЩИНА НА ВЕТХОМ МОСТУ",
        body: "На подходе к старым фермам механик замечает на опоре свежую трещину. Конструкция ещё держит, но лишний удар на скорости может её добить. Решать нужно сейчас.",
        choices: &[
            EventChoice {
                label: "Усилить опору бандажом",
                hint: "Две запчасти и сварка на морозе",
                need: Some(Requirement::Parts(2.0)),
                effect: EventEffect {
                    parts: -2.0,
                    heat: -2.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Трещина стянута стальным бандажом. Теперь мост выдержит.",
            },
            EventChoice {
                label: "Пройти мост на минимальном ходу",
                hint: "Тихо, без удара, но с потерей времени",
                need: None,
                effect: EventEffect {
                    speed_scale: 0.55,
                    morale: -2.0,
                    heat: -1.0,
                    ..EventEffect::NONE
                },
                result: "Состав крадётся по фермам едва дыша. Опора выдерживает.",
            },
            EventChoice {
                label: "Проскочить на полном ходу",
                hint: "Может, пронесёт",
                need: None,
                effect: EventEffect {
                    hull: -12.0,
                    heat: -3.0,
                    morale: -3.0,
                    speed_add: 4.0,
                    ..EventEffect::NONE
                },
                result: "Фермы стонут под ударом, в борту лопается лист обшивки. Но мост позади.",
            },
        ],
    },
    GameEvent {
        id: "cold_mutiny",
        trigger_m: 11040.0,
        kind: EventKind::Bad,
        title: "ХОЛОДНЫЙ БУНТ В ЖИЛОМ ВАГОНЕ",
        body: "В жилом вагоне вспыхнул бунт: замёрзшие люди требуют остановить состав и затопить печи, пока кто-нибудь не замёрз насмерть. Зачинщики уже забаррикадировали тамбур.",
        choices: &[
            EventChoice {
                label: "Выдать уголь на обогрев вагонов",
                hint: "Затопить печи и погасить недовольство",
                need: Some(Requirement::Coal(8.0)),
                effect: EventEffect {
                    coal: -8.0,
                    heat: 10.0,
                    morale: 9.0,
                    ..EventEffect::NONE
                },
                result: "Печи в жилом вагоне раскалились. Бунт стих так же быстро, как и начался.",
            },
            EventChoice {
                label: "Арестовать зачинщиков",
                hint: "Показать, кто здесь машинист",
                need: None,
                effect: EventEffect {
                    morale: -10.0,
                    pressure: 6.0,
                    ..EventEffect::NONE
                },
                result: "Зачинщиков заперли в багажном отсеке. Дисциплина держится на страхе, и не все с этим согласны.",
            },
            EventChoice {
                label: "Договориться и усилить вахту",
                hint: "Бригадир возьмёт кочегаров под свою ответственность",
                need: Some(Requirement::Morale(45.0)),
                effect: EventEffect {
                    heat: -4.0,
                    pressure: 8.0,
                    morale: 3.0,
                    ..EventEffect::NONE
                },
                result: "Машинист пообещал разобраться, а бригадир взял вахту на себя. Котёл получил лишние руки.",
            },
        ],
    },
    GameEvent {
        id: "distress_signal",
        trigger_m: 18800.0,
        kind: EventKind::Bad,
        title: "СИГНАЛ БЕДСТВИЯ У ПУТЕЙ",
        body: "У обочины мигает аварийный маяк: двое замерзших инженеров из разбитой экспедиции жмутся друг к другу у сломанной буровой. Они просят взять их на борт. Места в вагоне мало, но их руки умеют чинить машины.",
        choices: &[
            EventChoice {
                label: "Подобрать инженеров",
                hint: "Состав станет тяжелее, зато на станциях они бесплатно ремонтируют корпус",
                need: None,
                effect: EventEffect {
                    engineers: 2,
                    heat: -5.0,
                    morale: 6.0,
                    ..EventEffect::NONE
                },
                result: "Инженеры забираются в теплушку. Теперь состав тяжелее, но на каждой станции их руки пригодятся.",
            },
            EventChoice {
                label: "Забрать инструменты и паёк",
                hint: "Помочь делом, не беря на борт",
                need: None,
                effect: EventEffect {
                    parts: 2.0,
                    coal: 4.0,
                    heat: -1.0,
                    morale: -3.0,
                    ..EventEffect::NONE
                },
                result: "Ящик с инструментами и сухари — в грузовом вагоне. Маяк за кормой гаснет.",
            },
            EventChoice {
                label: "Проехать мимо",
                hint: "У нас своих проблем хватает",
                need: None,
                effect: EventEffect {
                    morale: -7.0,
                    pressure: 4.0,
                    ..EventEffect::NONE
                },
                result: "Состав проходит мимо. В вагонах долго молчат.",
            },
        ],
    },
    // -----------------------------------------------------------------------
    // ХОРОШИЕ (5)
    // -----------------------------------------------------------------------
    GameEvent {
        id: "tailwind",
        trigger_m: 3280.0,
        kind: EventKind::Good,
        title: "ПОПУТНЫЙ ВЕТЕР С ПЕРЕВАЛА",
        body: "С перевала срывается тёплый попутный ветер: он толкает состав в спину и уносит метель. Пока поток держится, топку можно почти не кормить.",
        choices: &[
            EventChoice {
                label: "Идти под парусами ветра",
                hint: "Держать ход без расхода угля",
                need: None,
                effect: EventEffect {
                    tailwind: 24.0,
                    speed_add: 5.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Ветер бьёт в корму, и расход угля падает до нуля. Пока поток не стихнет, можно экономить топливо.",
            },
            EventChoice {
                label: "Разогнаться, пока ветер попутный",
                hint: "Больше скорость — больше расстояния за тот же уголь",
                need: None,
                effect: EventEffect {
                    tailwind: 15.0,
                    speed_add: 12.0,
                    heat: -2.0,
                    pressure: -4.0,
                    morale: 1.0,
                    ..EventEffect::NONE
                },
                result: "Состав летит по ветру. Запас хода растёт, но котлу приходится туже.",
            },
        ],
    },
    GameEvent {
        id: "abandoned_convoy",
        trigger_m: 5680.0,
        kind: EventKind::Good,
        title: "БРОШЕННЫЙ ЭШЕЛОН СНАБЖЕНИЯ",
        body: "За поворотом — мёртвый разъезд. На запасном пути стоит брошенный эшелон снабжения, припорошённый снегом. В бункере ещё чернеет уголь, в тамбуре — ящики с запчастями, а из теплушки доносится стук изнутри.",
        choices: &[
            EventChoice {
                label: "Выгрести уголь из бункеров",
                hint: "Быстро, пока метель не замела путь",
                need: None,
                effect: EventEffect {
                    coal: 24.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Бункеры забиты под завязку. Угля хватит ещё на пару перегонов.",
            },
            EventChoice {
                label: "Снять запчасти и котловое железо",
                hint: "То, что не успели растащить мародёры",
                need: None,
                effect: EventEffect {
                    parts: 3.0,
                    coal: 4.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Ящик с запчастями и пара канистр масла — теперь в грузовом вагоне.",
            },
            EventChoice {
                label: "Вскрыть теплушку и забрать людей",
                hint: "Им нужно тепло, но они умеют работать",
                need: Some(Requirement::Heat(35.0)),
                effect: EventEffect {
                    morale: 14.0,
                    heat: -7.0,
                    parts: 1.0,
                    ..EventEffect::NONE
                },
                result: "В теплушке нашли троих. Их отогрели, и в жилом вагоне впервые за долгое время слышен смех.",
            },
        ],
    },
    GameEvent {
        id: "aurora",
        trigger_m: 6840.0,
        kind: EventKind::Good,
        title: "СЕВЕРНОЕ СИЯНИЕ (АВРОРА)",
        body: "Небо над пустошью вспыхивает изумрудно-бирюзовыми полотнами. Северное сияние заливает снег холодным светом, а стрелка реактора сама ползёт вверх: ионизированный воздух будто подпитывает контур.",
        choices: &[
            EventChoice {
                label: "Любоваться сиянием",
                hint: "Дать экипажу передышку и смотреть в небо",
                need: None,
                effect: EventEffect {
                    aurora: 26.0,
                    pressure: 6.0,
                    morale: 9.0,
                    ..EventEffect::NONE
                },
                result: "Разноцветные полотна дрожат над головами. Экипаж молчит, заворожённый, а реактор тем временем сам набирает давление.",
            },
            EventChoice {
                label: "Гонять реактор на ионизированном воздухе",
                hint: "Форсировать контур, пока небо светится",
                need: None,
                effect: EventEffect {
                    aurora: 18.0,
                    pressure: 16.0,
                    morale: 1.0,
                    heat: -2.0,
                    ..EventEffect::NONE
                },
                result: "Реактор гудит в унисон сиянию. Давление растёт быстрее обычного, но в вагонах становится чуть прохладнее.",
            },
        ],
    },
    GameEvent {
        id: "geothermal",
        trigger_m: 9680.0,
        kind: EventKind::Good,
        title: "ГЕОТЕРМАЛЬНЫЙ РАЗЛОМ",
        body: "Под настом слышится глухой гул, и в снегу открывается трещина с паром. Из разлома тянет живым теплом — достаточно сбавить ход и подставить трубы теплообменника.",
        choices: &[
            EventChoice {
                label: "Подключить теплообменник",
                hint: "Заправить вагоны теплом из недр",
                need: None,
                effect: EventEffect {
                    heat: 22.0,
                    pressure: 10.0,
                    speed_scale: 0.5,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Тёплый пар наполняет батареи. Приходится сбавить ход, зато в вагонах снова можно снять рукавицы.",
            },
            EventChoice {
                label: "Закачать пар в котёл",
                hint: "Поднять давление за счёт разлома",
                need: None,
                effect: EventEffect {
                    pressure: 26.0,
                    heat: 6.0,
                    speed_scale: 0.6,
                    ..EventEffect::NONE
                },
                result: "Котёл получает заряд бодрости из-под земли. Стрелка давления растёт на глазах.",
            },
            EventChoice {
                label: "Обыскать трещину",
                hint: "Рискнуть и спуститься в разлом за металлом",
                need: None,
                effect: EventEffect {
                    parts: 2.0,
                    heat: 8.0,
                    hull: -4.0,
                    morale: -1.0,
                    ..EventEffect::NONE
                },
                result: "Из трещины достают обломки старой буровой. Один из ящиков падает на борт — обшивка помята.",
            },
        ],
    },
    GameEvent {
        id: "radio_beacon",
        trigger_m: 12320.0,
        kind: EventKind::Good,
        title: "РАДИОМАЯК СТАРОЙ ЭКСПЕДИЦИИ",
        body: "В эфире пробивается зацикленная морзянка: у насыпи работает радиомаяк экспедиции, ушедшей за Купол много лет назад. Под снегом рядом с ним — герметичный контейнер с картами и снаряжением.",
        choices: &[
            EventChoice {
                label: "Откопать контейнер экспедиции",
                hint: "Карты, инструменты и запас запчастей",
                need: None,
                effect: EventEffect {
                    parts: 3.0,
                    morale: 4.0,
                    heat: -2.0,
                    ..EventEffect::NONE
                },
                result: "В контейнере — ящик инструментов и карты старого тракта. Теперь дорога до Купола знакома хотя бы на бумаге.",
            },
            EventChoice {
                label: "Расшифровать координаты склада",
                hint: "Починить приёмник и найти старый склад",
                need: Some(Requirement::Parts(1.0)),
                effect: EventEffect {
                    parts: -1.0,
                    coal: 14.0,
                    morale: 3.0,
                    ..EventEffect::NONE
                },
                result: "Приёмник оживает и выдаёт координаты старого склада. В снегу находят запас угля для Купола.",
            },
            EventChoice {
                label: "Проехать мимо",
                hint: "Не тратить время на старые сигналы",
                need: None,
                effect: EventEffect {
                    pressure: 4.0,
                    morale: -2.0,
                    ..EventEffect::NONE
                },
                result: "Морзянка тает в эфире. В котле прибавилось пару, в вагонах — тишины.",
            },
        ],
    },
    // -----------------------------------------------------------------------
    // НОВОГОДНИЕ (4)
    // -----------------------------------------------------------------------
    GameEvent {
        id: "polar_star",
        trigger_m: 13280.0,
        kind: EventKind::NewYear,
        title: "ЗАБЫТЫЙ ПОЛУСТАНОК «ПОЛЯРНАЯ ЗВЕЗДА»",
        body: "На забытом полустанке «Полярная Звезда» горит большая ель, украшенная цветными гирляндами. В сторожке пахнет горячим пуншем и хвоей. Экипаж просит хотя бы несколько минут праздника.",
        choices: &[
            EventChoice {
                label: "Отпраздновать на полустанке",
                hint: "Горячий пунш, гирлянды и несколько минут тишины",
                need: Some(Requirement::Coal(8.0)),
                effect: EventEffect {
                    coal: -8.0,
                    heat: 14.0,
                    morale: 12.0,
                    punch: 40.0,
                    speed_scale: 0.5,
                    ..EventEffect::NONE
                },
                result: "Ель сияет разноцветными огнями, в кружках горячий пунш. В вагоны возвращается тепло, а с ним — праздничное настроение.",
            },
            EventChoice {
                label: "Забрать гирлянды и пунш с собой",
                hint: "Праздник продолжится в пути",
                need: None,
                effect: EventEffect {
                    morale: 6.0,
                    heat: 4.0,
                    punch: 28.0,
                    ..EventEffect::NONE
                },
                result: "Гирлянды и бидон с пуншем — в грузовом вагоне. Огоньки ещё долго горят в окнах.",
            },
            EventChoice {
                label: "Проехать мимо, не сбавляя ход",
                hint: "Праздник не по расписанию",
                need: None,
                effect: EventEffect {
                    morale: -6.0,
                    pressure: 8.0,
                    ..EventEffect::NONE
                },
                result: "Огни «Полярной Звезды» тают в метели. В вагонах тихо.",
            },
        ],
    },
    GameEvent {
        id: "new_year_salute",
        trigger_m: 15040.0,
        kind: EventKind::NewYear,
        title: "НОВОГОДНИЙ САЛЮТ НАД ПУСТОШЬЮ",
        body: "В чёрном небе над пустошью расцветают разноцветные залпы. Салют такой яркий, что снег и рельсы на миг вспыхивают всеми цветами. Вместе с последними залпами на парашюте опускается контейнер с заводской маркировкой.",
        choices: &[
            EventChoice {
                label: "Принять контейнер с бронёй",
                hint: "Готовый комплект усиления корпуса",
                need: None,
                effect: EventEffect {
                    upgrade: Some(UpgradeId::Hull),
                    morale: 8.0,
                    heat: 2.0,
                    ..EventEffect::NONE
                },
                result: "В контейнере — броневые листы и крепёж. Корпус усиливают прямо под залпы салюта.",
            },
            EventChoice {
                label: "Принять контейнер с котлом",
                hint: "Форсированный реактор в заводской упаковке",
                need: None,
                effect: EventEffect {
                    upgrade: Some(UpgradeId::Reactor),
                    morale: 6.0,
                    heat: 2.0,
                    ..EventEffect::NONE
                },
                result: "В контейнере — новый реакторный контур. Салют будто приветствует обновлённое сердце состава.",
            },
            EventChoice {
                label: "Смотреть салют, не гонясь за контейнером",
                hint: "Праздник важнее трофеев",
                need: None,
                effect: EventEffect {
                    morale: 12.0,
                    heat: 4.0,
                    pressure: 6.0,
                    ..EventEffect::NONE
                },
                result: "Разноцветные искры долго висят над пустошью. Экипаж смотрит в небо, забыв про холод.",
            },
        ],
    },
    GameEvent {
        id: "punch_crate",
        trigger_m: 16320.0,
        kind: EventKind::NewYear,
        title: "ЯЩИК С ПРАЗДНИЧНЫМ ПУНШЕМ НА РЕЛЬСАХ",
        body: "Прямо на полотне стоит армейский ящик с трафаретом «ПРАЗДНИЧНЫЙ ПУНШ». Судя по маркировке, это новогодний паёк для гарнизона Купола, потерянный при перевозке. Даже на морозе пахнет корицей и клюквой.",
        choices: &[
            EventChoice {
                label: "Забрать ящик на борт",
                hint: "Пунш согреет вагоны и поднимет настроение",
                need: None,
                effect: EventEffect {
                    punch: 40.0,
                    morale: 8.0,
                    heat: 6.0,
                    speed_scale: 0.85,
                    ..EventEffect::NONE
                },
                result: "Ящик погружен в грузовой вагон. Праздничный пунш разливают по кружкам, и в вагонах становится теплее.",
            },
            EventChoice {
                label: "Раздать пунш прямо у путей",
                hint: "Устроить короткий привал",
                need: None,
                effect: EventEffect {
                    punch: 24.0,
                    morale: 12.0,
                    heat: 8.0,
                    speed_scale: 0.6,
                    ..EventEffect::NONE
                },
                result: "Экипаж пьёт пунш на морозе, пока поезд стоит. Настроение выше, но время уходит.",
            },
            EventChoice {
                label: "Не рисковать и объехать ящик",
                hint: "Мало ли, что в нём",
                need: None,
                effect: EventEffect {
                    pressure: 6.0,
                    morale: -3.0,
                    ..EventEffect::NONE
                },
                result: "Ящик остаётся позади. В вагонах ворчат, зато никто не отравился.",
            },
        ],
    },
    GameEvent {
        id: "santa_engineer",
        trigger_m: 17760.0,
        kind: EventKind::NewYear,
        title: "ВСТРЕЧА С ЛЕДОКОЛОМ ДЕДА-ИНЖЕНЕРА",
        body: "Из метели навстречу выныривает ледокол с алым флагом и гирляндами на рубке. На мостике — седой инженер в тулупе, которого все зовут Дедом-Инженером. Он предлагает помощь: у него есть запчасти, горячий чай и запас угля.",
        choices: &[
            EventChoice {
                label: "Принять помощь ледокола",
                hint: "Запчасти, тепло и доброе слово",
                need: None,
                effect: EventEffect {
                    parts: 3.0,
                    heat: 10.0,
                    morale: 8.0,
                    hull: 8.0,
                    ..EventEffect::NONE
                },
                result: "Дед-Инженер протягивает ящик с запчастями и термос. Ледокол гудит на прощание и уходит в метель.",
            },
            EventChoice {
                label: "Обменять уголь на запчасти",
                hint: "Десять мер угля — на четыре ящика запчастей",
                need: Some(Requirement::Coal(10.0)),
                effect: EventEffect {
                    coal: -10.0,
                    parts: 4.0,
                    hull: 4.0,
                    morale: 2.0,
                    ..EventEffect::NONE
                },
                result: "Уголь уходит в бункер ледокола, ящики с запчастями — в грузовой вагон. Борт латают на месте.",
            },
            EventChoice {
                label: "Отказаться и идти дальше",
                hint: "Не время для остановок",
                need: None,
                effect: EventEffect {
                    pressure: 8.0,
                    morale: -3.0,
                    ..EventEffect::NONE
                },
                result: "Ледокол растворяется в метели. В котле прибавилось жару, на душе — нет.",
            },
        ],
    },
];

mod variants;
mod translations;
pub use translations::english;

pub static EVENTS: &[GameEvent] = &variants::catalogue();

/// Детерминированный набор на рейс. У каждой отметки три варианта
/// с шагом SLOTS между ними. Нулевой ключ возвращает исходный маршрут.
pub fn event_plan(seed: u32) -> Vec<usize> {
    let mut rng = WyRand::new_seed(u64::from(seed));
    let mut plan: Vec<_> = (0..SLOTS)
        .map(|i| {
            let variant = if seed == 0 { 0 } else { rng.generate_range(0_u32..3) };
            i + variant as usize * SLOTS
        })
        .collect();
    plan.sort_unstable_by(|&a, &b| EVENTS[a].trigger_m.total_cmp(&EVENTS[b].trigger_m));
    plan
}

/// Две встречи на сектор, с чередованием типов и без дублей одной отметки.
pub fn leg_plan(seed: u32) -> Vec<usize> {
    let mut plan = event_plan(seed);
    let mut rng = WyRand::new_seed(u64::from(seed) ^ 0xC010_09);
    for pair in [[0, 1], [2, 7], [3, 4], [10, 11], [13, 14]] {
        let skip = pair[rng.generate_range(0_u32..2) as usize];
        plan.retain(|i| i % SLOTS != skip);
    }
    plan
}

/// Сдвинутые отметки оставляют место для развилок, остановок, завалов
/// и самого длинного варианта моста. У старых сохранений исходная сетка.
pub fn marker(run: &Run, i: usize) -> f32 {
    if run.plan.len() == 10 {
        // Позиции по сетке версии 1.1 (четверть новой дистанции).
        const METERS: [u16; SLOTS] = [
            220, 560, 1360, 2150, 2760, 4740, 855, 1420, 1790, 2470,
            3330, 3320, 3820, 4150, 4480,
        ];
        4.0 * METERS[i % SLOTS] as f32
    } else {
        EVENTS[i].trigger_m
    }
}

/// Разрешаем автополучение только для подарков без условий, платы,
/// потери скорости, новых членов команды или принудительного улучшения.
fn gift(i: usize) -> Option<usize> {
    let event = EVENTS.get(i)?;
    if event.kind == EventKind::Bad {
        return None;
    }
    event.choices.iter().position(|choice| {
        let fx = choice.effect;
        choice.need.is_none()
            && fx.coal >= 0.0 && fx.parts >= 0.0 && fx.heat >= 0.0
            && fx.hull >= 0.0 && fx.morale >= 0.0 && fx.pressure >= 0.0
            && fx.speed_add == 0.0 && fx.speed_scale == 0.0
            && fx.cryo == 0.0 && fx.engineers == 0 && fx.upgrade.is_none()
    })
}

/// До трёх коротких встреч без модального окна за этап. Порядок зависит
/// только от ключа маршрута, поэтому загрузка не меняет выбор автоматики.
pub fn ambient(run: &Run, i: usize) -> Option<usize> {
    if run.plan.len() != 10 || !run.plan.contains(&i) {
        return None;
    }
    let choice = gift(i)?;
    let mut rng = WyRand::new_seed(u64::from(run.leg_seed()) ^ 0xA8E1_2909);
    let mut order = [0; 10];
    order.copy_from_slice(&run.plan);
    for k in (1..order.len()).rev() {
        let j = rng.generate_range(0..k as u32 + 1);
        order.swap(k, j as usize);
    }
    // Даже при малом числе подарков каждый из них иногда остаётся выбором.
    order.iter().take(8).filter(|&&index| gift(index).is_some()).take(3)
        .any(|&index| index == i).then_some(choice)
}

/// Ответить только за выбранные истории. Пустой план используется в старых
/// сохранениях и тестах. Пройденные отметки разбираются по одной за кадр.
pub fn poll(run: &mut Run) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    let classic = run.plan.is_empty();
    for slot in 0..if classic { SLOTS } else { run.plan.len() } {
        let i = if classic { slot } else { run.plan[slot] };
        let Some(ev) = EVENTS.get(i) else { continue };
        let at = marker(run, i);
        if run.pos >= at && !run.fired_events.contains(&ev.id)
            && best.is_none_or(|(_, t)| at < t)
        {
            best = Some((i, at));
        }
    }
    let (i, _) = best?;
    let ev = &EVENTS[i];
    run.fired_events.push(ev.id);
    // Не навязываем развилку, если все доступные варианты сразу завершают рейс.
    ev.choices.iter().any(|c| {
        c.need.is_none_or(|req| req.met(run))
            && run.hull + c.effect.hull > 0.0 && run.morale + c.effect.morale > 0.0
    }).then_some(i)
}

/// Применить выбор игрока. Возвращает текст итога или None, если выбор
/// недоступен (не выполнено требование / неверные индексы).
pub fn choose(run: &mut Run, ev_idx: usize, choice_idx: usize) -> Option<&'static str> {
    let ev = EVENTS.get(ev_idx)?;
    let choice = ev.choices.get(choice_idx)?;
    if let Some(req) = choice.need {
        if !req.met(run) {
            return None;
        }
    }
    choice.effect.apply(run);
    Some(choice.result)
}

/// Близость состава к точке сработавшего события (0..1) — для сценных эффектов:
/// праздничной ели, салюта, ящика с пуншем. `before`/`after` — окно в метрах
/// до и после триггера.
pub fn fx_proximity(run: &Run, id: &str, before: f32, after: f32) -> f32 {
    let Some(i) = EVENTS.iter().position(|e| e.id == id) else {
        return 0.0;
    };
    // Все три варианта праздничной встречи делят один объект на пути.
    if !EVENTS[i % SLOTS..].iter().step_by(SLOTS).any(|e| run.fired_events.contains(&e.id)) {
        return 0.0;
    }
    let d = run.pos - marker(run, i);
    if d < -before || d > after {
        return 0.0;
    }
    let fade_in = ((d + before) / 18.0).clamp(0.0, 1.0);
    let fade_out = ((after - d) / 26.0).clamp(0.0, 1.0);
    fade_in.min(fade_out).clamp(0.0, 1.0)
}

fn fmt_num(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i32)
    } else {
        format!("{:.1}", v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Run;

    #[test]
    fn fifteen_events_with_required_balance() {
        assert_eq!(EVENTS.len(), 45);
        let mut seen = [false; 45];
        for seed in 0..128 {
            let plan = event_plan(seed);
            assert_eq!(plan, event_plan(seed));
            assert_eq!(plan.len(), 15);
            if seed == 0 {
                assert!(plan.iter().all(|&i| i < SLOTS));
            }
            assert!(plan.windows(2).all(|w| EVENTS[w[0]].trigger_m < EVENTS[w[1]].trigger_m));
            let mut counts = [0; 3];
            for i in plan {
                seen[i] = true;
                counts[EVENTS[i].kind as usize] += 1;
            }
            assert_eq!(counts, [6, 5, 4]);
        }
        assert!(seen.into_iter().all(|b| b));
    }

    #[test]
    fn only_planned_variants_fire_once() {
        let mut run = Run::new();
        run.pos = 19600.0;
        run.plan = event_plan(12345);
        for i in run.plan.clone() {
            assert_eq!(poll(&mut run), Some(i));
        }
        assert_eq!(poll(&mut run), None);
        assert_eq!(run.fired_events.len(), 15);
    }

    #[test]
    fn ambient_is_optional_safe_and_deterministic() {
        let mut manual = [false; 45];
        let mut automatic = 0;
        for seed in 1..256 {
            let mut run = Run::new();
            run.seed = seed;
            run.plan = leg_plan(seed);
            let mut count = 0;
            for &i in &run.plan {
                let at = marker(&run, i);
                assert!(at > 800.0 && at < 19000.0);
                if let Some(j) = ambient(&run, i) {
                    assert_eq!(Some(j), ambient(&run, i));
                    let choice = EVENTS[i].choices[j];
                    assert_ne!(EVENTS[i].kind, EventKind::Bad);
                    assert!(choice.need.is_none());
                    assert!(choice.effect.tags().iter().all(|t| t.sign >= 0));
                    assert_eq!(choice.effect.speed_add, 0.0);
                    assert_eq!(choice.effect.speed_scale, 0.0);
                    count += 1;
                } else {
                    manual[i] = true;
                }
            }
            assert!(count <= 3);
            automatic += count;
        }
        assert!(automatic > 0);
        assert!(manual.into_iter().all(|m| m));
    }

    #[test]
    fn all_story_strings_have_an_english_translation() {
        let check = |s: &str| {
            let en = english(s).unwrap_or_else(|| panic!("Missing translation for {s}"));
            assert!(!en.is_empty() && !en.chars().any(|c| ('\u{0400}'..='\u{04ff}').contains(&c)));
        };
        for event in EVENTS {
            check(event.title);
            check(event.body);
            for choice in event.choices {
                check(choice.label);
                check(choice.hint);
                check(choice.result);
            }
        }
    }

    #[test]
    fn events_are_unique_and_playable() {
        for (i, ev) in EVENTS.iter().enumerate() {
            assert!(!ev.id.is_empty());
            assert!(
                EVENTS.iter().skip(i + 1).all(|o| o.id != ev.id),
                "дубликат id {}",
                ev.id
            );
            // До финальной зоны торможения и после старта.
            assert!(ev.trigger_m > 200.0 && ev.trigger_m < 19200.0, "{}", ev.id);
            assert!(!ev.title.is_empty() && !ev.body.is_empty());
            assert!(
                (2..=3).contains(&ev.choices.len()),
                "у {} должно быть 2-3 варианта",
                ev.id
            );
            // Всегда есть хотя бы один безусловный выбор.
            assert!(
                ev.choices.iter().any(|c| c.need.is_none()),
                "у {} нет безусловного выбора",
                ev.id
            );
            for c in ev.choices {
                assert!(!c.label.is_empty() && !c.hint.is_empty() && !c.result.is_empty());
                let p = c.effect.preview();
                assert!(p.starts_with('[') && p.ends_with(']'), "{}: {}", ev.id, p);
            }
        }
    }

    #[test]
    fn required_titles_are_present() {
        for need in [
            "КРИО-ШТОРМ -65°C",
            "ЛЕДЯНОЙ ОБВАЛ НА ПУТЯХ",
            "УТЕЧКА ПАРА В КОНТУРЕ РЕАКТОРА",
            "ТРЕЩИНА НА ВЕТХОМ МОСТУ",
            "ХОЛОДНЫЙ БУНТ В ЖИЛОМ ВАГОНЕ",
            "СИГНАЛ БЕДСТВИЯ У ПУТЕЙ",
            "СЕВЕРНОЕ СИЯНИЕ (АВРОРА)",
            "ПОПУТНЫЙ ВЕТЕР С ПЕРЕВАЛА",
            "БРОШЕННЫЙ ЭШЕЛОН СНАБЖЕНИЯ",
            "ГЕОТЕРМАЛЬНЫЙ РАЗЛОМ",
            "РАДИОМАЯК СТАРОЙ ЭКСПЕДИЦИИ",
            "ЗАБЫТЫЙ ПОЛУСТАНОК «ПОЛЯРНАЯ ЗВЕЗДА»",
            "НОВОГОДНИЙ САЛЮТ НАД ПУСТОШЬЮ",
            "ЯЩИК С ПРАЗДНИЧНЫМ ПУНШЕМ НА РЕЛЬСАХ",
            "ВСТРЕЧА С ЛЕДОКОЛОМ ДЕДА-ИНЖЕНЕРА",
        ] {
            assert!(EVENTS.iter().any(|e| e.title == need), "нет события {}", need);
        }
    }

    #[test]
    fn poll_picks_nearest_unfired_event() {
        let mut run = Run::new();
        run.pos = 15200.0;
        let first = poll(&mut run).expect("event");
        assert_eq!(EVENTS[first].id, "cryo_storm");
        // Помечаем все события до 15040 сработавшими — следующим должен прийти салют.
        run.fired_events = EVENTS
            .iter()
            .filter(|e| e.trigger_m < 15040.0)
            .map(|e| e.id)
            .collect();
        run.pos = 15040.0;
        let next = poll(&mut run).expect("salute event");
        assert_eq!(EVENTS[next].id, "new_year_salute");
        // Повторно то же событие не срабатывает.
        let after = poll(&mut run);
        assert!(after.map_or(true, |i| EVENTS[i].id != "new_year_salute"));
    }

    #[test]
    fn blocked_choice_does_not_apply() {
        let mut run = Run::new();
        run.parts = 0.0;
        let leak_idx = EVENTS.iter().position(|e| e.id == "steam_leak").unwrap();
        let parts0 = run.parts;
        let heat0 = run.heat;
        let pressure0 = run.pressure;
        // Первый вариант требует 2 запчасти и заблокирован.
        assert!(choose(&mut run, leak_idx, 0).is_none());
        assert_eq!(run.parts, parts0);
        assert_eq!(run.heat, heat0);
        // Второй вариант доступен всегда: пар уходит в вагоны.
        assert!(choose(&mut run, leak_idx, 1).is_some());
        assert!(run.heat > heat0);
        assert!(run.pressure < pressure0);
        // Первый вариант без запчастей всё ещё недоступен.
        run.parts = 0.0;
        assert!(choose(&mut run, leak_idx, 0).is_none());
    }

    #[test]
    fn preview_lists_bracketed_effects() {
        let e = EventEffect {
            coal: -10.0,
            morale: 16.0,
            ..EventEffect::NONE
        };
        let p = e.preview();
        assert_eq!(p, "[-10 УГОЛЬ | +16 МОРАЛЬ]");
        let e2 = EventEffect {
            punch: 40.0,
            upgrade: Some(UpgradeId::Hull),
            engineers: 2,
            speed_scale: 0.5,
            ..EventEffect::NONE
        };
        let p2 = e2.preview();
        assert!(p2.contains("+1 УР. КОРПУС"));
        assert!(p2.contains("ПУНШ 40 С"));
        assert!(p2.contains("+2 ИНЖЕНЕРА"));
        assert!(p2.contains("x0.50 СКОРОСТЬ"));
    }

    #[test]
    fn timed_effects_and_upgrade_apply() {
        let mut run = Run::new();
        let e = EventEffect {
            aurora: 20.0,
            tailwind: 15.0,
            punch: 30.0,
            cryo: 12.0,
            engineers: 2,
            upgrade: Some(UpgradeId::Reactor),
            ..EventEffect::NONE
        };
        e.apply(&mut run);
        assert_eq!(run.aurora_time, 20.0);
        assert_eq!(run.tailwind_time, 15.0);
        assert_eq!(run.punch_time, 30.0);
        assert_eq!(run.cryo_time, 12.0);
        assert_eq!(run.engineers, 2);
        assert_eq!(run.upgrade_level(UpgradeId::Reactor), 1);
    }

    #[test]
    fn fx_proximity_requires_fired_event() {
        let mut run = Run::new();
        let ev = EVENTS.iter().find(|e| e.id == "polar_star").unwrap();
        run.pos = ev.trigger_m;
        assert_eq!(fx_proximity(&run, "polar_star", 80.0, 200.0), 0.0);
        run.fired_events.push("polar_star");
        assert_eq!(fx_proximity(&run, "polar_star", 80.0, 200.0), 1.0);
        run.pos = ev.trigger_m + 500.0;
        assert_eq!(fx_proximity(&run, "polar_star", 80.0, 200.0), 0.0);
    }
}
