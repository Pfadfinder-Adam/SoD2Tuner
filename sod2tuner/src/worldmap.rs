//! The map of the game: terrain, places, names. Everything is read from the game files (see map_plan.md).
use crate::gamedb::{clean, texts_of, Db};
use sod2pak::uasset::{self, Prop, Val};
use std::collections::{HashMap, HashSet};

pub mod raster;
mod homes;
pub use homes::Home;

/// What the terrain is made of, in drawing order (the number is the color in raster::PALETTE).
const LAYERS: [(&str, u8); 5] = [("BorderBuffer", 1), ("LakesBuffer", 2), ("RiverBuffer", 2), ("RoadBuffer", 3), ("BuildingBuffer", 4)];
const CONTENT: &str = "StateOfDecay2/Content/";

pub type P2 = [f32; 2];

pub struct Tri { pub p: [P2; 3], pub color: u8 }

/// a text in English and Russian
#[derive(Default, Clone)]
pub struct Name { pub en: String, ru: String }

/// a place: house, gas station, camp...
#[derive(Default)]
pub struct Site {
    pub kind: String, pub name: Name, pub tags: Vec<String>,
    /// corners of its box on the map
    pub corners: [P2; 4],
    pub pos: P2,
    /// height of the lower side of its box
    pub ground: f32,
    /// turn around the vertical axis, degrees
    pub yaw: f32,
    /// region it is in (index in WorldMap::regions)
    pub region: Option<usize>,
}
#[derive(Default)]
pub struct Region { pub name: Name, pub pos: P2, contains: HashSet<String> }

/// row of SiteTypesData: what may be found there and the outpost it can become
#[derive(Default, Clone)]
pub struct SiteType { pub loot: Vec<&'static str>, pub outpost: String }

#[derive(Default)]
pub struct WorldMap {
    pub name: Name, pub about: Name, pub feature: Name,
    pub tris: Vec<Tri>,
    /// borders of the playable land: low corner, high corner
    pub land: [P2; 2],
    pub sites: Vec<Site>,
    pub regions: Vec<Region>,
    pub types: HashMap<String, SiteType>,
    /// safe zone radius of the base and of an outpost, without mods
    pub safe: [f32; 2],
    by_guid: HashMap<String, usize>,
    /// bases of the map by the lower-case tag of their place
    homes: HashMap<String, Home>,
}

impl Name {
    pub fn get(&self) -> &str { if crate::i18n::en() || self.ru.is_empty() { &self.en } else { &self.ru } }
    fn new(en: &str, ru: &str) -> Name { Name { en: capital(&clean(en)), ru: capital(&clean(ru)) } }
}
fn capital(s: &str) -> String {
    // "«уэст»": the first letter, not the first sign
    let Some(at) = s.find(|c: char| c.is_alphabetic()) else { return s.to_string() };
    let c = s[at..].chars().next().unwrap();
    format!("{}{}{}", &s[..at], c.to_uppercase(), &s[at + c.len_utf8()..])
}

/// reads a game file by its pak path
pub type Files = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Reads the map with this MapArchetype (as the save names it).
pub fn load(read: &Files, archetype: &str) -> Result<WorldMap, String> {
    let file = |p: &str| read(&format!("{CONTENT}{p}.uasset")).ok_or_else(|| format!("no file {p}"));
    let (path, at) = map_entry(&props(&file("maps/MapList/DaytonMapList")?, false)?, archetype).ok_or_else(|| format!("no map {archetype}"))?;
    let stem = path.rsplit('/').next().unwrap_or("").to_string();
    let (back, tags) = (file(&format!("maps/Backgrounds/{stem}_Background"))?, file(&format!("Tagged/Cooked/{stem}_Tags"))?);
    let level = read(&format!("{CONTENT}{}.umap", path.trim_start_matches("/Game/"))).ok_or_else(|| format!("no file {path}"))?;
    let texts = |lang: &str| read(&format!("{CONTENT}Localization/Game/{lang}/Game.locres")).map(|d| map_texts(&d)).unwrap_or_default();
    // the big files are read side by side
    let (land, origin, db, en, ru) = std::thread::scope(|s| {
        let (a, o, b, c, d) = (s.spawn(|| terrain(&back)), s.spawn(|| terrain_origin(&level)), s.spawn(|| places(&tags)), s.spawn(|| texts("en-US")), s.spawn(|| texts("ru-RU")));
        (a.join().unwrap(), o.join().unwrap(), b.join().unwrap(), c.join().unwrap(), d.join().unwrap())
    });
    let mut m = WorldMap { tris: land?, ..db? };
    let origin = origin?;
    for p in m.tris.iter_mut().flat_map(|t| &mut t.p) { *p = [p[0] + origin[0], p[1] + origin[1]]; }
    let name = |ns: String, key: &str| { let k = (ns, key.to_string()); Name::new(en.get(&k).map_or("", |s| s), ru.get(&k).map_or("", |s| s)) };
    let place = |guid: &str| name(format!("Dayton.Location.{guid}"), "Name");
    for (guid, i) in &m.by_guid { m.sites[*i].name = place(guid); }
    for r in &mut m.regions { r.name = place(&r.name.en); }
    if m.sites.iter().any(|s| s.kind == "HomeSite" && s.name.en.is_empty()) {
        let bases: Vec<&str> = en.keys().filter_map(|(ns, k)| ns.strip_prefix("Dayton.BaseSettings.").filter(|b| k == "Name" && !b.contains('.'))).collect();
        for b in bases {
            let Some(tag) = file(&format!("GameSystems/BaseManagement/{b}")).and_then(|d| props(&d, false)).ok().and_then(|ps| location_tag(&ps)) else { continue };
            for s in m.sites.iter_mut().filter(|s| s.name.en.is_empty() && s.tags.contains(&tag)) { s.name = name(format!("Dayton.BaseSettings.{b}"), "Name"); }
        }
    }
    let parsed = |p: &str| file(p).and_then(|d| props(&d, false)).ok();
    m.homes = homes::read(&props(&file("maps/MapList/DaytonMapList")?, false)?, at, &parsed, &name);
    let list = format!("Dayton.DaytonMapList.DaytonMapList.Maps.{at}");
    (m.name, m.about, m.feature) = (name(list.clone(), "DisplayName"), name(list.clone(), "Description"), name(format!("{list}.ExclusiveList.0"), "Feature"));
    // the map of the Heartland mode has no title in the list: the title of the mode
    if m.name.en.is_empty() && archetype.eq_ignore_ascii_case("trumbull") { m.name = name("Dayton.UI.main_menu".into(), "ID_JUGG_HEARTLAND_MODE_NAME"); }
    m.land = bounds(m.tris.iter().filter(|t| t.color == 1));
    m.types = site_types(&props(&file("GameSystems/Sites/SiteTypesData")?, false)?, &loot_labels(&props(&file("UI/Map_BP")?, false)?));
    for (i, f) in ["ClaimedSiteSafeZoneRadius", "OutpostedSiteSafeZoneRadius"].iter().enumerate() { m.safe[i] = curve_start(&props(&file(&format!("GameSystems/Sites/{f}"))?, false)?); }
    m.link_regions();
    Ok(m)
}

impl Db {
    /// reader of game files for another thread
    pub fn files(&self) -> Files { let f = self.finder(); Box::new(move |p| f(p)) }
}

impl WorldMap {
    pub fn site(&self, guid: &str) -> Option<usize> { self.by_guid.get(guid).copied() }

    /// A region lists the GUIDs of all places in it.
    fn link_regions(&mut self) {
        let guids: HashMap<usize, &String> = self.by_guid.iter().map(|(g, i)| (*i, g)).collect();
        for (i, s) in self.sites.iter_mut().enumerate() {
            s.region = guids.get(&i).and_then(|g| self.regions.iter().position(|r| r.contains.contains(*g)));
        }
    }
}

fn props(d: &[u8], guids: bool) -> Result<Vec<Prop>, String> {
    uasset::GUIDS.with(|k| k.set(guids));
    let r = uasset::parse(d).map_err(|e| e.to_string());
    uasset::GUIDS.with(|k| k.set(false));
    r
}
fn text(v: &Val) -> &str { if let Val::Text(s) = v { s } else { "" } }
fn num(v: &Val) -> f32 { match v { Val::F32(x) => *x, Val::I32(x) => *x as f32, _ => 0.0 } }

/// "Sites[12].Boxes[0].Position.x" after `list` gives (12, "Boxes[0].Position.x")
fn item<'a>(path: &'a str, list: &str) -> Option<(usize, &'a str)> {
    let (n, field) = path.split_once(list)?.1.strip_prefix('[')?.split_once(']')?;
    Some((n.parse().ok()?, field.trim_start_matches('.')))
}

/// tag of the place a base stands on (some bases have their name only in the base settings)
fn location_tag(ps: &[Prop]) -> Option<String> { ps.iter().find(|p| p.path.ends_with("_C.LocationTag")).map(|p| text(&p.val).to_string()) }

/// (asset path, index in the list) of a map
fn map_entry(ps: &[Prop], archetype: &str) -> Option<(String, usize)> {
    let field = |p: &'_ Prop, f: &str| item(&p.path, ".Maps").filter(|x| x.1 == f).map(|x| x.0);
    let at = ps.iter().find_map(|p| field(p, "MapId").filter(|_| text(&p.val).eq_ignore_ascii_case(archetype)))?;
    let path = ps.iter().find(|p| field(p, "MapAssetPath") == Some(at))?;
    Some((text(&path.val).to_string(), at))
}

/// names of places and maps: (namespace, key) -> text
fn map_texts(locres: &[u8]) -> HashMap<(String, String), String> {
    texts_of(locres, |ns| ns.starts_with("Dayton.Location.") || ns.starts_with("Dayton.DaytonMapList.") || ns.starts_with("Dayton.BaseSettings.") || ns == "Dayton.UI.main_menu")
}

/// Triangles of all layers. The files repeat many triangles and have empty ones: each is kept once.
fn terrain(d: &[u8]) -> Result<Vec<Tri>, String> {
    let ps = props(d, false)?;
    let mut points: HashMap<&str, Vec<P2>> = HashMap::new();
    let mut index: HashMap<&str, Vec<u32>> = HashMap::new();
    for p in &ps {
        let mut w = p.path.splitn(4, '.');
        let (Some(layer), Some(rest)) = (w.nth(1), w.next()) else { continue };
        let Some(open) = p.path.rfind('[') else { continue };
        if let Val::I32(n) = p.val { if rest.starts_with("Indices[") { index.entry(layer).or_default().push(n as u32); } continue; }
        let (Some(i), Some(axis)) = (p.path[open + 1..].split(']').next().and_then(|n| n.parse::<usize>().ok()), p.path.rsplit('.').next()) else { continue };
        let v = points.entry(layer).or_default();
        if v.len() <= i { v.resize(i + 1, [0.0; 2]); }
        match axis { "x" => v[i][0] = num(&p.val), "y" => v[i][1] = num(&p.val), _ => {} }
    }
    let mut out = vec![];
    for (layer, color) in LAYERS {
        let (Some(v), Some(ix)) = (points.get(layer), index.get(layer)) else { continue };
        let mut seen = HashSet::new();
        for t in ix.chunks_exact(3) {
            let mut key = [t[0], t[1], t[2]];
            key.sort();
            if !seen.insert(key) { continue; }
            let Some(p) = t.iter().map(|i| v.get(*i as usize).copied()).collect::<Option<Vec<P2>>>() else { continue };
            if double_area(&p).abs() > 1.0 { out.push(Tri { p: [p[0], p[1], p[2]], color }); }
        }
    }
    if out.is_empty() { Err("no terrain in the map file".into()) } else { Ok(out) }
}

/// The terrain is drawn around the actor MapUIInfo_BP of the level; its box has the position. No position = zero.
fn terrain_origin(level: &[u8]) -> Result<P2, String> {
    let ps = props(level, false)?;
    let root = ps.iter().find(|p| p.path.contains(":MapUIInfo_BP_C.RootComponent")).map(|p| text(&p.val)).ok_or("no map info in the level")?;
    let axis = |a: &str| { let end = format!("{root}:BoxComponent.RelativeLocation.{a}"); ps.iter().find(|p| p.path == end).map_or(0.0, |p| num(&p.val)) };
    Ok([axis("x"), axis("y")])
}

fn double_area(p: &[P2]) -> f32 { (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]) }
fn bounds<'a>(t: impl Iterator<Item = &'a Tri>) -> [P2; 2] {
    t.flat_map(|t| t.p).fold([[f32::MAX; 2], [f32::MIN; 2]], |[a, b], p| [[a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]])
}

#[derive(Default, Clone, Copy)]
struct BoxOf { pos: P2, half: P2, turn: f32, z: P2 }
impl BoxOf {
    /// Rotation is stored pitch, yaw, roll: only the yaw turns the box on the map.
    fn take(&mut self, field: &str, v: f32) {
        match field {
            "Position.x" => self.pos[0] = v, "Position.y" => self.pos[1] = v,
            "Extent.x" => self.half[0] = v, "Extent.y" => self.half[1] = v,
            "Rotation.y" => self.turn = v.to_radians(),
            "Position.z" => self.z[0] = v, "Extent.z" => self.z[1] = v, _ => {}
        }
    }
    fn corners(&self) -> [P2; 4] {
        let (s, c) = self.turn.sin_cos();
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[a, b]: P2| {
            let (x, y) = (a * self.half[0], b * self.half[1]);
            [self.pos[0] + x * c - y * s, self.pos[1] + x * s + y * c]
        })
    }
}

/// places and regions of the Tags file
fn places(d: &[u8]) -> Result<WorldMap, String> {
    let ps = props(d, true)?;
    let mut m = WorldMap::default();
    let (mut site_box, mut region_box) = (vec![], vec![]);
    for p in &ps {
        if let Some((i, field)) = item(&p.path, ".Database.Sites") {
            if m.sites.len() <= i { m.sites.resize_with(i + 1, Site::default); site_box.resize(i + 1, BoxOf::default()); }
            match field {
                "SiteType" => m.sites[i].kind = text(&p.val).to_string(),
                "Guid" => { m.by_guid.insert(text(&p.val).to_string(), i); }
                f if f.starts_with("Tags[") => m.sites[i].tags.push(text(&p.val).to_string()),
                f => if let Some(b) = f.strip_prefix("Boxes[0].") { site_box[i].take(b, num(&p.val)) },
            }
        } else if let Some((i, field)) = item(&p.path, ".Database.Regions") {
            if m.regions.len() <= i { m.regions.resize_with(i + 1, Region::default); region_box.resize(i + 1, BoxOf::default()); }
            match field {
                "Guid" => m.regions[i].name.en = text(&p.val).to_string(),
                f if f.starts_with("Contains[") => { m.regions[i].contains.insert(text(&p.val).to_string()); }
                f => if let Some(b) = f.strip_prefix("Boxes[0].") { region_box[i].take(b, num(&p.val)) },
            }
        }
    }
    for (s, b) in m.sites.iter_mut().zip(&site_box) { (s.pos, s.corners, s.ground, s.yaw) = (b.pos, b.corners(), b.z[0] - b.z[1], b.turn.to_degrees()); }
    for (r, b) in m.regions.iter_mut().zip(&region_box) { r.pos = b.pos; }
    Ok(m)
}

/// Map_BP.ResourceTypeIcons: which loot type the game shows with which icon
fn loot_labels(ps: &[Prop]) -> HashMap<String, &'static str> {
    let mut quota = HashMap::new();
    let mut out = HashMap::new();
    for p in ps {
        match item(&p.path, ".ResourceTypeIcons") {
            Some((i, "QuotaType")) => { quota.insert(i, text(&p.val).to_string()); }
            Some((i, "ResourceIconLabel")) => if let (Some(q), Some(l)) = (quota.remove(&i), loot_ru(text(&p.val))) { out.insert(q, l); },
            _ => {}
        }
    }
    out
}
fn loot_ru(label: &str) -> Option<&'static str> {
    Some(match label { "ammo" => "Патроны", "fuel" => "Топливо", "materials" => "Материалы", "meds" => "Медикаменты", "food" => "Еда", "crafting" => "Для крафта", _ => return None })
}

fn site_types(ps: &[Prop], labels: &HashMap<String, &'static str>) -> HashMap<String, SiteType> {
    let mut out: HashMap<String, SiteType> = HashMap::new();
    for p in ps {
        let Some((row, field)) = p.path.split_once(".[").and_then(|x| x.1.split_once("].")) else { continue };
        let t = out.entry(row.to_string()).or_default();
        if field == "OutpostFacilityV2" { t.outpost = text(&p.val).to_string(); }
        else if let Some(l) = field.ends_with("_QuotaType").then(|| labels.get(text(&p.val))).flatten() { if !t.loot.contains(l) { t.loot.push(l); } }
    }
    out
}
fn curve_start(ps: &[Prop]) -> f32 { ps.iter().find(|p| p.path.ends_with("Keys[0].value")).map_or(0.0, |p| num(&p.val)) }

#[cfg(test)]
#[path = "worldmap_tests.rs"]
mod tests;
