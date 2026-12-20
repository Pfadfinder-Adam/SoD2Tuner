//! One look for all pages: the full width of the window, even cells, flat sections with a thin line between them.
use eframe::egui::{self, Color32, Rect, RichText, Ui};

/// space at the left and right of the page, added to the 8 px of the window panel
const SIDE: f32 = 16.0;
pub const GAP: f32 = 8.0;
pub const ROW_H: f32 = 22.0;
const GOLD: Color32 = Color32::from_rgb(240, 190, 80);
const LINE: Color32 = Color32::from_rgb(58, 63, 72);
const CARD: Color32 = Color32::from_rgb(40, 44, 52);

/// small text, small fields, solid scroll bars, the same in every page
pub fn set_look(ctx: &egui::Context) {
    use egui::{FontId, TextStyle::*};
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(Body, FontId::proportional(13.0));
        s.text_styles.insert(Button, FontId::proportional(13.0));
        s.text_styles.insert(Small, FontId::proportional(11.5));
        s.text_styles.insert(Heading, FontId::proportional(15.0));
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(7.0, 2.0);
        s.spacing.interact_size.y = 20.0;
        // the scroll bar takes its own strip at the right, it never lies over the values
        s.spacing.scroll = egui::style::ScrollStyle::solid();
    });
}

/// the page: the full width of the window with a small empty space (SIDE) at the left and right
pub fn column<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let r = ui.available_rect_before_wrap().shrink2(egui::vec2(SIDE, 0.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), body).inner
}

/// the rest of the page in two parts side by side; `left` = width of the left one
pub fn parts(ui: &mut Ui, left: f32) -> (Ui, Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    let x = r.min.x + left;
    let mut part = |id: &str, r: Rect| {
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
        u.set_clip_rect(r.expand(1.0).intersect(ui.clip_rect()));
        u
    };
    (part("left", Rect::from_min_max(r.min, egui::pos2(x, r.max.y))), part("right", Rect::from_min_max(egui::pos2(x + 2.0 * GAP, r.min.y), r.max)))
}

/// how many cells of at least `min` fit in a row, not more than `most`
pub fn fit(ui: &Ui, min: f32, most: usize) -> usize { (((ui.available_width() + GAP) / (min + GAP)) as usize).clamp(1, most) }

/// one row of `n` equal cells, `h` high, from edge to edge of the page
pub fn cells(ui: &mut Ui, (n, h): (usize, f32), mut each: impl FnMut(&mut Ui, usize)) {
    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    let w = (row.width() - GAP * (n - 1) as f32) / n as f32;
    for i in 0..n {
        let r = Rect::from_min_size(row.min + egui::vec2(i as f32 * (w + GAP), 0.0), egui::vec2(w, h));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(i).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
        u.set_clip_rect(r.expand(1.0).intersect(ui.clip_rect()));
        each(&mut u, i);
    }
}

/// the cells of a row as buttons, one is on; returns the clicked one
pub fn segments(ui: &mut Ui, labels: &[&str], on: usize) -> Option<usize> {
    let mut hit = None;
    cells(ui, (labels.len(), 26.0), |ui, i| {
        let (color, fill) = if i == on { (Color32::BLACK, GOLD) } else { (Color32::WHITE, CARD) };
        let b = egui::Button::new(RichText::new(labels[i]).size(14.0).strong().color(color)).fill(fill);
        if ui.add_sized(ui.available_size(), b).clicked() { hit = Some(i); }
    });
    hit
}

/// name of the value at the left, the value in the rest of the cell
pub fn field<R>(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui) -> R) -> R {
    const LABEL_W: f32 = 120.0;
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_H);
        let (r, _) = ui.allocate_exact_size(egui::vec2(LABEL_W, ROW_H), egui::Sense::hover());
        let color = ui.visuals().weak_text_color().gamma_multiply(1.4);
        ui.painter_at(r).text(r.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), color);
        value(ui)
    }).inner
}

/// a slider of whole numbers as wide as the rest of the cell; `value_w` = width of its number.
/// True when the user changed it: the slider also rounds the value when it is only drawn, that is not an edit.
pub fn wide_slider(ui: &mut Ui, x: &mut f32, (max, unit, value_w): (f32, &str, f32)) -> bool {
    let old = x.clamp(0.0, max).round();
    ui.spacing_mut().slider_width = (ui.available_width() - value_w - 6.0).max(40.0);
    ui.add(egui::Slider::new(x, 0.0..=max).suffix(unit).integer());
    *x != old
}

/// thin line between two sections
pub fn line(ui: &mut Ui) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, LINE);
    ui.add_space(4.0);
}

/// title of a section
pub fn title(s: impl Into<String>) -> RichText { RichText::new(s).size(14.0).strong().color(GOLD) }

/// things at the right end of a row; the first drawn is the last in the row
pub fn right<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), body).inner }

/// left end of a row: `w` wide, so that the next things start at the same place in each row
pub fn left(ui: &mut Ui, w: f32, text: RichText) -> egui::Response {
    ui.allocate_ui_with_layout(egui::vec2(w, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(w);
        ui.add(egui::Label::new(text).truncate())
    }).inner
}

/// a row: small values and buttons at the right end (the first drawn is the last), the rest of the row for `rest`
pub fn row(ui: &mut Ui, ends: impl FnOnce(&mut Ui), rest: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| right(ui, |ui| {
        ends(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), rest);
    }));
}

/// two equal halves of the page, as high as the higher one
pub fn halves(ui: &mut Ui, body: impl FnOnce(&mut Ui, &mut Ui)) {
    let r = ui.available_rect_before_wrap();
    let w = (r.width() - 2.0 * GAP) / 2.0;
    let mut half = |i: usize| {
        let min = r.min + egui::vec2(i as f32 * (w + 2.0 * GAP), 0.0);
        ui.new_child(egui::UiBuilder::new().id_salt(i).max_rect(Rect::from_min_size(min, egui::vec2(w, r.height()))).layout(egui::Layout::top_down(egui::Align::Min)))
    };
    let (mut a, mut b) = (half(0), half(1));
    body(&mut a, &mut b);
    ui.allocate_rect(Rect::from_min_size(r.min, egui::vec2(r.width(), a.min_rect().height().max(b.min_rect().height()))), egui::Sense::hover());
}
