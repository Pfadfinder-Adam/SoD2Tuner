//! Main window: tabs, the list of multipliers, the mod buttons.
use super::*;
use egui::{Color32, RichText};

const GOLD: Color32 = Color32::from_rgb(240, 190, 80);
const HINT: Color32 = Color32::from_rgb(150, 160, 175);

type Msg = Option<Result<String, String>>;

/// line of the menu: a click closes the menu
fn menu_item(ui: &mut egui::Ui, label: &str, tip: &str) -> bool {
    let mut r = ui.button(t(label));
    if !tip.is_empty() { r = r.on_hover_text(t(tip)); }
    if r.clicked() { ui.close(); }
    r.clicked()
}

fn path_line(ui: &mut egui::Ui, label: &str, path: &mut String) {
    page::field(ui, t(label), |ui| ui.add(egui::TextEdit::singleline(path).desired_width(520.0)));
}

fn group_title(ui: &mut egui::Ui, group: &str) {
    ui.add_space(8.0);
    ui.label(page::title(t(group).to_uppercase()));
}

/// up to two values of a rule with different names: (name, value in the game, value with the multiplier)
fn examples(r: &Rule, d: &Data, hits: &[(usize, usize)], m: f32) -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = vec![];
    for &(ai, pi) in hits {
        if v.len() >= 2 { break; }
        let (a, p) = (&d.assets[ai], &d.assets[ai].props[pi]);
        // DataTable rows: show the row name
        let name = p.path.split("DataTable.[").nth(1).and_then(|s| s.split(']').next()).unwrap_or(&a.name);
        if name.starts_with("DEPRECATED") || name.starts_with("(TEMP)") || name.contains("test") || v.iter().any(|x| x.0 == name) { continue; }
        v.push((name.to_string(), show(&p.val), show(&new_val(r, &p.val, m))));
    }
    v
}

/// values of a zoom rule as zoom (1 / part of the view angle), one line per kind of sight
fn zoom_examples(r: &Rule, d: &Data, hits: &[(usize, usize)], m: f32) -> Vec<(String, String, String)> {
    let zoom = |v: &Val| match v { Val::F32(x) => format!("{:.2}", 1.0 / x), _ => "?".into() };
    let mut v: Vec<(String, String, String)> = vec![];
    for &(ai, pi) in hits {
        let p = &d.assets[ai].props[pi];
        let name = if r.id == "zoom_aim" { "Любое стрелковое оружие" }
            else if p.path.contains("LowZoom") { "Коллиматор со слабым зумом" }
            else if p.path.contains("Scoped") { "Оптика" }
            else { "Коллиматор" };
        if v.iter().any(|x| x.0 == t(name)) { continue; }
        v.push((t(name).into(), zoom(&p.val), zoom(&new_val(r, &p.val, m))));
    }
    v
}

fn example_line(ui: &mut egui::Ui, (name, old, new): (String, String, String), m: f32) {
    let color = if m > 1.0 { Color32::from_rgb(110, 220, 120) } else if m < 1.0 { Color32::from_rgb(255, 130, 110) } else { Color32::LIGHT_GRAY };
    page::right(ui, |ui| {
        ui.label(RichText::new(new).strong().color(color));
        ui.label("→");
        ui.label(RichText::new(old).color(Color32::LIGHT_GRAY));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(name).color(HINT)).truncate()));
    });
}

/// name and slider; the hint is under them
fn rule_slider(ui: &mut egui::Ui, r: &Rule, hits: &[(usize, usize)], m: &mut f32) {
    const SLIDER_W: f32 = 180.0;
    let files: std::collections::HashSet<usize> = hits.iter().map(|h| h.0).collect();
    ui.horizontal(|ui| {
        let name = RichText::new(t(r.label)).size(14.0).strong().color(Color32::WHITE);
        let name_w = ui.available_width() - SLIDER_W - 74.0;
        page::left(ui, name_w, name).on_hover_text(f("{} знач. в {} файлах", &[&hits.len(), &files.len()]));
        ui.spacing_mut().slider_width = SLIDER_W;
        ui.add(egui::Slider::new(m, 0.1..=10.0).logarithmic(true).fixed_decimals(2).text("×"));
    });
    if !r.hint.is_empty() { ui.add(egui::Label::new(RichText::new(t(r.hint)).small().color(HINT)).wrap()); }
}

/// left half: the slider; right half: two values of the game
fn rule_card(ui: &mut egui::Ui, r: &Rule, (d, hits): (&Data, &[(usize, usize)]), m: &mut f32) {
    page::halves(ui, |l, right| {
        rule_slider(l, r, hits, m);
        right.spacing_mut().item_spacing.y = 1.0;
        let lines = if r.is_zoom() { zoom_examples(r, d, hits, *m) } else { examples(r, d, hits, *m) };
        for e in lines { right.horizontal(|ui| example_line(ui, e, *m)); }
        if hits.is_empty() { right.colored_label(Color32::RED, t("Значения не найдены в этой версии игры.")); }
    });
}

impl eframe::App for App {
    /// settings are kept on close too (the button for it is gone)
    fn on_exit(&mut self) { self.save_cfg(); }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let data = self.data.clone();
        let guard = data.lock().unwrap();
        if self.loading && guard.is_some() { self.loading = false; }
        if self.loading { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
        egui::Panel::top("top").show(ui, |ui| page::column(ui, |ui| self.top_panel(ui)));
        let loaded = guard.as_ref().and_then(|r| r.as_ref().ok());
        match self.tab {
            1 => { drop(guard); self.save_tab(ui); return; }
            #[cfg(feature = "base_slots")]
            2 => { self.base_tab(ui, loaded); return; }
            _ => {}
        }
        egui::Panel::bottom("bot").show(ui, |ui| page::column(ui, |ui| self.bottom_panel(ui, loaded)));
        egui::CentralPanel::default().show(ui, |ui| match guard.as_ref() {
            None => { ui.spinner(); ui.label(t("Читаю файлы игры...")); }
            Some(Err(e)) => { ui.colored_label(Color32::RED, f("Ошибка: {}", &[e])); }
            Some(Ok(d)) => { egui::ScrollArea::vertical().show(ui, |ui| page::column(ui, |ui| self.rule_list(ui, d))); }
        });
        drop(guard);
        if RELOAD.swap(false, std::sync::atomic::Ordering::SeqCst) { self.start_load(); }
    }
}

impl App {
    /// one row: pages at the left, folders and language at the right
    fn top_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (i, l) in [(0, "Множители (мод)"), (1, "Сохранение (редактор)"), (2, "Места базы")] {
                if i == 2 && !cfg!(feature = "base_slots") { continue; }
                if ui.selectable_label(self.tab == i, RichText::new(t(l)).size(14.0)).clicked() { self.tab = i; }
            }
            page::right(ui, |ui| {
                self.language(ui);
                let stay = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                egui::containers::menu::MenuButton::new(t("Папки")).config(stay).ui(ui, |ui| {
                    path_line(ui, "Паки игры:", &mut self.cfg.game_paks);
                    path_line(ui, "Папка модов:", &mut self.cfg.mod_paks);
                });
            });
        });
    }

    fn language(&mut self, ui: &mut egui::Ui) {
        for (en, l) in [(true, "EN"), (false, "RU")] {
            if !ui.selectable_label(self.cfg.en == en, l).clicked() { continue; }
            self.cfg.en = en;
            i18n::set_en(en);
            self.save_cfg();
        }
    }

    fn save_tab(&mut self, ui: &mut egui::Ui) {
        let gp = self.cfg.game_paks.clone();
        egui::CentralPanel::default().show(ui, |ui| page::column(ui, |ui| self.save.get_or_insert_with(savetab::SaveTab::new).ui(ui, &gp)));
    }

    #[cfg(feature = "base_slots")]
    fn base_tab(&mut self, ui: &mut egui::Ui, d: Option<&Data>) {
        let msg = egui::CentralPanel::default().show(ui, |ui| page::column(ui, |ui| basetab::ui(ui, d, &self.cfg.game_paks, &self.cfg.mod_paks))).inner;
        if let Some(m) = msg { self.status = m; }
    }

    fn rule_list(&mut self, ui: &mut egui::Ui, d: &Data) {
        let mut group = "";
        for (r, hits) in rules().iter().zip(&d.hits) {
            if r.group != group { group = r.group; group_title(ui, group); }
            page::line(ui);
            rule_card(ui, r, (d, hits), self.cfg.mult.get_mut(r.id).unwrap());
        }
    }

    /// write button, menu, conflicts, status
    fn bottom_panel(&mut self, ui: &mut egui::Ui, d: Option<&Data>) {
        let mut msg: Msg = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(d) = d { self.write_button(ui, d, &mut msg); }
            ui.label(RichText::new(t("Двигаешь ползунки → жмёшь эту кнопку → запускаешь игру.")).color(Color32::GRAY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(t("Ещё ▾"), |ui| self.menu(ui, d, &mut msg));
            });
        });
        if !self.conflicts.is_empty() {
            ui.colored_label(Color32::YELLOW, t("Эти моды меняют те же файлы (конфликт):"));
            for (name, n) in &self.conflicts { ui.label(f("  {} — {} файлов", &[name, n])); }
            if ui.button(t("Убрать их в бэкап")).clicked() { msg = Some(self.move_conflicts()); }
        }
        if let Some(m) = msg { self.status = m.unwrap_or_else(|e| f("Ошибка: {}", &[&e])); }
        ui.label(&self.status);
    }

    fn write_button(&mut self, ui: &mut egui::Ui, d: &Data, msg: &mut Msg) {
        let b = egui::Button::new(RichText::new(t("💾  Записать мод в игру")).size(14.0).strong().color(Color32::BLACK)).fill(GOLD).min_size(egui::vec2(0.0, 24.0));
        if !ui.add(b).on_hover_text(t("Сохраняет настройки и пишет мод. Потом запусти игру.")).clicked() { return; }
        let r = self.build(d);
        if r.is_ok() { self.find_conflicts(d); }
        let next = if self.conflicts.is_empty() { t("Готово: запускай игру.") } else { t("Есть конфликты с другими модами, смотри ниже.") };
        *msg = Some(r.map(|s| format!("{s}. {next}")));
    }

    fn find_conflicts(&mut self, d: &Data) {
        let changed = self.patched(d);
        self.scan_conflicts(d, &changed);
    }

    fn menu(&mut self, ui: &mut egui::Ui, d: Option<&Data>, msg: &mut Msg) {
        if let Some(d) = d {
            if menu_item(ui, "Проверить конфликты", "") { self.find_conflicts(d); *msg = Some(Ok(f("Конфликтов: {}", &[&self.conflicts.len()]))); }
        }
        if menu_item(ui, "Все = 1", "Все ползунки на 1. Чтобы применить, нажми «Записать мод в игру».") { for v in self.cfg.mult.values_mut() { *v = 1.0; } }
        if menu_item(ui, "Перечитать игру", "") { self.save_cfg(); drop_later(); self.loading = true; }
        ui.separator();
        if menu_item(ui, "Вернуть как было (убрать мод)", "") { *msg = Some(self.remove_mod()); }
        if menu_item(ui, "Вернуть прошлую версию мода", "") { *msg = Some(self.restore_last()); }
        if menu_item(ui, "Вернуть убранные моды", "") { *msg = Some(self.return_mods()); }
        ui.separator();
        self.switches(ui, msg);
        ui.separator();
        credits::all(ui);
    }

    /// mods of their own, each with one on/off line
    fn switches(&mut self, ui: &mut egui::Ui, msg: &mut Msg) {
        let intro = if self.intro_on() { "Выключить заставки" } else { "Включить заставки" };
        if menu_item(ui, intro, "") { *msg = Some(self.toggle_intro()); }
        let storage = if self.storage_on() { "Выключить полный склад 3 ур." } else { "Включить полный склад 3 ур." };
        if menu_item(ui, storage, "«Укрепленный склад» получает бонусы всех трёх складов 3 уровня: материалы, патроны, топливо, еда, медикаменты. Два других склада остаются как в игре. Отдельный мод, не зависит от ползунков.") { *msg = Some(self.toggle_storage()); }
        let knowledge = if self.knowledge_on() { "Выключить два знания" } else { "Включить два знания" };
        if menu_item(ui, knowledge, "Набор знаний на 16 человек, каждое знание один раз. 8 базовых навыков дают своё знание. Навыки Red Talon стали редкими специализациями базовых: по 2 своих знания и бонусы обычных специализаций. Их открывает новый трейт Red Talon Training (без дебафа, ещё 4 боевые специализации). 4 больших хобби по 4 знания. 4 навыка Heartland по 3 знания. Остальные навыки знаний не дают. Ещё: Tactics +1 карман, спартанские казармы без штрафа морали. Отдельный мод.") { *msg = Some(self.toggle_knowledge()); }
    }
}
