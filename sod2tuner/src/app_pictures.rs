//! Pictures of the pages without a window: the painted triangles go to .png files, so nothing pops up on the screen.
//! `SOD2_PICS=<folder> SOD2_SIZE=1920x1040 LOCALAPPDATA=<copy of the saves> <test exe> app_pictures --ignored`
use super::*;
use egui::epaint::{ImageDelta, Mesh, Primitive, Vertex};

struct Canvas { w: usize, h: usize, px: Vec<[f32; 4]>, tex: HashMap<egui::TextureId, egui::ColorImage> }

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas { Canvas { w, h, px: vec![[0.0, 0.0, 0.0, 1.0]; w * h], tex: HashMap::new() } }

    fn load(&mut self, id: egui::TextureId, d: &ImageDelta) {
        let egui::ImageData::Color(img) = &d.image;
        let Some([x, y]) = d.pos else { self.tex.insert(id, (**img).clone()); return };
        let t = self.tex.get_mut(&id).unwrap();
        for row in 0..img.height() {
            for col in 0..img.width() { t[(x + col, y + row)] = img[(col, row)]; }
        }
    }

    fn mesh(&mut self, m: &Mesh, clip: egui::Rect) {
        let Some(t) = self.tex.get(&m.texture_id) else { return };
        for i in m.indices.chunks_exact(3) {
            let v = [m.vertices[i[0] as usize], m.vertices[i[1] as usize], m.vertices[i[2] as usize]];
            triangle(&mut self.px, (self.w, self.h), t, &v, clip);
        }
    }

    fn save(&self, p: &Path) {
        let b: Vec<u8> = self.px.iter().flat_map(|c| [c[0], c[1], c[2], 1.0].map(|x| (x * 255.0).clamp(0.0, 255.0) as u8)).collect();
        image::save_buffer(p, &b, self.w as u32, self.h as u32, image::ColorType::Rgba8).unwrap();
    }
}

fn triangle(px: &mut [[f32; 4]], (w, h): (usize, usize), t: &egui::ColorImage, v: &[Vertex; 3], clip: egui::Rect) {
    let (a, b, c) = (v[0].pos, v[1].pos, v[2].pos);
    let area = (b - a).rot90().dot(c - a);
    if area.abs() < 1e-6 { return; }
    let low = |f: fn(egui::Pos2) -> f32, edge: f32| f(a).min(f(b)).min(f(c)).max(edge).max(0.0).floor() as usize;
    let high = |f: fn(egui::Pos2) -> f32, edge: f32, n: usize| (f(a).max(f(b)).max(f(c)).min(edge).max(0.0).ceil() as usize).min(n);
    for y in low(|p| p.y, clip.min.y)..high(|p| p.y, clip.max.y, h) {
        for x in low(|p| p.x, clip.min.x)..high(|p| p.x, clip.max.x, w) {
            let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let k = [(c - b).rot90().dot(p - b) / area, (a - c).rot90().dot(p - c) / area, (b - a).rot90().dot(p - a) / area];
            if clip.contains(p) && k.iter().all(|x| *x >= 0.0) { blend(&mut px[y * w + x], color(t, v, k)); }
        }
    }
}

/// vertex color times texture, both premultiplied
fn color(t: &egui::ColorImage, v: &[Vertex; 3], k: [f32; 3]) -> [f32; 4] {
    let mix = |f: &dyn Fn(&Vertex) -> f32| (0..3).map(|i| k[i] * f(&v[i])).sum::<f32>();
    let at = |x: f32, n: usize| ((x * n as f32) as usize).min(n - 1);
    let s = t[(at(mix(&|v| v.uv.x), t.width()), at(mix(&|v| v.uv.y), t.height()))].to_array();
    std::array::from_fn(|i| mix(&|v| v.color.to_array()[i] as f32 / 255.0) * s[i] as f32 / 255.0)
}
fn blend(d: &mut [f32; 4], s: [f32; 4]) { for i in 0..3 { d[i] = s[i] + d[i] * (1.0 - s[3]); } }

fn frame(ctx: &egui::Context, app: &mut App, c: &mut Canvas, time: f64) { frame_with(ctx, app, c, time, vec![]) }
fn frame_with(ctx: &egui::Context, app: &mut App, c: &mut Canvas, time: f64, events: Vec<egui::Event>) {
    let size = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(c.w as f32, c.h as f32));
    let input = egui::RawInput { screen_rect: Some(size), time: Some(time), events, ..Default::default() };
    let mut fr = eframe::Frame::_new_kittest();
    let out = ctx.clone().run_ui(input, |ui| eframe::App::ui(app, ui, &mut fr));
    for (id, d) in &out.textures_delta.set { for d in d { c.load(*id, d); } }
    c.px.fill([0.0, 0.0, 0.0, 1.0]);
    for p in ctx.tessellate(out.shapes, 1.0) { if let Primitive::Mesh(m) = &p.primitive { c.mesh(m, p.clip_rect); } }
}

#[test]
#[ignore]
fn app_pictures() {
    let dir = PathBuf::from(std::env::var("SOD2_PICS").unwrap());
    assert!(!find_mod_paks().contains(r"AppData\Local\StateOfDecay2"), "only on a copy");
    let size = std::env::var("SOD2_SIZE").unwrap_or("1920x1040".into());
    let (w, h) = size.split_once('x').unwrap();
    let only = std::env::var("SOD2_ONLY").unwrap_or_default();
    let en = std::env::var("SOD2_EN").is_ok();
    i18n::set_en(en);
    let mut cfg = Saved { game_paks: find_game_paks(), mod_paks: r"C:\Users\...\Saved\Paks".into(), mult: Default::default(), en };
    for r in rules() { cfg.mult.insert(r.id.into(), 1.0); }
    let data = Arc::new(Mutex::new((only.is_empty() || !only.starts_with("save")).then(|| load(&cfg.game_paks))));
    let mut app = App { cfg, data, loading: false, status: String::new(), conflicts: vec![], tab: 1, save: Some(savetab::SaveTab::new()) };
    let (ctx, mut c, mut time) = (egui::Context::default(), Canvas::new(w.parse().unwrap(), h.parse().unwrap()), 0.0);
    set_fonts(&ctx);
    frame(&ctx, &mut app, &mut c, time);
    while !savetab::tests::ready(app.save.as_ref().unwrap()) { std::thread::sleep(std::time::Duration::from_millis(50)); }
    let pages = [("save_0_people", 1, 0), ("save_0b_skill", 1, 5), ("save_1_locker", 1, 1), ("save_2_cars", 1, 2), ("save_3_base", 1, 3), ("save_4_community", 1, 4), ("save_6_map", 1, 7), ("save_0c_fifth", 1, 6), ("save_pick_trait", 1, 10), ("save_pick_skill", 1, 20), ("save_pick_item", 1, 31), ("save_pick_car_item", 1, 42), ("save_pick_backups", 1, 90), ("mult", 0, 0), ("plan", 2, 0)];
    for (name, tab, view) in pages.iter().filter(|p| p.0.starts_with(&only)) {
        app.tab = *tab;
        savetab::tests::show(app.save.as_mut().unwrap(), *view);
        for _ in 0..4 { time += 0.5; frame(&ctx, &mut app, &mut c, time); }
        if *view == 7 {
            while !savetab::tests::map_ready(app.save.as_ref().unwrap()) { std::thread::sleep(std::time::Duration::from_millis(50)); }
            for _ in 0..3 { time += 0.5; frame(&ctx, &mut app, &mut c, time); }
        }
        // SOD2_WHEEL=<x>,<y>,<points>: the wheel turned there before the picture
        if let Some([x, y, d]) = std::env::var("SOD2_WHEEL").ok().and_then(|s| s.split(',').map(|v| v.parse().ok()).collect::<Option<Vec<f32>>>()).and_then(|v| <[f32; 3]>::try_from(v).ok()) {
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, d), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel };
            time += 0.05;
            frame_with(&ctx, &mut app, &mut c, time, vec![egui::Event::PointerMoved(egui::pos2(x, y)), wheel]);
            for _ in 0..20 { time += 0.05; frame(&ctx, &mut app, &mut c, time); }
        }
        c.save(&dir.join(format!("{name}_{size}.png")));
        // SOD2_CLICK=<x>,<y>;<x>,<y>...: one more picture after clicks there (an open list)
        let clicks: Vec<egui::Pos2> = std::env::var("SOD2_CLICK").unwrap_or_default().split(';').filter_map(|s| s.split_once(',')).map(|(x, y)| egui::pos2(x.parse().unwrap(), y.parse().unwrap())).collect();
        if clicks.is_empty() { continue; }
        for pos in clicks {
            for down in [true, false] {
                time += 0.05;
                let press = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
                frame_with(&ctx, &mut app, &mut c, time, vec![egui::Event::PointerMoved(pos), press]);
            }
            let start = std::time::Instant::now();
            for _ in 0..4 { time += 0.5; frame(&ctx, &mut app, &mut c, time); }
            println!("4 frames after the click: {:?}", start.elapsed());
        }
        c.save(&dir.join(format!("{name}_click_{size}.png")));
    }
    let fifth: [(&str, &[(&str, i32)]); 7] = [
        ("save_5_hobby", &[("Painting", 1)]),
        ("save_5_cooking", &[("Cooking", 3)]),
        ("save_5_cuisine", &[("Cooking", 7), ("Cooking_Cuisine", 1)]),
        ("save_5_nutrition", &[("Cooking", 7), ("Cooking_Nutrition", 7)]),
        ("save_5_electronics", &[("Computers", 7), ("Computers_Electronics", 3)]),
        ("save_5_utilities", &[("utilities", 7), ("Utilities_Electrical", 6)]),
        ("save_5_gutpacking", &[("Cooking", 7), ("RT_GutPacking", 1)]),
    ];
    for (name, skills) in fifth.iter().filter(|p| p.0.starts_with(&only)) {
        app.tab = 1;
        savetab::tests::show_fifth(app.save.as_mut().unwrap(), skills);
        for _ in 0..4 { time += 0.5; frame(&ctx, &mut app, &mut c, time); }
        c.save(&dir.join(format!("{name}_{size}.png")));
    }
}
