//! Skill cards and the skill details panel.
use super::*;
use crate::page;
use super::survivors_ui::Person;
use super::skill_lines::{give_lines, gives, LINES_H};

pub(super) const SKILL_ROW_H: f32 = 40.0;
/// a frame: the skill, under it the specialization in the same form (picture, name, stars)
pub(super) const SKILL_H: f32 = 12.0 + CARD_H + 6.0 + SPEC_H + LINES_H;
const SPEC_H: f32 = 2.0 * page::ROW_H;
const CARD_H: f32 = SKILL_ROW_H + LINES_H;
const SKILL_PIC: f32 = 32.0;

/// one skill card: place in the save, skill, stars now and the most the game allows
pub(super) struct SkillStars { pub(super) si: usize, pub(super) id: String, pub(super) lvl: i32, pub(super) max: i32 }
pub struct SkillGroup { pub(super) id: String, pub(super) core: bool, pub(super) base: Option<(usize, i32)>, pub(super) spec: Option<(usize, String, i32)>, pub(super) has_specs: bool }

/// group the survivor's skills: 4 core skills always (fixed order), then the 5th skill(s)
pub(super) fn skill_groups(db: &Db, skills: &[(usize, String, i32)]) -> Vec<SkillGroup> {
    let parent = |id: &str| -> String { db.skill(id).filter(|d| !d.spec_of.is_empty()).and_then(|d| db.skill_by_asset(&d.spec_of)).map(|p| p.id.clone()).unwrap_or_else(|| id.to_string()) };
    let mut gs: Vec<SkillGroup> = ["Cardio", "Wits", "Fighting", "Shooting"].iter().map(|c| SkillGroup { id: c.to_string(), core: true, base: None, spec: None, has_specs: true }).collect();
    for (si, id, lvl) in skills {
        let p = parent(id);
        let gi = match gs.iter().position(|g| g.id == p) {
            Some(i) => i,
            None => {
                let has_specs = db.skills.values().any(|s| !s.spec_of.is_empty() && db.skill_by_asset(&s.spec_of).is_some_and(|x| x.id == p));
                gs.push(SkillGroup { id: p.clone(), core: db.skill(&p).is_some_and(|d| d.core), base: None, spec: None, has_specs });
                gs.len() - 1
            }
        };
        if p == *id { gs[gi].base = Some((*si, *lvl)) } else { gs[gi].spec = Some((*si, id.clone(), *lvl)) }
    }
    gs
}

/// clickable stars; a click on the top star takes it away
fn star_row(ui: &mut egui::Ui, s: &SkillStars, learned: bool, acts: &mut Vec<Act>) {
    ui.spacing_mut().item_spacing.x = 0.0;
    for n in 1..=s.max {
        let (star, color) = if n <= s.lvl { ("★", C_GOLD) } else { ("☆", C_EDGE) };
        let r = ui.add(egui::Label::new(sized(star, 17.0).color(color)).sense(egui::Sense::click())).on_hover_text(f("Уровень {}", &[&n]));
        if r.clicked() { acts.push(Act::Level(s.si, if s.lvl == n { n - 1 } else { n })); }
    }
    if !learned { ui.label(dim(format!("  {}", t("не изучен")))); }
}

/// the stars line of a card
fn level_line(ui: &mut egui::Ui, s: &SkillStars, learned: bool, acts: &mut Vec<Act>) {
    if s.lvl > s.max {
        // the game stops at `max`; a bigger number came from an editor
        let tip = f("⚠ уровень {} (в игре {})", &[&s.lvl, &s.max]);
        ui.label(colored(format!("⚠ {}★", s.lvl), C_WARN)).on_hover_text(&tip);
        if ui.small_button(t("Как в игре")).on_hover_text(&tip).clicked() { acts.push(Act::Level(s.si, s.max)); }
    } else if s.max > 1 {
        star_row(ui, s, learned, acts);
    } else {
        // a skill without levels: one star as a picture, no clicks
        ui.add(egui::Label::new(sized("★", 17.0).color(C_GOLD)).selectable(false));
    }
}

/// the two lines under the stars
fn stars_give(ui: &mut egui::Ui, p: &Person, s: &SkillStars, r: egui::Rect) {
    let Some(d) = p.db.skill(&s.id) else { return };
    let mut part = ui.new_child(egui::UiBuilder::new().max_rect(r));
    part.spacing_mut().item_spacing.y = 0.0;
    part.spacing_mut().interact_size.y = 0.0;
    give_lines(&mut part, &gives(p.db, d, s.lvl, s.max));
}

/// small red cross: takes the skill away
fn skill_cross(ui: &mut egui::Ui, si: usize, acts: &mut Vec<Act>) {
    if ui.add(egui::Button::new(sized("✕", 13.0).color(C_BAD)).frame(false)).on_hover_text(t("Убрать навык")).clicked() { acts.push(Act::DelSkill(si)); }
}

/// what the skill gives always, and what each star adds
fn level_effects(ui: &mut egui::Ui, db: &Db, d: &crate::gamedb::Skill, lvl: i32) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 17.0;
    let base = d.now_pol(db, 0);
    if !base.is_empty() { eff_line(ui, t("Всегда"), &base, true); }
    if !d.levels { return; }
    for l in 1..=7 {
        let e = d.adds_pol(db, l as usize);
        let on = l <= lvl;
        if !e.is_empty() { eff_line(ui, &format!("{} {}★", if on { "✔" } else { "  " }, l), &e, on); }
    }
}

/// choose or change the specialization of a group
fn spec_combo(ui: &mut egui::Ui, p: &mut Person, g: &SkillGroup) {
    let db = p.db;
    let cur = g.spec.as_ref().and_then(|s| db.skill(&s.1)).map(|d| clean(&d.name)).unwrap_or_else(|| t("— нет —").to_string());
    let mine = |s: &&crate::gamedb::Skill| !s.spec_of.is_empty() && !s.id.contains("DBONLY") && db.skill_by_asset(&s.spec_of).is_some_and(|p| p.id == g.id);
    let list = egui::ComboBox::from_id_salt(format!("spec_{}", g.id)).width(ui.available_width()).truncate().selected_text(cur);
    let r = list.show_ui(ui, |ui| {
        if let Some(x) = &g.spec { if ui.selectable_label(false, t("— убрать специализацию —")).clicked() { p.acts.push(Act::DelSkill(x.0)); } }
        for s in db.skills.values().filter(mine) {
            let is = g.spec.as_ref().is_some_and(|x| x.1 == s.id);
            let r = ui.selectable_label(is, clean(&s.name)).on_hover_text(s.now(db, 4).join("\n"));
            if !r.clicked() || is { continue; }
            p.acts.extend(g.spec.as_ref().map(|x| Act::DelSkill(x.0)));
            p.acts.push(Act::AddSkill(s.id.clone()));
        }
    });
    r.response.on_hover_text(t("Специализация:").trim_end_matches(':'));
}

impl SaveTab {
    /// picture, name and stars of a skill: the upper part of its frame
    pub(super) fn skill_card(&mut self, ui: &mut egui::Ui, p: &mut Person, stars: &SkillStars) {
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CARD_H), egui::Sense::hover());
        let (top, low) = r.split_top_bottom_at_y(r.top() + SKILL_ROW_H);
        let mut part = ui.new_child(egui::UiBuilder::new().max_rect(top).layout(egui::Layout::left_to_right(egui::Align::Center)));
        self.skill_body(&mut part, p, stars);
        stars_give(ui, p, stars, low);
        self.select_skill(ui, r, &stars.id);
    }

    /// specialization, the lower part of the frame: picture, list, stars; without one the list is as wide as the frame
    pub(super) fn spec_part(&mut self, ui: &mut egui::Ui, p: &mut Person, g: &SkillGroup) {
        let Some((si, id, lvl)) = &g.spec else { return spec_combo(ui, p, g) };
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), SPEC_H), egui::Sense::hover());
        let (pic, rest) = r.split_left_right_at_x(r.left() + SKILL_PIC);
        let pic = egui::Rect::from_center_size(pic.center(), egui::Vec2::splat(SKILL_PIC));
        let icon = p.db.skill(id).and_then(|d| self.icon(&p.ctx, p.db, &d.icon));
        if let Some(h) = icon { egui::Image::new(&h).paint_at(ui, pic); }
        self.select_skill(ui, pic, id);
        let mut part = ui.new_child(egui::UiBuilder::new().max_rect(rest.with_min_x(rest.left() + ui.spacing().item_spacing.x)));
        part.spacing_mut().item_spacing.y = 0.0;
        // room for the longest names
        (part.spacing_mut().button_padding.x, part.spacing_mut().icon_width, part.spacing_mut().icon_spacing) = (2.0, 10.0, 2.0);
        spec_combo(&mut part, p, g);
        let stars = p.stars(*si, id, *lvl);
        self.spec_stars(&mut part, p, &stars);
        let (low, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), LINES_H), egui::Sense::hover());
        stars_give(ui, p, &stars, low);
        self.select_skill(ui, low, id);
    }

    /// stars of the specialization
    fn spec_stars(&mut self, ui: &mut egui::Ui, p: &mut Person, stars: &SkillStars) {
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), page::ROW_H), egui::Sense::hover());
        let mut part = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
        skill_cross(&mut part, stars.si, &mut p.acts);
        part.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| level_line(ui, stars, true, &mut p.acts));
        self.select_skill(ui, r, &stars.id);
    }

    // no interact() on the frame: a click sense added after the stars takes their clicks away
    fn select_skill(&mut self, ui: &egui::Ui, r: egui::Rect, id: &str) {
        if ui.rect_contains_pointer(r) && ui.input(|i| i.pointer.primary_clicked()) { self.sel_skill = id.to_string(); }
    }

    fn skill_body(&mut self, ui: &mut egui::Ui, p: &mut Person, stars: &SkillStars) {
        let def = p.db.skill(&stars.id);
        let core = def.is_some_and(|d| d.core && d.spec_of.is_empty());
        let learned = stars.lvl > 0 || core;
        let (tint, color) = if learned { (egui::Color32::WHITE, egui::Color32::WHITE) } else { (egui::Color32::from_gray(110), C_DIM) };
        if let Some(h) = def.and_then(|d| self.icon(&p.ctx, p.db, &d.icon)) { ui.add(egui::Image::new(&h).fit_to_exact_size(egui::vec2(SKILL_PIC, SKILL_PIC)).tint(tint)); }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let name = def.map(|d| clean(&d.name)).filter(|n| !n.is_empty()).unwrap_or(stars.id.clone());
            ui.horizontal(|ui| page::right(ui, |ui| {
                if !core { skill_cross(ui, stars.si, &mut p.acts); }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(sized(name, 14.0).strong().color(color)).truncate()));
            }));
            ui.horizontal(|ui| level_line(ui, stars, learned, &mut p.acts));
        });
    }

    /// details of the selected skill, as the game shows them: description and the effect of each level
    pub(super) fn skill_details(&mut self, ui: &mut egui::Ui, db: &Db, skills: &[(usize, String, i32)]) {
        let Some(d) = db.skill(&self.sel_skill) else { return };
        let lvl = skills.iter().find(|s| s.1 == d.id).map_or(0, |s| s.2);
        page::line(ui);
        ui.horizontal(|ui| self.details_head(ui, db, d));
        ui.scope(|ui| level_effects(ui, db, d, lvl));
    }

    fn details_head(&mut self, ui: &mut egui::Ui, db: &Db, d: &crate::gamedb::Skill) {
        self.draw_icon(ui, db, &d.icon, 24.0);
        ui.label(sized(clean(&d.name), 14.0).strong().color(egui::Color32::WHITE));
        page::right(ui, |ui| {
            if ui.add(egui::Button::new("✕").frame(false)).on_hover_text(t("Закрыть")).clicked() { self.sel_skill.clear(); }
            let words = |ui: &mut egui::Ui| ui.add(egui::Label::new(dim(clean(&d.desc)).small()).truncate());
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), words);
        });
    }
}
