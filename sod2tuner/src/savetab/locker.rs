//! Locker, item library, gun mods, and items as files.
use super::*;

pub(super) fn library(s: &sod2save::Save) -> Option<&Vec<Prop>> { get(&s.props, "CommunitySave").map(kids).and_then(|k| get(k, "ItemLibrary")).and_then(|p| if let Val::Props(v) = &p.val { Some(v) } else { None }) }
pub(super) fn library_mut(s: &mut sod2save::Save) -> Option<&mut Vec<Prop>> { get_mut(&mut s.props, "CommunitySave").and_then(kids_mut).and_then(|k| get_mut(k, "ItemLibrary")).and_then(kids_mut) }
pub(super) fn locker_slots(s: &sod2save::Save) -> Option<&Prop> { get(&s.props, "CommunitySave").map(kids).and_then(|k| get(k, "Enclave")).map(kids).and_then(|k| get(k, "Inventory")).map(kids).and_then(|k| get(k, "Slots")) }
pub(super) fn locker_slots_mut(s: &mut sod2save::Save) -> Option<&mut Prop> { get_mut(&mut s.props, "CommunitySave").and_then(kids_mut).and_then(|k| get_mut(k, "Enclave")).and_then(kids_mut).and_then(|k| get_mut(k, "Inventory")).and_then(kids_mut).and_then(|k| get_mut(k, "Slots")) }
pub(super) fn ival(ps: &[Prop], k: &str) -> i32 { match get(ps, k).map(|p| &p.val) { Some(Val::I32(i)) => *i, _ => 0 } }
pub(super) fn cat_of(v: &Val) -> String { if let Val::Str(s) = v { s.s.rsplit("::").next().unwrap_or("").to_string() } else { String::new() } }

/// global item index -> (category, index inside the category array)
pub(super) fn resolve(lib: &[Prop], gi: usize) -> Option<(String, usize)> {
    let order = items(get(lib, "ItemOrder")?);
    let cat = cat_of(order.get(gi)?);
    let k = order[..gi].iter().filter(|v| cat_of(v) == cat).count();
    Some((cat, k))
}

pub struct Cell { pub(super) slot: usize, pub(super) class: String, pub(super) count: i32, pub(super) has_stack: bool, pub(super) cat: String, pub(super) gi: usize }

/// item cells of one inventory (slots) that indexes into one item library
pub(super) fn cells_of(lib: &[Prop], sl: &Prop) -> Vec<Cell> {
    let mut v = vec![];
    for (si, x) in items(sl).iter().enumerate() {
        let Val::Props(p) = x else { continue };
        let gi = ival(p, "Index");
        if gi < 0 { continue; }
        let gi = gi as usize;
        let Some((cat, k)) = resolve(lib, gi) else { continue };
        let Some(Val::Props(inst)) = get(lib, &format!("{cat}ItemInstances")).map(items).and_then(|a| a.get(k)) else { continue };
        let ci = ival(inst, "ClassIndex") as usize;
        let class = match get(lib, &format!("{cat}ItemClasses")).map(items).and_then(|a| a.get(ci)) { Some(Val::Str(s)) => s.s.clone(), _ => String::new() };
        let st = get(inst, "StackInfo").map(kids);
        let count = st.map(|s| ival(s, "StackCount")).unwrap_or(1);
        v.push(Cell { slot: si, class, count, has_stack: st.is_some(), cat, gi });
    }
    v
}
pub(super) fn locker_cells(s: &sod2save::Save) -> Vec<Cell> {
    match (library(s), locker_slots(s)) { (Some(lib), Some(sl)) => cells_of(lib, sl), _ => vec![] }
}

pub(super) enum LAct { Count(usize, i32), Remove(usize), Add(String), Dupe(usize), ModAdd(usize, String), ModDel(usize, usize), Export, Import(PathBuf), Clear }

pub(super) fn lib_set_count(lib: &mut [Prop], gi: usize, n: i32) -> Result<(), String> {
    let (cat, k) = resolve(lib, gi).ok_or("bad index")?;
    let a = get_mut(lib, &format!("{cat}ItemInstances")).and_then(items_mut).ok_or("no instances")?;
    if let Some(Val::Props(inst)) = a.get_mut(k) { if let Some(p) = get_mut(inst, "StackInfo").and_then(kids_mut).and_then(|s| get_mut(s, "StackCount")) { p.val = Val::I32(n); } }
    Ok(())
}
pub(super) fn set_count(save: &mut sod2save::Save, gi: usize, n: i32) -> Result<(), String> { lib_set_count(library_mut(save).ok_or("no library")?, gi, n) }

/// an instance of this category to copy: from this library, else from the community library
pub(super) fn template(save: &sod2save::Save, lib: Option<&[Prop]>, cat: &str) -> Option<Vec<Prop>> {
    let first = |l: &[Prop]| match get(l, &format!("{cat}ItemInstances")).map(items).and_then(|a| a.first()) { Some(Val::Props(p)) => Some(p.clone()), _ => None };
    lib.and_then(first).or_else(|| library(save).and_then(|l| first(l)))
}

/// add one item of `class` to a library; gives its global index
pub(super) fn lib_add(lib: &mut [Prop], db: &Db, class: &str, tmpl: Option<Vec<Prop>>) -> Result<usize, String> {
    let it = db.items.get(&class.to_lowercase()).ok_or("unknown item")?.clone();
    let cat = it.cat.clone();
    let classes = get_mut(lib, &format!("{cat}ItemClasses")).and_then(items_mut).ok_or("no class list")?;
    let ci = match classes.iter().position(|v| matches!(v, Val::Str(s) if s.s.eq_ignore_ascii_case(class))) {
        Some(i) => i,
        None => { classes.push(Val::Str(sod2save::prop::FStr::new(class))); classes.len() - 1 }
    };
    let Some(mut el) = tmpl else { return Err(f("В сейве нет ни одного предмета типа {}: не из чего взять образец.", &[&cat])) };
    if let Some(p) = get_mut(&mut el, "ClassIndex") { p.val = Val::I32(ci as i32) }
    if let Some(p) = get_mut(&mut el, "StackInfo").and_then(kids_mut).and_then(|s| get_mut(s, "StackCount")) { p.val = Val::I32(it.max_stack.max(1)) }
    if let Some(p) = get_mut(&mut el, "ModClassIndices").and_then(items_mut) { p.clear() }
    get_mut(lib, &format!("{cat}ItemInstances")).and_then(items_mut).ok_or("no instance list")?.push(Val::Props(el));
    let order = get_mut(lib, "ItemOrder").and_then(items_mut).ok_or("no order")?;
    let gi = order.len();
    order.push(Val::Str(sod2save::prop::FStr::new(&format!("EItemTypeIndex::{cat}"))));
    Ok(gi)
}

pub(super) fn add_item(save: &mut sod2save::Save, db: &Db, class: &str) -> Result<(), String> {
    let cat = db.items.get(&class.to_lowercase()).ok_or("unknown item")?.cat.clone();
    let tmpl = template(save, None, &cat);
    let gi = lib_add(library_mut(save).ok_or("no library")?, db, class, tmpl)?;
    push_slots(save, &[gi as i32])
}

/// an item as export_items wrote it
struct Packed { gi: i32, cat: String, class: String, mods: Vec<String>, inst: Vec<Prop> }

fn read_packed(r: &mut Rd) -> Result<Packed, String> {
    let gi = r.u32()? as i32;
    let cat = r.str()?;
    let class = r.str()?;
    let mut mods = vec![];
    for _ in 0..r.u32()? { mods.push(r.str()?); }
    Ok(Packed { gi, cat, class, mods, inst: r.props()? })
}

/// adds the item to its lists; returns (place in the instance list, library index)
fn add_packed(lib: &mut [Prop], mut it: Packed) -> Result<(usize, i32), String> {
    let ci = class_index(lib, &format!("{}ItemClasses", it.cat), &it.class)?;
    set_val(&mut it.inst, "ClassIndex", Val::I32(ci));
    let mut mods = vec![];
    for m in &it.mods { mods.push(Val::I32(class_index(lib, "RangedWeaponModItemClasses", m)?)); }
    if let Some(a) = get_mut(&mut it.inst, "ModClassIndices").and_then(items_mut) { *a = mods; }
    let arr = get_mut(lib, &format!("{}ItemInstances", it.cat)).and_then(items_mut).ok_or("no instance list")?;
    arr.push(Val::Props(it.inst));
    let place = arr.len() - 1;
    let order = get_mut(lib, "ItemOrder").and_then(items_mut).ok_or("no order")?;
    order.push(Val::Str(sod2save::prop::FStr::new(&format!("EItemTypeIndex::{}", it.cat))));
    Ok((place, order.len() as i32 - 1))
}

/// a gun names its ammo by library index: old index -> new index
fn relink_ammo(inst: &mut [Prop], map: &HashMap<i32, i32>) {
    let Some(p) = get_mut(inst, "AmmoItemInstance").and_then(kids_mut).and_then(|a| get_mut(a, "Index")) else { return };
    if let Val::I32(i) = p.val { if i >= 0 { p.val = Val::I32(*map.get(&i).unwrap_or(&-1)); } }
}

pub(super) fn import_items(lib: &mut Vec<Prop>, r: &mut Rd) -> Result<HashMap<i32, i32>, String> {
    let n = r.u32()?;
    let mut its = vec![];
    for _ in 0..n { its.push(read_packed(r)?); }
    let mut map: HashMap<i32, i32> = HashMap::new();
    let mut added = vec![];
    for it in its {
        let (gi, cat) = (it.gi, it.cat.clone());
        let (place, new) = add_packed(lib, it)?;
        added.push((cat, place));
        map.insert(gi, new);
    }
    for (cat, k) in added {
        let list = get_mut(lib, &format!("{cat}ItemInstances")).and_then(items_mut);
        if let Some(Val::Props(inst)) = list.and_then(|a| a.get_mut(k)) { relink_ammo(inst, &map) }
    }
    Ok(map)
}

pub(super) const LOCK_MAGIC: &[u8] = b"SOD2LOCK1\n";
/// a slot entry to copy: the locker's first slot, else any survivor's inventory slot
pub(super) fn slot_template(s: &sod2save::Save) -> Option<Vec<Prop>> {
    if let Some(Val::Props(p)) = locker_slots(s).map(items).and_then(|v| v.first()) { return Some(p.clone()) }
    survivors(s).map(items).unwrap_or(&[]).iter().find_map(|v| if let Val::Props(p) = v { get(p, "Inventory").map(kids).and_then(|k| get(k, "Slots")).map(items).and_then(|a| a.first()).and_then(|x| if let Val::Props(q) = x { Some(q.clone()) } else { None }) } else { None })
}
pub(super) fn push_slots(s: &mut sod2save::Save, gis: &[i32]) -> Result<(), String> {
    let tmpl = slot_template(s).ok_or("no slot sample")?;
    let slots = locker_slots_mut(s).and_then(items_mut).ok_or("no locker")?;
    for gi in gis { let mut sl = tmpl.clone(); if let Some(p) = get_mut(&mut sl, "Index") { p.val = Val::I32(*gi) } slots.push(Val::Props(sl)); }
    Ok(())
}
pub(super) fn locker_roots(s: &sod2save::Save) -> Vec<i32> { locker_slots(s).map(items).unwrap_or(&[]).iter().filter_map(|v| if let Val::Props(p) = v { Some(ival(p, "Index")) } else { None }).filter(|i| *i >= 0).collect() }
pub(super) fn export_locker(s: &sod2save::Save) -> Result<Vec<u8>, String> {
    let roots = locker_roots(s);
    let mut w = LOCK_MAGIC.to_vec();
    export_items(library(s).ok_or("no library")?, roots.clone(), &mut w)?;
    w.extend((roots.len() as u32).to_le_bytes()); for g in roots { w.extend(g.to_le_bytes()); }
    Ok(w)
}
pub(super) fn import_locker(s: &mut sod2save::Save, data: &[u8]) -> Result<usize, String> {
    if !data.starts_with(LOCK_MAGIC) { return Err(t("Это не файл склада тюнера.").into()) }
    let mut r = Rd { b: data, p: LOCK_MAGIC.len() };
    let map = import_items(library_mut(s).ok_or("no library")?, &mut r)?;
    let n = r.u32()?; let mut gis = vec![];
    for _ in 0..n { let g = r.u32()? as i32; if let Some(x) = map.get(&g) { gis.push(*x) } }
    push_slots(s, &gis)?;
    Ok(gis.len())
}
/// copy of the item in this locker slot (a gun with its own copy of the magazine)
pub(super) fn dupe_slot(s: &mut sod2save::Save, si: usize) -> Result<(), String> {
    let Some(Val::Props(p)) = locker_slots(s).map(items).and_then(|v| v.get(si)) else { return Err("slot".into()) };
    let gi = ival(p, "Index");
    let mut w = vec![];
    export_items(library(s).ok_or("no library")?, vec![gi], &mut w)?;
    let map = import_items(library_mut(s).ok_or("no library")?, &mut Rd { b: &w, p: 0 })?;
    push_slots(s, &[*map.get(&gi).ok_or("copy")?])
}
pub(super) fn gun_mods(s: &sod2save::Save, gi: usize) -> Vec<String> {
    let Some(lib) = library(s) else { return vec![] };
    let Some((cat, k)) = resolve(lib, gi) else { return vec![] };
    let Some(Val::Props(inst)) = get(lib, &format!("{cat}ItemInstances")).map(items).and_then(|a| a.get(k)) else { return vec![] };
    get(inst, "ModClassIndices").map(items).unwrap_or(&[]).iter().filter_map(|m| if let Val::I32(mi) = m { get(lib, "RangedWeaponModItemClasses").map(items).and_then(|a| a.get(*mi as usize)).and_then(|v| if let Val::Str(x) = v { Some(x.s.clone()) } else { None }) } else { None }).collect()
}
/// add (Some(class)) or remove (index) a weapon mod of the gun with library index gi
pub(super) fn gun_mod_edit(s: &mut sod2save::Save, gi: usize, add: Option<&str>, del: Option<usize>) -> Result<(), String> {
    let lib = library_mut(s).ok_or("no library")?;
    let (cat, k) = resolve(lib, gi).ok_or("item")?;
    let ci = match add { Some(c) => Some(class_index(lib, "RangedWeaponModItemClasses", c)?), None => None };
    let Some(Val::Props(inst)) = get_mut(lib, &format!("{cat}ItemInstances")).and_then(items_mut).and_then(|a| a.get_mut(k)) else { return Err("item".into()) };
    let a = get_mut(inst, "ModClassIndices").and_then(items_mut).ok_or(t("У этого предмета нет модов."))?;
    if let Some(c) = ci { a.push(Val::I32(c)) }
    if let Some(i) = del { if i < a.len() { a.remove(i); } }
    Ok(())
}
pub(super) fn lock_files() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(crate::exe_dir().join("lockers")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "sod2lock").unwrap_or(false)).collect()).unwrap_or_default();
    v.sort(); v
}
