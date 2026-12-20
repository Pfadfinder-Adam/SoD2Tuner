//! Save editor tab (port of Community Editor, step by step). Reads/writes .sav with sod2save, game data from gamedb.
use crate::page;
use crate::skillrules::SkillOp;
use crate::gamedb::{clean, Db};
use crate::i18n::{f, t};
use eframe::egui;
use sod2save::prop::{Prop, Val};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::{Arc, Mutex}};

mod backups;
mod base;
mod base_ui;
mod community;
mod community_ui;
mod enclaves;
mod locker;
mod locker_ui;
mod look;
mod map_data;
mod map_ui;
mod plague;
mod roster;
mod selftest;
mod skill_cards;
mod skill_lines;
mod survivors;
mod survivors_ui;
mod vehicles;
mod vehicles_ui;
use base::*;
use community::*;
use enclaves::*;
use locker::*;
use look::*;
use plague::*;
use roster::*;
use skill_cards::*;
use survivors::*;
use vehicles::*;
pub use selftest::selftest;

pub struct SaveTab {
    files: Vec<PathBuf>,
    sel: usize,
    save: Option<sod2save::Save>,
    status: String,
    db: Arc<Mutex<Option<Result<Db, String>>>>,
    db_started: bool,
    icons: HashMap<String, Option<egui::TextureHandle>>,
    surv: usize,
    dirty: bool,
    picker: u8,
    view: u8,
    sel_item: Option<usize>,
    veh: usize,
    filter: String,
    lfilter: String,
    cat_filter: String,
    /// skill shown in the details panel
    sel_skill: String,
    /// 5th skill: also add the trait that gives it (as in the game)
    with_trait: bool,
    /// base tab: selected slot (list order), facility search, all mods, delete confirm
    slot: usize,
    ffilter: String,
    all_mods: bool,
    all_pas: bool,
    del_ask: bool,
    /// account file (SaveUser.sav) next to the save: next survivor ID
    user: Option<sod2save::Save>,
    user_dirty: bool,
    surv_del: bool,
    encl_del: Option<i32>,
    lock_clear: bool,
    veh_del: bool,
    bak_ask: Option<usize>,
    map: map_ui::MapPage,
}

/// SaveGame_*.sav files of all Steam accounts, the newest first
fn save_dir_files() -> Vec<PathBuf> {
    let Ok(base) = std::env::var("LOCALAPPDATA") else { return vec![] };
    let list = |d: PathBuf| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let is_save = |p: &PathBuf| p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("SaveGame_") && n.ends_with(".sav") });
    let accounts = list(Path::new(&base).join("StateOfDecay2/Saved/Steam"));
    let games = accounts.into_iter().flat_map(list);
    let mut v: Vec<PathBuf> = games.flat_map(|g| list(g.join("Release/v2"))).filter(is_save).collect();
    v.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).and_then(|m| m.modified()).ok()));
    v
}

// ---- save tree helpers ----
pub fn get<'a>(ps: &'a [Prop], name: &str) -> Option<&'a Prop> { ps.iter().find(|p| p.name.s == name && p.idx == 0) }
pub fn get_mut<'a>(ps: &'a mut [Prop], name: &str) -> Option<&'a mut Prop> { ps.iter_mut().find(|p| p.name.s == name && p.idx == 0) }
pub fn kids(p: &Prop) -> &[Prop] { if let Val::Props(v) = &p.val { v } else { &[] } }
pub fn kids_mut(p: &mut Prop) -> Option<&mut Vec<Prop>> { if let Val::Props(v) = &mut p.val { Some(v) } else { None } }
pub fn items(p: &Prop) -> &[Val] { if let Val::Arr { items, .. } = &p.val { items } else { &[] } }
pub fn items_mut(p: &mut Prop) -> Option<&mut Vec<Val>> { if let Val::Arr { items, .. } = &mut p.val { Some(items) } else { None } }
pub fn sval(ps: &[Prop], name: &str) -> String { match get(ps, name).map(|p| &p.val) { Some(Val::Str(s)) => s.s.clone(), _ => String::new() } }

/// FText bytes -> display string (source string / invariant string)
pub fn text(raw: &[u8]) -> String {
    let mut c = sod2save::prop::Cur { b: raw, p: 0 };
    let r = (|| -> Result<String, String> {
        c.p = 4;
        let h = raw.get(4).copied().ok_or("eof")? as i8;
        c.p = 5;
        Ok(match h {
            -1 => { let has = u32::from_le_bytes(raw.get(5..9).ok_or("eof")?.try_into().unwrap()); c.p = 9; if has != 0 { c.fstr()?.s } else { String::new() } }
            0 => { c.fstr()?; c.fstr()?; c.fstr()?.s }
            11 => { c.fstr()?; c.fstr()?.s }
            _ => String::new(),
        })
    })();
    r.unwrap_or_default()
}
fn text_of(ps: &[Prop], name: &str) -> String { match get(ps, name).map(|p| &p.val) { Some(Val::Raw(r)) => text(r), _ => String::new() } }

fn survivors(s: &sod2save::Save) -> Option<&Prop> {
    let cs = get(&s.props, "CommunitySave")?;
    let en = get(kids(cs), "Enclave")?;
    get(kids(en), "SurvivorSaves")
}
fn survivors_mut(s: &mut sod2save::Save) -> Option<&mut Prop> {
    let cs = get_mut(&mut s.props, "CommunitySave")?;
    let en = get_mut(kids_mut(cs)?, "Enclave")?;
    get_mut(kids_mut(en)?, "SurvivorSaves")
}

impl SaveTab {
    pub fn new() -> Self {
        SaveTab { map: Default::default(), files: save_dir_files(), sel: 0, save: None, status: String::new(), db: Arc::new(Mutex::new(None)), db_started: false, icons: HashMap::new(), surv: 0, dirty: false, picker: 0, filter: String::new(), view: 0, sel_item: None, veh: 0, lfilter: String::new(), cat_filter: String::new(), sel_skill: String::new(), with_trait: true, slot: 0, ffilter: String::new(), all_mods: false, all_pas: false, del_ask: false, user: None, user_dirty: false, surv_del: false, encl_del: None, lock_clear: false, veh_del: false, bak_ask: None }
    }
    fn start_db(&mut self, game_paks: &str, ctx: &egui::Context) {
        if self.db_started { return; }
        self.db_started = true;
        let (slot, gp, ctx) = (self.db.clone(), game_paks.to_string(), ctx.clone());
        std::thread::spawn(move || { let r = Db::load(&gp); *slot.lock().unwrap() = Some(r); ctx.request_repaint(); });
    }
    fn open(&mut self) {
        self.save = None; self.dirty = false; self.surv = 0;
        let Some(p) = self.files.get(self.sel) else { return };
        self.user = fs::read(p.with_file_name("SaveUser.sav")).ok().and_then(|b| sod2save::Save::read(&b).ok()); self.user_dirty = false;
        match fs::read(p).map_err(|e| e.to_string()).and_then(|b| sod2save::Save::read(&b)) {
            Ok(s) => { self.status = f("Открыт: {}", &[&p.file_name().unwrap().to_string_lossy()]); self.save = Some(s); }
            Err(e) => self.status = f("Ошибка: {}", &[&e]),
        }
    }
    fn write(&mut self) -> Result<String, String> {
        let p = self.files.get(self.sel).ok_or("no file")?.clone();
        if crate::game::game_running() { return Err(t("Игра запущена. Закрой её и запиши снова.").into()) }
        let s = self.save.as_ref().ok_or("no save")?;
        let bak = crate::backups().join("saves").join(format!("{}", crate::now()));
        fs::create_dir_all(&bak).map_err(|e| e.to_string())?;
        // whole folder: SaveUser.sav belongs to the same state
        for e in fs::read_dir(p.parent().unwrap()).map_err(|e| e.to_string())?.flatten() {
            if e.path().is_file() { fs::copy(e.path(), bak.join(e.file_name())).map_err(|e| e.to_string())?; }
        }
        let bytes = s.write();
        // self check: the written file must read back
        sod2save::Save::read(&bytes)?;
        fs::write(&p, bytes).map_err(|e| e.to_string())?;
        self.dirty = false;
        if self.user_dirty { if let Some(u) = &self.user { let b = u.write(); sod2save::Save::read(&b)?; fs::write(p.with_file_name("SaveUser.sav"), b).map_err(|e| e.to_string())?; } self.user_dirty = false; }
        Ok(f("Записано. Бэкап: {}", &[&bak.display()]))
    }
    fn icon(&mut self, ctx: &egui::Context, db: &Db, obj: &str) -> Option<egui::TextureHandle> {
        if obj.is_empty() || obj == "None" { return None; }
        if let Some(h) = self.icons.get(obj) { return h.clone(); }
        let h = db.read(&Db::obj_to_pak(obj)).and_then(|d| crate::tex::decode(&d).ok()).map(|i| {
            let img = egui::ColorImage::from_rgba_unmultiplied([i.w, i.h], &i.rgba);
            ctx.load_texture(obj, img, egui::TextureOptions::LINEAR)
        });
        self.icons.insert(obj.to_string(), h.clone());
        h
    }

    /// a picture of the game; false (and nothing drawn) when the game has none
    fn draw_icon(&mut self, ui: &mut egui::Ui, db: &Db, obj: &str, size: f32) -> bool {
        let icon = self.icon(&ui.ctx().clone(), db, obj);
        if let Some(h) = &icon { ui.add(egui::Image::new(h).fit_to_exact_size(egui::vec2(size, size))); }
        icon.is_some()
    }

    /// picture of a facility: black lines, so it gets a light ground; without a picture the place stays empty
    fn fac_icon(&mut self, ui: &mut egui::Ui, db: &Db, obj: &str, size: f32) {
        let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        let Some(h) = self.icon(&ui.ctx().clone(), db, obj) else { return };
        ui.painter().rect_filled(r, 2.0, C_SAND);
        ui.painter().image(h.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
    fn item_icon(&mut self, ui: &mut egui::Ui, db: &Db, it: &crate::gamedb::Item, size: f32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        self.paint_item(ui, db, it, rect);
    }
    fn paint_item(&mut self, ui: &egui::Ui, db: &Db, it: &crate::gamedb::Item, rect: egui::Rect) {
        let ctx = ui.ctx();
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        if let Some(h) = self.icon(ctx, db, &it.fills) { ui.painter().image(h.id(), rect, uv, egui::Color32::from_rgb(120, 125, 135)); }
        if let Some(h) = self.icon(ctx, db, &it.lines) { ui.painter().image(h.id(), rect, uv, egui::Color32::WHITE); }
    }

    /// top bar: save file, reload, state, write button, section tabs
    fn header(&mut self, ui: &mut egui::Ui) {
        if self.save.is_none() && !self.files.is_empty() && self.status.is_empty() { self.open(); }
        ui.horizontal_wrapped(|ui| {
            self.file_choice(ui);
            page::right(ui, |ui| self.write_part(ui));
        });
        self.view_buttons(ui);
        ui.add_space(4.0);
    }

    /// which save is open, reread, backups
    fn file_choice(&mut self, ui: &mut egui::Ui) {
        ui.label(t("Сейв:"));
        let names: Vec<String> = self.files.iter().map(|p| format!("{}   ·   {}", save_name(&p.file_name().unwrap().to_string_lossy()), file_age(p))).collect();
        let cur = names.get(self.sel).cloned().unwrap_or_default();
        let old = self.sel;
        egui::ComboBox::from_id_salt("savefile").width(250.0).truncate().selected_text(cur).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut self.sel, i, n); }
        });
        if self.sel != old { self.open(); }
        if ui.button(t("⟳ Перечитать")).on_hover_text(t("Заново прочитать сейв с диска. Несохранённые правки пропадут.")).clicked() { self.files = save_dir_files(); self.open(); }
        if ui.button(t("🕘 Бэкапы")).on_hover_text(t("Список бэкапов. Можно вернуть любой.")).clicked() { self.picker = 9; self.bak_ask = None; }
    }

    /// write button, state, last message; drawn from the right end
    fn write_part(&mut self, ui: &mut egui::Ui) {
        let (txt, col, fill, ink) = if self.dirty { ("● Есть несохранённые изменения", C_WARN, C_GOLD, egui::Color32::BLACK) } else { ("✔ Всё записано", C_GOOD, C_CARD, C_DIM) };
        let b = egui::Button::new(sized(t("💾  Записать в сейв"), 14.0).strong().color(ink)).fill(fill).min_size(egui::vec2(0.0, 24.0));
        if ui.add_enabled(self.dirty, b).on_hover_text(t("Игра должна быть закрыта. Перед записью делается бэкап всей папки сейвов.")).clicked() {
            self.status = self.write().unwrap_or_else(|e| f("Ошибка: {}", &[&e]));
        }
        ui.label(colored(t(txt), col));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(dim(&self.status).small()).truncate()).on_hover_text(&self.status));
    }

    fn view_buttons(&mut self, ui: &mut egui::Ui) {
        let labels = ["👥  Выжившие", "📦  Склад", "🚗  Машины", "🏠  База", "🌍  Сообщество", "🗺  Карта"].map(t);
        if let Some(i) = page::segments(ui, &labels, self.view as usize) { (self.view, self.picker, self.sel_item) = (i as u8, 0, None); }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, game_paks: &str) {
        let ctx = ui.ctx().clone();
        self.backups_window(&ctx);
        self.start_db(game_paks, &ctx);
        self.header(ui);
        let dbg = self.db.clone();
        {
            let guard = dbg.lock().unwrap();
            match guard.as_ref() {
                None => { ui.horizontal(|ui| { ui.spinner(); ui.label(egui::RichText::new(t("Читаю данные игры (иконки, навыки, предметы)...")).size(16.0)); }); return; }
                Some(Err(e)) => { ui.colored_label(egui::Color32::RED, e); return; }
                _ => {}
            }
        }
        if self.save.is_none() { ui.label(egui::RichText::new(t("Сейв не открыт.")).size(16.0)); return; }
        match self.view { 1 => self.locker_ui(ui, &dbg), 2 => self.vehicles_ui(ui, &dbg), 3 => self.base_ui(ui, &dbg), 4 => self.community_ui(ui, &dbg), 5 => self.map_ui(ui, &dbg), _ => self.survivors_ui(ui, &dbg) }
    }
}

#[cfg(test)]
#[path = "savetab_tests.rs"]
pub(crate) mod tests;
