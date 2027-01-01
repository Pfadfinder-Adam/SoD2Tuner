//! What the save knows about a map: objects with a position. Nothing is guessed: an object without a place is not shown.
use super::*;
use crate::worldmap::{Site, WorldMap, P2};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Kind { Base, Outpost, Enclave, Heart, Infest, Horde, Car, FreeBase, DeadHeart, Cleared, Advanced, Scouted, Revealed, Hidden }
use Kind::*;

/// (kind, label, picture of the game, color)
pub(super) const KINDS: [(Kind, &str, &str, [u8; 3]); 14] = [
    (Base, "Наша база", "Base", [0, 150, 75]),
    (Outpost, "Аванпосты", "Base", [70, 170, 110]),
    (Enclave, "Анклавы", "Enclave", [70, 120, 185]),
    (Heart, "Чумные сердца", "Plague_Heart", [130, 85, 200]),
    (Infest, "Заражения", "Zombie", [220, 120, 30]),
    (Horde, "Орды", "Zombie_Horde", [195, 60, 45]),
    (Car, "Машины", "Vehicle", [85, 95, 110]),
    (FreeBase, "Свободные базы", "Base", [110, 110, 105]),
    (DeadHeart, "Уничтоженные сердца", "Plague_Heart", [75, 70, 85]),
    (Cleared, "Зачищено", "", [120, 220, 130]),
    (Advanced, "Разведано полностью", "", [245, 225, 150]),
    (Scouted, "Разведано", "", [235, 170, 70]),
    (Revealed, "Открыто", "", [200, 120, 80]),
    (Hidden, "Скрыто", "", [60, 58, 48]),
];
/// the first kinds are objects with a picture, the others are states of a place
pub(super) const OBJECTS: usize = 9;

pub(super) struct Obj {
    pub(super) kind: Kind, pub(super) pos: P2, pub(super) title: String,
    /// place it stands on (index in WorldMap::sites)
    pub(super) site: Option<usize>,
    /// where it goes (hordes)
    pub(super) goal: Option<usize>,
    /// name and value for the card
    pub(super) rows: Vec<(&'static str, String)>,
    pub(super) color: egui::Color32,
}

pub(super) fn color_of(k: Kind) -> egui::Color32 { let c = KINDS.iter().find(|x| x.0 == k).unwrap().3; egui::Color32::from_rgb(c[0], c[1], c[2]) }
fn guid(p: &[Prop], k: &str) -> String { sod2pak::uasset::guid_text(raw_of(p, k)) }
fn structs<'a>(m: &'a [Prop], part: &str, list: &str) -> impl Iterator<Item = &'a Vec<Prop>> {
    let v = get(m, part).map(kids).and_then(|k| get(k, list)).map(items).unwrap_or(&[]);
    v.iter().filter_map(|x| if let Val::Props(p) = x { Some(p) } else { None })
}
fn level(p: &[Prop]) -> Kind { match sval(p, "ScoutedLevel").rsplit("::").next() { Some("Advanced") => Advanced, Some("Scouted") => Scouted, Some("Revealed") => Revealed, _ => Hidden } }
fn percent(x: f32) -> String { format!("{:.0}%", x * 100.0) }
fn xy(r: &[u8]) -> P2 { let v = vec3(r); [v[0], v[1]] }
fn moved(p: &[Prop], transform: &str) -> P2 { xy(raw_of(get(p, transform).map(kids).unwrap_or(&[]), "Translation")) }

/// name of a place; three places of the game have none
pub(super) fn site_name(s: &Site) -> String { let n = s.name.get(); if n.is_empty() { t("Место без названия").into() } else { n.into() } }

/// Everything on map number `i` of the save. Places come last and in the order of the game file.
pub(super) fn objects(save: &sod2save::Save, i: usize, w: &WorldMap, db: &Db) -> Vec<Obj> {
    let Some(m) = map_saves(save).get(i).copied() else { return vec![] };
    let mut v = bases(save, m, w, db);
    v.extend(people(save, i, m, w));
    v.extend(danger(save, i, m, w));
    v.extend(cars(save, i, m, db));
    v.extend(places(m, w));
    v
}

fn at_site(kind: Kind, w: &WorldMap, site: usize, title: String, rows: Vec<(&'static str, String)>) -> Obj {
    Obj { kind, pos: w.sites[site].pos, title, site: Some(site), goal: None, rows, color: color_of(kind) }
}

/// our base, our outposts, base places nobody took
fn bases(save: &sod2save::Save, m: &[Prop], w: &WorldMap, db: &Db) -> Vec<Obj> {
    let ours = enclave(save).and_then(|e| w.site(&guid(e, "BaseGuid")));
    let mut v: Vec<Obj> = ours.map(|s| at_site(Base, w, s, site_name(&w.sites[s]), vec![("Безопасная зона", metres(w.safe[0]))])).into_iter().collect();
    let slots = base_slots(save);
    for p in structs(m, "SiteCollection", "MapSiteSaves") {
        let id = sval(p, "OutpostId");
        let Some(s) = w.site(&guid(p, "Guid")).filter(|_| !id.is_empty() && id != "None") else { continue };
        let fac = slots.iter().find(|x| x.id.eq_ignore_ascii_case(&id)).and_then(|x| db.facilities.get(&x.class.to_lowercase()));
        let state = if matches!(get(p, "bInfestedOutpost").map(|p| &p.head), Some(sod2save::prop::Head::Bool(1))) { t("Заражён") } else { t("В порядке") };
        let mut rows = vec![("Состояние", state.to_string()), ("Безопасная зона", metres(w.safe[1]))];
        rows.insert(0, ("Даёт", fac.map_or(t("В сейве не указано").to_string(), |f| f.title())));
        v.push(at_site(Outpost, w, s, site_name(&w.sites[s]), rows));
    }
    let free = w.sites.iter().enumerate().filter(|(i, s)| s.kind == "HomeSite" && Some(*i) != ours);
    v.extend(free.map(|(i, s)| at_site(FreeBase, w, i, site_name(s), vec![])));
    v
}
fn metres(units: f32) -> String { f("{} м", &[&format!("{:.0}", units / 100.0)]) }

fn people(save: &sod2save::Save, i: usize, m: &[Prop], w: &WorldMap) -> Vec<Obj> {
    let raw: Vec<&Vec<Prop>> = structs(m, "EnclaveCollection", "EnclaveSaves").collect();
    let all = enclaves(save);
    all.iter().filter(|e| e.map == i).filter_map(|e| {
        let s = w.site(&guid(raw.get(e.i)?, "BaseGuid"))?;
        let mut o = at_site(Enclave, w, s, e.name.clone(), vec![("Отношения", rel_ru(&e.rel)), ("Людей", e.people.to_string())]);
        o.color = match e.rel.as_str() { "Allied" | "Friendly" => egui::Color32::from_rgb(60, 130, 200), "Hostile" | "Upset" | "Cold" => egui::Color32::from_rgb(165, 45, 110), _ => egui::Color32::from_rgb(125, 120, 95) };
        Some(o)
    }).collect()
}

fn danger(save: &sod2save::Save, i: usize, m: &[Prop], w: &WorldMap) -> Vec<Obj> {
    let obj = |kind, pos, title, site, rows| Obj { kind, pos, title, site, goal: None, rows, color: color_of(kind) };
    let mut v = vec![];
    for (n, h) in hearts(save).0.into_iter().filter(|h| h.map == i).enumerate() {
        let state = if h.awake { t("Активно") } else { t("Спит") };
        v.push(obj(Heart, [h.loc[0], h.loc[1]], f("Чумное сердце {}", &[&(n + 1)]), nearest(w, [h.loc[0], h.loc[1]]), vec![("Состояние", state.into()), ("Здоровье", format!("{:.0}", h.health))]));
    }
    for p in structs(m, "PlagueNodeCollection", "DeadPlagueNodeSaves") {
        let pos = moved(p, "NodeTransform");
        v.push(obj(DeadHeart, pos, t("Уничтоженное сердце").into(), nearest(w, pos), vec![]));
    }
    for p in structs(m, "InfestationCollection", "InfestationSaves") {
        let n = |k| ival(p, k).to_string();
        let mut rows = vec![("Уровень", (ival(p, "SeverityIndex") + 1).to_string()), ("Зомби", n("ActiveZombies"))];
        for (k, l) in [("ActiveScreamers", "Крикуны"), ("ActiveFerals", "Дикие"), ("ActiveBloaters", "Толстяки"), ("ActiveJuggernauts", "Джаггернауты")] { if ival(p, k) > 0 { rows.push((l, n(k))); } }
        v.push(obj(Infest, xy(raw_of(p, "Location")), t("Заражение").into(), w.site(&guid(p, "SiteGuid")), rows));
    }
    for p in structs(m, "InfestationCollection", "HordeSaves") {
        let name = |k| w.site(&guid(p, k)).map(|s| site_name(&w.sites[s]));
        let mut rows = vec![("Уровень", ival(p, "InfestingHordeSeverity").to_string())];
        rows.extend(name("SourceSiteGuid").map(|n| ("Откуда", n)));
        rows.extend(name("TargetSiteGuid").map(|n| ("Куда", n)));
        let goal = w.site(&guid(p, "TargetSiteGuid"));
        v.push(Obj { goal, ..obj(Horde, xy(raw_of(p, "Location")), t("Заражающая орда").into(), None, rows) });
    }
    v
}

/// a heart stands this much above the ground of its place (approximate)
const HEART_LIFT: f32 = 100.0;
/// Places of the game files where a new heart may stand: no base, no outpost, no enclave, nobody's home.
pub(super) fn heart_spots(save: &sod2save::Save, i: usize, w: &WorldMap) -> Vec<HeartSpot> {
    let Some(m) = map_saves(save).get(i).copied() else { return vec![] };
    let mut taken: std::collections::HashSet<String> = structs(m, "EnclaveCollection", "EnclaveSaves").map(|e| guid(e, "BaseGuid")).collect();
    taken.extend(enclave(save).map(|e| guid(e, "BaseGuid")));
    taken.extend(structs(m, "SiteCollection", "MapSiteSaves").filter(|p| !matches!(sval(p, "OutpostId").as_str(), "" | "None")).map(|p| guid(p, "Guid")));
    let taken: Vec<usize> = taken.iter().filter_map(|g| w.site(g)).collect();
    let free = w.sites.iter().enumerate().filter(|(n, s)| s.kind != "HomeSite" && !taken.contains(n));
    free.map(|(_, s)| HeartSpot { at: [s.pos[0], s.pos[1], s.ground + HEART_LIFT], turn: [0.0, s.yaw, 0.0] }).collect()
}

/// the place whose box the point is in
fn nearest(w: &WorldMap, p: P2) -> Option<usize> { w.sites.iter().position(|s| inside(&s.corners, p)) }
pub(super) fn inside(c: &[P2; 4], p: P2) -> bool {
    let side = |a: P2, b: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let s: Vec<f32> = (0..4).map(|i| side(c[i], c[(i + 1) % 4])).collect();
    s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0)
}

fn cars(save: &sod2save::Save, i: usize, m: &[Prop], db: &Db) -> Vec<Obj> {
    let raw: Vec<&Vec<Prop>> = structs(m, "VehicleCollection", "VehicleSaves").collect();
    vehicles(save).iter().filter(|c| c.map == i).filter_map(|c| {
        let (name, kind) = db.vehicle_name(&c.class);
        let rows = vec![("Тип", kind), ("Топливо", percent(c.fuel)), ("Двигатель", percent(c.engine)), ("Кузов", percent(c.body)), ("Предметов", c.cells.len().to_string())];
        Some(Obj { kind: Car, pos: moved(raw.get(c.idx)?, "Transform"), title: name, site: None, goal: None, rows: rows.into_iter().filter(|r| !r.1.is_empty()).collect(), color: color_of(Car) })
    }).collect()
}

fn places(m: &[Prop], w: &WorldMap) -> Vec<Obj> {
    let cleared: std::collections::HashSet<String> = match get(m, "ContainerCollection").map(kids).and_then(|k| get(k, "ClearedSites")) {
        Some(p) => items(p).iter().filter_map(|v| if let Val::Raw(r) = v { Some(sod2pak::uasset::guid_text(r)) } else { None }).collect(),
        None => Default::default(),
    };
    structs(m, "SiteCollection", "MapSiteSaves").filter_map(|p| {
        let g = guid(p, "Guid");
        let s = w.site(&g)?;
        let kind = if cleared.contains(&g) { Cleared } else { level(p) };
        Some(at_site(kind, w, s, site_name(&w.sites[s]), vec![]))
    }).collect()
}
