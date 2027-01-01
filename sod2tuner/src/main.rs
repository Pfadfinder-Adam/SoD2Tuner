//! SoD2 Tuner: one mod pak with multipliers. Reads originals from the game paks,
//! patches numbers in place (same file size), writes <Paks>\900-SoD2Tuner_P.pak.
#![windows_subsystem = "windows"]
mod page;
mod app_ui;
mod i18n;
#[cfg(feature = "base_slots")]
mod layout;
#[cfg(feature = "base_slots")]
mod basetab;
#[cfg(feature = "base_slots")]
mod basemap;
mod game;
mod checks;
mod credits;
mod rules;
mod tex;
mod gamedb;
mod savetab;
mod worldmap;
mod skillrules;
mod skills;
use i18n::{f, t};
use eframe::egui;
use rules::{rules, Rule, DIRS};
use sod2pak::uasset::{parse, Prop, Val};
use std::{collections::{BTreeMap, HashMap}, fs, path::{Path, PathBuf}, sync::{Arc, Mutex}};

const PAK: &str = "900-SoD2Tuner_P.pak";

struct Asset { pak_path: String, short: String, name: String, bytes: Vec<u8>, props: Vec<Prop> }
struct Data { assets: Vec<Asset>, hits: Vec<Vec<(usize, usize)>> }

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Saved { game_paks: String, mod_paks: String, mult: BTreeMap<String, f32>, en: bool }

fn exe_dir() -> PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default() }
fn cfg_path() -> PathBuf { exe_dir().join("sod2tuner.json") }
fn backups() -> PathBuf { exe_dir().join("backups") }
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn find_game_paks() -> String {
    let vdfs = [r"C:\Steam\steamapps\libraryfolders.vdf", r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf"];
    let mut libs: Vec<String> = vdfs.iter().filter_map(|v| fs::read_to_string(v).ok()).flat_map(|t| steam_libraries(&t)).collect();
    libs.push(r"D:\SteamLibrary".into());
    for l in libs {
        let p = Path::new(&l).join(r"steamapps\common\StateOfDecay2\StateOfDecay2\Content\Paks");
        if p.is_dir() { return p.to_string_lossy().into(); }
    }
    String::new()
}
/// Steam library folders named in libraryfolders.vdf.
fn steam_libraries(vdf: &str) -> Vec<String> {
    vdf.lines().filter_map(|l| l.trim().strip_prefix("\"path\"")).map(|r| r.trim().trim_matches('"').replace("\\\\", "\\")).collect()
}
/// The .pak files of a folder, in the order the game reads them (the last one wins).
fn pak_files(dir: &str) -> std::io::Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "pak")).collect();
    v.sort();
    Ok(v)
}
fn find_mod_paks() -> String {
    std::env::var("LOCALAPPDATA").map(|l| format!(r"{l}\StateOfDecay2\Saved\Paks")).unwrap_or_default()
}

fn wanted(short: &str) -> bool {
    #[cfg(feature = "base_slots")]
    if layout::is_prefab(short) { return true; }
    if !short.ends_with(".uasset") || !DIRS.iter().any(|d| short.starts_with(d)) { return false; }
    if short.starts_with("Art/Driveables/") {
        let l = short.to_lowercase();
        return l.ends_with("_def.uasset") || l.contains("damagelayout") || l.contains("fueleconomy");
    }
    true
}

fn display_name(props: &[Prop], short: &str) -> String {
    let is_name = |p: &&Prop| p.path.ends_with("DisplayInfo.DisplayName") || p.path.ends_with("Resource.DisplayName");
    for p in props.iter().filter(is_name) {
        let Val::Text(t) = &p.val else { continue };
        let s = plural_free(t);
        if !s.trim().is_empty() { return s.trim().into(); }
    }
    Path::new(short).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn load(game_paks: &str) -> Result<Data, String> {
    let paks = pak_files(game_paks).map_err(|e| format!("{game_paks}: {e}"))?;
    if paks.is_empty() { return Err(t("В папке нет .pak файлов игры").into()); }
    // last pak wins
    let mut pick: BTreeMap<String, (usize, sod2pak::E)> = BTreeMap::new();
    for (i, p) in paks.iter().enumerate() {
        let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
        let (_, es) = sod2pak::index(&mut f).map_err(|e| format!("{}: {e}", p.display()))?;
        for e in es {
            let Some(short) = e.name.strip_prefix("StateOfDecay2/Content/").filter(|s| wanted(s)) else { continue };
            pick.insert(short.to_string(), (i, e));
        }
    }
    let mut files: Vec<Option<fs::File>> = paks.iter().map(|_| None).collect();
    let mut assets = vec![];
    for (short, (i, e)) in pick {
        let f = files[i].get_or_insert_with(|| fs::File::open(&paks[i]).unwrap());
        let Ok(bytes) = sod2pak::read(f, &e) else { continue };
        let Ok(props) = parse(&bytes) else { continue };
        let name = display_name(&props, &short);
        assets.push(Asset { pak_path: e.name.clone(), short, name, bytes, props });
    }
    let hits = rules().iter().map(|r| rule_hits(r, &assets)).collect();
    Ok(Data { assets, hits })
}

/// The numbers a rule changes: (asset, property).
fn rule_hits(r: &Rule, assets: &[Asset]) -> Vec<(usize, usize)> {
    let mut v = vec![];
    for (ai, a) in assets.iter().enumerate().filter(|(_, a)| (r.asset)(&a.short)) {
        let is_hit = |p: &Prop| matches!(p.val, Val::F32(_) | Val::I32(_)) && (r.prop)(p, &a.props);
        v.extend(a.props.iter().enumerate().filter(|(_, p)| is_hit(p)).map(|(pi, _)| (ai, pi)));
    }
    v
}

fn new_val(r: &Rule, v: &Val, m: f32) -> Val {
    // Backpack UI shows at most BAG_MAX slots (vanilla max 8; 16 broke the panel)
    const BAG_MAX: f32 = 16.0;
    let f = |x: f32| {
        if r.is_zoom() { return rules::zoomed(x, m); }
        let y = x * m;
        let y = if r.int { let y = y.round(); if r.min1 { y.max(1.0) } else { y } } else { y };
        if r.id == "bag" { y.min(BAG_MAX.max(x)) } else { y }
    };
    match *v {
        Val::F32(x) => Val::F32(f(x)),
        Val::I32(x) => Val::I32((f(x as f32) as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        ref o => o.clone(),
    }
}
fn show(v: &Val) -> String {
    match v { Val::F32(x) => { let s = format!("{x:.3}"); s.trim_end_matches('0').trim_end_matches('.').into() } Val::I32(x) => x.to_string(), _ => "?".into() }
}

struct App {
    cfg: Saved,
    data: Arc<Mutex<Option<Result<Data, String>>>>,
    loading: bool,
    status: String,
    conflicts: Vec<(String, usize)>,
    tab: u8,
    save: Option<savetab::SaveTab>,
}

/// Windows fonts: the first has the Russian letters the game uses, the second the symbols (stars, small pictures).
fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (i, (name, file)) in [("segoe", r"C:\Windows\Fonts\segoeui.ttf"), ("symbols", r"C:\Windows\Fonts\seguisym.ttf")].into_iter().enumerate() {
        let Ok(b) = fs::read(file) else { continue };
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(b)));
        let list = fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap();
        list.insert(i.min(list.len()), name.into());
    }
    ctx.set_fonts(fonts);
    page::set_look(ctx);
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        set_fonts(&cc.egui_ctx);
        let mut cfg: Saved = fs::read(cfg_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if cfg.game_paks.is_empty() { cfg.game_paks = find_game_paks(); }
        if cfg.mod_paks.is_empty() { cfg.mod_paks = find_mod_paks(); }
        for r in rules() { cfg.mult.entry(r.id.into()).or_insert(1.0); }
        for v in cfg.mult.values_mut() { *v = v.clamp(0.1, 10.0); }
        i18n::set_en(cfg.en);
        let mut a = App { cfg, data: Arc::new(Mutex::new(None)), loading: false, status: String::new(), conflicts: vec![], tab: 0, save: None };
        a.start_load();
        a
    }
    fn start_load(&mut self) {
        self.loading = true;
        *self.data.lock().unwrap() = None;
        let (d, p) = (self.data.clone(), self.cfg.game_paks.clone());
        std::thread::spawn(move || { let r = load(&p); *d.lock().unwrap() = Some(r); });
    }
    fn save_cfg(&self) { let _ = fs::write(cfg_path(), serde_json::to_vec_pretty(&self.cfg).unwrap()); }

    /// Files our pak would change, by game path.
    fn patched(&self, d: &Data) -> BTreeMap<usize, Vec<u8>> {
        let rs = rules();
        let mut out: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for (r, hits) in rs.iter().zip(&d.hits) {
            let m = self.cfg.mult[r.id];
            if (m - 1.0).abs() < 1e-6 { continue; }
            for &(ai, pi) in hits {
                let a = &d.assets[ai];
                let p = &a.props[pi];
                let b = out.entry(ai).or_insert_with(|| a.bytes.clone());
                match new_val(r, &p.val, m) {
                    Val::F32(x) => b[p.off..p.off + 4].copy_from_slice(&x.to_le_bytes()),
                    Val::I32(x) => b[p.off..p.off + 4].copy_from_slice(&x.to_le_bytes()),
                    _ => {}
                }
            }
        }
        out
    }

    /// Dev check list next to the exe (not in the pak): every value the pak changes, for gamectl\tuner_check.ps1
    /// to compare with the live values in game memory. Columns: rule, asset, object:path, original, expected.
    fn write_expected(&self, d: &Data) {
        let mut out = String::new();
        for (r, hits) in rules().iter().zip(&d.hits) {
            let m = self.cfg.mult[r.id];
            if (m - 1.0).abs() < 1e-6 { continue; }
            for &(ai, pi) in hits {
                let (a, p) = (&d.assets[ai], &d.assets[ai].props[pi]);
                out += &format!("{}\t{}\t{}\t{}\t{}\n", r.id, a.short, p.path, show(&p.val), show(&new_val(r, &p.val, m)));
            }
        }
        let _ = fs::write(exe_dir().join("expected.tsv"), out);
    }

    fn scan_conflicts(&mut self, d: &Data, changed: &BTreeMap<usize, Vec<u8>>) {
        self.conflicts.clear();
        let names: std::collections::HashSet<String> = changed.keys().map(|&i| d.assets[i].pak_path.to_lowercase()).collect();
        let Ok(rd) = fs::read_dir(&self.cfg.mod_paks) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let file = p.file_name().unwrap().to_string_lossy().into_owned();
            if file == PAK || p.extension().is_none_or(|x| x != "pak") { continue; }
            let Ok(mut f) = fs::File::open(&p) else { continue };
            let Ok((_, es)) = sod2pak::index(&mut f) else { continue };
            let n = es.iter().filter(|e| names.contains(&e.name.to_lowercase())).count();
            if n > 0 { self.conflicts.push((file, n)); }
        }
    }

    fn build(&mut self, d: &Data) -> Result<String, String> {
        let changed = self.patched(d);
        if changed.is_empty() { return Err(t("Все множители = 1. Нечего писать.").into()); }
        let mut files: Vec<(String, Vec<u8>)> = changed.iter().map(|(&i, b)| (d.assets[i].pak_path.clone(), b.clone())).collect();
        // outposts are slots too: FacilityManagerBp.OutpostSlotResources has 8 entries (Outpost1..8), so the limit stat
        // alone stops at 8. With the limit multiplier > 1 the array grows to ceil(8 x mult) (copies of Outpost8).
        let om = self.cfg.mult.get("outposts").copied().unwrap_or(1.0);
        // OFF: the 32-cell FacilityManagerBp from here crashed the game at load; the 16-cell one in mods\960-Outposts16_P.pak (sod2pak grow) works
        if false && om > 1.0 + 1e-6 {
            let fm = "StateOfDecay2/Content/GameSystems/Facility/FacilityManagerBp.uasset";
            let n = ((8.0 * om).ceil() as usize).clamp(8, 64);
            let g = sod2pak::uasset::grow_array(&read_from_paks(&self.cfg.game_paks, fm)?, "OutpostSlotResources", 7, n, 0xd1).map_err(|e| e.to_string())?;
            files.push((fm.into(), g));
        }
        let desc: Vec<String> = rules().iter().filter(|r| (self.cfg.mult[r.id] - 1.0).abs() > 1e-6).map(|r| format!("{} x{}", r.label, self.cfg.mult[r.id])).collect();
        let meta = serde_json::json!({"author": "SoD2 Tuner", "display_name": "SoD2 Tuner", "pak_name": "SoD2Tuner", "version": "1.0", "description": desc.join("; ")});
        files.push(("StateOfDecay2/metadata.json".into(), serde_json::to_vec_pretty(&meta).unwrap()));
        let dir = Path::new(&self.cfg.mod_paks);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let target = dir.join(PAK);
        if target.exists() {
            fs::create_dir_all(backups()).map_err(|e| e.to_string())?;
            fs::copy(&target, backups().join(format!("{}-{PAK}", now()))).map_err(|e| e.to_string())?;
        }
        sod2pak::write_pak(&target, &files).map_err(|e| e.to_string())?;
        self.write_expected(d);
        self.save_cfg();
        self.scan_conflicts(d, &changed);
        let m = f("Готово: {} файлов в {}", &[&(files.len() - 1), &target.display()]);
        Ok(m)
    }

    fn remove_mod(&self) -> Result<String, String> {
        let target = Path::new(&self.cfg.mod_paks).join(PAK);
        if !target.exists() { return Ok(t("Мода нет в папке. Игра уже в оригинале (по этому моду).").into()); }
        fs::create_dir_all(backups()).map_err(|e| e.to_string())?;
        fs::rename(&target, backups().join(format!("{}-{PAK}", now()))).map_err(|e| e.to_string())?;
        Ok(t("Мод убран (копия в backups). Игра снова с оригинальными значениями.").into())
    }
    fn restore_last(&self) -> Result<String, String> {
        let mut v: Vec<PathBuf> = fs::read_dir(backups()).map_err(|_| t("Бэкапов нет").to_string())?.flatten().map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(PAK))).collect();
        v.sort();
        let last = v.pop().ok_or(t("Бэкапов нет").to_string())?;
        let target = Path::new(&self.cfg.mod_paks).join(PAK);
        if target.exists() { fs::rename(&target, backups().join(format!("{}-{PAK}", now() + 1))).map_err(|e| e.to_string())?; }
        fs::copy(&last, &target).map_err(|e| e.to_string())?;
        Ok(f("Возвращена версия {}", &[&last.file_name().unwrap().to_string_lossy()]))
    }
    fn move_conflicts(&mut self) -> Result<String, String> {
        let dir = backups().join("mods");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (f, _) in &self.conflicts {
            fs::rename(Path::new(&self.cfg.mod_paks).join(f), dir.join(f)).map_err(|e| format!("{f}: {e}"))?;
        }
        let n = self.conflicts.len();
        self.conflicts.clear();
        Ok(f("Убрано модов: {}. Они в {}", &[&n, &dir.display()]))
    }
    /// Intro videos (Microsoft, Undead Labs, UE4) = one file Content\Movies\Logos.bk2.
    /// Off = rename to Logos.bk2.off (game starts fine, tested). On = rename back.
    fn movies(&self) -> PathBuf { Path::new(&self.cfg.game_paks).parent().map(|p| p.join("Movies")).unwrap_or_default() }
    fn intro_on(&self) -> bool { !self.movies().join("Logos.bk2.off").exists() }
    fn toggle_intro(&self) -> Result<String, String> {
        let (on, off) = (self.movies().join("Logos.bk2"), self.movies().join("Logos.bk2.off"));
        if on.exists() { fs::rename(&on, &off).map_err(|e| e.to_string())?; return Ok(t("Заставки выключены").into()); }
        if off.exists() { fs::rename(&off, &on).map_err(|e| e.to_string())?; return Ok(t("Заставки включены").into()); }
        Err(f("Нет файла {}", &[&on.display()]))
    }
    /// "Full storage T3": separate pak 905. The Heavy Duty storage passive also gets the ammo, fuel, food and meds T3 bonus rows.
    /// The other two T3 storages stay as they are. Off = the pak moves to backups\storage.
    fn storage_pak(&self) -> PathBuf { Path::new(&self.cfg.mod_paks).join("905-SoD2TunerStorage_P.pak") }
    fn storage_on(&self) -> bool { self.storage_pak().exists() }
    fn toggle_storage(&self) -> Result<String, String> {
        if crate::game::game_running() { return Err(t("Сначала закрой игру.").into()); }
        let p = self.storage_pak();
        if p.exists() {
            let dir = backups().join("storage"); fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::rename(&p, dir.join(p.file_name().unwrap())).map_err(|e| e.to_string())?;
            return Ok(t("Полный склад 3 ур.: выключен").into());
        }
        let base = "StateOfDecay2/Content/GameSystems/Facility/FacilityTypes/GeneralStorage/Stockpile/";
        let rf = |n: &str| read_from_paks(&self.cfg.game_paks, &format!("{base}{n}"));
        let heavy = "HeavyDutyStockpile/HeavyDutyStockPile_StoragePassive.uasset";
        let o = sod2pak::storage_t3_all(&rf(heavy)?, &rf("FiresafeStockpile/FiresafeStockPile_StoragePassive.uasset")?, &rf("RefrigeratedStockpile/RefrigeratedStockPile_StoragePassive.uasset")?).map_err(|e| e.to_string())?;
        let meta = serde_json::json!({"author": "SoD2 Tuner", "display_name": "SoD2 Tuner Full Storage", "pak_name": "SoD2TunerStorage", "version": "1.0", "description": "Heavy Duty storage gets all T3 storage bonuses"});
        let files = vec![(format!("{base}{heavy}"), o), ("StateOfDecay2/metadata.json".into(), serde_json::to_vec_pretty(&meta).unwrap())];
        sod2pak::write_pak(&p, &files).map_err(|e| e.to_string())?;
        Ok(t("Полный склад 3 ур.: включён. Перезапусти игру.").into())
    }
    /// "Two knowledges": separate pak 906. 12 skills get a second knowledge; the 12 pairs use all 24 standard
    /// knowledges once (8 base + 16 specialized). Off = the pak moves to backups\knowledge.
    fn knowledge_pak(&self) -> PathBuf { Path::new(&self.cfg.mod_paks).join("906-SoD2TunerKnowledge_P.pak") }
    fn knowledge_on(&self) -> bool { self.knowledge_pak().exists() }
    fn toggle_knowledge(&self) -> Result<String, String> {
        if crate::game::game_running() { return Err(t("Сначала закрой игру.").into()); }
        let p = self.knowledge_pak();
        if p.exists() {
            let dir = backups().join("knowledge"); fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::rename(&p, dir.join(p.file_name().unwrap())).map_err(|e| e.to_string())?;
            return Ok(t("Два знания: выключено").into());
        }
        let files = skills::build(&self.cfg.game_paks)?;
        sod2pak::write_pak(&p, &files).map_err(|e| e.to_string())?;
        Ok(t("Два знания: включено. Перезапусти игру.").into())
    }
    fn return_mods(&self) -> Result<String, String> {        let dir = backups().join("mods");
        let mut n = 0;
        for e in fs::read_dir(&dir).map_err(|_| t("Убранных модов нет").to_string())?.flatten() {
            fs::rename(e.path(), Path::new(&self.cfg.mod_paks).join(e.file_name())).map_err(|e| e.to_string())?;
            n += 1;
        }
        Ok(f("Возвращено модов: {}", &[&n]))
    }
}

static RELOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn drop_later() { RELOAD.store(true, std::sync::atomic::Ordering::SeqCst); }

/// one file from the game paks (last pak wins), by pak path
fn read_from_paks(game_paks: &str, name: &str) -> Result<Vec<u8>, String> {
    let paks = pak_files(game_paks).map_err(|e| e.to_string())?;
    let mut found = None;
    for p in &paks {
        let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
        let (_, es) = sod2pak::index(&mut f).map_err(|e| e.to_string())?;
        if let Some(e) = es.into_iter().find(|e| e.name.eq_ignore_ascii_case(name)) { found = Some((p.clone(), e)); }
    }
    let (p, e) = found.ok_or(format!("{name} not in game paks"))?;
    let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
    sod2pak::read(&mut f, &e).map_err(|e| e.to_string())
}

fn main() -> eframe::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if checks::run(&a) { return Ok(()); }
    let _ = HashMap::<u8, u8>::new();
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 860.0]).with_min_inner_size([820.0, 520.0]), ..Default::default() };
    // the game DLL starts "--layout-wait" with this exe after an in-game slot change
    #[cfg(feature = "base_slots")]
    if let Ok(p) = std::env::current_exe() { let _ = fs::create_dir_all(layout::dir_path()); let _ = fs::write(layout::dir_path().join("tuner_path.txt"), p.to_string_lossy().as_bytes()); }
    eframe::run_native("SoD2 Tuner", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// "Kni{[0,+|1]ves|fe}" -> "Knife", "Bat{[0,+]s}" -> "Bat".
fn plural_free(t: &str) -> String {
    let mut s = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        s += &rest[..i];
        let Some(j) = rest[i..].find('}') else { break };
        let inner = &rest[i + 1..i + j];
        // "[0,+|1]ves|fe": selector groups map to options; take the option for 1
        if let (Some(a), Some(b)) = (inner.find('['), inner.find(']')) {
            let groups: Vec<&str> = inner[a + 1..b].split('|').collect();
            let opts: Vec<&str> = inner[b + 1..].split('|').collect();
            if let Some(k) = groups.iter().position(|g| g.split(',').any(|x| x == "1")) {
                s += opts.get(k).copied().unwrap_or("");
            }
        }
        rest = &rest[i + j + 1..];
    }
    s + rest
}

#[cfg(feature = "base_slots")]
/// Base slot layout mod: new slots (copies), moved slots, map actors, base menu. Writes 920-SoD2TunerLayout_P.pak.
pub(crate) fn write_layout(d: &Data, gp: &str, mp: &str) -> Result<String, String> {
    let mut out = BTreeMap::new();
    let mut maps: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let read = |m: &str| read_from_paks(gp, m);
    // first the game's own slots, then the new ones: a new slot may stand where a slot of the game was
    let (mut ok, mut bad) = layout::apply(d, &mut out, layout::Of::Game);
    let mut moved = vec![];
    for m in layout::maps_of(layout::Of::Game) {
        let (nb, mok, mbad) = layout::apply_map(&m, &read(&m)?, layout::Of::Game)?;
        moved.push(format!("{m}: {mok} slots moved, {mbad} not matched"));
        maps.insert(m, nb);
    }
    let (btn, mut rep) = layout::apply_new(d, &mut out, &mut maps, layout::slots_max(gp), &read)?;
    let own = layout::apply(d, &mut out, layout::Of::New);
    (ok, bad) = (ok + own.0, bad + own.1);
    rep.extend(moved);
    let mut files: Vec<(String, Vec<u8>)> = out.iter().map(|(&i, b)| (d.assets[i].pak_path.clone(), b.clone())).collect();
    // the slot actors themselves are placed in the map: patch it too
    for m in layout::maps() {
        let bytes = match maps.remove(&m) { Some(b) => b, None => read(&m)? };
        let (nb, mok, mbad) = layout::apply_map(&m, &bytes, layout::Of::New)?;
        rep.push(format!("{m}: {mok} new slots moved, {mbad} not matched, {} bytes", nb.len()));
        files.push((m, nb));
    }
    // base menu: buttons by the real slot positions, new buttons
    // off at first: an older base_layouts patch crashed the base menu; new slots are built with E in the world
    let menus = if layout::menu_path().exists() { layout::menus(d, &out, &btn) } else { Vec::new() };
    if !menus.is_empty() {
        let bl = "StateOfDecay2/Content/Art/UI/base_layouts.uasset";
        let old = read(bl)?;
        let mut new = old.clone();
        for m in &menus {
            // two bases can have the same button names: then the right screen is not known, the base stays without new buttons
            match sod2pak::iggy::patch_base_layouts(&new, std::slice::from_ref(m)) {
                Ok((b, log)) => { new = b; rep.push(log.trim().replace('\n', "; ")); }
                Err(e) => rep.push(format!("no new buttons on the base screen: {e}")),
            }
        }
        if new != old { files.push((bl.into(), new)); }
    }
    if files.is_empty() && bad == 0 && layout::nothing_listed() {
        // both lists are empty: the pak of an earlier list must not stay, the game would keep its slots
        let old = Path::new(mp).join("920-SoD2TunerLayout_P.pak");
        if old.exists() { fs::remove_file(&old).map_err(|e| e.to_string())?; }
        let _ = fs::write(layout::map_path(), "");
        return Ok("no slots in the lists, layout pak removed".into());
    }
    if files.is_empty() { return Err(format!("no slot matched ({bad} lines)")); }
    let meta = serde_json::json!({"author": "SoD2 Tuner", "display_name": "SoD2 Tuner Layout", "pak_name": "SoD2TunerLayout", "version": "1.0", "description": "base slot layout and new base slots"});
    files.push(("StateOfDecay2/metadata.json".into(), serde_json::to_vec_pretty(&meta).unwrap()));
    let target = Path::new(mp).join("920-SoD2TunerLayout_P.pak");
    // no pak = no map of it: the DLL takes the map as "the pak holds these slots" and allows live slots
    sod2pak::write_pak(&target, &files).map_err(|e| { let _ = fs::remove_file(layout::map_path()); e.to_string() })?;
    Ok(format!("prefabs: {ok} slots moved, {bad} not matched; {}; {} files -> {}", rep.join("; "), files.len() - 1, target.display()))
}

#[cfg(all(test, feature = "base_slots"))]
mod app_screens;
#[cfg(test)]
mod app_pictures;
