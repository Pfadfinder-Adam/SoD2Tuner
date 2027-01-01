//! Tab «Места базы»: plan of a base (buildings, rooms, approximate bounds, slots). New slots are put on the plan here
//! (newslots.txt) and removed here; in the game (F8) slots are only moved (layout.txt). «Записать места базы» writes
//! the layout mod. Removed slot: its line becomes "#del" (index kept, so later new slots keep their IDs) unless it is
//! the last line, then it goes away.
use crate::page;
use crate::basemap::{self, Base, Row};
use crate::i18n::{f, t};
use crate::{layout, Data};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
mod plan;
mod edit;
mod running;
use edit::{half, snapped, trouble, Id, Snap, Square};
use plan::{Hit, Mark};

static MSG: Mutex<String> = Mutex::new(String::new());
static ROWS: Mutex<Option<Result<Vec<Row>, String>>> = Mutex::new(None);
static SCANNING: AtomicBool = AtomicBool::new(false);

struct St {
    key: usize, bases: Vec<Base>, base: String, add: Option<bool>, shelter: Option<bool>, sel: Option<Id>, zoom: f32, pan: Vec2,
    snap: Snap,
    /// turn of the slot that is being placed; None = as the source slot
    yaw: Option<f32>,
    /// slot that is being dragged, distance of its middle from the cursor
    drag: Option<(Id, f32, f32)>,
}
static ST: Mutex<Option<St>> = Mutex::new(None);

fn short_map(pkg: &str) -> &str { pkg.rsplit('/').next().unwrap_or(pkg) }
pub(crate) fn game_running() -> bool {
    // the tuner has no console: without this flag Windows opens a black window for a moment
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("tasklist"), CREATE_NO_WINDOW).args(["/FI", "IMAGENAME eq StateOfDecay2*", "/NH"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("StateOfDecay2")).unwrap_or(false)
}
pub(crate) fn near3(a: [f32; 3], b: [f32; 3]) -> bool { (0..3).all(|k| (a[k] - b[k]).abs() < 1.0) }
fn msg(s: String) { *MSG.lock().unwrap() = s; }

fn start_scan(gp: &str, bases: &[Base]) {
    if SCANNING.swap(true, Ordering::SeqCst) { return; }
    let want: Vec<(String, Vec<String>)> = bases.iter().map(|b| (b.short.clone(), b.slots.iter().map(|s| s.id.clone()).collect())).collect();
    let gp = gp.to_string();
    std::thread::spawn(move || {
        let r = basemap::scan(&gp, &want);
        *ROWS.lock().unwrap() = Some(r);
        SCANNING.store(false, Ordering::SeqCst);
    });
}

impl St {
    fn new(d: &Data) -> St {
        let bases = basemap::bases(d);
        let base = bases.iter().find(|b| b.short.contains("Firehouse")).or(bases.first()).map(|b| b.short.clone()).unwrap_or_default();
        St { key: d.assets.len(), bases, base, add: None, shelter: None, sel: None, zoom: 1.0, pan: Vec2::ZERO, snap: Snap::Near, yaw: None, drag: None }
    }
}

/// the list of maps with bases: from the cache, else a scan starts
fn load_rows(gp: &str, bases: &[Base]) {
    let mut r = ROWS.lock().unwrap();
    if r.is_none() { if let Some(c) = basemap::read_cache().filter(|c| !c.is_empty()) { *r = Some(Ok(c)); } }
    let missing = r.is_none();
    drop(r);
    if missing && !SCANNING.load(Ordering::SeqCst) { start_scan(gp, bases); }
}

/// layout.txt and newslots.txt as they are now, and whether they must be written
struct Slots { rows: Vec<Row>, lines: Vec<layout::Line>, news: Vec<layout::New>, info: Vec<Option<(usize, String)>>, lines_changed: bool, news_changed: bool, max: usize, key: Option<(Id, u8)> }

impl Slots {
    fn read(bases: &[Base]) -> Slots {
        let rows: Vec<Row> = match &*ROWS.lock().unwrap() { Some(Ok(v)) => v.clone(), _ => vec![] };
        let news = layout::read_new();
        let info = basemap::new_info(bases, &rows, &news);
        Slots { rows, lines: layout::read(), news, info, lines_changed: false, news_changed: false, key: None, max: layout::BASE_SLOTS_MAX }
    }

    fn write(&mut self) {
        if !self.lines_changed && !self.news_changed { return; }
        if !self.may_write(running::sure()) { return; }
        let before = edit::texts();
        let mut err = None;
        if self.lines_changed { err = layout::save(&self.lines).err(); }
        if self.news_changed { err = layout::save_new(&self.news).err().or(err); }
        edit::remember(self.key, before, edit::texts());
        if let Some(e) = err { msg(f("Ошибка: {}", &[&e])); }
    }

    /// base and name of new slot `i`
    fn new_slot(&self, i: usize) -> Option<(usize, &str)> { self.info.get(i)?.as_ref().map(|(b, n)| (*b, n.as_str())) }

    /// the move made in the game belongs to the old slot with this number
    fn forget_move(&mut self, i: usize) {
        let Some((_, name)) = self.new_slot(i).map(|(b, n)| (b, n.to_string())) else { return };
        let pkg = self.news[i].pkg.clone();
        self.lines.retain(|l| !(l.name == name && l.pkg.as_deref() == Some(&pkg)));
        self.lines_changed = true;
    }

    fn remove_new(&mut self, i: usize) {
        self.forget_move(i);
        self.news[i].dead = true;
        while self.news.last().is_some_and(|n| n.dead) { self.news.pop(); }
        self.news_changed = true;
        msg(f("Место #{} убрано. Нажми «Записать места базы».", &[&(i + 1)]));
    }

    /// all slots of a base: the ones of the game, then the new ones
    fn marks(&self, bi: usize, b: &Base) -> Vec<Mark> {
        let mut marks: Vec<Mark> = b.slots.iter().enumerate().map(|(k, s)| self.game_mark(k, s, b)).collect();
        marks.extend((0..self.news.len()).filter_map(|i| self.new_mark(i, bi, b)));
        marks
    }

    fn game_mark(&self, k: usize, s: &basemap::Slot, b: &Base) -> Mark {
        let size = if s.large { t("большое") } else { t("малое") };
        let tip = format!("{}  ·  {}  ·  {size}", if s.title.is_empty() { &s.ui } else { &s.title }, s.id);
        let mut m = Mark { pos: s.pos, yaw: s.yaw, large: s.large, indoor: s.indoor, builtin: s.builtin, moved: false, id: Id::Game(k), tip };
        if let Some(i) = self.line_of(b, s) { m.move_to(&self.lines[i]); }
        m
    }

    fn new_mark(&self, i: usize, bi: usize, b: &Base) -> Option<Mark> {
        let n = &self.news[i];
        let (_, name) = self.new_slot(i).filter(|(nb, _)| *nb == bi && !n.dead)?;
        let src = self.rows.iter().find(|r| r.1 == n.pkg && r.2 == n.actor).and_then(|r| b.slots.iter().find(|s| s.id == r.3));
        let mut m = Mark {
            pos: [n.n[0], n.n[1], n.n[2]], yaw: n.n[4], builtin: false, moved: false, id: Id::New(i),
            large: src.map_or(n.actor.starts_with("Large"), |s| s.large),
            indoor: n.shelter.unwrap_or(src.is_some_and(|s| s.indoor)),
            tip: f("#{} новое место ({})", &[&(i + 1), &name]),
        };
        if let Some(l) = self.lines.iter().find(|l| l.name == name && l.pkg.as_deref() == Some(n.pkg.as_str()) && near3(l.o, m.pos)) { m.move_to(l); }
        Some(m)
    }

    /// a removed line of base `bi`: its number (and its place in the game's array) can be used again
    fn free_number(&self, bi: usize) -> Option<usize> {
        (0..self.news.len()).find(|&i| self.news[i].dead && self.new_slot(i).is_some_and(|(nb, _)| nb == bi))
    }

    /// no number to use again and the game's array is full
    fn base_is_full(&self, bi: usize, b: &Base) -> bool {
        let new = self.info.iter().flatten().filter(|x| x.0 == bi).count();
        self.free_number(bi).is_none() && b.slots.len() + new >= self.max
    }

    /// puts a new slot at (x, y) of the plan
    fn place(&mut self, st: &mut St, (bi, b): (usize, &Base), at: Square) {
        if self.base_is_full(bi, b) {
            st.add = None;
            msg(f("Нельзя добавить: база полна ({} места).", &[&self.max]));
            return;
        }
        let Some((actor, pkg, _)) = basemap::source(b, &self.rows, at.large, st.shelter) else {
            msg(t("Нет образца такого размера на этой базе (или карта базы не найдена).").to_string());
            return;
        };
        let new = layout::New { actor, pkg, n: [at.x, at.y, at.z, 0.0, at.yaw, 0.0], shelter: st.shelter, dead: false };
        // a removed line of this base gives its number back
        let i = match self.free_number(bi) {
            Some(i) => { self.forget_move(i); self.news[i] = new; i }
            None => { self.news.push(new); self.news.len() - 1 }
        };
        self.news_changed = true;
        (st.sel, st.add) = (Some(Id::New(i)), None);
        msg(f("Место #{} поставлено. Закрой игру и нажми «Записать места базы».", &[&(i + 1)]));
    }

    /// moved and new slots as text
    fn lists(&mut self, ui: &mut egui::Ui) {
        ui.label(page::title(t("Сдвинутые места")));
        if self.lines.is_empty() { ui.label(t("нет")); }
        let mut del = None;
        for (i, l) in self.lines.iter().enumerate() { if moved_line(ui, l) { del = Some(i); } }
        if let Some(i) = del { self.lines.remove(i); self.lines_changed = true; }
        page::line(ui);
        ui.label(page::title(t("Новые места")));
        if self.news.is_empty() { ui.label(t("нет")); }
        for (i, n) in self.news.iter().enumerate() {
            if n.dead { ui.label(egui::RichText::new(f("#{} убрано (номер занят)", &[&(i + 1)])).weak()); }
            else { ui.add(egui::Label::new(f("#{} копия {}  ·  {}", &[&(i + 1), &n.actor, &short_map(&n.pkg)])).truncate()); }
        }
    }
}

/// one moved slot; true = take the move back
fn moved_line(ui: &mut egui::Ui, l: &layout::Line) -> bool {
    let dist = ((l.n[0] - l.o[0]).powi(2) + (l.n[1] - l.o[1]).powi(2) + (l.n[2] - l.o[2]).powi(2)).sqrt() / 100.0;
    let name = format!("{}  ·  {}", l.name, short_map(l.pkg.as_deref().unwrap_or("?")));
    ui.horizontal(|ui| page::right(ui, |ui| {
        let back = ui.button(t("↩ Вернуть")).on_hover_text(t("Убрать сдвиг: место вернётся")).clicked();
        ui.label(f("сдвиг {} м", &[&format!("{dist:.1}")]));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(name).truncate()));
        back
    })).inner
}

/// width of the words and lists at the right of the plan
const SIDE_W: f32 = 320.0;

// ---- tool row
fn base_choice(ui: &mut egui::Ui, st: &mut St, rows: &[Row]) {
    let cur = st.bases.iter().find(|b| b.short == st.base).map(|b| b.title.clone()).unwrap_or_default();
    let mut picked = None;
    egui::ComboBox::from_id_salt("base").selected_text(cur).width(220.0).show_ui(ui, |ui| {
        for b in st.bases.iter().filter(|b| rows.is_empty() || rows.iter().any(|r| r.0 == b.short)) {
            if ui.selectable_label(st.base == b.short, b.title.clone()).clicked() { picked = Some(b.short.clone()); }
        }
    });
    if let Some(b) = picked { (st.base, st.sel, st.zoom, st.pan, st.yaw, st.drag) = (b, None, 1.0, Vec2::ZERO, None, None); }
}

fn new_slot_kind(ui: &mut egui::Ui, st: &mut St) {
    for (large, l) in [(false, t("➕ Малое место")), (true, t("➕ Большое место"))] {
        if ui.selectable_label(st.add == Some(large), l).on_hover_text(t("Потом кликни на плане, где поставить")).clicked() { (st.yaw, st.add) = (None, if st.add == Some(large) { None } else { Some(large) }); }
    }
    let kinds = [(None, t("как образец")), (Some(true), t("внутреннее")), (Some(false), t("наружное"))];
    let cur = kinds.iter().find(|k| k.0 == st.shelter).map_or("", |k| k.1);
    egui::ComboBox::from_id_salt("shelter").selected_text(cur).show_ui(ui, |ui| {
        for (v, l) in kinds { if ui.selectable_label(st.shelter == v, l).clicked() { st.shelter = v; } }
    }).response.on_hover_text(t("Внутреннее или наружное место. «Как образец» = как у места, с которого сделана копия."));
}

fn snap_choice(ui: &mut egui::Ui, st: &mut St) {
    let kinds = [(Snap::Near, t("к соседям")), (Snap::Grid, t("сетка 0.5 м")), (Snap::Off, t("выключено"))];
    let cur = kinds.iter().find(|k| k.0 == st.snap).map_or("", |k| k.1);
    ui.label(t("Прилипание:"));
    egui::ComboBox::from_id_salt("snap").selected_text(cur).show_ui(ui, |ui| {
        for (v, l) in kinds { if ui.selectable_label(st.snap == v, l).clicked() { st.snap = v; } }
    }).response.on_hover_text(t("К соседям: место встаёт край к краю или по средней линии соседнего места."));
}

fn tool_row(ui: &mut egui::Ui, st: &mut St, s: &mut Slots, (gp, scanning): (&str, bool)) {
    base_choice(ui, st, &s.rows);
    new_slot_kind(ui, st);
    let can_remove = matches!(st.sel, Some(Id::New(i)) if s.news.get(i).is_some_and(|n| !n.dead));
    if ui.add_enabled(can_remove, egui::Button::new(t("✕ Убрать выбранное"))).on_hover_text(t("Только своё новое место (зелёное)")).clicked() {
        if let Some(Id::New(i)) = st.sel.take() { s.remove_new(i); }
    }
    snap_choice(ui, st);
    if ui.add_enabled(edit::can_undo(), egui::Button::new(t("↶ Отменить"))).on_hover_text("Ctrl+Z").clicked() {
        edit::undo(running::sure());
        *s = Slots::read(&st.bases);
    }
    if ui.add_enabled(!scanning, egui::Button::new(t("🔄 Найти карты"))).on_hover_text(t("Заново найти в паках игры карты со слотами баз")).clicked() { start_scan(gp, &st.bases); }
    if scanning { ui.spinner(); ui.label(t("ищу карты баз…")); }
}

fn write_mod(d: &Data, gp: &str, mp: &str) -> String {
    if game_running() { return t("Закрой игру: мод можно менять только при закрытой игре.").to_string(); }
    match crate::write_layout(d, gp, mp) { Ok(s) => f("Готово: {}", &[&s]), Err(e) => f("Ошибка: {}", &[&e]) }
}

/// buttons of new slots on the base screen, on or off
fn menu_buttons(ui: &mut egui::Ui) {
    let p = layout::menu_path();
    let mut on = p.exists();
    if ui.checkbox(&mut on, t("Кнопки новых мест на экране базы (проба)")).on_hover_text(t("Ещё не проверено в игре. Если экран базы вылетает, сними галочку и запиши места снова.")).changed() {
        let r = if on { std::fs::write(&p, "") } else { std::fs::remove_file(&p) };
        if let Err(e) = r { msg(f("Ошибка: {}", &[&e])); }
    }
}

// DEAD-CODE: the returned text is always None (messages go to MSG); the caller still reads it.
pub fn ui(ui: &mut egui::Ui, d: Option<&Data>, gp: &str, mp: &str) -> Option<String> {
    let Some(d) = d else {
        ui.label(t("Сначала загрузи паки игры на вкладке «Множители»."));
        return None;
    };
    let mut guard = ST.lock().unwrap();
    if guard.as_ref().is_none_or(|s| s.key != d.assets.len()) {
        *guard = Some(St::new(d));
        #[cfg(test)]
        tests::on_new_state(guard.as_mut().unwrap());
    }
    let mut side = slots_ui(ui, guard.as_mut().unwrap(), gp)?;
    drop(guard);
    page::line(&mut side);
    page::cells(&mut side, (1, 26.0), |ui, _| {
        let b = egui::Button::new(egui::RichText::new(t("Записать места базы")).size(14.0).strong().color(Color32::BLACK)).fill(Color32::from_rgb(240, 190, 80));
        if ui.add_sized(ui.available_size(), b).clicked() { msg(write_mod(d, gp, mp)); }
    });
    menu_buttons(&mut side);
    let m = MSG.lock().unwrap().clone();
    if !m.is_empty() { side.add(egui::Label::new(m).wrap()); }
    None
}

/// tools, plan at the left, words and lists at the right; gives the right part back, None when there is no such base
fn slots_ui(ui: &mut egui::Ui, st: &mut St, gp: &str) -> Option<egui::Ui> {
    load_rows(gp, &st.bases);
    let scanning = SCANNING.load(Ordering::SeqCst);
    if scanning { ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)); }
    let mut s = Slots::read(&st.bases);
    ui.horizontal_wrapped(|ui| tool_row(ui, st, &mut s, (gp, scanning)));
    if let Some(Err(e)) = &*ROWS.lock().unwrap() { ui.colored_label(Color32::from_rgb(230, 90, 90), f("Ошибка: {}", &[e])); }
    page::line(ui);
    let bi = st.bases.iter().position(|b| b.short == st.base)?;
    let b = st.bases[bi].clone();
    let src_yaw = basemap::source(&b, &s.rows, st.add == Some(true), st.shelter).map_or(0.0, |x| x.2.yaw);
    edit::keys(ui, st, &mut s, &b, src_yaw);
    let marks = s.marks(bi, &b);
    let plan_w = ui.available_width() - SIDE_W;
    let (mut left, mut side) = page::parts(ui, plan_w);
    match plan::show(&mut left, st, &b, &marks, st.yaw.unwrap_or(src_yaw)) {
        Some(Hit::Place(at)) => { s.max = layout::slots_max(gp); s.place(st, (bi, &b), at); }
        Some(Hit::Move { id, x, y }) => s.change(&b, id, None, |n| (n[0], n[1]) = (x, y)),
        Some(Hit::Select(i)) => st.sel = i,
        None => {}
    }
    let (how, color) = if running::now(side.ctx()) { (running::HOW, Color32::from_rgb(240, 190, 80)) } else { (running::TWO_WAYS, Color32::from_rgb(120, 200, 140)) };
    side.add(egui::Label::new(egui::RichText::new(t(how)).color(color)).wrap());
    side.add(egui::Label::new(t("Новое место: выбери базу, нажми «Малое место» или «Большое место» и кликни на плане. Потом закрой игру и нажми «Записать места базы». Обычные места игры тоже можно тащить и крутить на плане.")).wrap());
    side.add(egui::Label::new(egui::RichText::new(t("Убирай только пустое место: если на нём постройка, сначала снеси её в игре.")).color(Color32::from_rgb(230, 180, 80))).wrap());
    page::line(&mut side);
    edit::selected_ui(&mut side, &mut s, st, &marks, &b);
    page::line(&mut side);
    plan::legend(&mut side);
    crate::credits::diybase(&mut side);
    page::line(&mut side);
    let h = (side.available_height() - 156.0).max(80.0);
    egui::ScrollArea::vertical().max_height(h).show(&mut side, |ui| s.lists(ui));
    s.write();
    Some(side)
}

#[cfg(test)]
#[path = "basetab_tests.rs"]
pub(crate) mod tests;
#[cfg(test)]
#[path = "basetab_full_tests.rs"]
mod full_tests;
