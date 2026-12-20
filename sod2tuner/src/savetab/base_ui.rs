//! Tab "base".
use super::*;
use crate::page;
use crate::gamedb::{Fac, Gives, Item, ModType, Passive};

fn fac_of<'a>(db: &'a Db, class: &str) -> Option<&'a Fac> { db.facilities.get(&class.to_lowercase()) }
fn fac_name(db: &Db, class: &str) -> String {
    match fac_of(db, class) {
        Some(d) => d.title(),
        None if class.is_empty() => t("— пусто —").to_string(),
        None => class_name(class).to_string(),
    }
}
fn effect_color(good: bool) -> egui::Color32 { if good { C_GOOD } else { C_BAD } }

/// title of the tab and the two legacy boons
fn base_head(ui: &mut egui::Ui, count: usize, cur: &[String; 2], acts: &mut Vec<BAct>) {
    page::row(ui, |ui| {
        for (i, now) in cur.iter().enumerate().rev() {
            let label = BOONS.iter().find(|b| b.0.eq_ignore_ascii_case(now)).map_or(now.as_str(), |b| t(b.1));
            let list = egui::ComboBox::from_id_salt(format!("boon{i}")).width(130.0).truncate().selected_text(label);
            let picked = list.show_ui(ui, |ui| BOONS.iter().filter(|(k, l)| ui.selectable_label(now.eq_ignore_ascii_case(k), t(l)).clicked()).last()).inner.flatten();
            if let Some((k, _)) = picked { acts.push(BAct::Boon(i, k.to_string())); }
        }
        ui.label(t("Бонусы наследия:"));
    }, |ui| {
        ui.label(page::title(f("БАЗА  ·  {} мест", &[&count])));
        ui.add(egui::Label::new(dim(t("Изменения в игре пока не проверены. Сохрани сейв кнопкой сверху.")).small()).truncate());
    });
}

fn group_title(ui: &mut egui::Ui, g: usize, count: usize) {
    let name = t(["ВСТРОЕННЫЕ", "БОЛЬШИЕ МЕСТА", "МАЛЫЕ МЕСТА", "АВАНПОСТЫ", "ПРОЧЕЕ"][g]);
    ui.label(sized(f("{}  ({})", &[&name, &count]), 12.0).strong().color(C_GOLD));
}

/// name, count of mods, state as a coloured point
fn slot_text(ui: &mut egui::Ui, db: &Db, s: &Slot) {
    ends(ui, sized(fac_name(db, &s.class), 14.0).color(egui::Color32::WHITE), |ui| {
        let state = FSTATES.iter().find(|x| x.0 == s.state).map_or(s.state.as_str(), |x| t(x.1));
        ui.label(colored("●", state_col(&s.state))).on_hover_text(state);
        if !s.mods.is_empty() { ui.label(dim(format!("+{}", s.mods.len())).small()).on_hover_text(f("модов: {}", &[&s.mods.len()])); }
    });
}

fn state_row(ui: &mut egui::Ui, s: &Slot, acts: &mut Vec<BAct>) {
    page::field(ui, t("Состояние"), |ui| for (k, l) in FSTATES {
        if ui.selectable_label(s.state == *k, colored(t(l), state_col(k))).clicked() && s.state != *k { acts.push(BAct::State(s.idx, k.to_string())); }
    });
}

// ---- passive of the slot
/// the slot, its passive now, and all passives of the game
struct PassiveView<'a> { db: &'a Db, slot: &'a Slot, now: String }

impl PassiveView<'_> {
    fn name(&self) -> String {
        if self.now.is_empty() { return t("нет").to_string(); }
        self.db.passives.get(&self.now.to_lowercase()).map(|p| clean(&p.name)).unwrap_or_else(|| self.now.rsplit('.').next().unwrap_or("").to_string())
    }
    fn is_now(&self, p: &Passive) -> bool { p.class.eq_ignore_ascii_case(&self.now) }

    /// passives to choose from: the own ones of this facility first
    fn list(&self, all: bool) -> Vec<&Passive> {
        let class = self.slot.class.to_lowercase();
        let fam = class.split("/facilitytypes/").nth(1).and_then(|r| r.rsplit_once('/')).map_or("", |x| x.0);
        let own = |p: &Passive| !fam.is_empty() && p.fam.starts_with(fam);
        let mut ps: Vec<&Passive> = self.db.passives.values().filter(|p| all || own(p) || self.is_now(p)).collect();
        ps.sort_by_key(|p| (!own(p), clean(&p.name), p.class.clone()));
        ps
    }

    fn choice(&self, tab: &mut SaveTab, ui: &mut egui::Ui, acts: &mut Vec<BAct>) {
        ui.set_width(CHOICE_W);
        let set = |class: &str| BAct::Passive(self.slot.id.clone(), self.slot.class.clone(), class.to_string());
        if ui.selectable_label(self.now.is_empty(), t("нет")).clicked() && !self.now.is_empty() { acts.push(set("")); }
        let ps = self.list(tab.all_pas);
        if ps.is_empty() { ui.label(dim(t("У этого объекта нет своих пассивов."))); }
        for p in ps {
            let Some(g) = self.db.passive_gives(&p.class) else { continue };
            let clicked = tab.choice_row(ui, self.db, &g.icon, self.is_now(p), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(clean(&p.name)).strong().color(egui::Color32::WHITE)).wrap());
                about_line(ui, &clean(&g.desc));
                effects_line(ui, self.db, &[g]);
            });
            if clicked && !self.is_now(p) { acts.push(set(&p.class)); }
        }
    }
}

/// width of the lists with icons, descriptions and effects
const CHOICE_W: f32 = 520.0;

/// line between two parts of a list, as wide as the list (a separator would widen the pop-up)
fn choice_line(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(CHOICE_W, 9.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, ui.visuals().widgets.noninteractive.bg_stroke);
}

fn about_line(ui: &mut egui::Ui, text: &str) { if !text.is_empty() { ui.add(egui::Label::new(dim(text).small()).wrap()); } }

/// what the passives give, side by side; the name stands for an effect without numbers
fn effects_line(ui: &mut egui::Ui, db: &Db, gives: &[&Gives]) {
    if gives.is_empty() { return; }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for g in gives {
            let (eff, needs) = (g.effects(db), g.needs(db));
            if eff.is_empty() { ui.add(egui::Label::new(egui::RichText::new(clean(&g.name)).small()).wrap()); }
            for (e, good) in &eff { ui.add(egui::Label::new(egui::RichText::new(e).small().color(effect_color(*good))).wrap()); }
            if !needs.is_empty() { ui.add(egui::Label::new(colored(format!("({needs})"), C_WARN).small()).wrap()); }
        }
    });
}

impl SaveTab {
    pub(super) fn base_ui(&mut self, ui: &mut egui::Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(save) = self.save.as_ref() else { return };
        let mut slots = base_slots(save);
        let cur = boons(save).unwrap_or_else(|| ["None".into(), "None".into()]);
        slots.retain(|s| !s.id.contains("LegacyBoon"));
        slots.sort_by_key(|s| slot_group(&s.id));
        let mut acts: Vec<BAct> = vec![];
        base_head(ui, slots.len(), &cur, &mut acts);
        page::line(ui);
        if self.slot >= slots.len() { self.slot = 0; }
        let (mut list, mut card) = page::parts(ui, LIST_W);
        egui::ScrollArea::vertical().id_salt("sl").show(&mut list, |ui| self.slot_list(ui, db, &slots));
        let Some(slot) = slots.get(self.slot) else { return };
        let view = PassiveView { db, slot, now: self.save.as_ref().map(|s| slot_passive(s, &slot.id)).unwrap_or_default() };
        egui::ScrollArea::vertical().id_salt("sd").show(&mut card, |ui| self.slot_card(ui, &view, &mut acts));
        if acts.is_empty() { return; }
        let Some(sv) = self.save.as_mut() else { return };
        for a in acts { apply_base(sv, a); }
        self.dirty = true;
    }

    /// slots by groups
    fn slot_list(&mut self, ui: &mut egui::Ui, db: &Db, slots: &[Slot]) {
        let mut last = usize::MAX;
        for (i, s) in slots.iter().enumerate() {
            let g = slot_group(&s.id);
            if g != last { group_title(ui, g, slots.iter().filter(|x| slot_group(&x.id) == g).count()); }
            last = g;
            if list_row(ui, self.slot == i, |ui| self.slot_row(ui, db, s)) { self.slot = i; self.del_ask = false; }
        }
    }

    fn slot_row(&mut self, ui: &mut egui::Ui, db: &Db, s: &Slot) {
        ui.horizontal(|ui| {
            self.fac_icon(ui, db, fac_of(db, &s.class).map_or("", |d| d.icon.as_str()), 20.0);
            slot_text(ui, db, s);
        });
    }

    fn slot_card(&mut self, ui: &mut egui::Ui, v: &PassiveView, acts: &mut Vec<BAct>) {
        let (db, s) = (v.db, v.slot);
        let fac = fac_of(db, &s.class);
        ui.horizontal(|ui| {
            self.fac_icon(ui, db, fac.map_or("", |d| &d.icon), 36.0);
            ui.label(sized(fac_name(db, &s.class), 18.0).strong().color(egui::Color32::WHITE));
            ui.label(dim(f("Место: {}", &[&s.id])).small());
            page::right(ui, |ui| self.remove_facility(ui, s.idx, acts));
        });
        if let Some(d) = fac.filter(|d| !d.brief.is_empty()) { ui.add(egui::Label::new(dim(clean(&d.brief))).wrap()); }
        self.gives_part(ui, db, &db.facility_gives(&s.class));
        page::line(ui);
        self.facility_row(ui, db, s, acts);
        state_row(ui, s, acts);
        self.passive_row(ui, v, acts);
        page::line(ui);
        self.mods_part(ui, db, s, acts);
    }

    fn facility_row(&mut self, ui: &mut egui::Ui, db: &Db, s: &Slot, acts: &mut Vec<BAct>) {
        page::field(ui, t("Постройка"), |ui| egui::ComboBox::from_id_salt("fac_pick").truncate().width(pick_w(ui)).selected_text(fac_name(db, &s.class)).height(420.0).show_ui(ui, |ui| {
            ui.set_width(CHOICE_W);
            ui.add(egui::TextEdit::singleline(&mut self.ffilter).hint_text(t("Поиск…")).desired_width(CHOICE_W));
            self.facility_choice(ui, db, s, acts);
        }));
    }

    fn passive_row(&mut self, ui: &mut egui::Ui, v: &PassiveView, acts: &mut Vec<BAct>) {
        page::field(ui, t("Пассив места"), |ui| {
            egui::ComboBox::from_id_salt("pas_pick").truncate().width(pick_w(ui)).selected_text(v.name()).height(420.0).show_ui(ui, |ui| v.choice(self, ui, acts));
            ui.checkbox(&mut self.all_pas, t("все пассивы")).on_hover_text(t("Пассивы других объектов. Игра может их не применить: не проверено."));
        });
        let Some(g) = v.db.passive_gives(&v.now) else { return };
        page::field(ui, "", |ui| { self.fac_icon(ui, v.db, &g.icon, 22.0); effects_line(ui, v.db, &[g]); });
        if !g.desc.is_empty() { page::field(ui, "", |ui| about_line(ui, &clean(&g.desc))); }
    }

    /// what the facility gives: one line for each passive of it
    fn gives_part(&mut self, ui: &mut egui::Ui, db: &Db, gives: &[&Gives]) {
        for (i, g) in gives.iter().enumerate() {
            page::field(ui, if i == 0 { t("Даёт") } else { "" }, |ui| {
                self.fac_icon(ui, db, &g.icon, 20.0);
                ui.label(colored(clean(&g.name), egui::Color32::WHITE)).on_hover_text(clean(&g.desc));
                if !g.effects(db).is_empty() { effects_line(ui, db, &[g]); }
            });
        }
    }

    /// One line of a list: picture of the game at the left, the texts at the right. Pictures are read when they come into view.
    fn choice_row(&mut self, ui: &mut egui::Ui, db: &Db, icon: &str, selected: bool, texts: impl FnOnce(&mut egui::Ui)) -> bool {
        list_row(ui, selected, |ui| {
            ui.horizontal_top(|ui| {
                const SIZE: f32 = 32.0;
                let seen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::splat(SIZE)));
                self.fac_icon(ui, db, if seen { icon } else { "" }, SIZE);
                ui.vertical(|ui| { ui.set_max_width(ui.available_width()); texts(ui) });
            });
        })
    }

    /// facilities of the game: the same family first
    fn facility_choice(&mut self, ui: &mut egui::Ui, db: &Db, s: &Slot, acts: &mut Vec<BAct>) {
        let (fam, search) = (fac_of(db, &s.class).map_or("", |d| &d.fam), self.ffilter.to_lowercase());
        let mut all: Vec<&Fac> = db.facilities.values().filter(|x| x.title().to_lowercase().contains(&search)).collect();
        all.sort_by_key(|x| (x.fam != fam, x.title(), x.class.clone()));
        let first_other = all.iter().position(|x| x.fam != fam);
        for (i, x) in all.into_iter().enumerate() {
            if Some(i) == first_other { choice_line(ui); }
            let is = x.class.eq_ignore_ascii_case(&s.class);
            let clicked = self.choice_row(ui, db, &x.icon, is, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(x.title()).strong().color(egui::Color32::WHITE)).wrap());
                about_line(ui, &clean(&x.brief));
                effects_line(ui, db, &db.facility_gives(&x.class));
            });
            if clicked && !is { acts.push(BAct::Fac(s.idx, x.class.clone())); }
        }
    }

    fn mods_part(&mut self, ui: &mut egui::Ui, db: &Db, s: &Slot, acts: &mut Vec<BAct>) {
        page::field(ui, &f("МОДЫ  ·  {}", &[&s.mods.len()]), |ui| {
            egui::ComboBox::from_id_salt("mod_pick").truncate().width(pick_w(ui)).selected_text(t("+ Добавить мод")).height(420.0).show_ui(ui, |ui| mod_choice(ui, db, (s, self.all_mods), acts));
            ui.checkbox(&mut self.all_mods, t("все моды")).on_hover_text(t("все моды, не только для этой постройки"));
        });
        for (k, m) in s.mods.iter().enumerate() {
            let it = db.items.get(&m.to_lowercase());
            page::field(ui, "", |ui| {
                if ui.add(egui::Button::new(colored("✕", C_BAD)).frame(false)).on_hover_text(t("✕ Убрать").trim_start_matches("✕ ")).clicked() { acts.push(BAct::DelMod(s.idx, k)); }
                if let Some(it) = it { self.item_icon(ui, db, it, 22.0); }
                ui.label(it.map(|i| clean(&i.name)).unwrap_or_else(|| m.rsplit('.').next().unwrap_or("").to_string()));
                if let Some(m) = it.and_then(|i| mod_type(db, i)) { mod_effect(ui, m); }
            });
            let about = it.map(|i| mod_about(i, mod_type(db, i))).unwrap_or_default();
            if !about.is_empty() { page::field(ui, "", |ui| ui.add(egui::Label::new(dim(about).small()).wrap())); }
        }
    }

    fn remove_facility(&mut self, ui: &mut egui::Ui, slot: usize, acts: &mut Vec<BAct>) {
        if !self.del_ask {
            if red_button(ui, t("🗑 Убрать постройку с места")) { self.del_ask = true; }
            return;
        }
        if ui.button(t("Отмена")).clicked() { self.del_ask = false; }
        if red_button(ui, t("Да, убрать")) { acts.push(BAct::Del(slot)); self.del_ask = false; }
        ui.label(colored(t("Запись места удалится из сейва, место станет пустым. Точно?"), C_WARN));
    }
}

fn mod_type<'a>(db: &'a Db, i: &Item) -> Option<&'a ModType> { db.modtypes.get(&i.modt.to_lowercase()) }

/// what the mod gives, one small line
fn mod_effect(ui: &mut egui::Ui, m: &ModType) {
    let text = if m.effect.is_empty() { dim(t("эффект в файлах не указан")) } else { egui::RichText::new(m.effect_text()).color(C_GOOD) };
    ui.add(egui::Label::new(text.small()).wrap());
}

/// description of the mod (it says where to install it); the text of the item when the mod has none
fn mod_about(i: &Item, m: Option<&ModType>) -> String {
    clean(m.map(|m| m.desc.as_str()).filter(|d| !d.is_empty()).unwrap_or(&i.desc))
}

fn mod_choice(ui: &mut egui::Ui, db: &Db, (s, all): (&Slot, bool), acts: &mut Vec<BAct>) {
    let ftype = fac_of(db, &s.class).map_or("", |d| &d.ftype);
    let fits = |m: &ModType| all || m.req.is_empty() || m.req == "None" || m.req == ftype;
    let with_type = |i| -> Option<(&Item, &ModType)> { mod_type(db, i).map(|m| (i, m)) };
    let mut v: Vec<(&Item, &ModType)> = db.items.values().filter(|i| i.cat == "FacilityMod").filter_map(with_type).filter(|(_, m)| fits(m)).collect();
    v.sort_by_key(|(i, _)| (clean(&i.name), i.class.clone()));
    for (i, m) in v {
        let r = ui.selectable_label(false, egui::RichText::new(clean(&i.name)).strong());
        ui.horizontal(|ui| { ui.add_space(12.0); mod_effect(ui, m) });
        if r.on_hover_text(mod_about(i, Some(m))).clicked() { acts.push(BAct::AddMod(s.idx, i.class.clone(), m.class.clone())); }
    }
}
