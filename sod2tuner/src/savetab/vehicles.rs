//! Vehicles in the save.
use super::*;

/// (map index, vehicle collection) for every map in the save
pub(super) fn vcolls(s: &sod2save::Save) -> Vec<(usize, &Vec<Prop>)> {
    let Some(ms) = get(&s.props, "MapSaveCollection").map(kids).and_then(|k| get(k, "MapSaves")) else { return vec![] };
    items(ms).iter().enumerate().filter_map(|(i, m)| if let Val::Props(p) = m { get(p, "VehicleCollection").and_then(|v| if let Val::Props(v) = &v.val { Some((i, v)) } else { None }) } else { None }).collect()
}
pub(super) fn vcoll_mut(s: &mut sod2save::Save, m: usize) -> Option<&mut Vec<Prop>> {
    let ms = get_mut(&mut s.props, "MapSaveCollection").and_then(kids_mut).and_then(|k| get_mut(k, "MapSaves")).and_then(items_mut)?;
    match ms.get_mut(m) { Some(Val::Props(p)) => get_mut(p, "VehicleCollection").and_then(kids_mut), _ => None }
}
pub(super) fn veh_mut(vc: &mut [Prop], v: usize) -> Option<&mut Vec<Prop>> {
    match get_mut(vc, "VehicleSaves").and_then(items_mut)?.get_mut(v) { Some(Val::Props(p)) => Some(p), _ => None }
}
pub(super) fn fval(ps: &[Prop], k: &str) -> f32 { match get(ps, k).map(|p| &p.val) { Some(Val::F32(x)) => *x, _ => 0.0 } }

pub struct Veh { pub(super) map: usize, pub(super) idx: usize, pub(super) class: String, pub(super) fuel: f32, pub(super) engine: f32, pub(super) frame: f32, pub(super) tank: f32, pub(super) body: f32, pub(super) slots: usize, pub(super) cells: Vec<Cell> }

pub(super) fn vehicles(s: &sod2save::Save) -> Vec<Veh> {
    let mut out = vec![];
    for (m, vc) in vcolls(s) {
        let classes = get(vc, "VehicleClasses").map(items).unwrap_or(&[]);
        let lib = get(vc, "ItemLibrary").map(kids).unwrap_or(&[]);
        for (i, v) in get(vc, "VehicleSaves").map(items).unwrap_or(&[]).iter().enumerate() {
            let Val::Props(p) = v else { continue };
            let class = match classes.get(ival(p, "VehicleClassIndex") as usize) { Some(Val::Str(s)) => s.s.clone(), _ => String::new() };
            let zones: Vec<f32> = get(p, "ZoneHealthRatios").map(items).unwrap_or(&[]).iter().filter_map(|z| if let Val::F32(x) = z { Some(*x) } else { None }).collect();
            let body = if zones.is_empty() { 1.0 } else { zones.iter().sum::<f32>() / zones.len() as f32 };
            let sl = get(p, "Inventory").map(kids).and_then(|k| get(k, "Slots"));
            out.push(Veh { map: m, idx: i, class, fuel: fval(p, "FuelRatio"), engine: fval(p, "EngineHealthRatio"), frame: fval(p, "FrameHealthRatio"), tank: fval(p, "GasTankHealthRatio"), body,
                slots: sl.map(|s| items(s).len()).unwrap_or(0), cells: sl.map(|s| cells_of(lib, s)).unwrap_or_default() });
        }
    }
    out
}

pub enum VAct { Del(usize, usize), F32(usize, usize, &'static str, f32), Fix(usize, usize), FixAll, Count(usize, usize, i32), Remove(usize, usize, usize), Add(usize, usize, String, usize) }

pub(super) fn fix_vehicle(p: &mut [Prop]) {
    for k in ["FuelRatio", "EngineHealthRatio", "FrameHealthRatio", "GasTankHealthRatio"] { if let Some(x) = get_mut(p, k) { x.val = Val::F32(1.0) } }
    if let Some(z) = get_mut(p, "ZoneHealthRatios").and_then(items_mut) { for x in z.iter_mut() { *x = Val::F32(1.0) } }
}

/// one vehicle of a map
fn veh_of(s: &mut sod2save::Save, m: usize, v: usize) -> Option<&mut Vec<Prop>> { vcoll_mut(s, m).and_then(|vc| veh_mut(vc, v)) }

/// puts an item of the library (-1 = nothing) into a trunk slot
fn set_trunk_slot(veh: &mut [Prop], slot: usize, item: i32) {
    let slots = get_mut(veh, "Inventory").and_then(kids_mut).and_then(|k| get_mut(k, "Slots")).and_then(items_mut);
    if let Some(Val::Props(s)) = slots.and_then(|a| a.get_mut(slot)) { set_val(s, "Index", Val::I32(item)) }
}

/// first empty slot of a trunk
fn free_trunk_slot(vc: &[Prop], v: usize, cap: usize) -> Option<usize> {
    let Val::Props(p) = get(vc, "VehicleSaves").map(items)?.get(v)? else { return None };
    let slots = get(p, "Inventory").map(kids).and_then(|k| get(k, "Slots")).map(items)?;
    slots.iter().take(cap).position(|x| matches!(x, Val::Props(q) if ival(q, "Index") < 0))
}

fn add_to_trunk(save: &mut sod2save::Save, db: &Db, (m, v, cap): (usize, usize, usize), class: &str) -> Result<(), String> {
    // trunk has a fixed size: the item goes into the first empty slot
    let of_map = |s| vcolls(s).into_iter().find(|(i, _)| *i == m).map(|(_, vc)| vc);
    let Some(free) = of_map(save).and_then(|vc| free_trunk_slot(vc, v, cap)) else { return Err(t("Багажник полон.").into()) };
    let cat = db.items.get(&class.to_lowercase()).ok_or("unknown item")?.cat.clone();
    let lib = of_map(save).and_then(|vc| get(vc, "ItemLibrary").map(kids)).map(<[Prop]>::to_vec);
    let tmpl = template(save, lib.as_deref(), &cat);
    let vc = vcoll_mut(save, m).ok_or("no map")?;
    let gi = lib_add(get_mut(vc, "ItemLibrary").and_then(kids_mut).ok_or("no library")?, db, class, tmpl)?;
    if let Some(p) = veh_mut(vc, v) { set_trunk_slot(p, free, gi as i32) }
    Ok(())
}

fn fix_all(save: &mut sod2save::Save) {
    let maps: Vec<usize> = vcolls(save).iter().map(|(m, _)| *m).collect();
    for m in maps {
        let cars = vcoll_mut(save, m).and_then(|vc| get_mut(vc, "VehicleSaves")).and_then(items_mut);
        for x in cars.into_iter().flatten() { if let Val::Props(p) = x { fix_vehicle(p) } }
    }
}

pub(super) fn vapply(save: &mut sod2save::Save, db: &Db, a: VAct) -> Result<(), String> {
    match a {
        VAct::Del(m, v) => { let vs = vcoll_mut(save, m).and_then(|vc| get_mut(vc, "VehicleSaves")).and_then(items_mut).ok_or("no vehicles")?; if v < vs.len() { vs.remove(v); } }
        VAct::F32(m, v, k, x) => if let Some(p) = veh_of(save, m, v) { set_val(p, k, Val::F32(x)) },
        VAct::Fix(m, v) => if let Some(p) = veh_of(save, m, v) { fix_vehicle(p) },
        VAct::FixAll => fix_all(save),
        VAct::Count(m, gi, n) => { let vc = vcoll_mut(save, m).ok_or("no map")?; lib_set_count(get_mut(vc, "ItemLibrary").and_then(kids_mut).ok_or("no library")?, gi, n)?; }
        VAct::Remove(m, v, si) => if let Some(p) = veh_of(save, m, v) { set_trunk_slot(p, si, -1) },
        VAct::Add(m, v, class, cap) => add_to_trunk(save, db, (m, v, cap), &class)?,
    }
    Ok(())
}
