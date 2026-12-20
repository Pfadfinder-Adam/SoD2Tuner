//! Tab "survivors": list, person card, skills, traits.
use super::*;
use crate::page;

/// the selected survivor on the screen, and what the user clicked
pub(super) struct Person<'a> {
    pub(super) db: &'a Db,
    pub(super) ctx: egui::Context,
    pub(super) ps: Vec<Prop>,
    pub(super) skills: Vec<(usize, String, i32)>,
    pub(super) acts: Vec<Act>,
    sacts: Vec<SAct>,
    cure_all: bool,
}

impl Person<'_> {
    pub(super) fn stars(&self, si: usize, id: &str, lvl: i32) -> SkillStars { SkillStars { si, id: id.to_string(), lvl, max: self.db.max_level(id, &trait_ids(&self.ps)) } }
    fn skill_name(&self, id: &str) -> String { self.db.skill(id).map(|d| clean(&d.name)).unwrap_or_else(|| id.to_string()) }
}

/// a survivor in the list on the left
struct Row { name: String, dead: bool, standing: String, icons: Vec<String> }

fn full_name(ps: &[Prop]) -> String { format!("{} {}", text_of(ps, "FirstName"), text_of(ps, "LastName")) }

/// (place in the save, skill, level)
pub(super) fn skills_of(ps: &[Prop]) -> Vec<(usize, String, i32)> {
    let list = get(ps, "Skills").map(items).unwrap_or(&[]);
    list.iter().enumerate().filter_map(|(i, v)| if let Val::Props(s) = v { Some((i, sval(s, "SkillResourceID"), ival(s, "CurrentLevel"))) } else { None }).collect()
}

/// skill ids as the game files write them
pub(super) fn known_ids(db: &Db, mut v: Vec<(usize, String, i32)>) -> Vec<(usize, String, i32)> {
    for s in &mut v { if let Some(d) = db.skill(&s.1) { s.1 = d.id.clone(); } }
    v
}

fn row_of(db: &Db, ps: &[Prop]) -> Row {
    let shown = |(_, id, lvl): (usize, String, i32)| db.skill(&id).filter(|d| d.core || lvl > 0).map(|d| d.icon.clone());
    Row {
        name: full_name(ps),
        dead: matches!(get(ps, "bIsDead").map(|p| &p.head), Some(sod2save::prop::Head::Bool(1))),
        standing: sval(ps, "StandingLevel").rsplit("::").next().unwrap_or("").to_string(),
        icons: skills_of(ps).into_iter().filter_map(shown).take(7).collect(),
    }
}

fn good_bad(ui: &mut egui::Ui, good: &[String], bad: &[String]) {
    for e in good { ui.label(colored(format!("▲ {e}"), C_GOOD)); }
    for e in bad { ui.label(colored(format!("▼ {e}"), C_BAD)); }
}

// ---- values of a person
fn health_cell(ui: &mut egui::Ui, p: &mut Person, (k, lbl): (&'static str, &str)) {
    let Some(Val::F32(v)) = get(&p.ps, k).map(|p| &p.val) else { return };
    let mut x = *v;
    let changed = page::field(ui, t(lbl), |ui| page::wide_slider(ui, &mut x, (500.0, "", 40.0)));
    if changed { p.acts.push(Act::F32(k, x)); }
}

fn status_cell(ui: &mut egui::Ui, p: &mut Person) {
    let cur = sval(&p.ps, "StandingLevel");
    let list = egui::ComboBox::from_id_salt("standing").width(ui.available_width()).selected_text(standing_ru(cur.rsplit("::").next().unwrap_or("")));
    list.show_ui(ui, |ui| {
        for s in ["Recruit", "Citizen", "Hero", "Leader"] {
            let v = format!("ECharacterStanding::{s}");
            if ui.selectable_label(cur == v, standing_ru(s)).clicked() { p.acts.push(Act::Str("StandingLevel", v)); }
        }
    });
}

fn leader_cell(ui: &mut egui::Ui, p: &mut Person) {
    let lt = sval(&p.ps, "LeaderTypeID");
    egui::ComboBox::from_id_salt("leader").width(ui.available_width()).selected_text(leader_ru(&lt)).show_ui(ui, |ui| {
        for s in ["None", "Builder", "Sheriff", "Trader", "Warlord"] {
            if ui.selectable_label(lt == s, leader_ru(s)).clicked() { p.acts.push(Act::Str("LeaderTypeID", s.into())); }
        }
    });
}

/// conditions: only the ones that are not 0
fn conditions(ui: &mut egui::Ui, p: &mut Person) {
    let bad: Vec<(&str, f32)> = CURE.iter().filter_map(|(k, l)| match get(&p.ps, k).map(|p| &p.val) { Some(Val::F32(x)) if *x > 0.0 => Some((*l, *x)), _ => None }).collect();
    if bad.is_empty() { ui.label(colored(t("✔ Здоров: нет чумы, болезни, усталости, травмы и зависимостей."), C_GOOD)); return; }
    for (l, x) in &bad { ui.label(colored(format!("⚠ {} {:.0}", t(l), x), C_WARN)); }
    if ui.button(t("💊 Вылечить")).clicked() { p.acts.push(Act::Cure); }
}

/// MortalityFlags (game bit field): 1 cannot die, 2 no injury, 4 no trauma, 8 no fatigue, 16 no blood plague
fn protection(ui: &mut egui::Ui, p: &mut Person) {
    let Some(Val::U8(fl)) = get(&p.ps, "MortalityFlags").map(|p| &p.val) else { return };
    let fl = *fl;
    for (bit, l) in [(1u8, "не умирает"), (2, "без ран"), (4, "без травм"), (8, "без усталости"), (16, "без кровавой чумы")] {
        let mut on = fl & bit != 0;
        if ui.checkbox(&mut on, t(l)).changed() { p.acts.push(Act::Flags(fl ^ bit)); }
    }
}

// ---- traits
/// (place in the save, trait id)
fn trait_places(ps: &[Prop]) -> Vec<(usize, String)> {
    let list = get(ps, "Traits").map(items).unwrap_or(&[]);
    list.iter().enumerate().filter_map(|(i, v)| if let Val::Props(s) = v { Some((i, sval(s, "TraitResourceID"))) } else { None }).collect()
}

/// one trait in one row: take away, name, what it gives, its words
fn trait_row(ui: &mut egui::Ui, p: &mut Person, ti: usize, d: &crate::gamedb::Trait) {
    const NAME_W: f32 = 190.0;
    if ui.add(egui::Button::new(sized("✕", 13.0).color(C_BAD)).frame(false)).on_hover_text(t("Убрать трейт")).clicked() { p.acts.push(Act::DelTrait(ti)); }
    let name = if d.name.is_empty() { d.id.clone() } else { clean(&d.name) };
    ui.allocate_ui_with_layout(egui::vec2(NAME_W, 18.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(NAME_W);
        ui.add(egui::Label::new(sized(name, 14.0).strong().color(egui::Color32::WHITE)).wrap());
    });
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            let (good, bad) = trait_effects(p.db, d);
            good_bad(ui, &good, &bad);
            trait_skill_lines(ui, p.db, d);
        });
        if !d.desc.is_empty() { ui.add(egui::Label::new(dim(clean(&d.desc)).small()).wrap()); }
    });
}

fn trait_rows(ui: &mut egui::Ui, p: &mut Person) {
    let db = p.db;
    for (ti, id) in trait_places(&p.ps) {
        let Some(d) = db.traits.get(&id).filter(|d| d.visible()) else { continue };
        page::line(ui);
        ui.horizontal_top(|ui| trait_row(ui, p, ti, d));
    }
}

fn trait_choice(ui: &mut egui::Ui, p: &mut Person, d: &crate::gamedb::Trait, (good, bad): (&[String], &[String])) {
    if ui.button(sized(t("Добавить"), 15.0).strong()).clicked() { p.acts.push(Act::AddTrait(d.id.clone())); }
    ui.vertical(|ui| {
        ui.label(sized(clean(&d.name), 16.0).strong());
        if good.is_empty() && bad.is_empty() { ui.label(dim(t("без числовых эффектов"))); }
        ui.horizontal_wrapped(|ui| good_bad(ui, good, bad));
        trait_skill_lines(ui, p.db, d);
    });
}

fn trait_list(ui: &mut egui::Ui, p: &mut Person, flt: &str) {
    let db = p.db;
    let have = trait_ids(&p.ps);
    let mut n = 0;
    for d in db.traits.values().filter(|d| !have.contains(&d.id) && d.visible() && !d.name.is_empty()) {
        let (good, bad) = trait_effects(db, d);
        let hay = format!("{} {} {} {} {}", d.name, clean(&d.name), d.id, good.join(" "), bad.join(" ")).to_lowercase();
        if !hay.contains(flt) { continue; }
        n += 1;
        if n > 200 { ui.label(t("…показаны первые 200, уточни поиск")); break; }
        ui.horizontal(|ui| trait_choice(ui, p, d, (&good, &bad)));
        ui.separator();
    }
}

// ---- choice of the 5th skill
/// places of the 5th skill and its specialization in the save, sorted
fn fifth_places(p: &Person) -> Vec<usize> {
    let groups = skill_groups(p.db, &p.skills);
    let mut old: Vec<usize> = groups.iter().filter(|g| !g.core).flat_map(|g| [g.base.map(|b| b.0), g.spec.as_ref().map(|s| s.0)]).flatten().collect();
    old.sort_unstable();
    old
}

fn skill_found(s: &crate::gamedb::Skill, flt: &str) -> bool { [s.name.to_lowercase(), clean(&s.name).to_lowercase(), s.id.to_lowercase()].iter().any(|x| x.contains(flt)) }

/// name, trait that gives it, effect at 7 stars
fn skill_choice_text(ui: &mut egui::Ui, db: &Db, s: &crate::gamedb::Skill, by: Option<&crate::gamedb::Trait>) {
    ui.label(sized(clean(&s.name), 16.0).strong());
    if let Some(tr) = by { ui.label(colored(format!("➕ {}: {}", t("трейт"), clean(&tr.name)), C_WARN)); }
    if !s.levels { ui.label(dim(t("без уровней"))); }
    let eff = s.now_pol(db, 7);
    if eff.is_empty() { ui.label(dim(clean(&s.desc))); } else { eff_line(ui, t("на 7★"), &eff, true); }
}

impl SaveTab {
    pub(super) fn survivors_ui(&mut self, ui: &mut egui::Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(sp) = self.save.as_ref().and_then(survivors) else { ui.label(t("В сейве нет выживших.")); return };
        let rows: Vec<Row> = items(sp).iter().filter_map(|v| if let Val::Props(ps) = v { Some(row_of(db, ps)) } else { None }).collect();
        if self.surv >= rows.len() { self.surv = 0; }
        let Some(Val::Props(ps)) = items(sp).get(self.surv) else { return };
        let mut p = Person { db, ctx: ui.ctx().clone(), ps: ps.clone(), skills: known_ids(db, skills_of(ps)), acts: vec![], sacts: vec![], cure_all: false };
        let (mut list, mut card) = page::parts(ui, LIST_W);
        self.people_panel(&mut list, &mut p, &rows);
        egui::ScrollArea::vertical().id_salt("sv").show(&mut card, |ui| self.person_card(ui, &mut p));
        self.survivor_picker(&mut p);
        let Person { acts, sacts, cure_all, .. } = p;
        if cure_all { self.cure_everyone(db); }
        drop(guard);
        for a in sacts { self.status = self.surv_op(a, dbg).unwrap_or_else(|e| f("Ошибка: {}", &[&e])); }
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        if !acts.is_empty() { self.apply_to_selected(acts, db); }
    }

    fn cure_everyone(&mut self, db: &Db) {
        if let Some(v) = self.save.as_mut().and_then(survivors_mut).and_then(items_mut) {
            for x in v.iter_mut() { if let Val::Props(ps) = x { apply(ps, Act::Cure, db); } }
            self.dirty = true;
        }
    }

    fn apply_to_selected(&mut self, acts: Vec<Act>, db: &Db) {
        let surv = self.surv;
        let Some(Val::Props(ps)) = self.save.as_mut().and_then(survivors_mut).and_then(items_mut).and_then(|v| v.get_mut(surv)) else { return };
        for a in acts { apply(ps, a, db); }
        self.dirty = true;
    }

    // ---- list on the left
    fn people_panel(&mut self, ui: &mut egui::Ui, p: &mut Person, rows: &[Row]) {
        ui.horizontal(|ui| {
            ui.label(page::title(f("ВЫЖИВШИЕ ({})", &[&rows.len()])));
            page::right(ui, |ui| if ui.button("💊").on_hover_text(t("Убрать у всех чуму, болезнь, усталость, травмы и зависимости.")).clicked() { p.cure_all = true; });
        });
        let files = surv_files("sod2surv");
        egui::ComboBox::from_id_salt("surv_imp").width(ui.available_width()).selected_text(t("📥 Добавить из файла")).show_ui(ui, |ui| {
            p.sacts.extend(pick_file(ui, &files, f("Нет файлов. Папка: {}", &[&surv_dir().display()])).map(SAct::Import));
        });
        egui::ScrollArea::vertical().id_salt("sl").show(ui, |ui| {
            for (i, r) in rows.iter().enumerate() { if list_row(ui, self.surv == i, |ui| self.person_row(ui, p.db, r)) { self.surv = i; } }
            for (li, title, btn) in [(0usize, "ПОГИБШИЕ", "✚ Оживить"), (1, "УШЛИ", "↩ Вернуть в сообщество")] { self.gone_people(ui, p, li, (title, btn)); }
        });
    }

    fn person_row(&mut self, ui: &mut egui::Ui, db: &Db, r: &Row) {
        let (name, color) = if r.dead { (format!("† {}", r.name), C_DIM) } else { (r.name.clone(), egui::Color32::WHITE) };
        ui.horizontal(|ui| {
            page::right(ui, |ui| {
                ui.label(dim(standing_ru(&r.standing)).small());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(sized(name, 14.0).strong().color(color)).truncate()));
            });
        });
        ui.horizontal(|ui| for ic in &r.icons { self.draw_icon(ui, db, ic, 18.0); });
    }

    fn gone_people(&self, ui: &mut egui::Ui, p: &mut Person, li: usize, (title, btn): (&str, &str)) {
        let gone = self.save.as_ref().map(|s| gone_list(s, li)).unwrap_or_default();
        if gone.is_empty() { return; }
        ui.add_space(6.0);
        ui.label(sized(f("{} ({})", &[&t(title), &gone.len()]), 15.0).strong().color(C_DIM));
        for (k, n) in &gone {
            ui.horizontal(|ui| { ui.label(n); if ui.small_button(t(btn)).clicked() { p.sacts.push(SAct::Back(li, *k)); } });
        }
    }

    // ---- the card
    fn person_card(&mut self, ui: &mut egui::Ui, p: &mut Person) {
        self.person_head(ui, p);
        page::line(ui);
        self.skills_part(ui, p);
        if !self.sel_skill.is_empty() { self.skill_details(ui, p.db, &p.skills); }
        page::line(ui);
        ui.horizontal(|ui| {
            ui.label(page::title(t("ТРЕЙТЫ"))).on_hover_text(t("Зелёное — плюс, красное — минус."));
            page::right(ui, |ui| if ui.button(t("+ Добавить трейт")).clicked() { self.picker = 1; self.filter.clear(); });
        });
        trait_rows(ui, p);
    }

    /// name, file buttons, basic values in two even columns
    fn person_head(&mut self, ui: &mut egui::Ui, p: &mut Person) {
        let name = egui::Label::new(sized(full_name(&p.ps), 18.0).strong().color(egui::Color32::WHITE)).truncate();
        if ui.available_width() < 700.0 { // a narrow window: the name gets its own row
            ui.add(name);
            page::row(ui, |ui| self.person_buttons(ui, p), |_| {});
        } else {
            page::row(ui, |ui| self.person_buttons(ui, p), |ui| { ui.add(name); });
        }
        page::line(ui);
        page::cells(ui, (2, page::ROW_H), |ui, i| health_cell(ui, p, [("CurrentHealth", "❤ Здоровье"), ("CurrentStamina", "⚡ Выносливость")][i]));
        page::cells(ui, (2, page::ROW_H), |ui, i| match i {
            0 => page::field(ui, t("★ Статус"), |ui| status_cell(ui, p)),
            _ => page::field(ui, t("👑 Тип лидера"), |ui| leader_cell(ui, p)),
        });
        ui.horizontal_wrapped(|ui| { ui.set_min_height(page::ROW_H); conditions(ui, p) });
        page::field(ui, t("🛡 Защита:"), |ui| ui.horizontal_wrapped(|ui| protection(ui, p)));
    }

    fn person_buttons(&mut self, ui: &mut egui::Ui, p: &mut Person) {
        if self.surv_del {
            if ui.button(t("Отмена")).clicked() { self.surv_del = false; }
            if red_button(ui, t("Да, удалить")) { p.sacts.push(SAct::Delete(self.surv)); self.surv_del = false; }
            ui.label(colored(t("Удалить выжившего из сейва?"), C_WARN));
            return;
        }
        if red_button(ui, t("🗑 Удалить")) { self.surv_del = true; }
        let tf = surv_files("txt");
        egui::ComboBox::from_id_salt("tr_imp").width(150.0).selected_text(t("📜 Трейты из файла")).show_ui(ui, |ui| {
            p.sacts.extend(pick_file(ui, &tf, t("Нет файлов.").into()).map(|x| SAct::TraitsIn(self.surv, x)));
        });
        if ui.button(t("📜 Трейты в файл")).clicked() { p.sacts.push(SAct::TraitsOut(self.surv)); }
        if ui.button(t("📤 В файл")).on_hover_text(f("Выживший и его предметы. Папка: {}", &[&surv_dir().display()])).clicked() { p.sacts.push(SAct::Export(self.surv)); }
        if ui.button(t("⧉ Клонировать")).on_hover_text(t("Копия с новыми копиями предметов. Новый номер берётся из файла аккаунта, как в игре.")).clicked() { p.sacts.push(SAct::Clone(self.surv)); }
    }

    // ---- skills, in groups as in the game: 4 core (+ specialization) and the 5th skill
    fn skills_part(&mut self, ui: &mut egui::Ui, p: &mut Person) {
        let groups = skill_groups(p.db, &p.skills);
        let fifth = groups.iter().filter(|g| !g.core).count();
        ui.horizontal(|ui| {
            ui.label(page::title(t("НАВЫКИ")));
            page::right(ui, |ui| {
                let tip = t("Особый навык выжившего: медицина, химия, садоводство и т.д. В игре он один.");
                if ui.button(t("5-й навык: выбрать / сменить")).on_hover_text(tip).clicked() { self.picker = 2; self.filter.clear(); }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(dim(t("Клик по звезде меняет уровень. Клик по карточке показывает эффекты. На 7 звёздах можно выбрать специализацию.")).small()).truncate());
                });
            });
        });
        if fifth > 1 { ui.label(colored(t("⚠ У выжившего больше одного 5-го навыка. В обычной игре так не бывает."), C_WARN)); }
        let mut all: Vec<Option<&SkillGroup>> = groups.iter().map(Some).collect();
        if fifth == 0 { all.push(None); }
        let n = page::fit(ui, 150.0, 5);
        for row in all.chunks(n) {
            page::cells(ui, (n, SKILL_H), |ui, i| if let Some(g) = row.get(i) { self.skill_cell(ui, p, *g) });
        }
    }

    /// a skill and its specialization in one frame; None = the empty place of the 5th skill
    fn skill_cell(&mut self, ui: &mut egui::Ui, p: &mut Person, g: Option<&SkillGroup>) {
        let r = ui.max_rect();
        let on = g.is_some_and(|g| self.sel_skill == g.id || g.spec.as_ref().is_some_and(|s| s.1 == self.sel_skill));
        ui.painter().rect(r, 5.0, C_CARD, egui::Stroke::new(1.0, if on { C_GOLD } else { C_EDGE }), egui::StrokeKind::Inside);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(6.0)));
        let Some(g) = g else { ui.add(egui::Label::new(dim(t("5-го навыка нет."))).wrap()); return };
        match g.base {
            Some((si, lvl)) => { let stars = p.stars(si, &g.id, lvl); self.skill_card(&mut ui, p, &stars); }
            None if g.core => {
                let b = egui::Button::new(f("+ Добавить «{}»", &[&p.skill_name(&g.id)])).truncate().min_size(egui::vec2(ui.available_width(), SKILL_ROW_H));
                if ui.add(b).clicked() { p.acts.push(Act::AddSkill(g.id.clone())); }
            }
            None => { ui.add_sized([ui.available_width(), SKILL_ROW_H], egui::Label::new(sized(p.skill_name(&g.id), 14.0).strong()).truncate()); }
        }
        if g.has_specs { self.spec_part(&mut ui, p, g); }
    }

    // ---- pickers as a window in the middle
    fn survivor_picker(&mut self, p: &mut Person) {
        let (title, hint) = match self.picker {
            1 => (t("Добавить трейт"), t("название или эффект: stamina, morale, ammo...")),
            2 => (t("Добавить навык"), t("название навыка")),
            _ => return,
        };
        let mut open = true;
        let ctx = p.ctx.clone();
        popup(&ctx, title, &mut open).show(&ctx, |ui| {
            search_line(ui, &mut self.filter, hint);
            ui.separator();
            let flt = self.filter.to_lowercase();
            egui::ScrollArea::vertical().id_salt("pick").show(ui, |ui| if self.picker == 2 { self.fifth_list(ui, p, &flt) } else { trait_list(ui, p, &flt) });
        });
        if !open { self.picker = 0; }
    }

    /// 5th skill: replaces the current one (base + its specialization)
    fn fifth_list(&mut self, ui: &mut egui::Ui, p: &mut Person, flt: &str) {
        let db = p.db;
        let old = fifth_places(p);
        ui.checkbox(&mut self.with_trait, sized(t("Добавить трейт, который даёт навык (как в игре)"), 15.0));
        ui.add_space(4.0);
        let parents: std::collections::HashSet<String> = db.skills.values().filter(|s| !s.spec_of.is_empty()).filter_map(|s| db.skill_by_asset(&s.spec_of).map(|p| p.id.clone())).collect();
        let useful = |s: &crate::gamedb::Skill| parents.contains(&s.id) || s.id.starts_with("RT_") || s.id.starts_with("HL_");
        let fifth = |s: &&crate::gamedb::Skill| !(s.core || !s.spec_of.is_empty() || s.name.is_empty() || s.id.contains("DBONLY"));
        for (title, want) in [("Полезные (влияют на базу)", true), ("Хобби (почти без эффекта)", false)] {
            ui.label(sized(t(title), 17.0).strong().color(C_GOLD));
            for s in db.skills.values().filter(fifth).filter(|s| useful(s) == want && skill_found(s, flt)) {
                ui.horizontal(|ui| self.skill_choice(ui, p, s, &old));
                ui.separator();
            }
        }
        if !old.is_empty() { ui.label(colored(t("Старый 5-й навык и его специализация будут убраны."), C_WARN)); }
    }

    fn skill_choice(&mut self, ui: &mut egui::Ui, p: &mut Person, s: &crate::gamedb::Skill, old: &[usize]) {
        let by = if self.with_trait { p.db.grant_trait(&s.id) } else { None };
        if ui.button(sized(t("Выбрать"), 15.0).strong()).clicked() {
            p.acts.extend(old.iter().rev().map(|si| Act::DelSkill(*si)));
            p.acts.push(match by { Some(tr) => Act::AddTrait(tr.id.clone()), None => Act::AddSkill(s.id.clone()) });
        }
        self.draw_icon(ui, p.db, &s.icon, 34.0);
        ui.vertical(|ui| skill_choice_text(ui, p.db, s, by));
    }
}
