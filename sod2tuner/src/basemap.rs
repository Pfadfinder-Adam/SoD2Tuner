//! Data for the base plan in tab «Места базы»: bases and their slots (data prefab GameSystems/BaseManagement/*_prefab),
//! outlines (art prefab, layout::outlines), and the map (umap) that holds the slot actors of each base.
//! The slot actors are found once by a scan of the game paks (maps/*.umap whose header names the base prefab and a
//! slot class); the result is kept in base_maps.txt ("data short<TAB>map package<TAB>actor<TAB>slot ID").
//! All positions are in the base prefab frame (FacilitySlotResources[i].Transform = slot actor RelativeLocation).
use crate::{layout, Data};
use sod2pak::uasset::{Prop, Val};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Slot { pub id: String, pub ui: String, pub title: String, pub large: bool, pub indoor: bool, pub builtin: bool, pub pos: [f32; 3], pub yaw: f32 }
#[derive(Clone, Debug)]
pub struct Base { pub short: String, pub title: String, pub slots: Vec<Slot>, pub boxes: Vec<([f32; 5], u8)> }
/// one slot actor in a map: (data prefab short, map package "/Game/...", actor name, slot ID)
pub type Row = (String, String, String, String);

fn txt(v: &Val) -> String { if let Val::Text(s) = v { s.clone() } else { String::new() } }
fn yaw_of(q: [f32; 4]) -> f32 { let [x, y, z, w] = q; (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)).to_degrees() }

/// FacilitySlotResources elements with all fields the plan needs, by index.
pub fn slots(props: &[Prop]) -> Vec<Slot> {
    let mut m: BTreeMap<usize, (Slot, [f32; 4])> = BTreeMap::new();
    for p in props {
        let Some(k) = p.path.find("FacilitySlotResources[") else { continue };
        let r = &p.path[k + 22..];
        let Some(e) = r.find(']') else { continue };
        let Ok(i) = r[..e].parse::<usize>() else { continue };
        let f = &r[e + 1..];
        let (s, q) = m.entry(i).or_insert_with(|| (Slot::default(), [0.0, 0.0, 0.0, 1.0]));
        let fv = if let Val::F32(x) = p.val { x } else { 0.0 };
        match f {
            ".ID" => s.id = txt(&p.val),
            ".UIName" => s.ui = txt(&p.val),
            ".DisplayName" => s.title = txt(&p.val),
            ".Size" => s.large = txt(&p.val).contains("Large"),
            ".ShelterType" => s.indoor = txt(&p.val).contains("Indoor"),
            ".Transform.Translation.x" => s.pos[0] = fv,
            ".Transform.Translation.y" => s.pos[1] = fv,
            ".Transform.Translation.z" => s.pos[2] = fv,
            ".Transform.Rotation.r" => q[0] = fv,
            ".Transform.Rotation.g" => q[1] = fv,
            ".Transform.Rotation.b" => q[2] = fv,
            ".Transform.Rotation.a" => q[3] = fv,
            _ => if f.starts_with(".Builtins[") { s.builtin = true; },
        }
    }
    m.into_values().map(|(mut s, q)| { s.yaw = yaw_of(q); s }).collect()
}

/// Player bases: data prefabs with slots, with their title and outlines.
pub fn bases(d: &Data) -> Vec<Base> {
    let mut v = vec![];
    for a in &d.assets {
        if !(a.short.starts_with("GameSystems/BaseManagement/") && a.short.contains("_prefab")) { continue; }
        let sl = slots(&a.props);
        if sl.is_empty() { continue; }
        let title = a.props.iter().find(|p| p.path.ends_with("_C.DisplayName") && !p.path.contains('[')).map(|p| txt(&p.val)).filter(|s| !s.is_empty())
            .unwrap_or_else(|| stem(&a.short).to_string());
        v.push(Base { short: a.short.clone(), title, slots: sl, boxes: layout::outlines(d, &a.short) });
    }
    v.sort_by(|a, b| a.title.cmp(&b.title));
    v
}

pub fn stem(short: &str) -> &str { short.rsplit('/').next().unwrap_or(short).trim_end_matches(".uasset") }
fn cache_path() -> PathBuf { layout::dir_path().join("base_maps.txt") }
pub fn read_cache() -> Option<Vec<Row>> {
    let s = fs::read_to_string(cache_path()).ok()?;
    Some(s.lines().filter_map(|l| { let w: Vec<&str> = l.split('\t').collect(); (w.len() == 4).then(|| (w[0].into(), w[1].into(), w[2].into(), w[3].into())) }).collect())
}
fn write_cache(v: &[Row]) {
    let _ = fs::create_dir_all(layout::dir_path());
    let s: String = v.iter().map(|r| format!("{}\t{}\t{}\t{}\n", r.0, r.1, r.2, r.3)).collect();
    let _ = fs::write(cache_path(), s);
}

/// Scan the game paks: every maps/*.umap whose header names a base prefab gets its slot actors listed.
/// `want`: (data short, slot IDs) of the bases. Writes base_maps.txt.
pub fn scan(gp: &str, want: &[(String, Vec<String>)]) -> Result<Vec<Row>, String> {
    let mut rows = vec![];
    for (p, e) in map_files(gp)?.values() {
        let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
        let Some(h) = map_header(&mut f, e) else { continue };
        let hit = bases_named(&h, want);
        if hit.is_empty() { continue; }
        let Ok(d) = sod2pak::read(&mut f, e) else { continue };
        let pkg = format!("/Game/{}", e.name.trim_start_matches("StateOfDecay2/Content/").trim_end_matches(".umap"));
        for (actor, id) in slot_actors(&d) {
            let owners = hit.iter().map(|&bi| &want[bi]).filter(|w| w.1.contains(&id));
            rows.extend(owners.map(|w| (w.0.clone(), pkg.clone(), actor.clone(), id.clone())));
        }
    }
    keep_best_map(&mut rows, want);
    write_cache(&rows);
    Ok(rows)
}

/// Every map of the game: lower-case pak path -> (pak, entry), the last pak wins.
fn map_files(gp: &str) -> Result<BTreeMap<String, (PathBuf, sod2pak::E)>, String> {
    let mut last = BTreeMap::new();
    for p in crate::pak_files(gp).map_err(|e| e.to_string())? {
        let mut f = fs::File::open(&p).map_err(|e| e.to_string())?;
        let Ok((_, es)) = sod2pak::index(&mut f) else { continue };
        let is_map = |e: &sod2pak::E| e.name.starts_with("StateOfDecay2/Content/maps/") && e.name.ends_with(".umap");
        last.extend(es.into_iter().filter(is_map).map(|e| (e.name.to_lowercase(), (p.clone(), e))));
    }
    Ok(last)
}

/// The header of a map with slot actors (the rest of the file is large and not read yet).
fn map_header(f: &mut fs::File, e: &sod2pak::E) -> Option<Vec<u8>> {
    let h = sod2pak::read_head(f, e, 65536).ok()?;
    let at = sod2pak::clone::summary(&h).ok()?.total_header;
    let total = i32::from_le_bytes(h.get(at..at + 4)?.try_into().ok()?).max(0) as u64;
    let h = sod2pak::read_head(f, e, total).ok()?;
    has(&h, b"FacilitySlotBp_C").then_some(h)
}

fn has(h: &[u8], n: &[u8]) -> bool { h.windows(n.len()).any(|w| w == n) }

/// Which bases of `want` the header names. Exact name "/<stem>\0" first: "Player_Base_Truckstop_01_prefab" is also inside other names.
fn bases_named(h: &[u8], want: &[(String, Vec<String>)]) -> Vec<usize> {
    let find = |name: &dyn Fn(&str) -> String| -> Vec<usize> { (0..want.len()).filter(|&i| has(h, name(stem(&want[i].0)).as_bytes())).collect() };
    let exact = find(&|s| format!("/{s}\0"));
    if exact.is_empty() { find(&|s| s.to_string()) } else { exact }
}

/// (actor, slot ID) of every slot actor in a map.
fn slot_actors(d: &[u8]) -> Vec<(String, String)> {
    let Ok(pk) = sod2pak::clone::Pkg::read(d) else { return vec![] };
    let is_slot = |c: String| c == "SmallFacilitySlotBp_C" || c == "LargeFacilitySlotBp_C";
    let actors = pk.exports.iter().filter(|x| is_slot(pk.obj(x.class))).map(|x| pk.ename(x));
    actors.filter_map(|a| sod2pak::clone::actor_info(d, &a).ok().map(|(id, _, _)| (a, id))).collect()
}

/// Two bases can share slot IDs (one base copied in two maps): each base keeps only the map with most of its slots.
fn keep_best_map(rows: &mut Vec<Row>, want: &[(String, Vec<String>)]) {
    let mut best: BTreeMap<String, String> = BTreeMap::new();
    for w in want {
        let mut per: BTreeMap<&str, usize> = BTreeMap::new();
        for r in rows.iter().filter(|r| r.0 == w.0) { *per.entry(r.1.as_str()).or_default() += 1; }
        if let Some((m, _)) = per.into_iter().max_by_key(|x| x.1) { best.insert(w.0.clone(), m.to_string()); }
    }
    rows.retain(|r| best.get(&r.0).is_some_and(|m| *m == r.1));
}

/// Source slot actor for a new slot of this size in this base: a slot without built-in facility (its element is
/// copied, built-ins too), same shelter type when there is one. Returns (actor, map package, source slot).
pub fn source<'a>(b: &'a Base, rows: &[Row], large: bool, indoor: Option<bool>) -> Option<(String, String, &'a Slot)> {
    let mut best: Option<(u8, String, String, &Slot)> = None;
    for r in rows.iter().filter(|r| r.0 == b.short) {
        let Some(s) = b.slots.iter().find(|s| s.id == r.3) else { continue };
        if s.large != large || s.builtin { continue; }
        let score = match indoor { Some(i) if i == s.indoor => 0, None if !s.indoor => 0, _ => 1 };
        if best.as_ref().is_none_or(|x| score < x.0) { best = Some((score, r.2.clone(), r.1.clone(), s)); }
    }
    best.map(|x| (x.1, x.2, x.3))
}

/// For every newslots.txt line: (index of its base in `bases`, name of its actor in the pak), by the rule of
/// layout::apply_new (base = the one that has the source slot ID; FName number 1000 + new index).
pub fn new_info(bases: &[Base], rows: &[Row], news: &[layout::New]) -> Vec<Option<(usize, String)>> {
    let mut count: BTreeMap<usize, usize> = BTreeMap::new();
    let mut made: Vec<(String, String, usize)> = vec![]; // (map, clone name, base)
    let mut v = vec![];
    for n in news {
        let bi = made.iter().find(|m| m.0 == n.pkg && m.1 == n.actor).map(|m| m.2)
            .or_else(|| rows.iter().find(|r| r.1 == n.pkg && r.2 == n.actor).and_then(|r| bases.iter().position(|b| b.short == r.0)));
        let Some(bi) = bi else { v.push(None); continue };
        let c = count.entry(bi).or_insert(bases[bi].slots.len());
        let cn = layout::clone_name(&n.actor, 1000 + *c as i32);
        *c += 1;
        made.push((n.pkg.clone(), cn.clone(), bi));
        v.push(Some((bi, cn)));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaw() {
        assert!((yaw_of(layout::quat(0.0, 90.0, 0.0)) - 90.0).abs() < 0.01);
        assert!((yaw_of(layout::quat(0.0, -45.0, 0.0)) + 45.0).abs() < 0.01);
    }
}
