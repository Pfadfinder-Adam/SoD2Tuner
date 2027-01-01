//! Page "map": layers at the left, the map in the middle, the card of the chosen object at the right.
use super::map_data::{color_of, inside, objects, site_name, Kind, Obj, KINDS, OBJECTS};
use super::*;
use crate::page;
use crate::worldmap::{self, raster, WorldMap, P2};
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui};

/// the two side columns have the same width
const SIDE_W: f32 = 230.0;
const MAX_ZOOM: f32 = 24.0;
const INK: Color32 = Color32::from_rgb(30, 20, 46);
const CREAM: Color32 = Color32::from_rgb(248, 243, 218);
const ICONS: &str = "/Game/UI/BoonBanes/Icons/Buffs/Map/T_Icon_Journal_Buff_";

type Loaded = Arc<Mutex<HashMap<String, Option<Result<Arc<WorldMap>, String>>>>>;

pub struct MapPage {
    /// maps read so far; None = another thread reads it now
    maps: Loaded,
    /// which map of the save
    pick: usize,
    center: P2,
    /// 1 = the whole map fits
    zoom: f32,
    /// map the view belongs to
    shown: String,
    off: Vec<Kind>,
    zones: bool,
    names: bool,
    /// kind and position of the chosen object
    chosen: Option<(Kind, P2)>,
    ground: Option<(raster::View, egui::TextureHandle)>,
}
impl Default for MapPage {
    fn default() -> Self {
        MapPage { maps: Default::default(), pick: 0, center: [0.0; 2], zoom: 1.0, shown: String::new(), off: vec![], zones: true, names: true, chosen: None, ground: None }
    }
}

/// world <-> window
#[derive(Clone, Copy)]
struct Frame { rect: Rect, center: P2, scale: f32 }
impl Frame {
    fn pos(&self, p: P2) -> Pos2 { self.rect.center() + vec2(p[0] - self.center[0], p[1] - self.center[1]) * self.scale }
    fn world(&self, p: Pos2) -> P2 { let d = (p - self.rect.center()) / self.scale; [self.center[0] + d.x, self.center[1] + d.y] }
}

fn fit_scale(w: &WorldMap, rect: Rect) -> f32 {
    let [a, b] = w.land;
    (rect.width() / (b[0] - a[0])).min(rect.height() / (b[1] - a[1])) * 0.96
}
fn middle(w: &WorldMap) -> P2 { [(w.land[0][0] + w.land[1][0]) / 2.0, (w.land[0][1] + w.land[1][1]) / 2.0] }

// ---- pictures
fn badge_radius(k: Kind) -> f32 { match k { Kind::Base => 16.0, Kind::FreeBase | Kind::DeadHeart => 10.0, Kind::Car => 11.0, _ => 13.0 } }

/// round sign with a picture of the game
fn badge(p: &egui::Painter, at: Pos2, r: f32, color: Color32, icon: Option<&egui::TextureHandle>) {
    p.circle_filled(at, r + 1.5, INK);
    p.circle_filled(at, r, color);
    let Some(h) = icon else { return };
    p.image(h.id(), Rect::from_center_size(at, egui::Vec2::splat(r * 1.6)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
}

/// text with a dark edge, readable on any ground
fn edged(p: &egui::Painter, at: Pos2, anchor: Align2, s: &str, size: f32, color: Color32) {
    for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] { p.text(at + d, anchor, s, FontId::proportional(size), INK); }
    p.text(at, anchor, s, FontId::proportional(size), color);
}

// ---- side columns
fn layer_row(ui: &mut Ui, on: bool, (label, count): (&str, Option<usize>), sign: impl FnOnce(&egui::Painter, Pos2)) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let p = ui.painter_at(r);
    if resp.hovered() { p.rect_filled(r, 4.0, C_HOVER); }
    sign(&p, pos2(r.min.x + 14.0, r.center().y));
    let ink = if on { Color32::WHITE } else { C_DIM.gamma_multiply(0.55) };
    p.text(pos2(r.min.x + 34.0, r.center().y), Align2::LEFT_CENTER, t(label), FontId::proportional(13.0), ink);
    if let Some(n) = count { p.text(pos2(r.max.x - 6.0, r.center().y), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(13.0), if on { C_GOLD } else { ink }); }
    resp.on_hover_text(if on { t("Нажми, чтобы скрыть") } else { t("Нажми, чтобы показать") }).clicked()
}

fn card_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(112.0, 18.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t(label), FontId::proportional(13.0), C_DIM);
        ui.add(egui::Label::new(colored(value, Color32::WHITE)).wrap());
    });
}

/// rows every place has: region, loot, outpost
fn site_rows(ui: &mut Ui, w: &WorldMap, db: &Db, i: usize, places: &[&Obj]) {
    let s = &w.sites[i];
    if let Some(r) = s.region { card_row(ui, "Район", w.regions[r].name.get()); }
    if let Some(o) = places.iter().find(|o| o.site == Some(i)) { card_row(ui, "Разведка", t(KINDS.iter().find(|k| k.0 == o.kind).unwrap().1)); }
    let Some(kind) = w.types.get(&s.kind) else { return };
    if !kind.loot.is_empty() { card_row(ui, "Может быть", &kind.loot.iter().map(|l| t(l)).collect::<Vec<_>>().join(", ")); }
    if !s.tags.iter().any(|x| x == "Outpostable") { return; }
    let end = format!(".{}", kind.outpost.to_lowercase());
    if let Some(f) = db.facilities.iter().find(|(c, _)| c.ends_with(&end)).map(|x| x.1) { card_row(ui, "Аванпост", &f.title()); }
}

fn about_map(ui: &mut Ui, w: &WorldMap) {
    ui.label(page::title(w.name.get()));
    ui.add(egui::Label::new(w.about.get()).wrap());
    ui.add_space(4.0);
    ui.add(egui::Label::new(colored(w.feature.get(), C_GOLD)).wrap());
    page::line(ui);
    for s in ["Колесо: масштаб", "Зажми и тяни: сдвиг", "Клик: карточка", "Двойной клик: вся карта"] { ui.label(dim(t(s))); }
}

impl SaveTab {
    pub(super) fn map_ui(&mut self, ui: &mut Ui, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) {
        let guard = dbg.lock().unwrap();
        let Some(Ok(db)) = guard.as_ref() else { return };
        let Some(save) = self.save.as_ref() else { return };
        let kinds: Vec<String> = map_saves(save).iter().map(|m| sval(m, "MapArchetype")).collect();
        if kinds.is_empty() { ui.label(t("В сейве нет карты.")); return; }
        self.map.pick = self.map.pick.min(kinds.len() - 1);
        let archetype = kinds[self.map.pick].clone();
        let w = match self.map.world(&archetype, db, ui.ctx()) {
            None => { ui.horizontal(|ui| { ui.spinner(); ui.label(t("Читаю карту из файлов игры...")); }); return; }
            Some(Err(e)) => { ui.colored_label(C_BAD, f("Карту прочитать не удалось: {}", &[&e])); return; }
            Some(Ok(w)) => w,
        };
        // the other maps of the save are read too: the list shows their names
        let names: Vec<String> = kinds.iter().map(|k| match self.map.world(k, db, ui.ctx()) { Some(Ok(w)) => w.name.get().to_string(), _ => k.clone() }).collect();
        let objs = objects(save, self.map.pick, &w, db);
        let icons: HashMap<&str, Option<egui::TextureHandle>> = KINDS.iter().filter(|k| !k.2.is_empty()).map(|k| (k.2, self.icon(ui.ctx(), db, &format!("{ICONS}{0}_Purple.T_Icon_Journal_Buff_{0}_Purple", k.2)))).collect();
        let width = ui.available_width();
        let (mut left, mut rest) = page::parts(ui, SIDE_W);
        let (mut mid, mut right) = page::parts(&mut rest, width - 2.0 * SIDE_W - 4.0 * page::GAP);
        self.map.layers(&mut left, &objs, &icons, &names);
        self.map.field(&mut mid, (&w, db), &objs, &icons);
        egui::ScrollArea::vertical().id_salt("mapcard").show(&mut right, |ui| { ui.set_width(ui.available_width()); self.map.card(ui, &w, db, &objs) });
    }
}

impl MapPage {
    /// the map from the game files; the first time another thread reads it
    pub(super) fn world(&mut self, archetype: &str, db: &Db, ctx: &egui::Context) -> Option<Result<Arc<WorldMap>, String>> {
        let mut maps = self.maps.lock().unwrap();
        if let Some(m) = maps.get(archetype) { return m.clone(); }
        maps.insert(archetype.to_string(), None);
        let (slot, read, a, ctx) = (self.maps.clone(), db.files(), archetype.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let m = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worldmap::load(&read, &a))).unwrap_or_else(|_| Err("map file".into()));
            slot.lock().unwrap().insert(a, Some(m.map(Arc::new)));
            ctx.request_repaint();
        });
        None
    }

    #[cfg(test)]
    pub(super) fn ready(&self) -> bool { let m = self.maps.lock().unwrap(); !m.is_empty() && m.values().all(|x| x.is_some()) }

    fn visible(&self, k: Kind) -> bool { !self.off.contains(&k) }
    fn toggle(&mut self, k: Kind) { if self.visible(k) { self.off.push(k) } else { self.off.retain(|x| *x != k) } }

    fn layers(&mut self, ui: &mut Ui, objs: &[Obj], icons: &HashMap<&str, Option<egui::TextureHandle>>, maps: &[String]) {
        ui.spacing_mut().item_spacing.y = 2.0;
        if maps.len() > 1 {
            ui.label(page::title(t("КАРТА")));
            for (i, m) in maps.iter().enumerate() { if ui.selectable_label(i == self.pick, m).clicked() { self.pick = i; } }
            page::line(ui);
        }
        ui.label(page::title(t("ОБЪЕКТЫ")));
        for (n, (kind, label, icon, _)) in KINDS.into_iter().enumerate() {
            if n == OBJECTS { page::line(ui); ui.label(page::title(t("МЕСТА"))); }
            let (on, count) = (self.visible(kind), objs.iter().filter(|o| o.kind == kind).count());
            let color = if on { color_of(kind) } else { color_of(kind).gamma_multiply(0.35) };
            let sign = |p: &egui::Painter, at: Pos2| if n < OBJECTS { badge(p, at, 9.5, color, icons.get(icon).and_then(|h| h.as_ref()).filter(|_| on)) } else { place_dot(p, at, 5.0, color) };
            if layer_row(ui, on, (label, Some(count)), sign) { self.toggle(kind); }
        }
        page::line(ui);
        let ring = |p: &egui::Painter, at: Pos2| { p.circle_stroke(at, 7.0, Stroke::new(2.0, color_of(Kind::Outpost))); };
        if layer_row(ui, self.zones, ("Безопасные зоны", None), ring) { self.zones = !self.zones; }
        let letters = |p: &egui::Painter, at: Pos2| { p.text(at, Align2::CENTER_CENTER, "Aa", FontId::proportional(13.0), CREAM); };
        if layer_row(ui, self.names, ("Названия районов", None), letters) { self.names = !self.names; }
    }

    fn field(&mut self, ui: &mut Ui, (w, db): (&WorldMap, &Db), objs: &[Obj], icons: &HashMap<&str, Option<egui::TextureHandle>>) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let fr = self.moved(ui, w, rect, &resp);
        self.ground(ui, w, &fr);
        let p = ui.painter_at(rect);
        if self.zones { self.draw_zones(&p, w, objs, &fr); }
        self.draw_places(&p, w, objs, &fr);
        self.draw_objects(&p, w, objs, &fr, icons);
        if self.names { for r in &w.regions { edged(&p, fr.pos(r.pos), Align2::CENTER_CENTER, r.name.get(), 14.0, CREAM); } }
        let hit = resp.hover_pos().filter(|_| !resp.dragged()).and_then(|at| self.hit(w, objs, &fr, at));
        if let (Some(o), Some(at)) = (hit, resp.hover_pos()) { tip(ui, rect, at, o.color, |ui| about(ui, w, db, o, objs)); }
        if resp.clicked() { self.chosen = hit.map(|o| (o.kind, o.pos)); }
        scale_bar(&p, rect, fr.scale);
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, C_EDGE), egui::StrokeKind::Inside);
        self.zoom_buttons(ui, w, rect);
    }

    /// wheel, drag, double click; gives the frame of this picture
    fn moved(&mut self, ui: &Ui, w: &WorldMap, rect: Rect, resp: &egui::Response) -> Frame {
        if self.shown != w.name.en || resp.double_clicked() { (self.center, self.zoom, self.shown) = (middle(w), 1.0, w.name.en.clone()); }
        let mut fr = Frame { rect, center: self.center, scale: fit_scale(w, rect) * self.zoom };
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if let (Some(at), true) = (resp.hover_pos(), wheel != 0.0) {
            // the point under the pointer stays where it is
            let before = fr.world(at);
            self.zoom = (self.zoom * (wheel * 0.005).exp()).clamp(1.0, MAX_ZOOM);
            fr.scale = fit_scale(w, rect) * self.zoom;
            let after = fr.world(at);
            for k in 0..2 { self.center[k] += before[k] - after[k]; }
        }
        if resp.dragged() { let d = resp.drag_delta() / fr.scale; self.center = [self.center[0] - d.x, self.center[1] - d.y]; }
        for k in 0..2 { self.center[k] = self.center[k].clamp(w.land[0][k], w.land[1][k]); }
        if self.zoom <= 1.0 { self.center = middle(w); }
        fr.center = self.center;
        fr
    }

    /// terrain picture; drawn again only when the view changes
    fn ground(&mut self, ui: &Ui, w: &WorldMap, fr: &Frame) {
        let px = ui.ctx().pixels_per_point();
        let size = [(fr.rect.width() * px).round() as usize, (fr.rect.height() * px).round() as usize];
        let view = raster::View { center: fr.center, scale: fr.scale * px, size };
        if self.ground.as_ref().is_none_or(|g| g.0 != view) {
            let img = egui::ColorImage::from_rgb(size, &raster::draw(&w.tris, &view));
            self.ground = Some((view, ui.ctx().load_texture("world map", img, egui::TextureOptions::LINEAR)));
        }
        let Some((_, h)) = &self.ground else { return };
        ui.painter().image(h.id(), fr.rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }

    fn draw_zones(&self, p: &egui::Painter, w: &WorldMap, objs: &[Obj], fr: &Frame) {
        for o in objs.iter().filter(|o| self.visible(o.kind)) {
            let r = match o.kind { Kind::Base => w.safe[0], Kind::Outpost => w.safe[1], _ => continue } * fr.scale;
            p.circle(fr.pos(o.pos), r, o.color.gamma_multiply(0.25), Stroke::new(1.5, o.color));
        }
    }

    /// far away a place is a dot, near it is its real box
    fn draw_places(&self, p: &egui::Painter, w: &WorldMap, objs: &[Obj], fr: &Frame) {
        for o in objs.iter().filter(|o| KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind) && self.visible(o.kind)) {
            let (at, on) = (fr.pos(o.pos), self.is_chosen(o));
            if !fr.rect.expand(60.0).contains(at) { continue; }
            if let Some(s) = o.site.map(|i| &w.sites[i]).filter(|_| self.zoom >= 4.0) {
                let c = s.corners.map(|c| fr.pos(c));
                p.add(Shape::convex_polygon(c.to_vec(), o.color.gamma_multiply(0.30), Stroke::new(if on { 3.0 } else { 1.5 }, if on { Color32::WHITE } else { o.color })));
                if self.zoom >= 9.0 { edged(p, at, Align2::CENTER_CENTER, &o.title, 12.0, CREAM); }
            } else {
                place_dot(p, at, if on { 5.0 } else { 2.5 }, o.color);
                if on { p.circle_stroke(at, 8.0, Stroke::new(2.0, Color32::WHITE)); }
            }
        }
    }

    /// the least important first, so that our base is on top
    fn draw_objects(&self, p: &egui::Painter, w: &WorldMap, objs: &[Obj], fr: &Frame, icons: &HashMap<&str, Option<egui::TextureHandle>>) {
        for (kind, _, icon, _) in KINDS[..OBJECTS].iter().rev().filter(|k| self.visible(k.0)) {
            for o in objs.iter().filter(|o| o.kind == *kind) {
                let (at, r) = (fr.pos(o.pos), badge_radius(*kind));
                if let Some(g) = o.goal.filter(|_| self.is_chosen(o)) { p.add(Shape::dashed_line(&[at, fr.pos(w.sites[g].pos)], Stroke::new(2.5, CREAM), 8.0, 6.0)); }
                badge(p, at, r, o.color, icons.get(icon).and_then(|h| h.as_ref()));
                if self.is_chosen(o) { p.circle_stroke(at, r + 4.0, Stroke::new(2.5, Color32::WHITE)); }
            }
        }
    }

    fn is_chosen(&self, o: &Obj) -> bool { self.chosen == Some((o.kind, o.pos)) }

    /// object under the pointer: signs first (the top one), then places
    fn hit<'a>(&self, w: &WorldMap, objs: &'a [Obj], fr: &Frame, at: Pos2) -> Option<&'a Obj> {
        let near = |o: &&Obj, r: f32| fr.pos(o.pos).distance(at) <= r;
        for (kind, ..) in KINDS[..OBJECTS].iter().filter(|k| self.visible(k.0)) {
            if let Some(o) = objs.iter().rev().filter(|o| o.kind == *kind).find(|o| near(o, badge_radius(*kind) + 1.5)) { return Some(o); }
        }
        let places = || objs.iter().filter(|o| KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind) && self.visible(o.kind));
        if self.zoom >= 4.0 { if let Some(o) = places().find(|o| o.site.is_some_and(|i| inside(&w.sites[i].corners, fr.world(at)))) { return Some(o); } }
        places().filter(|o| near(o, 7.0)).min_by(|a, b| fr.pos(a.pos).distance(at).total_cmp(&fr.pos(b.pos).distance(at)))
    }

    fn zoom_buttons(&mut self, ui: &mut Ui, w: &WorldMap, rect: Rect) {
        for (i, (sign, tip)) in [("⛶", "Вся карта"), ("−", "Дальше"), ("+", "Ближе")].into_iter().enumerate() {
            let r = Rect::from_min_size(rect.max - vec2(34.0, 34.0 * (i + 1) as f32), vec2(28.0, 28.0));
            if !ui.put(r, egui::Button::new(sized(sign, 16.0)).fill(C_CARD)).on_hover_text(t(tip)).clicked() { continue; }
            match i { 0 => (self.center, self.zoom) = (middle(w), 1.0), 1 => self.zoom = (self.zoom / 1.5).max(1.0), _ => self.zoom = (self.zoom * 1.5).min(MAX_ZOOM) }
        }
    }

    fn card(&mut self, ui: &mut Ui, w: &WorldMap, db: &Db, objs: &[Obj]) {
        let Some(o) = objs.iter().find(|o| self.is_chosen(o)) else { about_map(ui, w); return };
        let label = KINDS.iter().find(|k| k.0 == o.kind).map(|k| k.1).unwrap_or("");
        ui.add(egui::Label::new(page::title(&o.title)).wrap());
        let is_place = KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind);
        if !is_place { ui.label(dim(t(one(o.kind, label)))); }
        page::line(ui);
        for (l, v) in &o.rows { card_row(ui, l, v); }
        let places: Vec<&Obj> = objs.iter().filter(|o| KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind)).collect();
        if let Some(i) = o.site {
            if site_name(&w.sites[i]) != o.title { card_row(ui, "Место", &site_name(&w.sites[i])); }
            site_rows(ui, w, db, i, &places);
            if let Some(h) = w.home(i).filter(|_| matches!(o.kind, Kind::Base | Kind::FreeBase)) { home_rows(ui, db, h, o.kind == Kind::Base); }
        }
        page::line(ui);
        ui.horizontal(|ui| {
            if ui.button(t("Показать ближе")).clicked() { (self.center, self.zoom) = (o.pos, self.zoom.max(8.0)); }
            if ui.button(t("Закрыть")).clicked() { self.chosen = None; }
        });
        if matches!(o.kind, Kind::Base | Kind::Outpost) { ui.add(egui::Label::new(dim(t("Радиус зоны указан без модов.")).small()).wrap()); }
    }
}

/// what one object is called (the layers have the plural)
fn one(k: Kind, many: &'static str) -> &'static str {
    match k { Kind::Outpost => "Аванпост", Kind::Enclave => "Анклав", Kind::Car => "Машина", Kind::FreeBase => "Свободная база", Kind::Heart => "Чумное сердце", Kind::DeadHeart => "Уничтоженное сердце", Kind::Infest => "Заражение", Kind::Horde => "Орда", _ => many }
}

fn place_dot(p: &egui::Painter, at: Pos2, r: f32, color: Color32) {
    p.circle_filled(at, r + 1.0, INK);
    p.circle_filled(at, r, color);
}

/// round length of about a fifth of the map; 1 m = 100 units
fn scale_bar(p: &egui::Painter, rect: Rect, scale: f32) {
    let most = rect.width() / 5.0 / scale / 100.0;
    let Some(m) = [1000.0, 500.0, 200.0, 100.0, 50.0, 20.0, 10.0, 5.0].into_iter().find(|m| *m <= most) else { return };
    let (a, b) = (rect.left_bottom() + vec2(12.0, -12.0), rect.left_bottom() + vec2(12.0 + m * 100.0 * scale, -12.0));
    for (w, c) in [(4.0, INK), (2.0, CREAM)] { p.line_segment([a, b], Stroke::new(w, c)); for e in [a, b] { p.line_segment([e - vec2(0.0, 5.0), e], Stroke::new(w, c)); } }
    edged(p, pos2((a.x + b.x) / 2.0, a.y - 6.0), Align2::CENTER_BOTTOM, &f("{} м", &[&m]), 12.0, CREAM);
}

/// Hint at the pointer, as the game shows one on its map: it opens away from the nearest edges of the map.
fn tip(ui: &Ui, rect: Rect, at: Pos2, edge: Color32, contents: impl FnOnce(&mut Ui)) {
    let right = at.x > rect.center().x;
    let low = at.y > rect.center().y;
    let pivot = match (right, low) { (false, false) => Align2::LEFT_TOP, (true, false) => Align2::RIGHT_TOP, (false, true) => Align2::LEFT_BOTTOM, (true, true) => Align2::RIGHT_BOTTOM };
    let gap = vec2(if right { -16.0 } else { 16.0 }, if low { -16.0 } else { 16.0 });
    egui::Area::new(egui::Id::unique("map tip")).order(egui::Order::Tooltip).pivot(pivot).fixed_pos(at + gap).interactable(false).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).fill(C_PANEL).stroke(Stroke::new(1.0, edge)).show(ui, |ui| { ui.set_max_width(TIP_W); contents(ui) });
    });
}
const TIP_W: f32 = 300.0;

/// what the hint says about an object: the same as its card
fn about(ui: &mut Ui, w: &WorldMap, db: &Db, o: &Obj, objs: &[Obj]) {
    ui.add(egui::Label::new(colored(&o.title, Color32::WHITE).strong().size(15.0)).wrap());
    let is_place = KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind);
    if !is_place { ui.label(dim(t(one(o.kind, KINDS.iter().find(|k| k.0 == o.kind).map_or("", |k| k.1))))); }
    for (l, v) in &o.rows { card_row(ui, l, v); }
    let Some(i) = o.site else { return };
    let places: Vec<&Obj> = objs.iter().filter(|o| KINDS[OBJECTS..].iter().any(|k| k.0 == o.kind)).collect();
    if site_name(&w.sites[i]) != o.title { card_row(ui, "Место", &site_name(&w.sites[i])); }
    site_rows(ui, w, db, i, &places);
    if let Some(h) = w.home(i).filter(|_| matches!(o.kind, Kind::Base | Kind::FreeBase)) { home_rows(ui, db, h, o.kind == Kind::Base); }
}

/// A base: its text, what moving in costs (not for our own base), free slots and the facilities already there.
fn home_rows(ui: &mut Ui, db: &Db, h: &worldmap::Home, ours: bool) {
    if !h.about.get().is_empty() { ui.add(egui::Label::new(dim(h.about.get()).small()).wrap()); }
    // the slots of the game file are the base before moving in; what stands there now is in the tab Base
    if ours { ui.add(egui::Label::new(dim(t("Что построено сейчас: вкладка «База».")).small()).wrap()); return; }
    if !ours && h.influence > 0 { card_row(ui, "Нужно влияния", &h.influence.to_string()); }
    if !ours && h.members > 0 { card_row(ui, "Нужно людей", &h.members.to_string()); }
    for (n, label) in h.free.iter().zip(["Больших мест", "Малых внутри", "Малых снаружи"]) { if *n > 0 { card_row(ui, label, &n.to_string()); } }
    let built = built_list(db, &h.built);
    if !built.is_empty() { card_row(ui, "Уже есть", &built); }
}

/// "Рация, Стоянка ×4": names of the facilities, the same ones counted
fn built_list(db: &Db, classes: &[String]) -> String {
    let mut names: Vec<(String, usize)> = vec![];
    for c in classes {
        let end = format!("/{c}");
        let Some(f) = db.facilities.iter().find(|(k, _)| k.ends_with(&end)).map(|x| x.1) else { continue };
        match names.iter_mut().find(|x| x.0 == f.title()) { Some(x) => x.1 += 1, None => names.push((f.title(), 1)) }
    }
    names.iter().map(|(n, c)| if *c > 1 { format!("{n} ×{c}") } else { n.clone() }).collect::<Vec<_>>().join(", ")
}
