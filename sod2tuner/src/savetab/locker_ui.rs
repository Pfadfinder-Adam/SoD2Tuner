//! Tab "locker": items, counts, item picker.
use super::*;
use crate::page;

/// picked item: where its name and picture come from
fn item_of<'a>(db: &'a Db, class: &str) -> Option<&'a crate::gamedb::Item> { db.items.get(&class.to_lowercase()) }
/// name in the game; None when the game gives no name
pub(super) fn item_name(db: &Db, class: &str) -> Option<String> { item_of(db, class).map(|i| clean(&i.name)).filter(|n| !n.is_empty()) }
fn cell_name(db: &Db, c: &Cell) -> String { item_name(db, &c.class).unwrap_or_else(|| class_name(&c.class).to_string()) }

/// width of the part about the chosen item
const INFO_W: f32 = 270.0;

fn gun_mod_choice(ui: &mut egui::Ui, db: &Db, gi: usize, acts: &mut Vec<LAct>) {
    let mut ms: Vec<_> = db.items.values().filter(|i| i.cat == "RangedWeaponMod" && !i.name.is_empty() && !clean(&i.name).starts_with("DNL")).collect();
    ms.sort_by_key(|i| (clean(&i.name), i.class.clone()));
    for m in ms { if ui.selectable_label(false, clean(&m.name)).clicked() { acts.push(LAct::ModAdd(gi, m.class.clone())); } }
}

fn gun_mods_part(ui: &mut egui::Ui, db: &Db, (gi, mods): (usize, &[String]), acts: &mut Vec<LAct>) {
    page::line(ui);
    ui.label(page::title(t("Моды оружия")));
    for (mi, m) in mods.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(colored("✕", C_BAD)).frame(false)).clicked() { acts.push(LAct::ModDel(gi, mi)); }
            let short = class_name(m);
            let name = item_name(db, m).filter(|n| !n.starts_with("DNL")).unwrap_or_else(|| f("{} (встроенный)", &[&short]));
            ui.add(egui::Label::new(name).truncate()).on_hover_text(short);
        });
    }
    egui::ComboBox::from_id_salt("gmod").selected_text(t("+ Добавить мод")).width(ui.available_width()).height(400.0).show_ui(ui, |ui| gun_mod_choice(ui, db, gi, acts));
    ui.label(dim(t("Подходит ли мод к стволу, тюнер не проверяет.")).small());
}

fn count_part(ui: &mut egui::Ui, c: &Cell, max: i32, acts: &mut Vec<LAct>) {
    page::line(ui);
    ui.horizontal(|ui| {
        ui.label(f("Количество (стак в игре: {})", &[&max]));
        let mut n = c.count;
        page::right(ui, |ui| if ui.add(egui::DragValue::new(&mut n).range(1..=9999).speed(1.0)).changed() { acts.push(LAct::Count(c.gi, n)); });
    });
    let sets = [("1", 1), ("стак", max), ("×2", max * 2), ("×5", max * 5)];
    page::cells(ui, (4, page::ROW_H), |ui, i| if full_button(ui, t(sets[i].0)) { acts.push(LAct::Count(c.gi, sets[i].1)); });
}

/// texts of the window with all items; `raw_names` = also search the name with its plural rule
pub(super) struct ItemWindow { pub(super) title: &'static str, pub(super) note: &'static str, pub(super) raw_names: bool }

impl SaveTab {
    pub(super) fn locker_ui(&mut self, ui: &mut egui::Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(save) = self.save.as_ref() else { return };
        let cells = locker_cells(save);
        let chosen = |si: Option<usize>| si.and_then(|si| cells.iter().find(|c| c.slot == si));
        let mods = chosen(self.sel_item).filter(|c| c.cat == "RangedWeapon").map(|c| gun_mods(save, c.gi)).unwrap_or_default();
        let mut acts: Vec<LAct> = vec![];
        ui.horizontal_wrapped(|ui| self.locker_toolbar(ui, cells.len(), &mut acts));
        ui.horizontal_wrapped(|ui| self.category_row(ui, |s| egui::RichText::new(s)));
        page::line(ui);
        let grid_w = ui.available_width() - INFO_W;
        let (mut grid, mut info) = page::parts(ui, grid_w);
        match chosen(self.sel_item) {
            Some(c) => self.item_details(&mut info, db, (c, &mods), &mut acts),
            None => { info.add(egui::Label::new(dim(t("Кликни по предмету, чтобы увидеть его и изменить."))).wrap()); }
        }
        egui::ScrollArea::vertical().id_salt("lk").show(&mut grid, |ui| self.locker_grid(ui, db, &cells));
        if self.picker == 3 {
            let w = ItemWindow { title: "Добавить предмет на склад", note: "Огнестрел пока не добавляется: у ствола своя связанная обойма.", raw_names: false };
            acts.extend(self.item_window(ui.ctx(), db, &w).map(LAct::Add));
        }
        for a in acts {
            match self.locker_act(a, db) { Ok(()) => self.dirty = true, Err(e) => self.status = f("Ошибка: {}", &[&e]) }
        }
    }

    fn locker_toolbar(&mut self, ui: &mut egui::Ui, count: usize, acts: &mut Vec<LAct>) {
        ui.label(page::title(f("СКЛАД  ·  {} предметов", &[&count])));
        let w = (ui.available_width() - 560.0).clamp(70.0, 200.0); // 560 = the buttons at the right
        ui.add(egui::TextEdit::singleline(&mut self.lfilter).hint_text(t("найти на складе")).desired_width(w));
        page::right(ui, |ui| {
            if self.lock_clear {
                if ui.button(t("Отмена")).clicked() { self.lock_clear = false; }
                if red_button(ui, t("Да, очистить")) { acts.push(LAct::Clear); }
                ui.label(colored(t("Убрать всё со склада?"), C_BAD));
            } else if red_button(ui, t("🗑 Очистить склад")) { self.lock_clear = true; }
            let files = lock_files();
            egui::ComboBox::from_id_salt("lkimp").selected_text(t("📥 Добавить из файла")).width(165.0).show_ui(ui, |ui| {
                acts.extend(pick_file(ui, &files, t("В папке lockers нет файлов.").into()).map(LAct::Import));
            });
            if ui.button(t("📤 Склад в файл")).on_hover_text(t("Все предметы склада в файл в папке lockers рядом с тюнером.")).clicked() { acts.push(LAct::Export); }
            if ui.button(t("+ Добавить предмет")).clicked() { self.picker = 3; self.filter.clear(); }
        });
    }

    /// buttons of item categories
    fn category_row(&mut self, ui: &mut egui::Ui, look: impl Fn(&str) -> egui::RichText) {
        for (k, l) in CATS { if ui.selectable_label(self.cat_filter == *k, look(t(l))).clicked() { self.cat_filter = k.to_string(); } }
    }

    fn item_details(&mut self, ui: &mut egui::Ui, db: &Db, (c, mods): (&Cell, &[String]), acts: &mut Vec<LAct>) {
        let it = item_of(db, &c.class);
        ui.horizontal(|ui| {
            if let Some(it) = it { self.item_icon(ui, db, it, 56.0); }
            ui.vertical(|ui| {
                ui.add(egui::Label::new(sized(cell_name(db, c), 15.0).strong().color(egui::Color32::WHITE)).wrap());
                ui.label(dim(cat_ru(&c.cat)).small());
            });
        });
        if let Some(it) = it { ui.add(egui::Label::new(dim(clean(&it.desc)).small()).wrap()); }
        if c.has_stack { count_part(ui, c, it.map_or(1, |i| i.max_stack).max(1), acts); }
        if c.cat == "RangedWeapon" { gun_mods_part(ui, db, (c.gi, mods), acts); }
        page::line(ui);
        page::cells(ui, (1, page::ROW_H), |ui, _| if full_button(ui, t("⧉  Сделать копию")) { acts.push(LAct::Dupe(c.slot)); });
        page::cells(ui, (1, page::ROW_H), |ui, _| if full_button(ui, colored(t("🗑  Убрать со склада"), C_BAD)) { acts.push(LAct::Remove(c.slot)); });
    }

    fn locker_grid(&mut self, ui: &mut egui::Ui, db: &Db, cells: &[Cell]) {
        let flt = self.lfilter.to_lowercase();
        let wanted = |c: &&Cell| (self.cat_filter.is_empty() || self.cat_filter == c.cat) && cell_name(db, c).to_lowercase().contains(&flt);
        let shown: Vec<&Cell> = cells.iter().filter(wanted).collect();
        self.tile_rows(ui, shown.len(), |s, ui, i| {
            let c = shown[i];
            let r = s.item_tile(ui, db, c, "?").on_hover_text(format!("{}\n{}", cell_name(db, c), cat_ru(&c.cat)));
            if r.clicked() { s.sel_item = Some(c.slot); }
        });
    }

    /// `count` tiles in even rows, from edge to edge
    pub(super) fn tile_rows(&mut self, ui: &mut egui::Ui, count: usize, mut tile: impl FnMut(&mut Self, &mut egui::Ui, usize)) {
        let w = ui.available_width();
        let n = (((w + 4.0) / (TILE + 4.0)) as usize).max(2);
        let gap = (w - n as f32 * TILE) / (n - 1) as f32;
        ui.spacing_mut().item_spacing = egui::vec2(gap, 5.0);
        for row in 0..count.div_ceil(n) {
            ui.horizontal(|ui| for i in row * n..((row + 1) * n).min(count) { tile(self, ui, i); });
        }
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
    }

    /// a square with the picture of the item and its count; `unknown` is drawn when the game has no such item
    pub(super) fn item_tile(&mut self, ui: &mut egui::Ui, db: &Db, c: &Cell, unknown: &str) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(TILE, TILE), egui::Sense::click());
        let (fill, edge) = match self.sel_item == Some(c.slot) {
            true => (C_SEL, egui::Stroke::new(2.0, C_GOLD)),
            false => (if resp.hovered() { C_HOVER } else { C_CARD }, egui::Stroke::new(1.0, C_EDGE)),
        };
        ui.painter().rect(rect, 6.0, fill, edge, egui::StrokeKind::Inside);
        match item_of(db, &c.class) {
            Some(it) => self.paint_item(ui, db, it, rect.shrink(6.0)),
            None if unknown.is_empty() => {}
            None => { ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, unknown, egui::FontId::proportional(28.0), C_DIM); }
        }
        if c.has_stack { ui.painter().text(rect.right_bottom() - egui::vec2(4.0, 2.0), egui::Align2::RIGHT_BOTTOM, format!("{}", c.count), egui::FontId::proportional(13.0), C_GOLD); }
        resp
    }

    /// window with all items of the game; returns the class of the added one
    pub(super) fn item_window(&mut self, ctx: &egui::Context, db: &Db, w: &ItemWindow) -> Option<String> {
        let (mut open, mut added) = (true, None);
        popup(ctx, t(w.title), &mut open).show(ctx, |ui| {
            search_line(ui, &mut self.filter, t("название предмета"));
            ui.horizontal_wrapped(|ui| self.category_row(ui, |s| egui::RichText::new(s)));
            ui.separator();
            egui::ScrollArea::vertical().id_salt("ipick").show(ui, |ui| added = self.item_list(ui, db, w.raw_names));
            if !w.note.is_empty() { ui.label(dim(t(w.note))); }
        });
        if !open { self.picker = 0; }
        added
    }

    fn item_list(&mut self, ui: &mut egui::Ui, db: &Db, raw_names: bool) -> Option<String> {
        let flt = self.filter.to_lowercase();
        let (mut n, mut added) = (0, None);
        for it in db.items.values().filter(|it| !it.name.is_empty() && it.cat != "RangedWeapon") {
            if !self.cat_filter.is_empty() && self.cat_filter != it.cat { continue; }
            let name = clean(&it.name);
            if !name.to_lowercase().contains(&flt) && !(raw_names && it.name.to_lowercase().contains(&flt)) { continue; }
            n += 1;
            if n > 200 { ui.label(t("…показаны первые 200, уточни поиск")); break; }
            ui.horizontal(|ui| {
                if ui.button(sized(t("Добавить"), 15.0).strong()).clicked() { added = Some(it.class.clone()); }
                self.item_icon(ui, db, it, 44.0);
                ui.vertical(|ui| {
                    ui.label(sized(&name, 16.0).strong());
                    ui.label(dim(format!("{}  ·  {}: {}", cat_ru(&it.cat), t("стак"), it.max_stack)));
                });
            });
            ui.separator();
        }
        added
    }

    fn locker_act(&mut self, a: LAct, db: &Db) -> Result<(), String> {
        let Some(save) = self.save.as_mut() else { return Ok(()) };
        match a {
            LAct::Count(gi, n) => set_count(save, gi, n),
            LAct::Add(class) => add_item(save, db, &class),
            LAct::Dupe(si) => dupe_slot(save, si),
            LAct::ModAdd(gi, cl) => gun_mod_edit(save, gi, Some(&cl), None),
            LAct::ModDel(gi, i) => gun_mod_edit(save, gi, None, Some(i)),
            LAct::Remove(si) => {
                if let Some(v) = locker_slots_mut(save).and_then(items_mut).filter(|v| si < v.len()) { v.remove(si); }
                self.sel_item = None;
                Ok(())
            }
            LAct::Clear => {
                if let Some(v) = locker_slots_mut(save).and_then(items_mut) { v.clear(); }
                (self.sel_item, self.lock_clear) = (None, false);
                Ok(())
            }
            LAct::Export => {
                let p = write_locker(save, self.files.get(self.sel))?;
                self.status = f("Склад записан в файл: {}", &[&p.display()]);
                Ok(())
            }
            LAct::Import(p) => {
                let n = import_locker(save, &fs::read(&p).map_err(|e| e.to_string())?)?;
                self.status = f("Добавлено предметов: {}", &[&n]);
                Ok(())
            }
        }
    }
}

/// writes the locker to a file with the name of the save
fn write_locker(save: &sod2save::Save, save_file: Option<&PathBuf>) -> Result<PathBuf, String> {
    let data = export_locker(save)?;
    let dir = crate::exe_dir().join("lockers");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = save_file.and_then(|p| p.file_stem()).map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let p = dir.join(format!("{}.sod2lock", safe_name(&name)));
    fs::write(&p, data).map_err(|e| e.to_string())?;
    Ok(p)
}
