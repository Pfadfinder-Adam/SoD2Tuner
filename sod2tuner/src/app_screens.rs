//! Fence for the main window (multipliers, base slots): every screen as text, and what each click does to the files.
//! Same use as savetab_screens.rs. LOCALAPPDATA must be a COPY (mods and SoD2Tuner folder), the exe must lie in its own folder:
//! `SOD2_SCREENS=<out> SOD2_PART=0/1 <test exe> app_screens --ignored`
use super::*;
use std::hash::{Hash, Hasher};

fn hash(x: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// Time stamps in file names differ from run to run.
fn no_stamps(s: &str) -> String {
    let mut o = String::new();
    for w in s.split_inclusive(|c: char| !c.is_ascii_digit()) {
        let digits = w.trim_end_matches(|c: char| !c.is_ascii_digit());
        if digits.len() >= 10 { o += "<time>"; o += &w[digits.len()..]; } else { o += w; }
    }
    o
}

fn add(shape: &egui::Shape, text: &mut String, points: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Vec(v) => v.iter().for_each(|s| add(s, text, points)),
        egui::Shape::Text(t) => {
            let colors: Vec<_> = t.galley.job.sections.iter().map(|s| s.format.color).collect();
            *text += &format!("text {:?} {:?} {:?} {colors:?}\n", t.pos, no_stamps(t.galley.text()), t.fallback_color);
            points.push((t.galley.text().to_string(), t.pos + t.galley.size() / 2.0));
        }
        egui::Shape::Rect(r) => {
            *text += &format!("rect {:?} {:?} {:?}\n", r.rect, r.fill, r.stroke);
            if r.rect.width() < 420.0 && r.rect.height() < 120.0 { points.push((String::new(), r.rect.center())); }
        }
        egui::Shape::Mesh(m) => *text += &format!("mesh {:?} {:?}\n", m.texture_id, m.calc_bounds()),
        other => *text += &format!("{other:?}\n"),
    }
}

type Files = Vec<(PathBuf, Vec<u8>)>;
fn files_of(dir: &Path) -> Files {
    let mut v: Files = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { v.extend(files_of(&p)); } else { v.push((p.clone(), fs::read(&p).unwrap())); }
    }
    v.sort();
    v
}

struct Bench { data: Arc<Mutex<Option<Result<Data, String>>>>, dirs: [PathBuf; 3], start: Files, cfg: Vec<u8>, app: App, ctx: egui::Context, time: f64 }
type Setup = (String, Box<dyn Fn(&mut App)>);

impl Bench {
    fn new() -> Bench {
        let mods = PathBuf::from(find_mod_paks());
        assert!(!mods.to_string_lossy().contains(r"AppData\Local\StateOfDecay2"), "only on a copy");
        let paks = find_game_paks();
        let d = load(&paks).expect("game files");
        // a mod that changes the same file as the tuner
        let a = &d.assets[d.hits[0][0].0];
        sod2pak::write_pak(&mods.join("950-Other_P.pak"), &[(a.pak_path.clone(), a.bytes.clone())]).unwrap();
        // "x\.." = the same folder, but the Movies folder next to it does not exist: the intro switch cannot touch the game
        let mut cfg = Saved { game_paks: format!(r"{paks}\x\.."), mod_paks: mods.to_string_lossy().into(), mult: Default::default(), en: false };
        assert!(fs::read_dir(&cfg.game_paks).is_ok() && !Path::new(&cfg.game_paks).parent().unwrap().join("Movies").exists());
        for r in rules() { cfg.mult.insert(r.id.into(), 1.0); }
        let dirs = [mods, layout::dir_path(), exe_dir().join("backups")];
        let start = dirs.iter().flat_map(|d| files_of(d)).collect();
        let data = Arc::new(Mutex::new(Some(Ok(d))));
        Bench { app: Self::app(&data, &serde_json::to_vec(&cfg).unwrap()), cfg: serde_json::to_vec(&cfg).unwrap(), data, dirs, start, ctx: Default::default(), time: 0.0 }
    }

    fn app(data: &Arc<Mutex<Option<Result<Data, String>>>>, cfg: &[u8]) -> App {
        App { cfg: serde_json::from_slice(cfg).unwrap(), data: data.clone(), loading: false, status: String::new(), conflicts: vec![], tab: 0, save: None }
    }

    /// everything as at the start, then `set`
    fn reset(&mut self, set: &dyn Fn(&mut App)) {
        for d in &self.dirs { let _ = fs::remove_dir_all(d); }
        for f in ["expected.tsv", "sod2tuner.json"] { let _ = fs::remove_file(exe_dir().join(f)); }
        for (p, b) in &self.start { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }
        (self.app, self.ctx, self.time) = (Self::app(&self.data, &self.cfg), Default::default(), 0.0);
        i18n::set_en(false);
        basetab::tests::reset();
        set(&mut self.app);
        for _ in 0..3 { self.frame(vec![]); }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (String, Vec<(String, egui::Pos2)>) {
        self.time += 0.5;
        let size = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1500.0, 1400.0));
        let input = egui::RawInput { screen_rect: Some(size), time: Some(self.time), events, ..Default::default() };
        let mut fr = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.clone().run_ui(input, |ui| eframe::App::ui(app, ui, &mut fr));
        // work of other threads is waited for, else each run would differ
        while basetab::tests::busy() || self.app.data.lock().unwrap().is_none() && self.app.loading { std::thread::sleep(std::time::Duration::from_millis(20)); }
        let (mut text, mut points) = (String::new(), vec![]);
        out.shapes.iter().for_each(|s| add(&s.shape, &mut text, &mut points));
        (text, points)
    }

    fn click(&mut self, pos: egui::Pos2) -> (String, Vec<(String, egui::Pos2)>) {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![])
    }

    /// settings, status and all files the tuner may write
    fn state(&self) -> String {
        let mut files: Vec<String> = self.dirs.iter().flat_map(|d| files_of(d)).map(|(p, b)| format!("{} {:x}", no_stamps(&p.to_string_lossy()), hash(b))).collect();
        files.extend(["expected.tsv", "sod2tuner.json"].iter().filter_map(|f| Some(format!("{f} {:x}", hash(fs::read(exe_dir().join(f)).ok()?)))));
        files.sort();
        format!("{} {:?} {:?} tab {} cfg {:x} files {files:?}", basetab::tests::state(), no_stamps(&self.app.status), self.app.conflicts, self.app.tab, hash(serde_json::to_vec(&self.app.cfg).unwrap()))
    }
}

fn setups(bases: &[usize]) -> Vec<Setup> {
    let mult = |a: &mut App, x: f32| a.cfg.mult.values_mut().enumerate().for_each(|(i, v)| if i % 3 == 0 { *v = x });
    let mut v: Vec<Setup> = vec![
        ("plain".into(), Box::new(|_| {})),
        ("english".into(), Box::new(|a| { a.cfg.en = true; i18n::set_en(true); })),
        ("changed".into(), Box::new(move |a| mult(a, 2.0))),
        ("smaller".into(), Box::new(move |a| mult(a, 0.5))),
        ("conflicts".into(), Box::new(|a| a.conflicts = vec![("950-Other_P.pak".into(), 1)])),
        ("loading".into(), Box::new(|a| a.data = Arc::new(Mutex::new(None)))),
        ("no game".into(), Box::new(|a| a.data = Arc::new(Mutex::new(Some(Err("bad".into())))))),
        ("base tab, no game".into(), Box::new(|a| (a.tab, a.data) = (2, Arc::new(Mutex::new(Some(Err("bad".into()))))))),
    ];
    for &i in bases {
        for mode in 0..4 { v.push((format!("base {i} mode {mode}"), Box::new(move |a| { a.tab = 2; basetab::tests::choose(i, mode) }))); }
    }
    v
}

#[test]
#[ignore]
fn app_screens() {
    let part = std::env::var("SOD2_PART").unwrap_or("0/1".into());
    let (k, m): (usize, usize) = part.split_once('/').map(|(k, m)| (k.parse().unwrap(), m.parse().unwrap())).unwrap();
    let every: usize = std::env::var("SOD2_CLICKS").ok().and_then(|n| n.parse().ok()).unwrap_or(1000);
    let mut b = Bench::new();
    let bases = { let g = b.data.lock().unwrap(); basetab::tests::init(g.as_ref().unwrap().as_ref().unwrap()) };
    let (mut o, mut clicks) = (String::new(), 0);
    let at = |x: f32, y: f32| egui::pos2(x, y);
    for (n, (name, set)) in setups(&bases).iter().enumerate().filter(|(n, _)| n % m == k) {
        let t0 = std::time::Instant::now();
        b.reset(set);
        let (text, points) = b.frame(vec![]);
        if std::env::var("SOD2_TIMES").is_ok() { eprintln!("{name}: {} points, {:?} for 4 frames, {clicks} clicks before", points.len(), t0.elapsed()); }
        o += &format!("=== {name} {}\n{text}", b.state());
        // the menu and the buttons of the base tab always, the rest every n-th
        let named = |s: &str| ["Ещё", "More", "Малое", "Большое", "Убрать", "Записать", "Вернуть", "Списки", "как образец"].iter().any(|w| s.contains(w));
        let mut todo: Vec<egui::Pos2> = points.iter().enumerate().filter(|(i, (s, _))| (i + n) % every == 0 || (named(s) && (n % 5 < 2 || !name.starts_with("base")))).map(|(_, p)| p.1).collect();
        if name.starts_with("base") { todo.extend([at(400.0, 400.0), at(750.0, 600.0), at(900.0, 480.0)]); }
        for pos in todo {
            b.reset(set);
            let (text, after) = b.click(pos);
            o += &format!("--- {name} click {pos:?} {}\n{text}", b.state());
            clicks += 1;
            let new: Vec<_> = after.iter().filter(|p| !points.contains(p)).map(|p| p.1).collect();
            let menu = points.iter().any(|(s, p)| *p == pos && (s.contains("Ещё") || s.contains("More")));
            let picks: Vec<egui::Pos2> = if menu { new } else if new.len() > 2 { vec![new[clicks % new.len()]] } else { vec![] };
            for p2 in picks {
                b.reset(set);
                b.click(pos);
                let (text, _) = b.click(p2);
                o += &format!("--- --- {name} {pos:?} then {p2:?} {}\n{text}", b.state());
                clicks += 1;
            }
        }
        if !name.starts_with("base") { continue; }
        // zoom and move of the plan
        b.reset(set);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() };
        b.frame(vec![egui::Event::PointerMoved(at(700.0, 500.0))]);
        b.frame(vec![wheel]);
        for button in [egui::PointerButton::Secondary, egui::PointerButton::Primary] {
            b.frame(vec![egui::Event::PointerButton { pos: at(700.0, 500.0), button, pressed: true, modifiers: Default::default() }]);
            b.frame(vec![egui::Event::PointerMoved(at(760.0, 530.0))]);
            b.frame(vec![egui::Event::PointerButton { pos: at(760.0, 530.0), button, pressed: false, modifiers: Default::default() }]);
        }
        o += &format!("--- {name} zoom {}\n{}", b.state(), b.frame(vec![]).0);
    }
    println!("{clicks} clicks, {} lines", o.lines().count());
    if let Ok(f) = std::env::var("SOD2_SCREENS") { fs::write(f, o).unwrap(); }
}
