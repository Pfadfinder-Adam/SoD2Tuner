//! Tab "vehicles".
use super::locker_ui::{item_name, ItemWindow};
use super::*;
use crate::page;

/// name, kind, fuel, engine, trunk: one row of the list
fn vehicle_row(ui: &mut egui::Ui, db: &Db, v: &Veh) {
    let (name, kind) = db.vehicle_name(&v.class);
    ends(ui, sized(&name, 14.0).strong().color(egui::Color32::WHITE), |ui| { ui.label(dim(format!("{}/{}", v.cells.len(), v.slots)).small()).on_hover_text(t("📦  Склад").trim_start_matches(|c: char| !c.is_alphabetic())); });
    ends(ui, dim(&kind).small(), |ui| {
        ui.label(colored(format!("🔧{:.0}%", v.engine * 100.0), bar_col(v.engine)).small());
        ui.label(colored(format!("⛽{:.0}%", v.fuel * 100.0), bar_col(v.fuel)).small());
    });
}

/// one value of a vehicle: fuel, health of the parts
fn vehicle_value(ui: &mut egui::Ui, v: &Veh, i: usize, acts: &mut Vec<VAct>) {
    let rows = [("FuelRatio", "⛽ Топливо", v.fuel), ("EngineHealthRatio", "🔧 Двигатель", v.engine), ("FrameHealthRatio", "🚙 Рама", v.frame), ("GasTankHealthRatio", "🛢 Бак (целость)", v.tank)];
    let Some((k, l, x)) = rows.get(i).copied() else {
        if i == rows.len() { page::field(ui, t("🚪 Кузов (среднее)"), |ui| ui.label(colored(format!("{:.0} %", v.body * 100.0), bar_col(v.body)))); }
        return;
    };
    let mut p = x * 100.0;
    if page::field(ui, t(l), |ui| page::wide_slider(ui, &mut p, (100.0, " %", 50.0))) { acts.push(VAct::F32(v.map, v.idx, k, p / 100.0)); }
}

impl SaveTab {
    pub(super) fn vehicles_ui(&mut self, ui: &mut egui::Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(save) = self.save.as_ref() else { return };
        let vs = vehicles(save);
        let mut acts: Vec<VAct> = vec![];
        ui.horizontal(|ui| {
            ui.label(page::title(f("МАШИНЫ НА КАРТЕ  ·  {}", &[&vs.len()])));
            ui.label(dim(t("В сейве хранятся все машины на карте, не только твои.")).small());
            page::right(ui, |ui| if ui.button(t("🔧 Заправить и починить все")).clicked() { acts.push(VAct::FixAll); });
        });
        page::line(ui);
        if self.veh >= vs.len() { self.veh = 0; }
        let (mut list, mut card) = page::parts(ui, LIST_W);
        egui::ScrollArea::vertical().id_salt("vl").show(&mut list, |ui| self.vehicle_list(ui, db, &vs));
        let Some(v) = vs.get(self.veh) else { return };
        egui::ScrollArea::vertical().id_salt("vv").show(&mut card, |ui| self.vehicle_card(ui, db, v, &mut acts));
        if self.picker == 4 {
            let class = self.item_window(ui.ctx(), db, &ItemWindow { title: "Добавить предмет в багажник", note: "", raw_names: true });
            acts.extend(class.map(|c| VAct::Add(v.map, v.idx, c, v.slots)));
        }
        let Some(save) = self.save.as_mut() else { return };
        for a in acts {
            if matches!(a, VAct::Del(..)) { self.veh_del = false; self.veh = 0; }
            match vapply(save, db, a) { Ok(()) => self.dirty = true, Err(e) => self.status = f("Ошибка: {}", &[&e]) }
        }
    }

    fn vehicle_list(&mut self, ui: &mut egui::Ui, db: &Db, vs: &[Veh]) {
        for (i, v) in vs.iter().enumerate() {
            if list_row(ui, self.veh == i, |ui| vehicle_row(ui, db, v)) { self.veh = i; self.sel_item = None; }
        }
    }

    fn vehicle_card(&mut self, ui: &mut egui::Ui, db: &Db, v: &Veh, acts: &mut Vec<VAct>) {
        ui.horizontal_wrapped(|ui| self.vehicle_head(ui, db, v, acts));
        page::line(ui);
        for row in 0..3 { page::cells(ui, (2, page::ROW_H), |ui, i| vehicle_value(ui, v, row * 2 + i, acts)); }
        page::line(ui);
        ui.horizontal(|ui| {
            ui.label(page::title(f("БАГАЖНИК  ·  {} из {}", &[&v.cells.len(), &v.slots])));
            page::right(ui, |ui| if ui.button(t("+ Добавить предмет")).clicked() { self.picker = 4; self.filter.clear(); });
        });
        self.tile_rows(ui, v.cells.len(), |s, ui, i| s.trunk_tile(ui, db, &v.cells[i]));
        let Some(c) = self.sel_item.and_then(|s| v.cells.iter().find(|c| c.slot == s)) else { return };
        page::line(ui);
        ui.horizontal_wrapped(|ui| self.trunk_item(ui, db, (v, c), acts));
    }

    fn vehicle_head(&mut self, ui: &mut egui::Ui, db: &Db, v: &Veh, acts: &mut Vec<VAct>) {
        let (name, kind) = db.vehicle_name(&v.class);
        ui.label(sized(&name, 18.0).strong().color(egui::Color32::WHITE));
        ui.label(dim(&kind));
        page::right(ui, |ui| {
            if self.veh_del {
                if ui.button(t("Отмена")).clicked() { self.veh_del = false; }
                if red_button(ui, t("Да, убрать")) { acts.push(VAct::Del(v.map, v.idx)); }
            } else if ui.button(colored(t("🗑 Убрать машину"), C_BAD)).on_hover_text(t("Машина исчезнет с карты вместе с грузом.")).clicked() { self.veh_del = true; }
            if ui.button(t("🔧 Заправить и починить")).clicked() { acts.push(VAct::Fix(v.map, v.idx)); }
        });
    }

    fn trunk_tile(&mut self, ui: &mut egui::Ui, db: &Db, c: &Cell) {
        let name = item_name(db, &c.class).unwrap_or_else(|| c.class.rsplit('.').next().unwrap_or("").to_string());
        if self.item_tile(ui, db, c, "").on_hover_text(&name).clicked() { self.sel_item = Some(c.slot); }
    }

    /// the selected item of the trunk
    fn trunk_item(&mut self, ui: &mut egui::Ui, db: &Db, (v, c): (&Veh, &Cell), acts: &mut Vec<VAct>) {
        if let Some(it) = db.items.get(&c.class.to_lowercase()) { self.item_icon(ui, db, it, 28.0); }
        ui.label(sized(item_name(db, &c.class).unwrap_or_default(), 14.0).strong().color(egui::Color32::WHITE));
        page::right(ui, |ui| {
            if red_button(ui, t("🗑  Убрать из багажника")) { acts.push(VAct::Remove(v.map, v.idx, c.slot)); self.sel_item = None; }
            if !c.has_stack { return; }
            let mut n = c.count;
            if ui.add(egui::DragValue::new(&mut n).range(1..=9999)).changed() { acts.push(VAct::Count(v.map, c.gi, n)); }
            ui.label(dim(t("Количество:")));
        });
    }
}
