//! Two short lines under the stars of a skill: what it gives at once, and what the nearest useful star gives.
use super::*;
use crate::gamedb::Skill;

const LINE_H: f32 = 15.0;
pub(super) const LINES_H: f32 = 2.0 * LINE_H;

/// one line: "7★", its effects (text, good for the player), already earned or not
#[derive(Debug, PartialEq)]
pub(super) struct Gives { pub(super) at: String, pub(super) what: Vec<(String, bool)>, pub(super) on: bool }

/// The game offers a specialization at the last star of a skill that has some.
fn has_specs(db: &Db, d: &Skill) -> bool {
    d.spec_of.is_empty() && db.skills.values().any(|s| !s.id.contains("DBONLY") && !s.spec_of.is_empty() && s.spec_of.eq_ignore_ascii_case(d.asset_name()))
}

/// A knowledge opens facility actions. Its effect line says only "Knowledge: X +1", so the words of the skill stand for it.
fn at_once(db: &Db, d: &Skill) -> Vec<(String, bool)> {
    let is_knowledge = |b: &String| b.starts_with("Knowledge");
    let mut rest = d.clone();
    rest.cbuffs[0].retain(|b| !is_knowledge(b));
    let mut v = rest.adds_pol(db, 0);
    let at = if d.levels { 0 } else { v.len() };
    if d.cbuffs[0].iter().any(is_knowledge) { v.insert(at, (d.first_words(), true)); }
    v
}

fn at_star(db: &Db, d: &Skill, n: i32) -> Vec<(String, bool)> {
    let mut v = d.adds_pol(db, n as usize);
    if n == crate::skillrules::TOP_LEVEL && has_specs(db, d) { v.push((t("выбор специализации").into(), true)); }
    v
}

/// `lvl` stars now, `max` = the most this survivor can have
pub(super) fn gives(db: &Db, d: &Skill, lvl: i32, max: i32) -> Vec<Gives> {
    let mut out = vec![Gives { at: t("Сразу").into(), what: at_once(db, d), on: lvl > 0 || d.core }];
    if d.levels && max > 1 {
        let star = |n: i32| Gives { at: format!("{n}★"), what: at_star(db, d, n), on: n <= lvl };
        let useful: Vec<Gives> = (1..=max).map(star).filter(|g| !g.what.is_empty()).collect();
        let nearest = useful.iter().position(|g| !g.on).unwrap_or(useful.len().saturating_sub(1));
        out.extend(useful.into_iter().nth(nearest));
    }
    out.retain(|g| !g.what.is_empty());
    out
}

/// each line is cut at the card's edge; the mouse over it shows all of it
pub(super) fn give_lines(ui: &mut egui::Ui, list: &[Gives]) {
    for g in list {
        let mut job = egui::text::LayoutJob::default();
        let mut add = |s: String, color| job.append(&s, 0.0, egui::TextFormat { font_id: egui::FontId::proportional(12.0), color, ..Default::default() });
        add(format!("{}: ", g.at), if g.on { C_GOLD } else { C_DIM });
        for (i, (s, good)) in g.what.iter().enumerate() {
            let color = if !g.on { C_DIM } else if *good { C_GOOD } else { C_BAD };
            add(format!("{}{s}", if i > 0 { "; " } else { "" }), color);
        }
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), LINE_H), egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(job).selectable(false).truncate()));
    }
}

#[cfg(test)]
#[path = "skill_lines_tests.rs"]
mod tests;
