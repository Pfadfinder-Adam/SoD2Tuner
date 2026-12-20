//! The plan of a base: place on the screen, drawing.
use super::*;

pub(super) const GREEN: Color32 = Color32::from_rgb(80, 200, 90);
pub(super) const BLUE: Color32 = Color32::from_rgb(70, 125, 220);
pub(super) const TEAL: Color32 = Color32::from_rgb(60, 170, 175);
pub(super) const ORANGE: Color32 = Color32::from_rgb(240, 150, 50);
pub(super) const YELLOW: Color32 = Color32::from_rgb(200, 170, 70);

/// a slot drawn on the plan
pub(super) struct Mark { pub(super) pos: [f32; 3], pub(super) yaw: f32, pub(super) large: bool, pub(super) indoor: bool, pub(super) builtin: bool, pub(super) moved: bool, pub(super) line: Option<usize>, pub(super) tip: String }

impl Mark {
    /// a line of layout.txt: the slot was moved in the game
    pub(super) fn move_to(&mut self, l: &layout::Line) { (self.pos, self.yaw, self.moved) = ([l.n[0], l.n[1], l.n[2]], l.n[4], true); }
    fn color(&self) -> Color32 {
        if self.line.is_some() { GREEN } else if self.builtin { Color32::from_gray(120) } else if self.indoor { TEAL } else { BLUE }
    }
}

/// half of the side of a slot on the plan
fn half(large: bool) -> f32 { if large { 400.0 } else { 200.0 } }

/// part of the world to show (x0, x1, y0, y1): bounds box, else slots
fn extent(b: &Base, marks: &[Mark]) -> (f32, f32, f32, f32) {
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    let mut grow = |x: f32, y: f32, r: f32| { x0 = x0.min(x - r); x1 = x1.max(x + r); y0 = y0.min(y - r); y1 = y1.max(y + r); };
    for (bx, _) in &b.boxes { grow(bx[0], bx[1], bx[2].max(bx[3])); }
    for m in marks { grow(m.pos[0], m.pos[1], 600.0); }
    if x0 >= x1 { (-2000.0, 2000.0, -2000.0, 2000.0) } else { (x0, x1, y0, y1) }
}

/// world <-> screen. Screen x = prefab X, screen y = prefab Y (as the game's base menu drawings)
struct View { center: Pos2, fit: f32, k: f32, mid: Vec2, cx: f32, cy: f32 }

impl View {
    fn new(rect: egui::Rect, (x0, x1, y0, y1): (f32, f32, f32, f32), st: &St) -> View {
        let fit = (rect.width() / (x1 - x0)).min(rect.height() / (y1 - y0));
        let mid = egui::vec2((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        View { center: rect.center(), fit, k: fit * st.zoom, mid, cx: mid.x + st.pan.x, cy: mid.y + st.pan.y }
    }
    fn to(&self, x: f32, y: f32) -> Pos2 { Pos2::new(self.center.x + (x - self.cx) * self.k, self.center.y + (y - self.cy) * self.k) }
    fn from(&self, p: Pos2) -> (f32, f32) { ((p.x - self.center.x) / self.k + self.cx, (p.y - self.center.y) / self.k + self.cy) }
    /// corners of a turned box: center, half sizes, yaw
    fn quad(&self, [x, y, hx, hy, yaw]: [f32; 5]) -> Vec<Pos2> {
        let (s, c) = yaw.to_radians().sin_cos();
        [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)].map(|(a, b)| self.to(x + a * c - b * s, y + a * s + b * c)).to_vec()
    }

    /// zoom at the cursor, pan with right/middle drag (or left drag when not placing)
    fn user_move(&self, ui: &egui::Ui, resp: &egui::Response, st: &mut St) {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if let Some(hp) = resp.hover_pos().filter(|_| wheel != 0.0) {
            let (wx, wy) = self.from(hp);
            st.zoom = (st.zoom * (wheel * 0.003).exp()).clamp(0.3, 20.0);
            let k = self.fit * st.zoom;
            st.pan.x = wx - (hp.x - self.center.x) / k - self.mid.x;
            st.pan.y = wy - (hp.y - self.center.y) / k - self.mid.y;
        }
        let by = |b| resp.dragged_by(b);
        if by(egui::PointerButton::Secondary) || by(egui::PointerButton::Middle) || (by(egui::PointerButton::Primary) && st.add.is_none()) { st.pan -= resp.drag_delta() / self.k; }
    }

    /// kind: 0 building, 1 room, else the safe zone circle (center bx[0..2], radius bx[2])
    fn draw_box(&self, pc: &egui::Painter, bx: [f32; 5], kind: u8) {
        match kind {
            0 => { pc.add(egui::Shape::convex_polygon(self.quad(bx), Color32::from_gray(52), Stroke::new(1.0, Color32::from_gray(115)))); }
            1 => { pc.add(egui::Shape::closed_line(self.quad(bx), Stroke::new(1.0, Color32::from_gray(85)))); }
            _ => {
                let point = |i| { let a = i as f32 / 96.0 * std::f32::consts::TAU; self.to(bx[0] + bx[2] * a.cos(), bx[1] + bx[2] * a.sin()) };
                let p: Vec<Pos2> = (0..=96).map(point).collect();
                pc.extend(egui::Shape::dashed_line(&p, Stroke::new(1.5, YELLOW), 8.0, 6.0));
            }
        }
    }

    fn draw_mark(&self, pc: &egui::Painter, m: &Mark, selected: bool) {
        let stroke = if selected { Stroke::new(2.5, Color32::WHITE) } else if m.moved { Stroke::new(1.5, ORANGE) } else { Stroke::new(1.0, Color32::from_gray(20)) };
        let hw = half(m.large);
        pc.add(egui::Shape::convex_polygon(self.quad([m.pos[0], m.pos[1], hw, hw, m.yaw]), m.color().gamma_multiply(0.85), stroke));
        if let Some(l) = m.line { pc.text(self.to(m.pos[0], m.pos[1]), egui::Align2::CENTER_CENTER, format!("#{}", l + 1), egui::FontId::proportional(12.0), Color32::BLACK); }
    }

    /// the mark under the cursor
    fn nearest(&self, marks: &[Mark], cursor: Pos2) -> Option<usize> {
        let far = |m: &Mark| self.to(m.pos[0], m.pos[1]).distance(cursor);
        let near = marks.iter().enumerate().filter(|(_, m)| far(m) < (half(m.large) * self.k).max(10.0));
        near.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|(i, _)| i)
    }

    /// the new slot under the cursor
    fn draw_ghost(&self, pc: &egui::Painter, large: bool, cursor: Pos2) {
        let (x, y) = self.from(cursor);
        pc.add(egui::Shape::convex_polygon(self.quad([x, y, half(large), half(large), 0.0]), Color32::from_rgba_unmultiplied(80, 200, 90, 90), Stroke::new(1.0, GREEN)));
    }
}

fn draw_tip(pc: &egui::Painter, tip: &str, cursor: Pos2) {
    let g = pc.layout_no_wrap(tip.to_string(), egui::FontId::proportional(13.0), Color32::WHITE);
    let r = egui::Rect::from_min_size(cursor + egui::vec2(14.0, 10.0), g.size()).expand(4.0);
    pc.rect_filled(r, 3.0, Color32::from_black_alpha(220));
    pc.galley(r.min + egui::vec2(4.0, 4.0), g, Color32::WHITE);
}

/// a click on the plan
pub(super) enum Hit { Place { large: bool, x: f32, y: f32 }, Select(Option<usize>) }

/// draws the plan; returns the click
pub(super) fn show(ui: &mut egui::Ui, st: &mut St, b: &Base, marks: &[Mark]) -> Option<Hit> {
    let h = ui.available_height().max(260.0);
    let (resp, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), h), egui::Sense::click_and_drag());
    painter.rect_filled(resp.rect, 4.0, Color32::from_gray(24));
    let v = View::new(resp.rect, extent(b, marks), st);
    v.user_move(ui, &resp, st);
    let pc = painter.with_clip_rect(resp.rect);
    for (bx, kind) in &b.boxes { v.draw_box(&pc, *bx, *kind); }
    for m in marks { v.draw_mark(&pc, m, m.line.is_some() && m.line == st.sel); }
    let hot = resp.hover_pos().and_then(|hp| v.nearest(marks, hp));
    match (st.add, hot, resp.hover_pos()) {
        (Some(large), _, Some(hp)) => v.draw_ghost(&pc, large, hp),
        (None, Some(i), Some(hp)) => draw_tip(&pc, &marks[i].tip, hp),
        _ => {}
    }
    if !resp.clicked() { return None; }
    if let (Some(large), Some(hp)) = (st.add, resp.interact_pointer_pos()) {
        let (x, y) = v.from(hp);
        return Some(Hit::Place { large, x, y });
    }
    Some(Hit::Select(hot.and_then(|i| marks[i].line)))
}

pub(super) fn legend(ui: &mut egui::Ui) {
    let rows = [(BLUE, "наружное"), (TEAL, "внутреннее"), (Color32::from_gray(120), "встроенное"), (GREEN, "твоё новое"), (ORANGE, "сдвинуто в игре (рамка)"), (YELLOW, "граница базы: безопасная зона игры, без вышек (пунктир)")];
    for (c, s) in rows {
        ui.horizontal(|ui| {
            ui.colored_label(c, "■");
            ui.add(egui::Label::new(t(s)).truncate()).on_hover_text(t(s));
        });
    }
    ui.add(egui::Label::new(egui::RichText::new(t("Колесо — масштаб, правая кнопка — сдвиг плана. Размер квадратов условный.")).weak().small()).wrap());
}
