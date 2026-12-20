//! The program without its window: developer checks and the calls of the game DLL. Each one writes a log file.
use super::*;
#[cfg(feature = "base_slots")]
use image::{Rgba, RgbaImage};

/// Run the mode named in the arguments; false = no such mode, open the window.
pub fn run(a: &[String]) -> bool {
    let words: Vec<&str> = a.iter().map(String::as_str).collect();
    match words[..] {
        ["--savetest", save] => log("savetest.txt", savetab::selftest(&find_game_paks(), save)),
        ["--tex", from, to] => log("tex.log", format!("{:?}", save_texture(from, to))),
        ["--selftest", out] => selftest(out),
        ["--knowledge", dir] => log("knowledge.log", text(knowledge(Path::new(dir)))),
        #[cfg(feature = "base_slots")]
        ["--basemap"] => log("basemap.log", text(base_maps())),
        #[cfg(feature = "base_slots")]
        ["--layout-wait"] => layout_wait(),
        #[cfg(feature = "base_slots")]
        ["--layout"] => layout_pak(None),
        #[cfg(feature = "base_slots")]
        ["--layout", out] => layout_pak(Some(out)),
        ["--expected"] => expected(),
        ["--apply"] => apply(),
        _ => return false,
    }
    true
}

fn log(file: &str, s: String) { let _ = fs::write(exe_dir().join(file), s); }
fn text(r: Result<String, String>) -> String { r.unwrap_or_else(|e| format!("ERROR {e}")) }
fn app_without_window(cfg: Saved) -> App { App { cfg, data: Arc::new(Mutex::new(None)), loading: false, status: String::new(), conflicts: vec![], tab: 0, save: None } }

/// sod2tuner.json with the folders filled in.
fn config() -> Saved {
    let mut cfg: Saved = fs::read(cfg_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if cfg.game_paks.is_empty() { cfg.game_paks = find_game_paks(); }
    if cfg.mod_paks.is_empty() { cfg.mod_paks = find_mod_paks(); }
    cfg
}

fn save_texture(from: &str, to: &str) -> Result<(), String> {
    let i = tex::decode(&fs::read(from).map_err(|e| e.to_string())?)?;
    image::save_buffer(to, &i.rgba, i.w as u32, i.h as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

fn selftest(out: &str) {
    // all x2, pak into <out>, report to <out>/report.txt
    let mut rep = String::new();
    let d = load(&find_game_paks()).expect("load");
    let mut cfg = Saved { game_paks: find_game_paks(), mod_paks: out.into(), mult: BTreeMap::new(), en: false };
    for r in rules() { cfg.mult.insert(r.id.into(), 2.0); }
    let mut app = app_without_window(cfg);
    for (r, hits) in rules().iter().zip(&d.hits) {
        let files: std::collections::HashSet<usize> = hits.iter().map(|h| h.0).collect();
        rep += &format!("{}: {} values, {} files
", r.id, hits.len(), files.len());
        for &(ai, pi) in hits.iter().take(3) { let a = &d.assets[ai]; let p = &a.props[pi]; rep += &format!("   {} [{}] {} -> {}
", a.name, p.path, show(&p.val), show(&new_val(r, &p.val, 2.0))); }
    }
    rep += &format!("{:?}
", app.build(&d));
    fs::write(Path::new(out).join("report.txt"), rep).unwrap();
    let _ = fs::remove_file(cfg_path()); // selftest must not leave its settings
}

/// Build the changed skill definitions into `dir` (loose files + pak), list the knowledge rows.
fn knowledge(dir: &Path) -> Result<String, String> {
    let files = skills::build(&find_game_paks())?;
    let mut o = String::new();
    for (p, d) in files.iter().filter(|f| f.0.ends_with(".uasset")) {
        let props = parse(d).map_err(|e| format!("{p}: {e}"))?;
        let ks: Vec<String> = props.iter().filter(|x| x.path.contains("BaseCommunityBuffs.Buffs[")).map(|x| format!("{:?}", x.val)).collect();
        o += &format!("{p}: {}\n", ks.join(", "));
        let f = dir.join(p);
        let _ = fs::create_dir_all(f.parent().unwrap());
        let _ = fs::write(f, d);
    }
    sod2pak::write_pak(&dir.join("906-SoD2TunerKnowledge_P.pak"), &files).map_err(|e| e.to_string())?;
    Ok(o)
}

#[cfg(feature = "base_slots")]
/// Started by the game DLL after a slot change: wait until the game exits, then write the layout pak
/// (the game keeps its paks open while running). Result in %LOCALAPPDATA%\StateOfDecay2\Saved\SoD2Tuner\autolayout.log
fn layout_wait() {
    use std::os::windows::process::CommandExt;
    let running = || std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq StateOfDecay2*", "/NH"]).creation_flags(0x0800_0000).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("StateOfDecay2")).unwrap_or(true);
    while running() { std::thread::sleep(std::time::Duration::from_secs(3)); }
    std::thread::sleep(std::time::Duration::from_secs(2));
    let cfg = config();
    let r = load(&cfg.game_paks).and_then(|d| write_layout(&d, &cfg.game_paks, &cfg.mod_paks));
    let _ = fs::write(layout::dir_path().join("autolayout.log"), format!("{} {r:?}\n", now()));
}

#[cfg(feature = "base_slots")]
/// Base slot layout + new slots from the in-game editor -> <mod paks>\920-SoD2TunerLayout_P.pak, or into `out` (tests).
fn layout_pak(out: Option<&str>) {
    let cfg = config();
    let r = load(&cfg.game_paks).and_then(|d| write_layout(&d, &cfg.game_paks, out.unwrap_or(&cfg.mod_paks)));
    log("layout.log", format!("{r:?}\n"));
}

/// Only expected.tsv (check list) from sod2tuner.json, no pak written.
fn expected() {
    let mut cfg = config();
    for r in rules() { cfg.mult.entry(r.id.into()).or_insert(1.0); }
    let app = app_without_window(cfg);
    if let Ok(d) = load(&app.cfg.game_paks) { app.write_expected(&d); }
}

/// Build the pak from sod2tuner.json without the window.
fn apply() {
    let mut cfg = config();
    for r in rules() { cfg.mult.entry(r.id.into()).or_insert(1.0); }
    for v in cfg.mult.values_mut() { *v = v.clamp(0.1, 10.0); }
    i18n::set_en(cfg.en);
    let mut app = app_without_window(cfg);
    let r = load(&app.cfg.game_paks).and_then(|d| app.build(&d));
    log("apply.log", format!("{r:?}\n"));
}

#[cfg(feature = "base_slots")]
/// Bases, their maps (fresh scan -> base_maps.txt), slot sources, new slot lines; plan picture of the fire station.
fn base_maps() -> Result<String, String> {
    let gp = find_game_paks();
    let t0 = std::time::Instant::now();
    let d = load(&gp)?;
    let bases = basemap::bases(&d);
    let want: Vec<(String, Vec<String>)> = bases.iter().map(|b| (b.short.clone(), b.slots.iter().map(|s| s.id.clone()).collect())).collect();
    let rows = basemap::scan(&gp, &want)?;
    let mut o = format!("scan {:.1}s, {} bases, {} slot actors\n", t0.elapsed().as_secs_f32(), bases.len(), rows.len());
    for b in &bases {
        let maps: std::collections::BTreeSet<&str> = rows.iter().filter(|r| r.0 == b.short).map(|r| r.1.as_str()).collect();
        let src = |l: bool| basemap::source(b, &rows, l, None).map(|x| format!("{} ({})", x.0, x.2.id)).unwrap_or("-".into());
        o += &format!("{} | {} | slots {} | boxes {} | maps {:?} | small src {} | large src {}\n", b.title, b.short, b.slots.len(), b.boxes.len(), maps, src(false), src(true));
    }
    let news = layout::read_new();
    let info = basemap::new_info(&bases, &rows, &news);
    for (i, x) in info.iter().enumerate() { o += &format!("new line {i}: {:?}\n", x.as_ref().map(|(bi, cn)| (bases[*bi].title.clone(), cn.clone()))); }
    if let Some(b) = bases.iter().find(|b| b.short.contains("Firehouse")) {
        let is_here = |i: usize| info[i].as_ref().is_some_and(|(bi, _)| bases[*bi].short == b.short) && !news[i].dead;
        let new_here: Vec<&layout::New> = (0..info.len()).filter(|&i| is_here(i)).map(|i| &news[i]).collect();
        o += &draw_plan(b, &new_here);
    }
    Ok(o)
}

#[cfg(feature = "base_slots")]
/// basemap_plan.png: same drawing rules as the tab, no layout moves. Returns the log lines of the safe zones.
fn draw_plan(b: &basemap::Base, news: &[&layout::New]) -> String {
    let mut plan = Plan::new(b);
    for (bx, kind) in &b.boxes {
        match kind {
            0 => plan.fill(*bx, [60, 60, 60, 255], false),
            1 => plan.fill(*bx, [110, 110, 110, 255], true),
            _ => {}
        }
    }
    for s in &b.slots {
        let hw = if s.large { 400.0 } else { 200.0 };
        let c = if s.builtin { [120, 120, 120, 255] } else if s.indoor { [60, 170, 175, 255] } else { [70, 125, 220, 255] };
        plan.fill([s.pos[0], s.pos[1], hw, hw, s.yaw], c, false);
    }
    for n in news { plan.fill([n.n[0], n.n[1], 200.0, 200.0, n.n[4]], [80, 200, 90, 255], false); }
    let mut o = String::new();
    // safe zone circle (kind 2): center bx[0..2], radius bx[2]
    for (bx, _) in b.boxes.iter().filter(|x| x.1 == 2) {
        plan.circle(bx[0], bx[1], bx[2]);
        o += &format!("safe zone: center {:.0} {:.0} radius {:.0}\n", bx[0], bx[1], bx[2]);
    }
    let _ = plan.img.save(exe_dir().join("basemap_plan.png"));
    o
}

#[cfg(feature = "base_slots")]
/// Picture of one base: `k` pixels per unit, `mid` = the point in the middle.
struct Plan { img: RgbaImage, k: f32, mid: (f32, f32) }

#[cfg(feature = "base_slots")]
impl Plan {
    const SIDE: u32 = 900;

    fn new(b: &basemap::Base) -> Plan {
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let boxes = b.boxes.iter().map(|(bx, _)| (bx[0], bx[1], bx[2].max(bx[3])));
        for (x, y, r) in boxes.chain(b.slots.iter().map(|s| (s.pos[0], s.pos[1], 600.0))) {
            x0 = x0.min(x - r); x1 = x1.max(x + r);
            y0 = y0.min(y - r); y1 = y1.max(y + r);
        }
        let side = Self::SIDE as f32;
        Plan {
            img: RgbaImage::from_pixel(Self::SIDE, Self::SIDE, Rgba([24, 24, 24, 255])),
            k: (side / (x1 - x0)).min(side / (y1 - y0)),
            mid: ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
        }
    }

    fn px(&self, x: f32, y: f32) -> (f32, f32) {
        let half = Self::SIDE as f32 / 2.0;
        ((x - self.mid.0) * self.k + half, (y - self.mid.1) * self.k + half)
    }

    /// `bx` = center x, y, half sizes, yaw in degrees. `edge` = only the outline.
    fn fill(&mut self, bx: [f32; 5], c: [u8; 4], edge: bool) {
        let [x, y, hx, hy, yaw] = bx;
        let (s, co) = yaw.to_radians().sin_cos();
        let q = [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)].map(|(a, b)| self.px(x + a * co - b * s, y + a * s + b * co));
        let mn = q.iter().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let mx = q.iter().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        let last = Self::SIDE as f32 - 1.0;
        for py in mn.1.max(0.0) as u32..mx.1.min(last) as u32 {
            for px in mn.0.max(0.0) as u32..mx.0.min(last) as u32 {
                if covers(&q, (px as f32 + 0.5, py as f32 + 0.5), edge) { self.img.put_pixel(px, py, Rgba(c)); }
            }
        }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32) {
        let side = Self::SIDE as f32;
        for i in 0..2000 {
            let a = i as f32 / 2000.0 * std::f32::consts::TAU;
            let (px, py) = self.px(x + r * a.cos(), y + r * a.sin());
            let on_picture = px >= 0.0 && py >= 0.0 && px < side && py < side;
            if on_picture { self.img.put_pixel(px as u32, py as u32, Rgba([200, 170, 70, 255])); }
        }
    }
}

#[cfg(feature = "base_slots")]
/// Is the point inside the four-corner shape (`edge`: and within 1.2 px of a side)?
fn covers(q: &[(f32, f32); 4], f: (f32, f32), edge: bool) -> bool {
    let ds = [0, 1, 2, 3].map(|i| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        ((b.0 - a.0) * (f.1 - a.1) - (b.1 - a.1) * (f.0 - a.0)) / (b.0 - a.0).hypot(b.1 - a.1).max(1e-3)
    });
    let inside = ds.iter().all(|&d| d >= 0.0) || ds.iter().all(|&d| d <= 0.0);
    inside && (!edge || ds.iter().any(|d| d.abs() < 1.2))
}
