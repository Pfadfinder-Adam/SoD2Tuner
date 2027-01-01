//! Vehicles on the maps: fuel, health of the parts, trunk.
use super::tree::*;
use super::*;
use sod2save::Save;

/// "Fix" sets all of them to 1
const RATIOS: [&str; 4] = ["FuelRatio", "EngineHealthRatio", "FrameHealthRatio", "GasTankHealthRatio"];

/// One vehicle; `map` and `idx` are its place in the save.
pub struct Veh {
    pub(super) map: usize,
    pub(super) idx: usize,
    pub(super) class: String,
    pub(super) fuel: f32,
    pub(super) engine: f32,
    pub(super) frame: f32,
    pub(super) tank: f32,
    /// mean of all zones of the body
    pub(super) body: f32,
    pub(super) slots: usize,
    pub(super) cells: Vec<Cell>,
}

/// The first two numbers are the map and the vehicle on it.
pub enum VAct {
    Del(usize, usize),
    F32(usize, usize, &'static str, f32),
    Fix(usize, usize),
    FixAll,
    /// map, item of its library, number of pieces
    Count(usize, usize, i32),
    /// the last number is the slot of the trunk
    Remove(usize, usize, usize),
    /// class of the item, slots of the trunk
    Add(usize, usize, String, usize),
}

pub(super) fn fval(ps: &[Prop], name: &str) -> f32 {
    match get(ps, name).map(|p| &p.val) {
        Some(Val::F32(x)) => *x,
        _ => 0.0,
    }
}

// ---- reading

/// Mean health of the zones; 1 without zones.
fn body_health(car: &[Prop]) -> f32 {
    let zone = |v: &Val| if let Val::F32(x) = v { Some(*x) } else { None };
    let zones: Vec<f32> = entries(car, "ZoneHealthRatios").iter().filter_map(zone).collect();
    if zones.is_empty() {
        1.0
    } else {
        zones.iter().sum::<f32>() / zones.len() as f32
    }
}

fn vehicles_on(map: usize, fleet: &[Prop]) -> Vec<Veh> {
    let classes = entries(fleet, "VehicleClasses");
    let shelf = Shelf::of(part(fleet, "ItemLibrary"));
    let class = |car: &[Prop]| {
        let i = int_field(car, "VehicleClassIndex").and_then(|i| usize::try_from(i).ok());
        i.and_then(|i| classes.get(i)).map_or(String::new(), |v| str_of(v).to_string())
    };
    let read = |(idx, v): (usize, &Val)| {
        let car = fields(v);
        let trunk = entries(part(car, "Inventory"), "Slots");
        Veh {
            map,
            idx,
            class: class(car),
            fuel: fval(car, "FuelRatio"),
            engine: fval(car, "EngineHealthRatio"),
            frame: fval(car, "FrameHealthRatio"),
            tank: fval(car, "GasTankHealthRatio"),
            body: body_health(car),
            slots: trunk.len(),
            cells: shelf.cells(trunk),
        }
    };
    entries(fleet, "VehicleSaves").iter().enumerate().map(read).collect()
}

pub(super) fn vehicles(s: &Save) -> Vec<Veh> {
    let maps = map_saves(s).into_iter().enumerate();
    maps.flat_map(|(m, map)| vehicles_on(m, part(map, "VehicleCollection"))).collect()
}

// ---- changing

fn fleet_mut(s: &mut Save, m: usize) -> Result<&mut Vec<Prop>, String> {
    map_part_mut(s, m, "VehicleCollection")
}

fn car_mut(s: &mut Save, m: usize, v: usize) -> Result<&mut Vec<Prop>, String> {
    entry_mut(fleet_mut(s, m)?, "VehicleSaves", v).ok_or_else(|| format!("no vehicle {v} on map {m}"))
}

fn trunk_mut(s: &mut Save, m: usize, v: usize) -> Result<&mut Vec<Val>, String> {
    let trunk = part_mut(car_mut(s, m, v)?, "Inventory").and_then(|i| entries_mut(i, "Slots"));
    trunk.ok_or_else(|| "the vehicle has no trunk".into())
}

fn repair(car: &mut [Prop]) {
    for name in RATIOS {
        set_val(car, name, Val::F32(1.0));
    }
    for zone in entries_mut(car, "ZoneHealthRatios").into_iter().flatten() {
        *zone = Val::F32(1.0);
    }
}

fn repair_all(s: &mut Save) {
    for m in 0..map_saves(s).len() {
        let cars = fleet_mut(s, m).ok().and_then(|f| entries_mut(f, "VehicleSaves"));
        cars.into_iter().flatten().filter_map(fields_mut).for_each(|car| repair(car));
    }
}

/// The slot keeps its place: a trunk has a fixed number of them.
fn empty_slot(s: &mut Save, (m, v): (usize, usize), slot: usize) -> Result<(), String> {
    let found = trunk_mut(s, m, v)?.get_mut(slot).and_then(fields_mut);
    set_val(found.ok_or_else(|| format!("no slot {slot} in the trunk"))?, "Index", Val::I32(-1));
    Ok(())
}

fn load_trunk(s: &mut Save, db: &Db, (m, v): (usize, usize), class: &str, capacity: usize) -> Result<(), String> {
    let is_free = |slot: &Val| int_field(fields(slot), "Index").is_some_and(|i| i < 0);
    let free = trunk_mut(s, m, v)?.iter().take(capacity).position(is_free);
    let slot = free.ok_or_else(|| t("Багажник полон.").to_string())?;
    attempt(s, |s| {
        let ours = library(s).cloned();
        let lib = part_mut(fleet_mut(s, m)?, "ItemLibrary").ok_or("the map has no vehicle item library")?;
        let gi = new_item(lib, ours.as_deref(), db, class)?;
        if let Some(slot) = trunk_mut(s, m, v)?.get_mut(slot).and_then(fields_mut) {
            set_val(slot, "Index", Val::I32(gi));
        }
        Ok(())
    })
}

pub(super) fn vapply(s: &mut Save, db: &Db, act: VAct) -> Result<(), String> {
    match act {
        VAct::Del(m, v) => {
            let gone = take_entry(fleet_mut(s, m)?, "VehicleSaves", v);
            gone.map(drop).ok_or_else(|| format!("no vehicle {v} on map {m}"))
        }
        VAct::F32(m, v, name, x) => {
            set_val(car_mut(s, m, v)?, name, Val::F32(x));
            Ok(())
        }
        VAct::Fix(m, v) => {
            repair(car_mut(s, m, v)?);
            Ok(())
        }
        VAct::FixAll => {
            repair_all(s);
            Ok(())
        }
        VAct::Count(m, gi, n) => {
            let lib = part_mut(fleet_mut(s, m)?, "ItemLibrary").ok_or("the map has no vehicle item library")?;
            set_stack(lib, gi, n)
        }
        VAct::Remove(m, v, slot) => empty_slot(s, (m, v), slot),
        VAct::Add(m, v, class, capacity) => load_trunk(s, db, (m, v), &class, capacity),
    }
}
