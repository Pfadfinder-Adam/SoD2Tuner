//! Base slot layout from the in-game editor (tunernative DLL writes layout.txt) and new slots (newslots.txt).
//! layout.txt line: "ox oy oz nx ny nz pitch yaw roll name map". o = original slot translation in the base prefab.
//! The base prefab asset GameSystems/BaseManagement/*_prefab.uasset holds FacilitySlotResources[i].Transform;
//! a slot whose Translation matches o (within 1 unit) gets Translation = n and Rotation = quat(pitch,yaw,roll).
//! newslots.txt line: "actor map nx ny nz pitch yaw roll [in|out]": a copy of slot actor `actor` (map package `map`) at n;
//! optional last word = shelter type of the new slot (Indoor / Outdoor), else the source slot's.
//! A copy = the actor with its components cloned in the map + one more FacilitySlotResources element (copy of the
//! source slot, ID with FName number = new index + 1) + one more button in the base menu (base_layouts).
use crate::Data;
use sod2pak::uasset::{header, parse, Prop, Val};
use std::collections::BTreeMap;

fn dir() -> String { std::env::var("LOCALAPPDATA").map(|l| format!(r"{l}\StateOfDecay2\Saved\SoD2Tuner")).unwrap_or_default() }
pub fn dir_path() -> std::path::PathBuf { std::path::PathBuf::from(dir()) }
pub fn path() -> String { format!(r"{}\layout.txt", dir()) }
pub fn new_path() -> String { format!(r"{}\newslots.txt", dir()) }

/// GameSystems/BaseManagement/*_prefab (FacilitySlotResources: data) and Art/Prefabs/Bases/*_prefab* (FacilitySlotPlacements:
/// the placement the game spawns the slot actors from; a test showed the data asset alone does not move slots).
pub fn is_prefab(short: &str) -> bool {
    (short.starts_with("GameSystems/BaseManagement/") || short.starts_with("Art/Prefabs/Bases/")) && short.contains("_prefab") && short.ends_with(".uasset")
}

/// o = original relative translation, n = new translation + pitch yaw roll, pkg = map package of the slot actor
pub struct Line { pub o: [f32; 3], pub n: [f32; 6], pub name: String, pub pkg: Option<String> }
pub fn read() -> Vec<Line> {
    std::fs::read_to_string(path()).unwrap_or_default().lines().filter_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        let f: Vec<f32> = w.iter().take(9).filter_map(|x| x.parse().ok()).collect();
        (f.len() == 9).then(|| Line { o: [f[0], f[1], f[2]], n: [f[3], f[4], f[5], f[6], f[7], f[8]], name: w.get(9).unwrap_or(&"").to_string(), pkg: w.get(10).map(|s| s.to_string()) })
    }).collect()
}
pub fn save(v: &[Line]) -> std::io::Result<()> {
    let s: String = v.iter().map(|l| format!("{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {} {}\n", l.o[0], l.o[1], l.o[2], l.n[0], l.n[1], l.n[2], l.n[3], l.n[4], l.n[5], l.name, l.pkg.clone().unwrap_or_default())).collect();
    std::fs::write(path(), s)
}

/// a new slot: copy of slot actor `actor` in map package `pkg`, placed at n (translation + pitch yaw roll).
/// dead = deleted in game (line starts with "#del "): its FacilitySlotResources element stays (keeps the index, so the
/// IDs of later new slots and their buildings in the save do not shift), but no actor and no menu button.
pub struct New { pub actor: String, pub pkg: String, pub n: [f32; 6], pub shelter: Option<bool>, pub dead: bool }
pub const DEAD: &str = "#del ";
pub fn parse_new(l: &str) -> Option<New> {
    let (dead, l) = match l.strip_prefix(DEAD) { Some(r) => (true, r), None => (false, l) };
    let w: Vec<&str> = l.split_whitespace().collect();
    if w.len() < 8 { return None; }
    let f: Vec<f32> = w[2..8].iter().filter_map(|x| x.parse().ok()).collect();
    let shelter = match w.get(8).copied() { Some("in") => Some(true), Some("out") => Some(false), _ => None };
    (f.len() == 6).then(|| New { actor: w[0].into(), pkg: w[1].into(), n: [f[0], f[1], f[2], f[3], f[4], f[5]], shelter, dead })
}
pub fn read_new() -> Vec<New> {
    std::fs::read_to_string(new_path()).unwrap_or_default().lines().filter_map(parse_new).collect()
}
pub fn save_new(v: &[New]) -> std::io::Result<()> {
    let _ = std::fs::create_dir_all(dir());
    let s: String = v.iter().map(|l| format!("{}{} {} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3}{}\n", if l.dead { DEAD } else { "" }, l.actor, l.pkg, l.n[0], l.n[1], l.n[2], l.n[3], l.n[4], l.n[5], match l.shelter { Some(true) => " in", Some(false) => " out", None => "" })).collect();
    std::fs::write(new_path(), s)
}
/// no moved and no new slots at all
pub fn nothing_listed() -> bool { read().is_empty() && read_new().is_empty() }
/// newslots_map.txt, written with the layout pak: "line actor map" = newslots.txt line index -> name of its slot actor
/// in the pak (the tunernative DLL reads it: Del in the in-game editor marks that line dead).
pub fn map_path() -> String { format!(r"{}\newslots_map.txt", dir()) }
/// name of the copy of `actor` made with FName number `num` ("SmallFacilitySlotBp_C_0", 1018 -> "SmallFacilitySlotBp_C_1017")
pub fn clone_name(actor: &str, num: i32) -> String {
    let base = match actor.rsplit_once('_') { Some((b, d)) if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) && (d == "0" || !d.starts_with('0')) => b, _ => actor };
    format!("{base}_{}", num - 1)
}

pub fn map_pak(pkg: &str) -> Option<String> { pkg.strip_prefix("/Game/").map(|p| format!("StateOfDecay2/Content/{p}.umap")) }

/// Map packages named in layout.txt and newslots.txt, as pak paths.
pub fn maps() -> Vec<String> {
    let mut v: Vec<String> = read().iter().filter_map(|l| l.pkg.as_deref().and_then(map_pak)).chain(read_new().iter().filter_map(|n| map_pak(&n.pkg))).collect();
    v.sort(); v.dedup(); v
}

fn near(a: f32, b: f32) -> bool { (a - b).abs() < 1.0 }
/// a slot of the game at `at` is the one of a line with the old place `o`. The heights of two slots differ between the
/// map and the prefab (Fire Station large 2: 10.8 cm, Sawmill large 5: 8 cm)
pub fn same_place(at: [f32; 3], o: [f32; 3]) -> bool { near(at[0], o[0]) && near(at[1], o[1]) && (at[2] - o[2]).abs() < 20.0 }

/// Which lines of layout.txt: moves of the game's slots, or moves of our new slots (made in the game with F8)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Of { Game, New }
impl Line {
    /// copies have FName numbers from 1000 (apply_new), slot actors of the game do not (base_maps.txt)
    fn of(&self) -> Of { if self.name.rsplit_once('_').and_then(|x| x.1.parse::<u32>().ok()).is_some_and(|n| n >= 1000) { Of::New } else { Of::Game } }
}
fn read_of(of: Of) -> Vec<Line> { read().into_iter().filter(|l| l.of() == of).collect() }
/// Map packages of these lines, as pak paths.
pub fn maps_of(of: Of) -> Vec<String> {
    let mut v: Vec<String> = read_of(of).iter().filter_map(|l| l.pkg.as_deref().and_then(map_pak)).collect();
    v.sort(); v.dedup(); v
}
/// Names of the prefabs a line may change: its own base. Other bases can have a slot at the same place (Suburban Home
/// and Suburban Home 03). Empty = not known, every prefab.
fn own_prefabs(rows: &[crate::basemap::Row], l: &Line) -> Vec<String> {
    let Some(pkg) = l.pkg.as_deref() else { return vec![] };
    let of_map: Vec<_> = rows.iter().filter(|r| r.1 == pkg).collect();
    let named: Vec<_> = of_map.iter().copied().filter(|r| r.2 == l.name).collect();
    let mut v: Vec<String> = if named.is_empty() { of_map } else { named }.iter().map(|r| crate::basemap::stem(&r.0).to_lowercase()).collect();
    v.sort(); v.dedup(); v
}

/// The slot actors of a base are placed in the map (umap): their root SceneComponent has RelativeLocation
/// (relative to the base "Prefab" component) and, when not zero, RelativeRotation right after it.
/// Patches the lines of this map. A missing RelativeRotation is inserted: the export is copied to the end of the
/// file (before the closing package tag) with the new property, and its export entry points there.
/// Returns (new bytes, moved slots, lines of this map without exactly one match).
pub fn apply_map(pak_path: &str, d: &[u8], of: Of) -> Result<(Vec<u8>, usize, usize), String> {
    let lines: Vec<Line> = read_of(of).into_iter().filter(|l| l.pkg.as_ref().and_then(|p| p.strip_prefix("/Game/")).map(|p| format!("StateOfDecay2/Content/{p}.umap")).as_deref() == Some(pak_path)).collect();
    let props = parse(d).map_err(|e| e.to_string())?;
    let h = header(d).map_err(|e| e.to_string())?;
    let f = |i: usize| if let Val::F32(x) = props[i].val { Some(x) } else { None };
    let mut out = d.to_vec();
    let put = |b: &mut Vec<u8>, o: usize, v: f32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    let mut inserts: Vec<(usize, [f32; 3])> = vec![]; // (file offset to insert at, rotator)
    let (mut ok, mut bad) = (0, 0);
    for l in &lines {
        let hits: Vec<usize> = (0..props.len().saturating_sub(2)).filter(|&i| {
            props[i].path.ends_with(":SceneComponent.RelativeLocation.x") && props[i + 1].path.ends_with(".RelativeLocation.y") && props[i + 2].path.ends_with(".RelativeLocation.z")
                && matches!((f(i), f(i + 1), f(i + 2)), (Some(x), Some(y), Some(z)) if same_place([x, y, z], l.o))
        }).collect();
        if hits.len() != 1 { bad += 1; continue; }
        let i = hits[0];
        for k in 0..3 { put(&mut out, props[i + k].off, l.n[k]); }
        let rot = props.get(i + 3).is_some_and(|p| p.path.ends_with(":SceneComponent.RelativeRotation.x"));
        let r = [l.n[3], l.n[4], l.n[5]];
        if rot { for k in 0..3 { put(&mut out, props[i + 3 + k].off, r[k]); } }
        else if r.iter().any(|x| x.abs() > 0.01) { inserts.push((props[i + 2].off + 4, r)); }
        ok += 1;
    }
    if inserts.is_empty() { return Ok((out, ok, bad)); }
    // tagged property: Name, Type, Size, ArrayIndex, StructName, StructGuid(16), HasPropertyGuid(1), Pitch Yaw Roll
    let ni = |n: &str| h.names.iter().position(|x| x == n).map(|i| i as i32).ok_or(format!("name {n} not in map"));
    let (n_rr, n_sp, n_rot) = (ni("RelativeRotation")?, ni("StructProperty")?, ni("Rotator")?);
    let tail = out.split_off(out.len() - 4); // closing package tag
    if u32::from_le_bytes(tail[..].try_into().unwrap()) != 0x9E2A83C1 { return Err("no package tag at file end".into()); }
    for (at, r) in inserts {
        let (e, size, off) = *h.exports.iter().find(|x| x.2 <= at && at <= x.2 + x.1).ok_or("offset outside exports")?;
        let mut tag: Vec<u8> = vec![];
        for v in [n_rr, 0, n_sp, 0, 12, 0, n_rot, 0] { tag.extend(v.to_le_bytes()); }
        tag.extend([0u8; 17]);
        for v in r { tag.extend(v.to_le_bytes()); }
        let mut ex = out[off..off + size].to_vec();
        ex.splice(at - off..at - off, tag.iter().copied());
        let new_off = out.len();
        out.extend(&ex);
        out[e + 24..e + 28].copy_from_slice(&(ex.len() as i32).to_le_bytes());
        out[e + 28..e + 32].copy_from_slice(&(new_off as i32).to_le_bytes());
    }
    out.extend(tail);
    Ok((out, ok, bad))
}


/// UE4 FRotator -> FQuat (degrees), returns x,y,z,w
pub fn quat(pitch: f32, yaw: f32, roll: f32) -> [f32; 4] {
    let h = std::f32::consts::PI / 360.0;
    let (sp, cp) = (pitch * h).sin_cos(); let (sy, cy) = (yaw * h).sin_cos(); let (sr, cr) = (roll * h).sin_cos();
    [cr * sp * sy - sr * cp * cy, -cr * sp * cy - sr * cp * sy, cr * cp * sy - sr * sp * cy, cr * cp * cy + sr * sp * sy]
}

/// slot -> field -> prop index, e.g. "...FacilitySlotResources[3]" -> "Translation.x" -> 17
fn slots(props: &[Prop]) -> BTreeMap<String, BTreeMap<String, usize>> {
    let mut m: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for (i, p) in props.iter().enumerate() {
        let Some(k) = p.path.find(".Transform.") else { continue };
        if !(p.path[..k].contains("FacilitySlotResources[") || p.path[..k].contains("FacilitySlotPlacements[")) || !matches!(p.val, Val::F32(_)) { continue; }
        m.entry(p.path[..k].to_string()).or_default().insert(p.path[k + 11..].to_string(), i);
    }
    m
}

fn cur<'a>(d: &'a Data, out: &'a BTreeMap<usize, Vec<u8>>, ai: usize) -> &'a [u8] { out.get(&ai).map(|b| &b[..]).unwrap_or(&d.assets[ai].bytes) }

/// One slot of a prefab: field ("Translation.x") -> property index.
type SlotFields = BTreeMap<String, usize>;

/// Patches matching slots into `out` (on top of earlier changes there). Returns (moved slots, lines without a unique match).
pub fn apply(d: &Data, out: &mut BTreeMap<usize, Vec<u8>>, of: Of) -> (usize, usize) {
    let lines = read_of(of);
    if lines.is_empty() { return (0, 0); }
    let rows = crate::basemap::read_cache().unwrap_or_default();
    let own: Vec<Vec<String>> = lines.iter().map(|l| own_prefabs(&rows, l)).collect();
    let mut hits: Vec<Vec<(usize, SlotFields)>> = lines.iter().map(|_| vec![]).collect();
    let mut props: BTreeMap<usize, Vec<Prop>> = BTreeMap::new();
    for (ai, a) in d.assets.iter().enumerate().filter(|(_, a)| is_prefab(&a.short)) {
        let pr = if out.contains_key(&ai) { parse(cur(d, out, ai)).unwrap_or_default() } else { a.props.clone() };
        let name = crate::basemap::stem(&a.short).to_lowercase();
        for (li, f) in slots_of_lines(&pr, &lines) { if own[li].is_empty() || own[li].contains(&name) { hits[li].push((ai, f)); } }
        props.insert(ai, pr);
    }
    let (mut ok, mut bad) = (0, 0);
    for (l, h) in lines.iter().zip(hits) {
        // every matching asset must match once (data + placement asset of the same base)
        let mut assets: Vec<usize> = h.iter().map(|x| x.0).collect();
        assets.dedup();
        if h.is_empty() || assets.len() != h.len() { bad += 1; continue; }
        for (ai, f) in &h {
            let b = out.entry(*ai).or_insert_with(|| d.assets[*ai].bytes.clone());
            move_slot(b, &props[ai], f, l);
        }
        ok += 1;
    }
    (ok, bad)
}

/// The slots of one prefab that stand where a line of layout.txt says: (line, slot).
fn slots_of_lines(pr: &[Prop], lines: &[Line]) -> Vec<(usize, SlotFields)> {
    let mut v = vec![];
    for (_, f) in slots(pr) {
        let g = |k: &str| f.get(k).and_then(|&i| if let Val::F32(x) = pr[i].val { Some(x) } else { None });
        let (Some(x), Some(y), Some(z)) = (g("Translation.x"), g("Translation.y"), g("Translation.z")) else { continue };
        let here = |l: &Line| same_place([x, y, z], l.o);
        v.extend(lines.iter().enumerate().filter(|(_, l)| here(l)).map(|(li, _)| (li, f.clone())));
    }
    v
}

fn move_slot(b: &mut [u8], pr: &[Prop], f: &SlotFields, l: &Line) {
    let mut put = |k: &str, v: f32| if let Some(&i) = f.get(k) { let o = pr[i].off; b[o..o + 4].copy_from_slice(&v.to_le_bytes()); };
    for (k, v) in ["Translation.x", "Translation.y", "Translation.z"].into_iter().zip(l.n) { put(k, v); }
    let turn = ["Rotation.r", "Rotation.g", "Rotation.b", "Rotation.a"];
    if turn.iter().all(|k| f.contains_key(*k)) {
        for (k, v) in turn.into_iter().zip(quat(l.n[3], l.n[4], l.n[5])) { put(k, v); }
    }
}

fn txt(v: &Val) -> String { if let Val::Text(s) = v { s.clone() } else { String::new() } }
/// FacilitySlotResources elements of a BaseManagement prefab: index -> (ID, UIName, large, x, y)
pub fn slot_list(props: &[Prop]) -> BTreeMap<usize, (String, String, bool, f32, f32)> {
    let mut m: BTreeMap<usize, (String, String, bool, f32, f32)> = BTreeMap::new();
    for p in props {
        let Some(k) = p.path.find("FacilitySlotResources[") else { continue };
        let r = &p.path[k + 22..];
        let Some(e) = r.find(']') else { continue };
        let Ok(i) = r[..e].parse::<usize>() else { continue };
        let f = &r[e + 1..];
        let s = m.entry(i).or_default();
        match f {
            ".ID" => s.0 = txt(&p.val),
            ".UIName" => s.1 = txt(&p.val),
            ".Size" => s.2 = txt(&p.val).contains("Large"),
            ".Transform.Translation.x" => if let Val::F32(x) = p.val { s.3 = x },
            ".Transform.Translation.y" => if let Val::F32(x) = p.val { s.4 = x },
            _ => {}
        }
    }
    m
}
/// The game holds the slots of a base in a fixed array of 24 and does not check it: slot 25 writes over the outposts
/// (exe build 16535856, constructor 0x1409d6660). Removed slots ("#del") count too: their element stays.
pub const BASE_SLOTS_MAX: usize = 24;
/// The same with our DLL without limits (tools\tunernative idtable.rs).
pub const BASE_SLOTS_PATCHED: usize = 64;
/// How many slots a base may have in this game: 64 only when our DLL is in the game folder and its patch is on.
pub fn slots_max(game_paks: &str) -> usize {
    let win64 = std::path::Path::new(game_paks).join(r"..\..\Binaries\Win64");
    let dll = std::fs::read(win64.join("dwmapi.dll")).unwrap_or_default();
    let mark = b"base slots 24 -> 64";
    let patched = !win64.join("no_idtable.txt").exists() && dll.windows(mark.len()).any(|w| w == mark);
    if patched { BASE_SLOTS_PATCHED } else { BASE_SLOTS_MAX }
}
/// Buttons of new slots on the base screen: on when this file exists. Not checked in the game yet, so off at first.
pub fn menu_path() -> std::path::PathBuf { dir_path().join("menu_buttons.txt") }

fn is_data_prefab(short: &str) -> bool { short.starts_with("GameSystems/BaseManagement/") && short.contains("_prefab") }

/// New slots: clone actors into `maps` (pak path -> bytes, read from the game paks when missing), grow the base prefabs
/// in `out`. Returns the new buttons per prefab asset (new UIName, source UIName) and a report.
pub fn apply_new(d: &Data, out: &mut BTreeMap<usize, Vec<u8>>, maps: &mut BTreeMap<String, Vec<u8>>, max: usize, read_pak: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(BTreeMap<usize, Vec<(String, String)>>, Vec<String>), String> {
    let mut btn: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
    let mut rep = vec![];
    // clone name -> (its source actor, dead): a line whose source is a dead clone (not in the map) uses that clone's source
    let mut made: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut mapf = String::new();
    for (li, n0) in read_new().into_iter().enumerate() {
        let mut n = n0;
        while let Some(s) = made.get(&(n.pkg.clone(), n.actor.clone())) { if s == &n.actor { break; } n.actor = s.clone(); }
        let mp = map_pak(&n.pkg).ok_or(format!("bad map {}", n.pkg))?;
        if !maps.contains_key(&mp) { maps.insert(mp.clone(), read_pak(&mp)?); }
        let (id, _, _) = sod2pak::clone::actor_info(&maps[&mp], &n.actor).map_err(|e| e.to_string())?;
        // the base prefab that has this slot ID
        let mut found = None;
        for (ai, a) in d.assets.iter().enumerate() {
            if !is_data_prefab(&a.short) { continue; }
            let pr = parse(cur(d, out, ai)).map_err(|e| e.to_string())?;
            let sl = slot_list(&pr);
            if let Some((&i, _)) = sl.iter().find(|(_, s)| s.0 == id) { found = Some((ai, i, sl.len(), sl[&i].1.clone())); break; }
        }
        let (ai, src, count, src_ui) = found.ok_or(format!("slot {id} ({}) not in any base prefab", n.actor))?;
        if count >= max { return Err(crate::i18n::f("На базе {} больше {} мест, игра столько не держит. Убери лишние новые места.", &[&crate::basemap::stem(&d.assets[ai].short), &max])); }
        let grown = sod2pak::uasset::grow_array(cur(d, out, ai), "FacilitySlotResources", src, count + 1, 0xd1).map_err(|e| e.to_string())?;
        let pr = parse(&grown).map_err(|e| e.to_string())?;
        let mut b = grown.clone();
        let q = quat(n.n[3], n.n[4], n.n[5]);
        let key = format!("FacilitySlotResources[{count}].Transform.");
        for p in &pr {
            let Some(k) = p.path.find(&key) else { continue };
            let v = match &p.path[k + key.len()..] { "Translation.x" => n.n[0], "Translation.y" => n.n[1], "Translation.z" => n.n[2], "Rotation.r" => q[0], "Rotation.g" => q[1], "Rotation.b" => q[2], "Rotation.a" => q[3], _ => continue };
            b[p.off..p.off + 4].copy_from_slice(&v.to_le_bytes());
        }
        // shelter type chosen in the tuner: FName index of EFacilitySlotShelterType::Indoor/Outdoor (must be in the name table)
        if let Some(indoor) = n.shelter {
            let want = if indoor { "EFacilitySlotShelterType::Indoor" } else { "EFacilitySlotShelterType::Outdoor" };
            let h = header(&b).map_err(|e| e.to_string())?;
            let ni = h.names.iter().position(|x| x == want).ok_or(format!("{want} not in {} (base has no such slots)", d.assets[ai].short))?;
            let p = pr.iter().find(|p| p.path.ends_with(&format!("FacilitySlotResources[{count}].ShelterType"))).ok_or("no ShelterType")?;
            b[p.off..p.off + 4].copy_from_slice(&(ni as i32).to_le_bytes());
            b[p.off + 4..p.off + 8].copy_from_slice(&0i32.to_le_bytes());
        }
        let new_ui = slot_list(&pr).get(&count).map(|s| s.1.clone()).unwrap_or_default();
        out.insert(ai, b);
        let num = 1000 + count as i32;
        let cn = clone_name(&n.actor, num);
        if n.dead {
            // element kept (index), no actor, no button
            made.insert((n.pkg.clone(), cn.clone()), n.actor.clone());
            btn.entry(ai).or_default().push((new_ui.clone(), String::new())); // empty source = dead: menus() drops this button
            rep.push(format!("deleted slot {id} #{count} ({new_ui}) in {}: index kept, no actor", d.assets[ai].short));
            mapf += &format!("{li} - {}\n", n.pkg);
            continue;
        }
        let m = sod2pak::clone::clone_actor(&maps[&mp], &n.actor, num, count as i32 + 1, [n.n[0], n.n[1], n.n[2]], Some([n.n[3], n.n[4], n.n[5]])).map_err(|e| e.to_string())?;
        maps.insert(mp.clone(), m);
        btn.entry(ai).or_default().push((new_ui.clone(), src_ui));
        rep.push(format!("new slot {id} #{count} ({new_ui}) {cn} in {}", d.assets[ai].short));
        mapf += &format!("{li} {cn} {}\n", n.pkg);
    }
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(map_path(), mapf);
    Ok((btn, rep))
}

/// Base menu for every changed base prefab: buttons at the real slot positions, new buttons added.
pub fn menus(d: &Data, out: &BTreeMap<usize, Vec<u8>>, btn: &BTreeMap<usize, Vec<(String, String)>>) -> Vec<sod2pak::iggy::BaseMenu> {
    let mut v = vec![];
    for (&ai, b) in out {
        if !is_data_prefab(&d.assets[ai].short) { continue; }
        let Ok(pr) = parse(b) else { continue };
        let b = btn.get(&ai).cloned().unwrap_or_default();
        let dead: Vec<&String> = b.iter().filter(|x| x.1.is_empty()).map(|x| &x.0).collect();
        let slots = slot_list(&pr).into_values().filter(|s| !s.1.is_empty() && !dead.contains(&&s.1)).map(|s| (s.1, s.2, s.3, s.4)).collect();
        let new = b.iter().filter(|x| !x.1.is_empty()).cloned().collect();
        v.push(sod2pak::iggy::BaseMenu { slots, new, boxes: Vec::new() }); // outlines off: they crashed the base menu (iggy_w64.dll); fn outlines kept
    }
    v
}

/// Outlines from the base's art prefab (Art/Prefabs/Bases/<name>): buildings and building extensions (kind 0),
/// rooms (kind 1), and the base bounds around everything plus fence/wall meshes (kind 2). Volume half size = 100 x Scale3D.
#[allow(dead_code)]
pub fn outlines(d: &Data, data_short: &str) -> Vec<([f32; 5], u8)> {
    let art = data_short.replace("GameSystems/BaseManagement/", "Art/Prefabs/Bases/");
    let Some(a) = d.assets.iter().find(|a| a.short == art) else { return vec![] };
    let mut m: BTreeMap<(String, usize), [f32; 9]> = BTreeMap::new(); // tx ty r g b a sx sy z
    let mut pts: Vec<(f32, f32)> = vec![];
    for p in &a.props {
        let Val::F32(v) = p.val else { continue };
        let Some(k) = p.path.find("PrefabAsset.") else { continue };
        let r = &p.path[k + 12..];
        let Some(b) = r.find('[') else { continue };
        let Some(e) = r.find(']') else { continue };
        let (arr, Ok(i)) = (&r[..b], r[b + 1..e].parse::<usize>()) else { continue };
        let f = &r[e + 1..];
        let slot = match f { ".Transform.Translation.x" => 0, ".Transform.Translation.y" => 1, ".Transform.Rotation.r" => 2, ".Transform.Rotation.g" => 3, ".Transform.Rotation.b" => 4, ".Transform.Rotation.a" => 5, ".Transform.Scale3D.x" => 6, ".Transform.Scale3D.y" => 7, ".Transform.Translation.z" => 8, _ => continue };
        if arr == "MeshPlacements" { continue; }
        m.entry((arr.to_string(), i)).or_insert([0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0])[slot] = v;
    }
    // fence and wall meshes only widen the base bounds
    let mut mesh: BTreeMap<usize, (bool, f32, f32)> = BTreeMap::new();
    for p in &a.props {
        let Some(k) = p.path.find("PrefabAsset.MeshPlacements[") else { continue };
        let r = &p.path[k + 27..];
        let Some(e) = r.find(']') else { continue };
        let Ok(i) = r[..e].parse::<usize>() else { continue };
        let x = mesh.entry(i).or_insert((false, 0.0, 0.0));
        match (&r[e + 1..], &p.val) {
            (".Mesh", Val::Text(s)) => { let s = s.to_lowercase(); x.0 = s.contains("fence") || s.contains("wall") && !s.contains("sign") || s.contains("gate"); }
            (".Transform.Translation.x", Val::F32(v)) => x.1 = *v,
            (".Transform.Translation.y", Val::F32(v)) => x.2 = *v,
            _ => {}
        }
    }
    pts.extend(mesh.values().filter(|x| x.0).map(|x| (x.1, x.2)));
    let mut v = vec![];
    for ((arr, _), t) in &m {
        let kind = match arr.as_str() { "TaggedBuildingPlacements" | "TaggedBuildingExtensionPlacements" => 0, "TaggedRoomPlacements" => 1, _ => continue };
        let (x, y, z, w) = (t[2], t[3], t[4], t[5]);
        let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)).to_degrees();
        let bx = [t[0], t[1], 100.0 * t[6].abs(), 100.0 * t[7].abs(), yaw];
        v.push((bx, kind));
    }
    let _ = pts;
    // Base bounds = the game's safe zone circle (kind 2: [cx, cy, r, r, 0]).
    // Exe (verified): SiteManager CalculateSafezoneSphereForSite 0x140696bb0 -> TaggedManager 0x1406d7f20:
    // center = middle of the 2D box around the building volume boxes; radius = ClaimedSafeZoneRadiusCurve (flat 7250).
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (b, k) in &v {
        if *k != 0 { continue; }
        let (s, c) = b[4].to_radians().sin_cos();
        for (a, bb) in [(-b[2], -b[3]), (b[2], -b[3]), (b[2], b[3]), (-b[2], b[3])] {
            let (x, y) = (b[0] + a * c - bb * s, b[1] + a * s + bb * c);
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
        }
    }
    if x0 < x1 { let r = safe_zone_radius(d); v.push(([(x0 + x1) / 2.0, (y0 + y1) / 2.0, r, r, 0.0], 2)); }
    v
}

/// Home base safe zone radius from GameSystems/Sites/ClaimedSiteSafeZoneRadius (largest key value), else 7250.
pub fn safe_zone_radius(d: &Data) -> f32 {
    d.assets.iter().filter(|a| a.short.ends_with("ClaimedSiteSafeZoneRadius"))
        .flat_map(|a| a.props.iter())
        .filter(|p| p.path.contains("FloatCurve.Keys[") && p.path.ends_with(".value"))
        .filter_map(|p| if let Val::F32(v) = p.val { Some(v) } else { None })
        .fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v))))
        .unwrap_or(7250.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clone_names() {
        assert_eq!(clone_name("SmallFacilitySlotBp_C_0", 1018), "SmallFacilitySlotBp_C_1017");
        assert_eq!(clone_name("SmallFacilitySlotBp_C_1017", 1020), "SmallFacilitySlotBp_C_1019");
        assert_eq!(clone_name("LargeFacilitySlotBp_C", 1019), "LargeFacilitySlotBp_C_1018");
    }
    #[test]
    fn dead_lines() {
        let a = parse_new("#del SmallFacilitySlotBp_C_0 /Game/m 1 2 3 0 90 0 in").unwrap();
        assert!(a.dead && a.actor == "SmallFacilitySlotBp_C_0" && a.shelter == Some(true) && a.n[4] == 90.0);
        let b = parse_new("LargeFacilitySlotBp_C_1 /Game/m 1 2 3 0 0 0").unwrap();
        assert!(!b.dead && b.shelter.is_none());
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod game_tests;
