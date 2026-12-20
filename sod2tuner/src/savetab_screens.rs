//! Fence for the window: every screen of the save tab as text, and what each click does to the save.
//! Run it on two versions of the code and compare the files (LOCALAPPDATA = a COPY of the save folders):
//! `SOD2_SCREENS=<out> LOCALAPPDATA=<copy> cargo test --release screens -- --ignored --skip app_screens`
use super::super::*;
use std::hash::{Hash, Hasher};

const SIZE: egui::Vec2 = egui::vec2(1500.0, 2600.0);

fn hash(x: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// Time stamps in folder names differ from run to run.
fn no_stamps(s: &str) -> String {
    let mut o = String::new();
    let mut digits = String::new();
    for c in s.chars().chain(['\0']) {
        if c.is_ascii_digit() { digits.push(c); continue; }
        o.push_str(if digits.len() >= 10 { "<time>" } else { &digits });
        digits.clear();
        if c != '\0' { o.push(c); }
    }
    o
}

struct Seen { text: String, points: Vec<egui::Pos2> }

impl Seen {
    fn add(&mut self, shape: &egui::Shape) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| self.add(s)),
            egui::Shape::Text(t) => {
                let colors: Vec<_> = t.galley.job.sections.iter().map(|s| s.format.color).collect();
                self.text += &format!("text {:?} {:?} {:?} {colors:?} {:?}\n", t.pos, no_stamps(t.galley.text()), t.fallback_color, t.override_text_color);
                self.points.push(t.pos + t.galley.size() / 2.0);
            }
            egui::Shape::Rect(r) => {
                self.text += &format!("rect {:?} {:?} {:?} {:?}\n", r.rect, r.fill, r.stroke, r.brush.as_ref().map(|b| b.fill_texture_id));
                if r.rect.width() < 420.0 && r.rect.height() < 120.0 { self.points.push(r.rect.center()); }
            }
            egui::Shape::Mesh(m) => self.text += &format!("mesh {:?} {:?}\n", m.texture_id, m.calc_bounds()),
            other => self.text += &format!("{other:?}\n"),
        }
    }
}

struct Bench { ctx: egui::Context, time: f64, db: Arc<Mutex<Option<Result<Db, String>>>>, files: Vec<(PathBuf, Vec<u8>)> }

impl Bench {
    fn new() -> Bench {
        let db = Db::load(&crate::find_game_paks()).expect("game files");
        let dir = save_dir_files().first().expect("a copy of the saves").parent().unwrap().to_path_buf();
        assert!(!dir.to_string_lossy().contains(r"AppData\Local\StateOfDecay2"), "only on a copy of the saves");
        let files = fs::read_dir(dir).unwrap().flatten().map(|e| (e.path(), fs::read(e.path()).unwrap())).collect();
        Bench { ctx: egui::Context::default(), time: 0.0, db: Arc::new(Mutex::new(Some(Ok(db)))), files }
    }

    fn tab(&self, save: &str, icons: HashMap<String, Option<egui::TextureHandle>>) -> SaveTab {
        for d in ["backups", "survivors", "lockers"] { let _ = fs::remove_dir_all(crate::exe_dir().join(d)); }
        // each file gets its own write time: the tuner sorts the saves by it
        let now = std::time::SystemTime::now();
        for (i, (p, b)) in self.files.iter().enumerate() {
            fs::write(p, b).unwrap();
            fs::File::options().write(true).open(p).unwrap().set_modified(now - std::time::Duration::from_secs(i as u64)).unwrap();
        }
        let mut t = SaveTab::new();
        t.files.sort();
        t.sel = t.files.iter().position(|p| p.to_string_lossy().contains(save)).expect(save);
        (t.db, t.db_started, t.icons) = (self.db.clone(), true, icons);
        t.open();
        t
    }

    fn frame(&mut self, t: &mut SaveTab, events: Vec<egui::Event>) -> Seen {
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)), time: Some(self.time), events, ..Default::default() };
        let out = self.ctx.clone().run_ui(input, |ui| { egui::CentralPanel::default().show(ui, |ui| t.ui(ui, "")); });
        let mut seen = Seen { text: String::new(), points: vec![] };
        out.shapes.iter().for_each(|s| seen.add(&s.shape));
        seen
    }

    fn settle(&mut self, t: &mut SaveTab) -> Seen {
        self.frame(t, vec![egui::Event::PointerGone]);
        self.frame(t, vec![]);
        self.frame(t, vec![])
    }

    fn click(&mut self, t: &mut SaveTab, pos: egui::Pos2) -> Seen {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(t, vec![egui::Event::PointerMoved(pos)]);
        self.frame(t, vec![button(true)]);
        self.frame(t, vec![button(false)]);
        self.frame(t, vec![])
    }
}

fn save_hash(t: &SaveTab) -> (u64, u64) {
    let h = |s: &Option<sod2save::Save>| s.as_ref().map_or(0, |s| hash(s.body_bytes()));
    (h(&t.save), h(&t.user))
}

type Setup = (String, Box<dyn Fn(&mut SaveTab)>);

/// Every screen worth a look: all people, cars and slots, and each pop-up window.
fn setups(t: &SaveTab, db: &Db) -> Vec<Setup> {
    let s = t.save.as_ref().unwrap();
    let mut v: Vec<Setup> = vec![];
    let people = survivors(s).map(items).map_or(0, <[Val]>::len);
    for i in 0..people { v.push((format!("person {i}"), Box::new(move |t| t.surv = i))); }
    for i in 0..vehicles(s).len() { v.push((format!("car {i}"), Box::new(move |t| (t.view, t.veh) = (2, i)))); }
    for i in 0..base_slots(s).len() { v.push((format!("slot {i}"), Box::new(move |t| (t.view, t.slot) = (3, i)))); }
    v.push(("locker".into(), Box::new(|t| t.view = 1)));
    v.push(("community".into(), Box::new(|t| t.view = 4)));
    for i in (0..locker_cells(s).len()).step_by(7) { v.push((format!("locker item {i}"), Box::new(move |t| (t.view, t.sel_item) = (1, Some(i))))); }
    for view in 0..5u8 { for picker in 1..12u8 { v.push((format!("view {view} window {picker}"), Box::new(move |t| (t.view, t.picker) = (view, picker)))); } }
    for (n, id) in db.skills.keys().enumerate().filter(|(n, _)| n % 9 == 0) { let id = id.clone(); v.push((format!("skill details {n}"), Box::new(move |t| t.sel_skill = id.clone()))); }
    for (view, picker, text) in [(0, 1, "stam"), (0, 1, "zzz"), (0, 2, "med"), (1, 3, "bandage"), (1, 3, "[0,+"), (2, 4, "ammo"), (2, 4, "[0,+")] {
        v.push((format!("search {view} {picker} {text}"), Box::new(move |t| (t.view, t.picker, t.filter) = (view, picker, text.into()))));
    }
    v.push(("search locker".into(), Box::new(|t| (t.view, t.lfilter) = (1, "am".into()))));
    v.push(("search facility".into(), Box::new(|t| (t.view, t.ffilter) = (3, "storage".into()))));
    v.push(("category".into(), Box::new(|t| (t.view, t.cat_filter) = (1, "Ammo".into()))));
    v.push(("all mods and passives".into(), Box::new(|t| (t.view, t.all_mods, t.all_pas) = (3, true, true))));
    v.push(("ask slot".into(), Box::new(|t| (t.view, t.del_ask) = (3, true))));
    v.push(("ask person".into(), Box::new(|t| t.surv_del = true)));
    v.push(("ask locker".into(), Box::new(|t| (t.view, t.lock_clear) = (1, true))));
    v.push(("ask car".into(), Box::new(|t| (t.view, t.veh_del) = (2, true))));
    v
}

/// SOD2_CLICKS=<n>: also click every n-th thing on every screen. SOD2_PART=<k>/<m>: only a part of the screens.
#[test]
#[ignore]
fn screens() {
    let save = std::env::var("SOD2_SAVE_NAME").unwrap_or("SaveGame_Vanilla_2".into());
    let every: usize = std::env::var("SOD2_CLICKS").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let part = std::env::var("SOD2_PART").unwrap_or("0/1".into());
    let (k, m): (usize, usize) = part.split_once('/').map(|(k, m)| (k.parse().unwrap(), m.parse().unwrap())).unwrap();
    let mut b = Bench::new();
    let mut t = b.tab(&save, HashMap::new());
    let all = { let g = b.db.clone(); let g = g.lock().unwrap(); setups(&t, g.as_ref().unwrap().as_ref().unwrap()) };
    let (mut o, mut clicks) = (String::new(), 0);
    for (n, (name, set)) in all.iter().enumerate().filter(|(n, _)| n % m == k) {
        t = b.tab(&save, std::mem::take(&mut t.icons));
        set(&mut t);
        let seen = b.settle(&mut t);
        o += &format!("=== {name} {:?}\n{}", save_hash(&t), seen.text);
        if every == 0 { continue; }
        for pos in seen.points.iter().skip(n % every).step_by(every) {
            t = b.tab(&save, std::mem::take(&mut t.icons));
            set(&mut t);
            b.settle(&mut t);
            let after = b.click(&mut t, *pos);
            let place = (t.view, t.picker, t.surv, t.veh, t.slot, t.sel_item, t.dirty);
            o += &format!("--- {name} click {pos:?} -> {:?} {place:?} {:?} screen\n{}", save_hash(&t), no_stamps(&t.status), after.text);
            clicks += 1;
            // a list that opened: click one line of it too
            let new: Vec<_> = after.points.iter().filter(|p| !seen.points.contains(p)).collect();
            if new.len() < 3 { continue; }
            let pos = *new[clicks % new.len()];
            let last = b.click(&mut t, pos);
            o += &format!("--- --- then {pos:?} -> {:?} {:?} screen\n{}", save_hash(&t), no_stamps(&t.status), last.text);
            clicks += 1;
        }
    }
    assert!(all.len() > 50);
    println!("{} screens, {clicks} clicks, {} lines", all.len(), o.lines().count());
    if let Ok(f) = std::env::var("SOD2_SCREENS") { fs::write(f, o).unwrap(); }
}
