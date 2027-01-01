//! Tab "community".
use super::*;
use crate::page;

/// a part of the tab
fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.label(page::title(t(title)));
    body(ui);
    page::line(ui);
}

/// button with a tooltip; true when clicked
fn tip_button(ui: &mut egui::Ui, s: impl Into<egui::WidgetText>, tip: &str) -> bool { ui.button(s).on_hover_text(t(tip)).clicked() }

fn place_text(p: [f32; 3]) -> String { format!("{:.0} {:.0} {:.0}", p[0], p[1], p[2]) }

fn map_part(ui: &mut egui::Ui, save: &sod2save::Save, acts: &mut Vec<CAct>) {
    for m in map_saves(save) {
        let (a, all) = scout_stats(m);
        ui.label(f("{}: разведано {} из {} мест и машин", &[&sval(m, "MapArchetype"), &a, &all]));
    }
    ui.horizontal_wrapped(|ui| {
        if tip_button(ui, t("🗺 Открыть всю карту"), "Все места и машины на карте станут разведанными.") { acts.push(CAct::Reveal); }
        if tip_button(ui, t("📦 Сбросить лут"), "Игра забудет, какие контейнеры открыты: лут появится снова.") { acts.push(CAct::Loot); }
    });
}

// ---- enclaves
fn enclaves_part(ui: &mut egui::Ui, save: &sod2save::Save, del_ask: &mut Option<i32>, acts: &mut Vec<CAct>) {
    let ens = enclaves(save);
    if ens.is_empty() { ui.label(t("На карте нет анклавов.")); return; }
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Всем:"));
        for r in ["Allied", "Neutral", "Hostile"] { if ui.button(colored(rel_ru(r), rel_col(r))).clicked() { acts.push(CAct::Rel(ens[0].map, None, r)); } }
    });
    for e in &ens { enclave_row(ui, e, del_ask, acts); }
    ui.add(egui::Label::new(dim(t("Меняется только запись отношений. Даст ли игра бонус союзника, не проверено.")).small()).wrap());
}

fn enclave_row(ui: &mut egui::Ui, e: &Encl, del_ask: &mut Option<i32>, acts: &mut Vec<CAct>) {
    let name = |ui: &mut egui::Ui| { ui.add(egui::Label::new(egui::RichText::new(&e.name).strong()).truncate()).on_hover_text(format!("ID {}, {}", e.id, e.kind)); };
    page::row(ui, |ui| {
        if *del_ask == Some(e.id) { confirm_enclave(ui, e, del_ask, acts); }
        else if tip_button(ui, t("🗑 Удалить"), "Анклав исчезнет с карты вместе с людьми.") { *del_ask = Some(e.id); }
        relation_list(ui, e, acts);
        ui.label(f("людей: {}", &[&e.people]));
    }, name);
}

fn relation_list(ui: &mut egui::Ui, e: &Encl, acts: &mut Vec<CAct>) {
    egui::ComboBox::from_id_salt(("rel", e.map, e.id)).selected_text(colored(rel_ru(&e.rel), rel_col(&e.rel))).width(150.0).show_ui(ui, |ui| {
        for r in RELS { if ui.selectable_label(e.rel == r, colored(rel_ru(r), rel_col(r))).clicked() && e.rel != r { acts.push(CAct::Rel(e.map, Some(e.id), r)); } }
    });
}

fn confirm_enclave(ui: &mut egui::Ui, e: &Encl, del_ask: &mut Option<i32>, acts: &mut Vec<CAct>) {
    if ui.button(t("Отмена")).clicked() { *del_ask = None; }
    if red_button(ui, t("Да, удалить")) { acts.push(CAct::DelEncl(e.map, e.i)); }
}

// ---- plague
fn plague_part(ui: &mut egui::Ui, save: &sod2save::Save, acts: &mut Vec<CAct>) {
    let (hs, dead) = hearts(save);
    let infs = infestations(save);
    page::row(ui, |ui| {
        if tip_button(ui, t("➕ Новое сердце"), "Спящее сердце там, где игра уже ставила сердце. Нет такого места: на свободном месте карты. В игре не проверено.") { acts.push(CAct::HeartNew(0)); }
    }, |ui| { ui.label(f("Сердец: {}, уничтожено: {}", &[&hs.len(), &dead])); });
    for (n, h) in hs.iter().enumerate() { heart_row(ui, n, h, acts); }
    page::line(ui);
    page::row(ui, |ui| if !infs.is_empty() && ui.button(t("🗑 Удалить все заражения")).clicked() { acts.push(CAct::InfDelAll); }, |ui| { ui.label(f("Заражённых мест: {}", &[&infs.len()])); });
    for (n, x) in infs.iter().enumerate() {
        page::row(ui, |ui| if ui.button(t("🗑 Удалить")).clicked() { acts.push(CAct::InfDel(x.map, x.i)); }, |ui| {
            ui.label(f("☣ Заражение {} (уровень {})", &[&(n + 1), &(x.sev + 1)])).on_hover_text(place_text(x.loc));
            let who = f("зомби {}, крикунов {}, диких {}, толстяков {}, джаггернаутов {}", &[&x.z[0], &x.z[1], &x.z[2], &x.z[3], &x.z[4]]);
            ui.add(egui::Label::new(dim(&who).small()).truncate()).on_hover_text(&who);
        });
    }
}

fn heart_row(ui: &mut egui::Ui, n: usize, h: &Heart, acts: &mut Vec<CAct>) {
    let name = egui::RichText::new(f("❤ Сердце {}", &[&(n + 1)])).strong().color(C_BAD);
    let place = |ui: &mut egui::Ui| { ui.label(name).on_hover_text(place_text(h.loc)); };
    page::row(ui, |ui| {
        if ui.button(t("🗑 Удалить")).clicked() { acts.push(CAct::HeartDel(h.map, h.i)); }
        let (mut hp, mut aw) = (h.health, h.awake);
        if ui.checkbox(&mut aw, t("Активно")).on_hover_text(t("Снято: сердце спит.")).changed() { acts.push(CAct::HeartAwake(h.map, h.i, aw)); }
        if ui.add(egui::DragValue::new(&mut hp).range(1.0..=1000.0).speed(1.0)).changed() { acts.push(CAct::HeartHp(h.map, h.i, hp)); }
        ui.label(t("Здоровье"));
    }, place);
}

// ---- account file
fn account_part(ui: &mut egui::Ui, db: &Db, user: Option<&sod2save::Save>, acts: &mut Vec<CAct>) {
    let Some(u) = user else { ui.label(colored(t("Файл аккаунта SaveUser.sav не найден рядом с сейвом."), C_WARN)); return };
    let count = |part: &str, list: &str| get(ustruct(u, part), list).map_or(0, |v| items(v).len());
    let outfits: std::collections::BTreeSet<&str> = db.items.values().filter(|i| !i.outfit.is_empty()).map(|i| i.outfit.as_str()).collect();
    let rows = [
        ("👕 Одежда", f("открыто {} (в игре {})", &[&count("Outfits", "UnlockedOutfitItemIDs"), &outfits.len()]), "Открыть всю", CAct::Outfits),
        ("🎯 Награды за задания", f("каталогов в файле: {}", &[&count("Bounties", "Catalogs")]), "Получить все", CAct::Bounties),
        ("🏅 Бонусы наследия", f("записей: {} из 25", &[&count("LegacySave", "LegacyBoons")]), "Открыть все", CAct::Boons),
        ("🌅 Daybreak", daybreak_text(u), "Открыть награды", CAct::Daybreak),
    ];
    for (title, state, button, act) in rows {
        page::row(ui, |ui| {
            let mut r = ui.button(t(button));
            if matches!(act, CAct::Bounties) { r = r.on_hover_text(t("Все предметы каталогов наград станут полученными.")); }
            if r.clicked() { acts.push(act); }
        }, |ui| {
            page::left(ui, 150.0, egui::RichText::new(t(title)));
            ui.add(egui::Label::new(state).truncate());
        });
    }
    prestige_row(ui, u, acts);
    ui.add(egui::Label::new(dim(t("Файл аккаунта пишется вместе с сейвом кнопкой «Записать в сейв». Бэкап делается для всей папки.")).small()).wrap());
}

fn daybreak_text(u: &sod2save::Save) -> String {
    let sets = get(ustruct(u, "ContentUnlockSave"), "ContentUnlockSetProgress").map(items).unwrap_or(&[]);
    let text = |p: &[Prop]| format!("{} {}", sval(p, "SetId").trim_end_matches("_CU23").trim_start_matches("Daybreak"), ival(p, "Progress"));
    sets.iter().filter_map(|v| if let Val::Props(p) = v { Some(text(p)) } else { None }).collect::<Vec<_>>().join(", ")
}

fn prestige_row(ui: &mut egui::Ui, u: &sod2save::Save, acts: &mut Vec<CAct>) {
    let Some(Val::F32(p)) = get(ustruct(u, "AccountResources"), "Prestige").map(|p| &p.val) else { return };
    let mut x = *p;
    let drag = egui::DragValue::new(&mut x).range(0.0..=999999.0).speed(10.0);
    let mut changed = false;
    page::row(ui, |ui| changed = ui.add(drag).changed(), |ui| { ui.label(t("⭐ Престиж")); });
    if changed { acts.push(CAct::Prestige(x)); }
}

// ---- edits
fn delete_infestations(s: &mut sod2save::Save) -> Result<usize, String> {
    let mut n = 0;
    while let Some(x) = infestations(s).pop() {
        if delete_infestation(s, x.map, x.i).is_err() { break }
        n += 1;
    }
    Ok(n)
}

fn set_prestige(u: &mut sod2save::Save, x: f32) { if let Some(a) = ustruct_mut(u, "AccountResources") { set_val(a, "Prestige", Val::F32(x)) } }

impl SaveTab {
    pub(super) fn community_ui(&mut self, ui: &mut egui::Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(save) = self.save.as_ref() else { return };
        let mut acts: Vec<CAct> = vec![];
        egui::ScrollArea::vertical().id_salt("comm").show(ui, |ui| page::halves(ui, |ui, right| {
            card(ui, "КАРТА (этот сейв)", |ui| map_part(ui, save, &mut acts));
            card(ui, "АНКЛАВЫ (этот сейв)", |ui| enclaves_part(ui, save, &mut self.encl_del, &mut acts));
            card(right, "ЧУМНЫЕ СЕРДЦА И ЗАРАЖЕНИЯ (этот сейв)", |ui| plague_part(ui, save, &mut acts));
            card(ui, "АККАУНТ (общий для всех сейвов)", |ui| account_part(ui, db, self.user.as_ref(), &mut acts));
            ui.add(egui::Label::new(dim(t("Радио (перезарядка, заряды) изменить нельзя: в сейвах текущей версии игры этих данных нет.")).small()).wrap());
        }));
        if let Some(r) = self.waiting_heart(db, ui.ctx()) { self.status = r.unwrap_or_else(|e| f("Ошибка: {}", &[&e])); }
        for a in acts {
            let r = match a {
                CAct::Outfits | CAct::Bounties | CAct::Boons | CAct::Daybreak | CAct::Prestige(_) if self.user.is_none() => continue,
                CAct::Outfits | CAct::Bounties | CAct::Boons | CAct::Daybreak | CAct::Prestige(_) => self.account_act(a, db),
                a => self.community_act(a),
            };
            self.status = r.unwrap_or_else(|e| f("Ошибка: {}", &[&e]));
        }
    }

    /// changes the save; `done` makes the status line from the result
    fn edit<T>(&mut self, op: impl FnOnce(&mut sod2save::Save) -> Result<T, String>, done: impl FnOnce(T) -> String) -> Result<String, String> {
        let r = op(self.save.as_mut().ok_or("no save")?)?;
        self.dirty = true;
        Ok(done(r))
    }

    /// The new heart waits until the map is read from the game files; without them only the places in the save are used.
    fn waiting_heart(&mut self, db: &Db, ctx: &egui::Context) -> Option<Result<String, String>> {
        let m = self.heart_wait?;
        let save = self.save.as_ref()?;
        let archetype = map_saves(save).get(m).map(|p| sval(p, "MapArchetype")).unwrap_or_default();
        let world = self.map.world(&archetype, db, ctx)?;
        self.heart_wait = None;
        let spots = world.map(|w| map_data::heart_spots(save, m, &w)).unwrap_or_default();
        let pick = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        Some(self.edit(|s| spawn_heart(s, m, &spots, pick), |_| t("Сердце добавлено.").into()))
    }

    fn community_act(&mut self, a: CAct) -> Result<String, String> {
        match a {
            CAct::Rel(m, id, r) => self.edit(|s| set_rel(s, m, id, r), |n| f("Отношения изменены: {}", &[&n])),
            CAct::DelEncl(m, i) => {
                let r = self.edit(|s| delete_enclave(s, m, i), |_| t("Анклав удалён.").into())?;
                self.encl_del = None;
                Ok(r)
            }
            CAct::HeartNew(m) => { self.heart_wait = Some(m); Ok(t("Читаю карту из файлов игры...").into()) }
            CAct::HeartAwake(m, i, on) => {
                let state = if on { "EPlagueNodeState::Awakened" } else { "EPlagueNodeState::Dormant" };
                self.edit(|s| heart_set(s, m, i, |p| set_str(p, "PlagueNodeState", state)), |_| String::new())
            }
            CAct::HeartHp(m, i, x) => self.edit(|s| heart_set(s, m, i, |p| set_val(p, "Health", Val::F32(x))), |_| String::new()),
            CAct::HeartDel(m, i) => self.edit(|s| delete_heart(s, m, i), |_| t("Сердце удалено.").into()),
            CAct::InfDel(m, i) => self.edit(|s| delete_infestation(s, m, i), |_| t("Заражение удалено.").into()),
            CAct::InfDelAll => self.edit(delete_infestations, |n| f("Удалено заражений: {}", &[&n])),
            CAct::Reveal => self.edit(|s| Ok(reveal_map(s)), |n| f("Открыто мест и машин: {}", &[&n])),
            CAct::Loot => self.edit(|s| Ok(reset_loot(s)), |n| f("Сброшено записей: {}", &[&n])),
            CAct::Outfits | CAct::Bounties | CAct::Boons | CAct::Daybreak | CAct::Prestige(_) => Err("account action".into()),
        }
    }

    /// changes the account file
    fn account_act(&mut self, a: CAct, db: &Db) -> Result<String, String> {
        let u = self.user.as_mut().ok_or("no account file")?;
        let n = match a {
            CAct::Outfits => unlock_outfits(u, db)?,
            CAct::Bounties => complete_bounties(u, db)?,
            CAct::Boons => unlock_boons(u)?,
            CAct::Daybreak => complete_daybreak(u)?,
            CAct::Prestige(x) => { set_prestige(u, x); 1 }
            _ => 0,
        };
        (self.user_dirty, self.dirty) = (true, true);
        Ok(f("Готово, изменений: {}", &[&n]))
    }
}
