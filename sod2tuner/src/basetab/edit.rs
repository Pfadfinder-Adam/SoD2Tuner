//! Placing help on the base plan: snapping, overlap check, move and turn of the new slots, undo.
//! The idea of these helps comes from the mod DIYBase by DYoyor (credits::DIYBASE_URL); the code is our own.
use super::*;

/// half of the side of a slot, cm: bounds of the game's models facility_slot_small / facility_slot_large
pub(super) fn half(large: bool) -> f32 { if large { 450.0 } else { 300.0 } }
/// slots with a bigger height difference stand on different floors
const FLOOR: f32 = 100.0;
/// how near a side or middle line must be to snap to it, cm
const NEAR: f32 = 80.0;
const GRID: f32 = 50.0;
pub(super) const TURN: f32 = 15.0;

/// a slot on the plan: number of its newslots.txt line, or its number in the base prefab
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Id { New(usize), Game(usize) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Snap { Near, Grid, Off }

/// a slot as a square on the ground
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Square { pub(super) x: f32, pub(super) y: f32, pub(super) z: f32, pub(super) yaw: f32, pub(super) large: bool }

pub(super) fn turned(yaw: f32, by: f32) -> f32 { let a = (yaw + by).rem_euclid(360.0); if a > 180.0 { a - 360.0 } else { a } }

impl Square {
    pub(super) fn of(m: &Mark) -> Square { Square { x: m.pos[0], y: m.pos[1], z: m.pos[2], yaw: m.yaw, large: m.large } }

    /// (dx, dy) of the world along the sides of this square
    fn local(&self, dx: f32, dy: f32) -> (f32, f32) { let (s, c) = self.yaw.to_radians().sin_cos(); (dx * c + dy * s, dy * c - dx * s) }
    fn world(&self, u: f32, v: f32) -> (f32, f32) { let (s, c) = self.yaw.to_radians().sin_cos(); (self.x + u * c - v * s, self.y + u * s + v * c) }

    /// a side line of `self` separates the two squares (sides that only touch do separate)
    fn separates(&self, o: &Square) -> bool {
        let (u, v) = self.local(o.x - self.x, o.y - self.y);
        let (s, c) = (o.yaw - self.yaw).to_radians().sin_cos();
        let reach = half(self.large) + half(o.large) * (s.abs() + c.abs()) - 2.0;
        u.abs() >= reach || v.abs() >= reach
    }
    fn same_floor(&self, o: &Square) -> bool { (self.z - o.z).abs() <= FLOOR }
    pub(super) fn overlaps(&self, o: &Square) -> bool { self.same_floor(o) && !self.separates(o) && !o.separates(self) }

    /// all corners lie in the base bounds (the dashed circle); true when the bounds are not known
    pub(super) fn inside(&self, boxes: &[([f32; 5], u8)]) -> bool {
        let h = half(self.large);
        boxes.iter().filter(|b| b.1 == 2).all(|(b, _)| [(-h, -h), (h, -h), (h, h), (-h, h)].iter().all(|&(u, v)| { let (x, y) = self.world(u, v); (x - b[0]).hypot(y - b[1]) <= b[2] }))
    }
}

/// shift to the nearest of the lines, None when all are too far
fn to_line(at: f32, lines: &[f32]) -> Option<f32> {
    lines.iter().map(|l| l - at).filter(|d| d.abs() <= NEAR).min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// `s` moved to the sides and middle lines of the best neighbour: both directions fit is better than one, then the shortest way
fn snap_near(s: Square, others: &[Square]) -> Square {
    let mut best: Option<(i32, f32, Square)> = None;
    for o in others.iter().filter(|o| o.same_floor(&s)) {
        let quarter = (s.yaw - o.yaw).rem_euclid(90.0);
        if quarter.min(90.0 - quarter) > 0.5 { continue; }
        let (beside, flush) = (half(o.large) + half(s.large), half(o.large) - half(s.large));
        let (u, v) = o.local(s.x - o.x, s.y - o.y);
        if u.abs().max(v.abs()) > beside + 300.0 { continue; }
        let lines = [0.0, beside, -beside, flush, -flush];
        let (du, dv) = (to_line(u, &lines), to_line(v, &lines));
        let fits = du.is_some() as i32 + dv.is_some() as i32;
        if fits == 0 { continue; }
        let (x, y) = o.world(u + du.unwrap_or(0.0), v + dv.unwrap_or(0.0));
        let to = Square { x, y, ..s };
        if others.iter().any(|q| to.overlaps(q)) { continue; }
        let way = du.unwrap_or(0.0).hypot(dv.unwrap_or(0.0));
        if best.as_ref().is_none_or(|b| fits > b.0 || fits == b.0 && way < b.1) { best = Some((fits, way, to)); }
    }
    best.map_or(s, |b| b.2)
}

pub(super) fn snapped(s: Square, others: &[Square], how: Snap) -> Square {
    match how {
        Snap::Off => s,
        Snap::Grid => Square { x: (s.x / GRID).round() * GRID, y: (s.y / GRID).round() * GRID, ..s },
        Snap::Near => snap_near(s, others),
    }
}

/// what is wrong with this place; "" = nothing. Only a warning, the slot can still be put there
pub(super) fn trouble(s: &Square, others: &[Square], boxes: &[([f32; 5], u8)]) -> &'static str {
    if others.iter().any(|o| s.overlaps(o)) { "Накладывается на другое место" } else if !s.inside(boxes) { "За границей базы" } else { "" }
}

// ---- undo
/// texts of layout.txt and newslots.txt
type Texts = [String; 2];
struct Step { key: Option<(Id, u8)>, before: Texts, after: Texts }
static UNDO: Mutex<Vec<Step>> = Mutex::new(Vec::new());
const STEPS: usize = 200;

pub(super) fn texts() -> Texts { [layout::path(), layout::new_path()].map(|p| std::fs::read_to_string(p).unwrap_or_default()) }

/// `key`: changes with the same key in a row (a value that is being dragged) are one step
pub(super) fn remember(key: Option<(Id, u8)>, before: Texts, after: Texts) {
    if before == after { return; }
    let mut u = UNDO.lock().unwrap();
    match u.last_mut() {
        Some(l) if key.is_some() && l.key == key && l.after == before => l.after = after,
        _ => u.push(Step { key, before, after }),
    }
    if u.len() > STEPS { u.remove(0); }
}
pub(super) fn can_undo() -> bool { !UNDO.lock().unwrap().is_empty() }
/// takes the last change back. The game writes the same files: steps older than its change are forgotten
pub(super) fn undo(game_runs: bool) {
    if game_runs { return msg(t(running::HOW).to_string()); }
    let mut u = UNDO.lock().unwrap();
    let Some(l) = u.pop() else { return };
    if l.after != texts() {
        u.clear();
        return msg(t("Файлы мест изменились не здесь: отменять нечего.").to_string());
    }
    for (p, s) in [layout::path(), layout::new_path()].iter().zip(&l.before) {
        if let Err(e) = std::fs::write(p, s) { return msg(f("Ошибка: {}", &[&e])); }
    }
    msg(t("Отменено. Нажми «Записать места базы».").to_string());
}

// ---- change of a slot
impl Slots {
    pub(super) fn change(&mut self, b: &Base, id: Id, key: Option<u8>, set: impl FnOnce(&mut [f32; 6])) {
        match id { Id::New(i) => self.change_new(i, set), Id::Game(k) => self.change_game(b, k, set) }
        self.key = key.map(|k| (id, k));
    }

    /// (map, actor) of a slot of the game
    fn actor(&self, b: &Base, s: &basemap::Slot) -> Option<(&str, &str)> { self.rows.iter().find(|r| r.0 == b.short && r.3 == s.id).map(|r| (r.1.as_str(), r.2.as_str())) }

    /// the layout.txt line of a slot of the game. The place alone is not enough: another base can have a slot at the same one
    pub(super) fn line_of(&self, b: &Base, s: &basemap::Slot) -> Option<usize> {
        let me = self.actor(b, s);
        let mine = |l: &layout::Line| match (me, l.pkg.as_deref()) {
            (Some((pkg, actor)), Some(p)) => p == pkg && (l.name == actor || !self.rows.iter().any(|r| r.1 == p && r.2 == l.name)),
            _ => true,
        };
        self.lines.iter().position(|l| layout::same_place(s.pos, l.o) && mine(l))
    }

    /// new place of slot `k` of the game; back at its old place and turn = no line
    fn change_game(&mut self, b: &Base, k: usize, set: impl FnOnce(&mut [f32; 6])) {
        let s = &b.slots[k];
        let Some((pkg, name)) = self.actor(b, s).map(|(p, a)| (p.to_string(), a.to_string())) else {
            return msg(t("Карта этой базы не найдена. Нажми «Найти карты».").to_string());
        };
        let at = self.line_of(b, s);
        let mut n = at.map_or([s.pos[0], s.pos[1], s.pos[2], 0.0, s.yaw, 0.0], |i| self.lines[i].n);
        set(&mut n);
        let home = near3([n[0], n[1], n[2]], s.pos) && turned(n[4], -s.yaw).abs() < 0.1;
        match at {
            Some(i) if home => { self.lines.remove(i); }
            Some(i) => self.lines[i].n = n,
            None if home => return,
            None => self.lines.push(layout::Line { o: s.pos, n, name, pkg: Some(pkg) }),
        }
        self.lines_changed = true;
        msg(t(if home { "Место стоит как в игре. Нажми «Записать места базы»." } else { "Место игры сдвинуто. Нажми «Записать места базы»." }).to_string());
    }

    pub(super) fn send_home(&mut self, b: &Base, k: usize) {
        let s = &b.slots[k];
        self.change(b, Id::Game(k), None, |n| (n[0], n[1], n[2], n[3], n[4], n[5]) = (s.pos[0], s.pos[1], s.pos[2], 0.0, s.yaw, 0.0));
    }

    /// new place of new slot `i`: [x y z pitch yaw roll]. A move made in the game (F8) becomes part of it
    fn change_new(&mut self, i: usize, set: impl FnOnce(&mut [f32; 6])) {
        let Some(name) = self.new_slot(i).map(|(_, n)| n.to_string()) else { return };
        let mut n = self.news[i].n;
        if let Some(l) = self.lines.iter().find(|l| l.name == name && l.pkg.as_deref() == Some(&self.news[i].pkg) && near3(l.o, [n[0], n[1], n[2]])) { n = l.n; }
        set(&mut n);
        self.forget_move(i);
        self.news[i].n = n;
        self.news_changed = true;
        msg(f("Место #{} изменено. Нажми «Записать места базы».", &[&(i + 1)]));
    }
}

/// angle and height of the selected slot
pub(super) fn selected_ui(ui: &mut egui::Ui, s: &mut Slots, st: &St, marks: &[Mark], b: &Base) {
    let Some(m) = marks.iter().find(|m| m.can_move() && Some(m.id) == st.sel) else {
        ui.add(egui::Label::new(egui::RichText::new(t("Выбери место: его можно тащить мышью, крутить Q / E и менять высоту. Встроенные (серые) не двигаются.")).weak()).wrap());
        return;
    };
    let id = m.id;
    match id {
        Id::New(i) => { ui.label(page::title(f("Место #{}", &[&(i + 1)]))); }
        Id::Game(k) => {
            let g = &b.slots[k];
            ui.add(egui::Label::new(page::title(if g.title.is_empty() { &g.ui } else { &g.title })).truncate()).on_hover_text(&m.tip);
            if ui.add_enabled(m.moved, egui::Button::new(t("↩ Вернуть"))).on_hover_text(t("Убрать сдвиг: место вернётся")).clicked() { s.send_home(b, k); }
        }
    }
    page::field(ui, t("Поворот"), |ui| {
        let mut yaw = m.yaw;
        if ui.add(egui::DragValue::new(&mut yaw).speed(1.0).range(-180.0..=180.0).suffix("°").max_decimals(1)).changed() { s.change(b, id, Some(0), |n| n[4] = yaw); }
        for (l, by) in [("⟲ Q", -TURN), ("⟳ E", TURN)] { if ui.button(l).clicked() { s.change(b, id, None, |n| n[4] = turned(n[4], by)); } }
    });
    page::field(ui, t("Высота"), |ui| {
        let mut z = m.pos[2] / 100.0;
        if ui.add(egui::DragValue::new(&mut z).speed(0.01).suffix(t(" м")).max_decimals(2)).on_hover_text(t("От нуля базы. Рядом с местом той же высоты пол обычно тот же.")).changed() { s.change(b, id, Some(1), |n| n[2] = z * 100.0); }
    });
    let others: Vec<Square> = marks.iter().filter(|o| !o.builtin && o.id != id).map(Square::of).collect();
    let bad = trouble(&Square::of(m), &others, &b.boxes);
    if !bad.is_empty() { ui.colored_label(plan::RED, t(bad)); }
}

/// Q / E: turn the slot that is being placed or dragged, else the selected one. Ctrl+Z: undo. Esc: stop placing
pub(super) fn keys(ui: &egui::Ui, st: &mut St, s: &mut Slots, b: &Base, src_yaw: f32) {
    if ui.ctx().egui_wants_keyboard_input() { return; }
    let (q, e, z, esc) = ui.input_mut(|i| (i.key_pressed(egui::Key::Q), i.key_pressed(egui::Key::E), i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), i.key_pressed(egui::Key::Escape)));
    if esc { (st.add, st.drag) = (None, None); }
    if z && st.drag.is_none() { undo(running::sure()); *s = Slots::read(&st.bases); }
    if q == e { return; }
    let by = if q { -TURN } else { TURN };
    if st.add.is_some() { st.yaw = Some(turned(st.yaw.unwrap_or(src_yaw), by)); }
    else if let Some(id) = st.sel.filter(|id| match *id { Id::New(i) => s.news.get(i).is_some_and(|n| !n.dead), Id::Game(k) => b.slots.get(k).is_some_and(|g| !g.builtin) }) { s.change(b, id, None, |n| n[4] = turned(n[4], by)); }
}

#[cfg(test)]
#[path = "../basetab_edit_tests.rs"]
mod tests;
