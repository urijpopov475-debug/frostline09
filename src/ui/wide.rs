//! Landscape controls use the same actions as portrait. A single set of
//! rectangles drives both drawing and hit testing, including the volume bars.
use super::*;
use crate::{consist::Fault, voyage::BADGES};
use pages::{option, row};

impl Layout {
    pub fn landscape(&mut self, w: f32) {
        self.wide = w;
        let side = (w * 0.26).min(295.0);
        let aux = (w - side * 2.0 - 48.0) / 2.0;
        self.brake = Rect::new(10.0, 425.0, side, 105.0);
        self.boost = Rect::new(w - side - 10.0, 425.0, side, 105.0);
        self.emergency = Rect::new(side + 19.0, 472.0, aux, 58.0);
        self.cruise = Rect::new(w - side - 19.0 - aux, 472.0, aux, 58.0);
        self.pause = Rect::new(w-62.0, 7.0, 52.0, 52.0);
        self.sound = Rect::new(w-174.0, 7.0, 51.0, 52.0);
        self.gfx = Rect::new(w-119.0, 7.0, 53.0, 52.0);
    }
}

pub(super) fn driving(g: &Game) -> bool {
    g.book.page == Page::None && g.screen == Screen::Driving && g.run.active_event.is_none()
}

fn slot(r: Rect, i: usize, n: usize) -> Rect {
    let w = (r.w + 6.0) / n as f32;
    Rect::new(r.x + i as f32 * w, r.y, w-6.0, r.h)
}

struct Grid {
    left: f32,
    right: f32,
    width: f32,
    actions: Vec<(Rect, Rect)>,
}

impl Grid {
    fn col(&self, side: usize, y: f32, h: f32) -> Rect {
        Rect::new(if side == 0 {self.left} else {self.right}, y, self.width, h)
    }

    fn get(&self, original: Rect) -> Rect {
        self.actions.iter().find(|p| p.0 == original).expect("unmapped landscape action").1
    }

    fn add(&mut self, src: Rect, side: usize, y: f32, h: f32) {
        self.actions.push((src, self.col(side, y, h)));
    }

    fn tabs(&mut self, old: f32, side: usize, y: f32, n: usize) {
        for i in 0..n {
            self.actions.push((option(old, i, n), slot(self.col(side,y,51.0),i,n)));
        }
    }

    fn new(g: &Game, f: &Fonts, l: &Layout) -> Self {
        let margin = (l.wide * 0.035).clamp(14.0, 48.0);
        let mut grid = Self { left: margin, right: l.wide*0.5+14.0, width: l.wide*0.5-14.0-margin, actions: Vec::with_capacity(20) };
        match g.book.page {
            Page::Depot => {
                grid.tabs(103.0, 0, 99.0, 3);
                grid.tabs(234.0, 1, 55.0, 3);
                grid.tabs(365.0, 1, 173.0, 5);
                grid.tabs(650.0, 1, 292.0, 3);
                grid.add(pages::PREVIEW, 0, 210.0, 213.0);
                grid.add(row(750.0), 1, 392.0, 52.0);
                grid.add(option(860.0,0,3),0,464.0,58.0);
                grid.add(pages::depart(),1,464.0,58.0);
            }
            Page::Settings => {
                grid.tabs(116.0,0,105.0,4);
                grid.tabs(793.0,0,245.0,2);
                for (i,y) in [292.0,360.0,428.0,561.0,629.0].iter().enumerate() {
                    grid.add(row(*y),1,[67.0,132.0,197.0,302.0,367.0][i],56.0);
                }
                grid.add(row(870.0),1,464.0,58.0);
            }
            Page::History => {
                for i in 0..5 { grid.add(pages::history_row(i),0,167.0+54.0*i as f32,49.0); }
                grid.add(row(870.0),0,464.0,58.0);
            }
            Page::Workshop => {
                for i in 0..5 { grid.add(pages::workshop_row(i),1,24.0+99.0*i as f32,92.0); }
                grid.add(row(870.0),0,464.0,58.0);
            }
            Page::Fork => {
                for i in 0..2 { grid.add(pages::fork_option(i),1,74.0+190.0*i as f32,164.0); }
                grid.add(row(744.0),0,464.0,58.0);
            }
            Page::None => match g.screen {
                Screen::Menu => {
                    grid.add(l.start,1,117.0,86.0);
                    grid.add(l.help,1,215.0,59.0);
                    grid.add(l.settings,1,284.0,59.0);
                    grid.add(l.journal(g.book.saved.is_some()),1,353.0,59.0);
                    if g.book.saved.is_some() { grid.add(l.new_trip,1,422.0,59.0); }
                }
                Screen::Help => grid.add(HELP_CLOSE,1,471.0,53.0),
                Screen::Paused => {
                    for (i,r) in [PAUSE_RESUME, PAUSE_OPTIONS, PAUSE_HELP, PAUSE_RESTART, PAUSE_MENU].iter().enumerate() {
                        grid.add(*r,1,75.0+80.0*i as f32,68.0);
                    }
                }
                Screen::Station => {
                    grid.add(ST_REPAIR,0,291.0,66.0);
                    grid.add(ST_WARM,0,367.0,66.0);
                    grid.add(ST_DEPART,0,456.0,64.0);
                    for i in 0..4 { grid.add(station_upgrade_btn(i),1,71.0+i as f32*114.0,104.0); }
                    let base = Layout::station();
                    for (i,src) in [base.sound,base.gfx].iter().enumerate() {
                        grid.actions.push((*src, slot(grid.col(0,10.0,44.0),i,2)));
                    }
                }
                Screen::Outcome => {
                    grid.add(OUT_NEW,1,308.0,66.0);
                    grid.add(OUT_MENU,1,384.0,58.0);
                    grid.add(OUT_HELP,1,452.0,58.0);
                }
                Screen::Driving => if let Some(idx) = g.run.active_event {
                    let layout = event_layout(f, g, idx);
                    let count = layout.choices.len();
                    let h = (490.0 / count as f32).min(200.0);
                    for (i,src) in layout.choices.iter().enumerate() {
                        grid.add(*src,1,270.0 + (i as f32 - count as f32*0.5)*h,h-9.0);
                    }
                }
            }
        }
        grid
    }
}

pub(super) fn remap(g: &Game, f: &Fonts, input: &InputFrame, l: &Layout) -> InputFrame {
    let grid = Grid::new(g,f,l);
    let map = |p: &Vec2| grid.actions.iter().find(|(_,r)|r.contains(*p))
        .map(|(src,r)| vec2(src.x + src.w*(p.x-r.x)/r.w, src.y + src.h*0.5));
    let mut out = input.clone();
    out.presses = input.presses.iter().filter_map(map).collect();
    out.pointers = input.pointers.iter().filter_map(map).collect();
    out
}

fn fit(f:&Fonts, label:&str, r:Rect, size:f32, color:Color) {
    let size = size.min(size * r.w / text_w(f,label,Face::Bold,size).max(1.0));
    text(f,label,r.x,r.y,Face::Bold,size,color);
}

fn body(f:&Fonts, label:&str, r:Rect, color:Color) {
    let mut size = 17.0;
    while size > 12.0 && wrap_text(f,label,Face::Body,size,r.w).len() as f32 * (size+3.0) > r.h {
        size -= 1.0;
    }
    draw_wrapped(f,label,r.x,r.y+size,Face::Body,size,color,r.w,size+3.0);
}

fn key(f:&Fonts,input:&InputFrame,r:Rect,label:&str,primary:bool) {
    let col = if primary {C_WARM} else {C_FROST};
    let bg = if primary { C_BRASS } else if input.down_in(r) || input.hover_in(r) { rgb(0x253947) } else { rgb(0x13222D) };
    panel(r.x,r.y,r.w,r.h,bg,with_a(col,0.22),col);
    text_center_rect(f,label,r,Face::Head,21.0,if primary {rgb(0x170F0B)} else {C_SNOW});
}

fn stats(f:&Fonts,g:&Game,x:f32,y:f32,w:f32) {
    let r = &g.run;
    for (i,(label,value,max,col,low)) in [
        ("УГОЛЬ",r.coal,COAL_MAX,C_WARM,15.0), ("ЗАПЧАСТИ",r.parts,PARTS_MAX,C_SNOW,1.0),
        ("ТЕПЛО",r.heat,HEAT_MAX,C_FROST,20.0), ("ДАВЛЕНИЕ",r.pressure,PRESSURE_MAX,C_WARM,15.0),
        ("МОРАЛЬ",r.morale,MORALE_MAX,C_FROST,20.0), ("КОРПУС",r.hull,r.max_hull(),C_FROST,30.0)
    ].iter().enumerate() {
        let step = w/6.0;
        let x = x + step * i as f32;
        let col = if value < low {C_ALARM} else {*col};
        text_center_rect(f,label,Rect::new(x,y,step,18.0),Face::Bold,14.0,MUTED);
        text_center(f,&format!("{value:.0}"), x+step*0.5,y+40.0,Face::Head,23.0,col);
        pbar(x+4.0,y+46.0,step-8.0,4.0,value/max,col,rgb(0x263743));
    }
}

fn cab(g:&Game,f:&Fonts,input:&InputFrame,l:&Layout) {
    let w = l.wide;
    let r = &g.run;
    let bg = rgb(0x070F16);
    fill(0.0,0.0,w,108.0,bg);
    let speed_w = (w*0.125).min(144.0);
    text_center(f,&format!("{:.0}",r.speed),speed_w*0.5,40.0,Face::Head,38.0,C_SNOW);
    text_center(f,"КМ/Ч",speed_w*0.5,57.0,Face::Bold,13.0,C_FROST);
    stats(f,g,speed_w,8.0,w-speed_w-184.0);
    key(f,input,l.gfx,g.gfx.label(),false);
    key(f,input,l.pause,"II",false);
    key(f,input,l.sound,"",false);
    let x = l.sound.x + 23.0;
    let y = l.sound.y + 26.0;
    let ink = if g.sound_on {C_FROST} else {MUTED};
    fill(x-8.0,y-5.0,8.0,10.0,ink);
    draw_triangle(vec2(x-6.0,y),vec2(x+3.0,y-10.0),vec2(x+3.0,y+10.0),ink);
    if g.sound_on {
        for radius in [9.0,14.0] { ui_arc(x,y,radius,2.0,-0.65,0.65,ink,8); }
    } else {
        draw_line(x-12.0,y+13.0,x+13.0,y-12.0,2.5,C_ALARM);
    }
    let ratio = (r.pos / TRACK_END).clamp(0.0, 1.0);
    pbar(10.0,70.0,w-20.0,3.0,ratio,C_FROST,rgb(0x2D414C));
    for st in STATION_POS {
        draw_circle(10.0+(w-20.0)*st/TRACK_END,71.5,4.0,if st>r.pos {C_WARM} else {C_FROST});
    }
    let a = g.alert();
    fit(f,&a.text,Rect::new(14.0,97.0,w*0.59,0.0),17.0,tone_color(a.tone));
    let target = if r.next_station == 4 {"ДО КУПОЛА"} else {"ДО СТАНЦИИ"};
    let line = format!("{}  {}   {}",tr(target),distance(r.distance_to_target()),eta(r));
    text_center_rect(f,&line,Rect::new(w*0.61,76.0,w*0.39-8.0,31.0),Face::Bold,16.0,C_WARM);
    fill(0.0,415.0,w,125.0,with_a(bg,0.94));
    let mid = w - l.brake.w*2.0 - 40.0;
    let (ahead,col) = next_sign(g);
    let grade = g.track.grade(r.pos)*100.0;
    let route = format!("{}  ·  {grade:+.1}%{}",route_text(r),
        if r.faults_count()>0 { format!("  ·  {} {}",tr("ОТКАЗЫ"),r.faults_count()) } else { String::new() });
    text_center_rect(f,&route,Rect::new((w-mid)*0.5,417.0,mid,23.0),Face::Bold,14.0,MUTED);
    text_center_rect(f,&ahead,Rect::new((w-mid)*0.5,438.0,mid,27.0),Face::Head,21.0,col);
    auxiliaries(g,f,input,l);
    for (rect,label,sub,val,col,pressed) in [
        (l.brake,"ТОРМОЗ",crate::i18n::loc!("До остановки  {:.0} м","Stop in  {:.0} m",g.stopping_distance()),r.brake,C_ALARM,g.pedal_brake||input.brake_key||r.emergency),
        (l.boost,"ТЯГА",crate::i18n::loc!("Уголь  {:.2} / с","Coal  {:.2} / s",r.coal_rate()),r.throttle,C_BRASS,g.pedal_boost||input.boost_key)
    ] {
        let bg = if pressed { mixc(rgb(0x14202B),col,0.22) } else {rgb(0x14202B)};
        panel(rect.x,rect.y,rect.w,rect.h,bg,col,col);
        text_center_rect(f,label,Rect::new(rect.x,rect.y+6.0,rect.w,43.0),Face::Head,29.0,C_SNOW);
        text_center_rect(f,&sub,Rect::new(rect.x,rect.y+46.0,rect.w,27.0),Face::Body,17.0,MUTED);
        pbar(rect.x+13.0,rect.y+84.0,rect.w-26.0,8.0,val,col,bg_dark());
    }
    if !pages::lesson(g,f,l) { draw_toast(g,f,l); }
    if g.flash>0.01 {fill(0.0,108.0,w,307.0,with_a(C_ALARM,g.flash*0.2));}
}

fn bg_dark() -> Color { rgb(0x070D13) }

pub(super) fn draw(g:&Game,f:&Fonts,input:&InputFrame,l:&Layout) {
    if driving(g) { return cab(g,f,input,l); }
    let grid = Grid::new(g,f,l);
    let rect = |s| grid.get(s);
    let col = |i,y,h| grid.col(i,y,h);
    let line = |i,y,s:&str,color| fit(f,s,col(i,y,0.0),16.0,color);
    let title = |i,y,s:&str| fit(f,s,col(i,y,0.0),31.0,C_SNOW);
    let note = |i,y,h,s:&str| body(f,s,col(i,y,h),MUTED);
    let action = |r,s:&str,primary| key(f,input,rect(r),s,primary);
    let tabs = |src,labels:&[&str],active:usize| {
        for (i,label) in labels.iter().enumerate() {
            let r = rect(option(src,i,labels.len()));
            let locked = src == 365.0 && !g.book.log.has_loco(i as u8);
            let color = if locked {MUTED} else if active==i {C_WARM} else {C_SNOW};
            fill(r.x,r.y,r.w,r.h,rgb(if active==i {0x332B20} else {0x12202B}));
            text_center_rect(f,label,r,Face::Head,18.0,color);
            if active==i { fill(r.x,r.bottom()-3.0,r.w,3.0,color); }
            if locked {draw_rectangle_lines(r.x+r.w*0.5-4.0,r.y+37.0,8.0,8.0,2.0,MUTED);}
        }
    };
    let w = l.wide;
    let p = &g.book.preferences;
    let r = &g.run;
    let bg = bg_dark();
    let logo = |y| {
        let box_w = grid.width;
        let size = (box_w/6.8).min(66.0);
        let width = text_w(f,"FROSTLINE 09",Face::Head,size);
        let x = grid.left+(box_w-width)*0.5;
        text(f,"FROSTLINE",x,y,Face::Head,size,C_SNOW);
        text(f,"09",x+text_w(f,"FROSTLINE ",Face::Head,size),y,Face::Head,size,C_WARM);
        text_center(f,"L A S T   E X P R E S S",grid.left+box_w*0.5,y+33.0,Face::Bold,16.0,C_FROST);
    };
    let half = g.book.page==Page::Depot || (g.book.page==Page::None && matches!(g.screen,Screen::Menu|Screen::Paused));
    if half {
        fill(w*0.5,0.0,w*0.5,540.0,with_a(bg,0.96));
        fill(0.0,0.0,w*0.5,if g.book.page==Page::Depot {201.0} else {168.0},with_a(bg,0.96));
        fill(0.0,if g.book.page==Page::Depot {363.0} else {406.0},w*0.5,180.0,with_a(bg,0.94));
    } else { fill(0.0,0.0,w,540.0,with_a(bg,0.97)); }
    match g.book.page {
        Page::Depot => {
            title(0,43.0,"ДЕПО");
            line(0,85.0,if p.daily {"СМЕНА В 00:00 UTC"} else {"МАРШРУТ"}, C_WARM);
            tabs(103.0,&pages::MODES,if p.daily { 2 } else { p.endless as usize });
            note(0,154.0,42.0, if p.daily {"Один путь для всех. Меняется каждый день в 00:00 UTC."}
                else if p.endless {"Каждые 20 км меняется путь и крепчает мороз."}
                else {"20 км до Купола. Четыре станции и две развилки."});
            for (label,y,src,labels,idx,detail) in [
                ("СЛОЖНОСТЬ",41.0,234.0,&pages::LEVELS[..],p.difficulty,pages::DIFFICULTY[p.difficulty as usize]),
                ("ЛОКОМОТИВ",159.0,365.0,&pages::LOCOS[..],p.loco,g.book.depot_hint.unwrap_or(pages::SPECS[p.loco as usize])),
                ("НАПАРНИК",278.0,650.0,&pages::CREW[..],p.crew,pages::MEMBERS[p.crew as usize])
            ] {
                line(1,y,label,C_WARM);
                tabs(src,labels,idx as usize);
                note(1,y+69.0,40.0,detail);
            }
            key(f,input,col(0,368.0,52.0),&format!("{}    {}    ›",tr("ОКРАСКА"),tr(pages::PAINT[p.paint as usize])),false);
            if g.book.saved.is_some(){line(0,447.0,"Отправление заменит сохранённый рейс",C_WARM);}
            action(row(750.0), if p.tutorial {"ОБУЧЕНИЕ   /   ВКЛ"} else {"ОБУЧЕНИЕ   /   ВЫКЛ"},false);
            action(option(860.0,0,3),"НАЗАД",false);
            action(pages::depart(),"ОТПРАВИТЬСЯ",true);
        }
        Page::Settings => {
            title(0,47.0,"НАСТРОЙКИ");
            line(0,91.0,"ГРАФИКА",C_WARM);
            let idx = if p.auto {0} else {PRESETS.iter().position(|&m|m==g.gfx).unwrap_or(0)+1};
            tabs(116.0,&["АВТО","ECO","MED","ULTRA"],idx);
            note(0,165.0,46.0,g.gfx.desc());
            line(0,230.0,"ЯЗЫК",C_WARM);
            tabs(793.0,&["Русский","English"],usize::from(!i18n::ru()));
            let d = crate::device();
            note(0,326.0,146.0,if d.bundled {"Игра работает без интернета. Рейсы и журнал хранятся на этом устройстве. Удаление приложения сотрёт их."}
                else if cfg!(target_arch="wasm32") {"Для игры без сети дождись первой загрузки и добавь игру на главный экран. На iPhone открой в Safari меню «Поделиться» и выбери «На экран Домой»."}
                else {"Настройки, текущий рейс и журнал хранятся на этом компьютере."});
            line(1,49.0,"ЗВУК",C_WARM);
            action(row(292.0),if g.sound_on {"ЗВУК   /   ВКЛ"} else {"ЗВУК   /   ВЫКЛ"},false);
            for (src,label,value) in [(360.0,"Музыка",p.music),(428.0,"Эффекты",p.effects)] {
                let r = rect(row(src));
                fit(f,label,Rect::new(r.x,r.y+34.0,r.w*0.34,0.0),17.0,C_SNOW);
                for k in 0..5 {
                    let step = r.w*44.0/480.0;
                    fill(r.x+r.w*176.0/480.0+k as f32*step,r.y+22.0,step-4.0,13.0,
                        if k<value {C_FROST} else {rgb(0x253A46)});
                }
                text_right(f,&format!("{}%",20*value),r.right(),r.y+34.0,Face::Bold,15.0,C_SNOW);
            }
            line(1,286.0,"УСТРОЙСТВО",C_WARM);
            if d.haptics { action(row(561.0),if p.vibration {"ВИБРАЦИЯ   /   ВКЛ"} else {"ВИБРАЦИЯ   /   ВЫКЛ"},false); }
            else {note(1,317.0,40.0,"Вибрация на этом устройстве недоступна.");}
            if d.fullscreen {action(row(629.0),"ПОЛНЫЙ ЭКРАН",false);}
            else if d.bundled {note(1,382.0,40.0,"Полноэкранный режим включён.");}
            action(row(870.0),"ГОТОВО",true);
        }
        Page::History => {
            let log = &g.book.log;
            title(0,52.0,"БОРТОВОЙ ЖУРНАЛ");
            line(0,91.0,&crate::i18n::loc!("Рейсы {}    Победы {}    Путь {:.1} км","Runs {}    Wins {}    Distance {:.1} km",log.count,g.wins,log.meters as f64/1000.0),C_FROST);
            line(0,130.0,"ПОСЛЕДНИЕ РЕЙСЫ",C_WARM);
            line(0,154.0,"Нажми на запись, чтобы повторить маршрут.",MUTED);
            if log.recent.is_empty() {note(0,183.0,65.0,"Здесь появятся итоги первого рейса.");}
            for (i,e) in log.recent.iter().take(5).enumerate() {
                let rr = rect(pages::history_row(i));
                fill(rr.x,rr.y,rr.w,rr.h,rgb(0x13222D));
                fit(f,&e.label,Rect::new(rr.x+10.0,rr.y+30.0,rr.w*0.53,0.0),16.0,C_SNOW);
                text_center_rect(f,&format!("{}  {}",distance(e.distance as f32),fmt_time(e.time as f32)),
                    Rect::new(rr.x+rr.w*0.56,rr.y,rr.w*0.44,rr.h),Face::Bold,15.0,C_FROST);
            }
            line(1,47.0,&format!("{}     {} / {}",tr("ДОСТИЖЕНИЯ"),log.badges.count_ones(),BADGES.len()),C_WARM);
            for (i,(name,desc)) in BADGES.iter().enumerate() {
                let y = 88.0+i as f32*56.0;
                let got = log.badges & (1<<i) != 0;
                line(1,y,name,if got {C_WARM}else{C_SNOW});
                note(1,y+2.0,35.0,desc);
            }
            action(row(870.0),"НАЗАД",false);
        }
        Page::Fork => {
            line(0,116.0,"СТРЕЛОЧНЫЙ ПОСТ",C_WARM);
            title(0,165.0,"ВЫБЕРИ ПУТЬ");
            line(0,211.0,STATION_NAMES[r.next_station.min(4)],C_FROST);
            for (i,(name,desc)) in pages::LINES.iter().enumerate() {
                let a = rect(pages::fork_option(i));
                let color = if i==0 {C_FROST} else {C_WARM};
                let y = 274.0 + i as f32*62.0;
                draw_line(grid.left,305.0,grid.left+grid.width*0.2,y,3.0,color);
                draw_line(grid.left+grid.width*0.2,y,grid.left+grid.width*0.8,y,3.0,color);
                draw_line(grid.left+grid.width*0.8,y,grid.left+grid.width,305.0,3.0,color);
                panel(a.x,a.y,a.w,a.h,rgb(0x14212B),color,color);
                let label = if crate::device().touch { name.trim_start_matches(['1','2',' ']) } else {name};
                fit(f,label,Rect::new(a.x+17.0,a.y+38.0,a.w-34.0,0.0),21.0,color);
                body(f,desc,Rect::new(a.x+17.0,a.y+54.0,a.w-34.0,95.0),C_SNOW);
            }
            action(row(744.0),"СОХРАНИТЬ И ВЫЙТИ",false);
        }
        Page::Workshop => {
            title(0,70.0,"МАСТЕРСКАЯ");
            line(0,118.0,"РЕМОНТ НА СТАНЦИИ",C_WARM);
            note(0,143.0,74.0,"1 запчасть за узел. Ремонт даёт до 30 корпуса.");
            line(0,247.0,&format!("{}    {:.0}",tr("ЗАПЧАСТИ"),r.parts),C_FROST);
            line(0,288.0,&format!("{}    {:.0} / {:.0}",tr("КОРПУС"),r.hull,r.max_hull()),C_FROST);
            pbar(grid.left,306.0,grid.width,7.0,r.hull/r.max_hull(),C_FROST,rgb(0x253744));
            for (i,part) in Fault::ALL.into_iter().enumerate() {
                let a = rect(pages::workshop_row(i));
                let hit = r.broken(part);
                let color = if hit {C_WARM} else {MUTED};
                panel(a.x,a.y,a.w,a.h,rgb(if hit {0x32251B} else {0x111F28}),color,color);
                fit(f,part.label(),Rect::new(a.x+14.0,a.y+30.0,a.w*0.55,0.0),19.0,color);
                if hit {
                    text_center_rect(f,if r.parts>=1.0 {"ПОЧИНИТЬ"} else {"НЕТ ЗАПЧАСТЕЙ"},
                        Rect::new(a.x+a.w*0.61,a.y+6.0,a.w*0.38,34.0),Face::Bold,16.0,C_WARM);
                }
                fit(f,if hit {part.effect()} else {"Исправен"},Rect::new(a.x+14.0,a.y+66.0,a.w-28.0,0.0),16.0,C_SNOW);
            }
            action(row(870.0),"НА СТАНЦИЮ",true);
        }
        Page::None => match g.screen {
            Screen::Menu => {
                logo(89.0);
                let save = g.book.saved.as_ref();
                let detail = if let Some(saved) = save {format!("{}  /  {}",tr(SECTOR_NAMES[saved.sector()]),distance(saved.distance()))}
                    else {tr("Выбрать локомотив и напарника").into_owned()};
                let b = rect(l.start);
                key(f,input,b,"",true);
                fit(f,if save.is_some() {"ПРОДОЛЖИТЬ"} else {"НОВЫЙ РЕЙС"},Rect::new(b.x+19.0,b.y+37.0,b.w-35.0,0.0),25.0,bg);
                fit(f,&detail,Rect::new(b.x+19.0,b.y+63.0,b.w-35.0,0.0),15.0,bg);
                for (rr,label) in [(l.help,"КАК ИГРАТЬ"),(l.settings,"НАСТРОЙКИ"),(l.journal(save.is_some()),"ЖУРНАЛ")] {
                    action(rr,label,false);
                }
                if save.is_some() {action(l.new_trip,"НОВЫЙ РЕЙС",false);}
                line(0,458.0,&format!("{}   {}     /     {}   {}",tr("РЕКОРД"),distance(g.best_m),tr("ПОБЕДЫ"),g.wins),C_WARM);
                if g.book.storage_error { note(0,467.0,55.0,"Нет доступа к хранилищу. Прогресс только в памяти."); }
                else { line(0,497.0,"20 км до Купола. Четыре станции и две развилки.",MUTED); }
            }
            Screen::Paused => {
                title(0,64.0,"ПАУЗА");
                line(0,107.0,&route_text(r),C_FROST);
                note(0,445.0,60.0, if g.book.storage_error {"Запись недоступна. Рейс останется в памяти."} else {"Прогресс сохранён на устройстве"});
                for (a,label) in [(PAUSE_RESUME,"ПРОДОЛЖИТЬ РЕЙС"),(PAUSE_OPTIONS,"НАСТРОЙКИ"),(PAUSE_HELP,"КАК ИГРАТЬ"),(PAUSE_RESTART,"НОВЫЙ РЕЙС"),(PAUSE_MENU,"СОХРАНИТЬ И ВЫЙТИ")] {
                    action(a,label,a==PAUSE_RESUME);
                }
            }
            Screen::Help => {
                for (i,(name,desc)) in HELP.iter().enumerate() {
                    if i==5 && crate::device().touch {continue;}
                    let x = i/3;
                    let y = if x==0 {[32.0,197.0,363.0]} else {[32.0,202.0,336.0]}[i%3];
                    line(x,y,name,C_WARM);
                    note(x,y+8.0,if x==0 {136.0} else {[139.0,106.0,111.0][i%3]},desc);
                }
                action(HELP_CLOSE,"ПОНЯТНО",true);
            }
            Screen::Station => {
                let base = Layout::station();
                action(base.sound,if g.sound_on {"ЗВУК ВКЛ"} else {"ЗВУК ВЫКЛ"},false);
                action(base.gfx,g.gfx.label(),false);
                let i = r.docked_at.unwrap_or(0).min(3);
                title(0,97.0,STATION_NAMES[i]);
                line(0,127.0,"+28 угля   +2 запчасти   +6 морали",C_FROST);
                line(0,153.0,["Депо   +8 угля","Цех   +15 корпуса","Котельная   +15 тепла","Ночлег   +10 морали"][i],C_WARM);
                stats(f,g,grid.left,174.0,grid.width);
                line(0,264.0,&format!("{}   {}   ·   {}",tr("ДАЛЕЕ"),tr(STATION_NAMES[i+1]),distance(r.distance_to_target())),MUTED);
                for (a,label,detail,block) in [
                    (ST_REPAIR,if r.faults_count()>0 {"МАСТЕРСКАЯ"} else {"РЕМОНТ КОРПУСА"},"+30 корпуса за 1 запчасть",if r.faults_count()>0 {None} else {g.repair_block()}),
                    (ST_WARM,"ОБОГРЕВ ВАГОНОВ","+26 тепла за 10 угля",g.warm_block())
                ] {
                    let rr = rect(a);
                    button(f,rr,label,Some(block.unwrap_or(detail)),BtnKind::Secondary,C_FROST,BtnStyle::new(input,rr,block.is_some()));
                }
                action(ST_DEPART,"ОТПРАВИТЬСЯ",true);
                line(1,43.0,"УЛУЧШЕНИЯ · ДЕЙСТВУЮТ ДО КОНЦА РЕЙСА",C_WARM);
                for (i,id) in UPGRADE_ORDER.iter().enumerate() {
                    let rr = rect(station_upgrade_btn(i));
                    let d = upgrade_def(*id);
                    let disabled = g.upgrade_block(*id);
                    let color = if disabled.is_none() {C_WARM} else {MUTED};
                    panel(rr.x,rr.y,rr.w,rr.h,rgb(0x14212B),with_a(color,0.3),color);
                    let row = |y| Rect::new(rr.x+14.0,rr.y+y,rr.w-28.0,0.0);
                    let head = format!("{}  {}/{}    ·    {}",tr(d.name),r.upgrade_level(*id),d.max_level,tr(disabled.unwrap_or("УЛУЧШИТЬ")));
                    fit(f,&head,row(30.0),18.0,color);
                    fit(f,d.effect,row(58.0),16.0,C_SNOW);
                    fit(f,&crate::i18n::loc!("ЦЕНА: {} ЗАПЧ. + {} УГЛЯ","COST · {} PARTS + {} COAL",d.parts as i32,d.coal as i32),row(85.0),15.0,MUTED);
                }
            }
            Screen::Outcome => {
                let (name,desc) = r.ending();
                let win = r.outcome == Some(Outcome::Victory);
                line(0,93.0,if win {"РЕЙС ЗАВЕРШЁН · ПОБЕДА"} else {"РЕЙС ЗАВЕРШЁН · ПОРАЖЕНИЕ"},if win {C_WARM} else {C_ALARM});
                title(0,148.0,name);
                note(0,179.0,184.0,desc);
                if r.new_record { line(0,400.0,"НОВЫЙ РЕКОРД",C_WARM); }
                if g.book.new_badges!=0 { line(0,445.0,&crate::i18n::loc!("Новые достижения в журнале   +{}","New logbook achievements   +{}",g.book.new_badges.count_ones()),C_FROST); }
                for (i,(label,value)) in [("ПРОЙДЕНО",distance(r.distance())),("ВРЕМЯ В ПУТИ",fmt_time(r.time)),("СТЫКОВКИ",format!("{} / {}",r.stations_docked,4*(r.laps+1))),("РЕКОРД",distance(g.best_m))].iter().enumerate() {
                    let y = 72.0+43.0*i as f32;
                    line(1,y,label,MUTED);
                    text_right(f,value,grid.right+grid.width,y,Face::Head,21.0,C_SNOW);
                }
                stats(f,g,grid.right,227.0,grid.width);
                action(OUT_NEW,"НОВЫЙ РЕЙС",true);
                action(OUT_MENU,"В МЕНЮ",false);
                action(OUT_HELP,"КАК ИГРАТЬ",false);
            }
            Screen::Driving => {
                let idx = r.active_event.unwrap();
                let ev = &EVENTS[idx];
                let layout = event_layout(f,g,idx);
                line(0,65.0,&format!("{}  ·  {}",tr(ev.kind.tag()),distance(events::marker(r,idx))),C_WARM);
                title(0,122.0,ev.title);
                note(0,147.0,207.0,ev.body);
                stats(f,g,grid.left,384.0,grid.width);
                line(0,489.0,if crate::device().touch {"Выбери действие"} else {"Нажми на вариант или выбери его цифрой"},C_FROST);
                for (i,ch) in ev.choices.iter().enumerate() {
                    let a = rect(layout.choices[i]);
                    let blocked = ch.need.is_some_and(|req| !req.met(r));
                    let accent = if blocked {MUTED} else {C_WARM};
                    panel(a.x,a.y,a.w,a.h,rgb(if blocked {0x10181F} else if input.hover_in(a) {0x203440} else {0x14232F}),accent,accent);
                    let x = a.x+14.0;
                    let w = a.w-28.0;
                    let label = if crate::device().touch {tr(ch.label).into_owned()} else {format!("{}   {}",i+1,tr(ch.label))};
                    fit(f,&label,Rect::new(x,a.y+27.0,w,0.0),18.0,accent);
                    let mut y = a.y+34.0;
                    if let Some(req) = ch.need {
                        fit(f,&req.label(),Rect::new(x,y+15.0,w,0.0),14.0,if blocked {C_ALARM} else {C_FROST});
                        y+=19.0;
                    }
                    let h = (preview_lines(f,&ch.effect,blocked,w).len() as f32)*19.0;
                    body(f,ch.hint,Rect::new(x,y,w,a.bottom()-y-h-15.0),C_SNOW);
                    draw_preview_lines(f,&ch.effect,blocked,x,a.bottom()-h-8.0,w);
                }
            }
        }
    }
}
