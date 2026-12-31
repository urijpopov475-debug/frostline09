//! Меню перед отправлением и путевой журнал.
use super::*;
use crate::consist::Fault;
use crate::voyage::BADGES;

pub(super) const SPECS: [&str; 5] = ["121 км/ч · Универсальный. Прочность 100.",
                "105 км/ч · Бронепоезд. Прочность 130, тяга −9%.",
                "153 км/ч · Тяга +18%, расход угля +12%.",
                "119 км/ч · Теплопотери −18%. Прочность 90.",
                "128 км/ч · Давление +14%, уголь +9%. Корпус 115."];
pub(super) const DIFFICULTY: [&str; 3] = ["Больше запасов. Мосты выдерживают на 6 км/ч больше.", "Обычный расход тепла и топлива.", "Меньше запасов. Лимиты ниже на 4 км/ч, мороз крепче."];
pub(super) const MEMBERS: [&str; 3] = ["Механик. Берёт из депо две дополнительные запчасти.", "Кочегар. Экономит 12% угля в пути.", "Машинист. Тормозит на 20% сильнее."];
pub(super) const LINES: [(&str, &str); 2] = [
                ("1     ОБХОД", "Завал уже расчистили. Лимит на мосту останется прежним."),
                ("2     ГРУЗОВАЯ ВЕТКА", "+16 угля и 2 запчасти. Впереди завал. Мост длиннее на 48 м, лимит ниже на 5 км/ч."),
            ];
pub(super) const MODES: [&str; 3] = ["ДО КУПОЛА", "БЕСКОНЕЧНЫЙ", "РЕЙС ДНЯ"];
pub(super) const LEVELS: [&str; 3] = ["ЛЁГКИЙ", "ОБЫЧНЫЙ", "ТЯЖЁЛЫЙ"];
pub(super) const LOCOS: [&str; 5] = ["СЕВЕР", "БАСТИОН", "СТРИЖ", "БОРЕЙ", "КЕДР"];
pub(super) const PAINT: [&str; 3] = ["ЗАВОДСКАЯ", "СИГНАЛ", "ИНЕЙ"];
pub(super) const PREVIEW: Rect = Rect { x: 30.0, y: 466.0, w: 480.0, h: 144.0 };

pub(super) fn workshop_row(i: usize) -> Rect {
    Rect::new(30.0, 211.0 + i as f32 * 117.0, 480.0, 103.0)
}
pub(super) const CREW: [&str; 3] = ["МАРА", "ЛЕВ", "АСЯ"];

pub(super) fn row(y: f32) -> Rect { Rect::new(30.0, y, 480.0, 58.0) }
pub(super) fn option(y: f32, i: usize, n: usize) -> Rect {
    let w = 486.0 / n as f32;
    Rect::new(30.0 + i as f32 * w, y, w - 6.0, 54.0)
}
fn picked(input: &InputFrame, y: f32, n: usize) -> Option<usize> {
    (0..n).find(|&i| input.press_in(option(y, i, n)))
}
fn tabs(f: &Fonts, input: &InputFrame, y: f32, labels: &[&str], selected: usize) {
    for (i, label) in labels.iter().enumerate() {
        let r = option(y, i, labels.len());
        let active = selected == i;
        let bg = if active { 0x31302A } else if input.hover_in(r) { 0x213544 } else { 0x13222D };
        fill(r.x, r.y, r.w, r.h, rgb(bg));
        text_center_rect(f, label, r, Face::Head, 18.0, if active { C_WARM } else { C_SNOW });
        if active { fill(r.x, r.bottom() - 3.0, r.w, 3.0, C_WARM); }
    }
}

fn action(f: &Fonts, input: &InputFrame, r: Rect, label: &str, primary: bool) {
    button(f, r, label, None, if primary { BtnKind::Primary } else { BtnKind::Secondary },
        C_FROST, BtnStyle::new(input, r, false));
}

fn level_bar(f: &Fonts, label: &str, y: f32, value: u8) {
    let r = row(y);
    fill(r.x, y, r.w, r.h, rgb(0x11202B));
    text(f, label, 46.0, y + 35.0, Face::Head, 19.0, C_SNOW);
    text_right(f, &format!("{}%", value * 20), 494.0, y + 35.0, Face::Bold, 16.0, C_FROST);
    for i in 0..5 {
        fill(210.0 + i as f32 * 44.0, y + 23.0, 39.0, 12.0, if i < value { C_FROST } else { rgb(0x2A3C48) });
    }
}

fn volume(input: &InputFrame, y: f32) -> Option<u8> {
    let r = row(y);
    input.pointers.iter().chain(&input.presses).find(|&&p| r.contains(p))
        .map(|p| ((p.x - 206.0) / 44.0).ceil().clamp(0.0, 5.0) as u8)
}

pub(super) fn open_depot(g: &mut Game) {
    g.go_menu();
    g.book.retry_seed = None;
    g.book.depot_hint = None;
    g.book.page = Page::Depot;
}

pub(super) fn interact(g: &mut Game, input: &InputFrame, cues: &mut Vec<Cue>) {
    if !input.presses.is_empty() || input.confirm || input.back {
        cues.push(Cue::Click);
    }
    let back = input.back || input.pause;
    match g.book.page {
        Page::Depot => {
            if back || input.press_in(option(860.0, 0, 3)) {
                g.book.page = Page::None;
                g.book.retry_seed = None;
                return;
            }
            let p = &mut g.book.preferences;
            if let Some(i) = picked(input, 103.0, 3) {
                p.endless = i == 1;
                p.daily = i == 2;
                if p.daily { g.book.retry_seed = None; }
            }
            if let Some(i) = picked(input, 234.0, 3) { p.difficulty = i as u8; }
            if let Some(i) = picked(input, 365.0, LOCOS.len()) {
                if g.book.log.has_loco(i as u8) {
                    p.loco = i as u8;
                    g.book.depot_hint = None;
                } else {
                    g.book.depot_hint = Some(if i == 3 {
                        "Борей откроется за остановку на всех станциях этапа."
                    } else {
                        "Кедр откроется после первой победы."
                    });
                }
            }
            if input.press_in(PREVIEW) {
                let next = (1..=3).map(|i| (p.paint + i) % 3)
                    .find(|&n| g.book.log.has_paint(n)).unwrap_or(0);
                g.book.depot_hint = (p.paint == next).then_some("Первая станция откроет окраску «Сигнал».");
                p.paint = next;
            }
            if let Some(i) = picked(input, 650.0, 3) { p.crew = i as u8; }
            if input.press_in(row(750.0)) { p.tutorial = !p.tutorial; }
            if input.press_in(depart()) || input.confirm { g.launch(); }
        }
        Page::History => {
            if back || input.press_in(row(870.0)) { g.book.page = Page::None; return; }
            for (i, entry) in g.book.log.recent.iter().enumerate() {
                if input.press_in(history_row(i)) {
                    g.book.retry_seed = Some(entry.seed);
                    g.book.preferences.daily = false;
                    g.book.depot_hint = None;
                    g.book.page = Page::Depot;
                    break;
                }
            }
        }
        Page::Settings => {
            if back || input.press_in(row(870.0)) {
                g.book.page = Page::None;
                g.book.persist_preferences();
                return;
            }
            if let Some(i) = picked(input, 793.0, 2) {
                i18n::set(i == 0);
                g.toast = None; // прошлое уведомление могло быть собрано на другом языке
            }
            if let Some(i) = picked(input, 116.0, 4) {
                if i == 0 {
                    g.book.preferences.auto = true;
                    g.gfx = GfxMode::Med;
                } else {
                    g.set_gfx(PRESETS[i - 1]);
                }
            }
            if input.press_in(row(292.0)) { g.toggle_sound(); }
            let p = &mut g.book.preferences;
            let old = (p.music, p.effects);
            if let Some(v) = volume(input, 360.0) { p.music = v; }
            if let Some(v) = volume(input, 428.0) { p.effects = v; }
            if input.press_in(row(561.0)) && crate::device().haptics {
                p.vibration = !p.vibration;
                if p.vibration { crate::vibrate(32); }
            }
            if input.press_in(row(629.0)) && crate::device().fullscreen { crate::toggle_fullscreen(); }
            if !input.presses.is_empty() || old != (p.music,p.effects) { g.book.persist_preferences(); }
        }
        Page::Workshop => {
            if back || input.press_in(row(870.0)) {
                g.book.page = Page::None;
                return;
            }
            for (i, part) in Fault::ALL.into_iter().enumerate() {
                if input.press_in(workshop_row(i)) && g.repair_part(part) {
                    if g.run.faults_count() == 0 { g.book.page = Page::None; }
                    break;
                }
            }
        }
        Page::Fork => {
            if input.press_in(fork_option(0)) || input.choice_keys[0] { g.take_branch(false); }
            else if input.press_in(fork_option(1)) || input.choice_keys[1] { g.take_branch(true); }
            else if back || input.press_in(row(744.0)) { g.go_menu(); }
        }
        Page::None => {}
    }
}

pub(super) fn depart() -> Rect { Rect::new(192.0, 860.0, 318.0, 54.0) }
pub(super) fn history_row(i: usize) -> Rect { Rect::new(30.0, 181.0 + i as f32 * 54.0, 480.0, 49.0) }
pub(super) fn fork_option(i: usize) -> Rect { Rect::new(46.0, 392.0 + i as f32 * 139.0, 448.0, 124.0) }

pub(super) fn draw(g: &Game, f: &Fonts, input: &InputFrame, layout: &Layout) {
    let bg = rgb(0x080F16);
    let p = &g.book.preferences;
    let title = match g.book.page {
        Page::Depot => "ДЕПО",
        Page::History => "БОРТОВОЙ ЖУРНАЛ",
        Page::Workshop => "МАСТЕРСКАЯ",
        Page::Settings => "НАСТРОЙКИ",
        Page::Fork => {
            layout.cover(rgba(0x04080C, 0.86));
            text(f, "СТРЕЛОЧНЫЙ ПОСТ", 46.0, 220.0, Face::Bold, 15.0, C_WARM);
            text(f, "ВЫБЕРИ ПУТЬ", 46.0, 262.0, Face::Head, 34.0, C_SNOW);
            let dest = STATION_NAMES[g.run.next_station.min(4)];
            text(f, &crate::i18n::loc!("Следующая станция — «{}»", "Next stop — {}", tr(dest)), 46.0, 295.0, Face::Body, 16.0, MUTED);
            // Схема соединения путей.
            for (dir, col) in [(-1.0, C_FROST), (1.0, C_WARM)] {
                let y = 344.0 + dir * 17.0;
                draw_line(90.0, 344.0, 138.0, y, 2.5, col);
                draw_line(138.0, y, 401.0, y, 2.5, col);
                draw_line(401.0, y, 450.0, 344.0, 2.5, col);
                draw_circle(270.0, y, 5.0, col);
            }
            for (i, (name, desc)) in LINES.iter().enumerate() {
                let r = fork_option(i);
                let col = if i == 0 { C_FROST } else { C_WARM };
                panel(r.x,r.y,r.w,r.h, if input.hover_in(r) { rgb(0x243844) } else { rgb(0x12212C) }, C_FROST, col);
                let name = if crate::device().touch { name.trim_start_matches(['1', '2', ' ']) } else { name };
                text(f, name, r.x+20.0, r.y+34.0, Face::Head, 21.0, col);
                draw_wrapped(f,desc,r.x+20.0,r.y+64.0,Face::Body,16.0,C_SNOW,r.w-40.0,21.0);
            }
            action(f,input,row(744.0),"СОХРАНИТЬ И ВЫЙТИ",false);
            return;
        }
        Page::None => return,
    };
    if g.book.page == Page::Depot {
        fill(0.0,-layout.extra,540.0,467.0+layout.extra,bg);
        fill(0.0,610.0,540.0,350.0+layout.extra,bg);
    } else { layout.cover(bg); }
    text(f,title,30.0,58.0,Face::Head,32.0,C_SNOW);
    let route = match g.book.page {
        Page::Workshop => crate::i18n::loc!("ЗАПЧАСТИ    {:.0}", "PARTS    {:.0}", g.run.parts),
        Page::Depot if p.daily => "СМЕНА В 00:00 UTC".into(),
        Page::Depot if g.book.retry_seed.is_some() => format!("№ {}", g.book.retry_seed.unwrap()),
        _ => "FROSTLINE 09".into(),
    };
    text_right(f,&route,510.0,55.0,Face::Bold,15.0,C_FROST);
    let heading = |s: &str,y| section_label(f,s,30.0,y,510.0,C_WARM);
    let detail = |s: &str,y| text(f,s,30.0,y,Face::Body,16.0,MUTED);
    match g.book.page {
        Page::Workshop => {
            let r = &g.run;
            heading("РЕМОНТ НА СТАНЦИИ", 110.0);
            detail("1 запчасть за узел. Ремонт даёт до 30 корпуса.", 144.0);
            text(f, &crate::i18n::loc!("Корпус    {:.0} / {:.0}", "Hull    {:.0} / {:.0}", r.hull, r.max_hull()), 30.0, 184.0, Face::Bold, 18.0, C_FROST);
            for (i, part) in Fault::ALL.into_iter().enumerate() {
                let rect = workshop_row(i);
                let damaged = r.broken(part);
                let col = if damaged { C_WARM } else { MUTED };
                fill(rect.x, rect.y, rect.w, rect.h, rgb(if damaged { 0x30281E } else { 0x111C25 }));
                text(f, part.label(), 48.0, rect.y + 39.0, Face::Head, 23.0, col);
                let status = if !damaged { "Исправен" } else { part.effect() };
                text(f, status, 48.0, rect.y + 73.0, Face::Body, 16.0, C_SNOW);
                if damaged {
                    let action = if r.parts >= 1.0 { "ПОЧИНИТЬ" } else { "НЕТ ЗАПЧАСТЕЙ" };
                    text_right(f, action, 490.0, rect.y + 56.0, Face::Head, 18.0, col);
                }
            }
            action(f, input, row(870.0), "НА СТАНЦИЮ", true);
        }
        Page::Depot => {
            heading("МАРШРУТ",92.0);
            tabs(f,input,103.0,&MODES,if p.daily { 2 } else { p.endless as usize });
            detail(if p.daily { "Один путь для всех. Меняется каждый день в 00:00 UTC." } else if p.endless { "Каждые 20 км меняется путь и крепчает мороз." } else { "20 км до Купола. Четыре станции и две развилки." },181.0);
            heading("СЛОЖНОСТЬ",223.0);
            tabs(f,input,234.0,&LEVELS,p.difficulty as usize);
            detail(DIFFICULTY[p.difficulty as usize],312.0);
            heading("ЛОКОМОТИВ",354.0);
            tabs(f,input,365.0,&LOCOS,p.loco as usize);
            for i in 3..LOCOS.len() {
                if !g.book.log.has_loco(i as u8) {
                    let r = option(365.0, i, LOCOS.len());
                    fill(r.x, r.y, r.w, r.h, rgba(0x080F16, 0.45));
                    let x = r.x + 0.5 * r.w;
                    draw_rectangle_lines(x-4.0, r.y+39.0, 8.0, 9.0, 2.0, MUTED);
                    fill(x-6.0,r.y+43.0,12.0,7.0,MUTED);
                }
            }

            detail(g.book.depot_hint.unwrap_or(SPECS[p.loco as usize]), 447.0);
            fill(30.0, 473.0, 270.0, 33.0, rgba(0x070D15, 0.92));
            text(f, &crate::i18n::loc!("ОКРАСКА    {}    ›", "LIVERY    {}    ›", tr(PAINT[p.paint as usize])), 43.0, 495.0, Face::Bold, 16.0, C_FROST);
            heading("НАПАРНИК",639.0);
            tabs(f,input,650.0,&CREW,p.crew as usize);
            detail(MEMBERS[p.crew as usize],730.0);
            action(f,input,row(750.0), if p.tutorial { "ОБУЧЕНИЕ   /   ВКЛ" } else { "ОБУЧЕНИЕ   /   ВЫКЛ" },false);
            if g.book.saved.is_some() {
                text_center(f,"Отправление заменит сохранённый рейс",270.0,840.0,Face::Bold,15.0,C_WARM);
            }
            action(f,input,option(860.0,0,3),"НАЗАД",false);
            action(f,input,depart(),"ОТПРАВИТЬСЯ",true);
        }
        Page::Settings => {
            heading("ГРАФИКА",102.0);
            let idx = if p.auto { 0 } else { PRESETS.iter().position(|&m|m==g.gfx).unwrap_or(0)+1 };
            tabs(f,input,116.0,&["АВТО","ECO","MED","ULTRA"],idx);
            detail(&format!("{}   /   {}",g.gfx.label(),tr(g.gfx.desc())),201.0);
            heading("ЗВУК",274.0);
            action(f,input,row(292.0),if g.sound_on {"ЗВУК   /   ВКЛ"} else {"ЗВУК   /   ВЫКЛ"},false);
            level_bar(f,"Музыка",360.0,p.music);
            level_bar(f,"Эффекты",428.0,p.effects);
            heading("УСТРОЙСТВО",546.0);
            let device = crate::device();
            if device.haptics {
                let label = if p.vibration { "ВИБРАЦИЯ   /   ВКЛ" } else { "ВИБРАЦИЯ   /   ВЫКЛ" };
                action(f, input, row(561.0), label, false);
            } else {
                detail("Вибрация на этом устройстве недоступна.", 597.0);
            }
            if device.fullscreen {
                action(f, input, row(629.0), "ПОЛНЫЙ ЭКРАН", false);
            } else if device.bundled {
                detail("Полноэкранный режим включён.", 665.0);
            }
            #[cfg(target_arch = "wasm32")]
            let hint = if device.bundled {
                "Игра работает без интернета. Рейсы и журнал хранятся на этом устройстве. Удаление приложения сотрёт их."
            } else {
                "Для игры без сети дождись первой загрузки и добавь игру на главный экран. На iPhone открой в Safari меню «Поделиться» и выбери «На экран Домой»."
            };
            #[cfg(not(target_arch = "wasm32"))]
            let hint = "Настройки, текущий рейс и журнал хранятся на этом компьютере.";
            draw_wrapped(f, hint, 30.0, 715.0, Face::Body, 15.0, C_SNOW, 470.0, 19.0);
            tabs(f,input,793.0,&["Русский","English"],usize::from(!i18n::ru()));
            action(f,input,row(870.0),"ГОТОВО",true);
        }
        Page::History => {
            let log = &g.book.log;
            text(f,&crate::i18n::loc!("Рейсы   {}       Победы   {}       Путь   {:.1} км", "Runs   {}       Wins   {}       Distance   {:.1} km",log.count,g.wins,log.meters as f64 /1000.0),
                30.0,102.0,Face::Bold,17.0,C_SNOW);
            heading("ПОСЛЕДНИЕ РЕЙСЫ",148.0);
            detail("Нажми на запись, чтобы повторить маршрут.",171.0);
            if log.recent.is_empty() { detail("Здесь появятся итоги первого рейса.",245.0); }
            for (i,e) in log.recent.iter().take(5).enumerate() {
                let r = history_row(i);
                fill(r.x,r.y,r.w,r.h,if input.hover_in(r){rgb(0x213544)} else {rgb(0x13202A)});
                text(f,&e.label,43.0,r.y+31.0,Face::Head,17.0,C_SNOW);
                text_right(f,&format!("{}    {}",distance(e.distance as f32),fmt_time(e.time as f32)),496.0,r.y+30.0,Face::Bold,15.0,C_FROST);
            }
            heading(&crate::i18n::loc!("ДОСТИЖЕНИЯ    {} / {}", "ACHIEVEMENTS    {} / {}",log.badges.count_ones(),BADGES.len()),487.0);
            for (i,(title,desc)) in BADGES.iter().enumerate() {
                let y = 520.0 + i as f32 * 43.0;
                let got = log.badges & (1<<i) != 0;
                let col = if got { C_WARM } else { MUTED };
                draw_circle_lines(42.0,y+3.0,8.0,2.0,col);
                if got { draw_circle(42.0,y+3.0,4.0,col); }
                text(f,title,65.0,y,Face::Bold,16.0,col);
                text(f,desc,65.0,y+18.0,Face::Body,14.0,MUTED);
            }
            action(f,input,row(870.0),"НАЗАД",true);
        }
        _ => {}
    }
}

pub(super) fn lesson(g:&Game, f:&Fonts, layout:&Layout) -> bool {
    let r = &g.run;
    let (title, detail, highlight) = match r.lesson {
        1 => ("01    РАЗГОН", "Удерживай «Тягу» до 20 км/ч.",Some(layout.boost)),
        2 => ("02    ТОРМОЖЕНИЕ","Теперь зажми «Тормоз». Снизь скорость до 12 км/ч.",Some(layout.brake)),
        3 => ("03    СВОБОДНЫЙ ХОД","Набери скорость. Отпускай тягу, чтобы котёл восстановил давление.",None),
        4 if r.pos > 3650.0 && r.next_station == 0 => ("04    ПЕРРОН","Остановись в зоне станции с 3910 до 4055 м. Получишь припасы.",Some(layout.brake)),
        _ => return false,
    };
    let x = (layout.wide.max(LOGICAL_W) - LOGICAL_W) * 0.5;
    let y = if layout.wide > 0.0 {116.0} else { HUD_H + 12.0 - layout.extra };
    fill(x+22.0,y,496.0,84.0,rgba(0x080F16,0.94));
    text(f,title,x+40.0,y+25.0,Face::Bold,15.0,C_WARM);
    draw_wrapped(f,detail,x+40.0,y+49.0,Face::Body,16.0,C_SNOW,456.0,20.0);
    if let Some(r)=highlight {
        draw_rectangle_lines(r.x,r.y,r.w,r.h,4.0,with_a(C_WARM,0.75+0.2*(g.time*4.0).sin()));
    }
    true
}
