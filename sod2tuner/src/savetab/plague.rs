//! Plague hearts and infestations of the maps.
use super::tree::*;
use super::*;
use sod2save::prop::Cur;
use sod2save::Save;
use std::collections::HashSet;

const HEARTS: (&str, &str) = ("PlagueNodeCollection", "PlagueNodes");
const INFESTATIONS: (&str, &str) = ("InfestationCollection", "InfestationSaves");
const DESTROYED: &str = "DeadPlagueNodeSaves";
const NEW_HEALTH: f32 = 130.0;
/// two hearts stand at least this far from each other, in world units
const APART: f32 = 1000.0;
/// a heart as the game writes it, for a map that has none to copy
const TEMPLATE: &[u8] = include_bytes!("../heart_tmpl.bin");

/// A live heart; `map` and `i` are its place in the save.
pub(super) struct Heart {
    pub(super) map: usize,
    pub(super) i: usize,
    pub(super) guid: String,
    pub(super) loc: [f32; 3],
    pub(super) health: f32,
    pub(super) awake: bool,
}

pub(super) struct Infest {
    pub(super) map: usize,
    pub(super) i: usize,
    pub(super) loc: [f32; 3],
    pub(super) sev: i32,
    /// zombies, screamers, ferals, bloaters, juggernauts
    pub(super) z: [i32; 5],
}

/// A place where a heart may stand; `turn` = pitch, yaw, roll.
#[derive(Clone, Copy)]
pub(super) struct HeartSpot {
    pub(super) at: [f32; 3],
    pub(super) turn: [f32; 3],
}

// ---- raw values

pub(super) fn raw_of<'a>(ps: &'a [Prop], name: &str) -> &'a [u8] {
    match get(ps, name).map(|p| &p.val) {
        Some(Val::Raw(r)) => r,
        _ => &[],
    }
}

/// Three numbers; 0 where the bytes end too early.
pub(super) fn vec3(raw: &[u8]) -> [f32; 3] {
    let mut b = Bytes(raw);
    [0; 3].map(|_| b.int().map_or(0.0, |x| f32::from_bits(x as u32)))
}

fn vec3_bytes(v: [f32; 3]) -> Val {
    Val::Raw(v.iter().flat_map(|x| x.to_le_bytes()).collect())
}

fn guid_hex(raw: &[u8]) -> String {
    let mut b = Bytes(raw);
    std::iter::from_fn(|| b.long()).map(|x| format!("{x:08X}")).collect()
}

// ---- reading

/// (map, place in the list, fields) of every entry of a list that each map has
fn on_maps<'a>(s: &'a Save, (coll, list): (&str, &str)) -> Vec<(usize, usize, &'a [Prop])> {
    let mut out = vec![];
    for (m, map) in map_saves(s).into_iter().enumerate() {
        out.extend(entries(part(map, coll), list).iter().enumerate().map(|(i, v)| (m, i, fields(v))));
    }
    out
}

/// Live hearts of all maps, and the number of destroyed ones.
pub(super) fn hearts(s: &Save) -> (Vec<Heart>, usize) {
    let read = |(map, i, p): (usize, usize, &[Prop])| Heart {
        map,
        i,
        guid: guid_hex(raw_of(p, "PlagueNodeGUID")),
        loc: vec3(raw_of(p, "Location")),
        health: fval(p, "Health"),
        awake: word(&sval(p, "PlagueNodeState")) == "Awakened",
    };
    (on_maps(s, HEARTS).into_iter().map(read).collect(), on_maps(s, (HEARTS.0, DESTROYED)).len())
}

pub(super) fn infestations(s: &Save) -> Vec<Infest> {
    const KINDS: [&str; 5] =
        ["ActiveZombies", "ActiveScreamers", "ActiveFerals", "ActiveBloaters", "ActiveJuggernauts"];
    let read = |(map, i, p): (usize, usize, &[Prop])| Infest {
        map,
        i,
        loc: vec3(raw_of(p, "Location")),
        sev: ival(p, "SeverityIndex"),
        z: KINDS.map(|k| ival(p, k)),
    };
    on_maps(s, INFESTATIONS).into_iter().map(read).collect()
}

// ---- changing

fn delete(s: &mut Save, map: usize, (coll, list): (&str, &str), i: usize) -> Result<(), String> {
    take_entry(map_part_mut(s, map, coll)?, list, i).map(drop).ok_or_else(|| format!("no entry {i} in {list}"))
}

pub(super) fn heart_set(s: &mut Save, map: usize, i: usize, change: impl FnOnce(&mut Vec<Prop>)) -> Result<(), String> {
    let heart = entry_mut(map_part_mut(s, map, HEARTS.0)?, HEARTS.1, i);
    change(heart.ok_or_else(|| format!("no heart {i} on map {map}"))?);
    Ok(())
}

pub(super) fn delete_heart(s: &mut Save, map: usize, i: usize) -> Result<(), String> {
    delete(s, map, HEARTS, i)
}

pub(super) fn delete_infestation(s: &mut Save, map: usize, i: usize) -> Result<(), String> {
    delete(s, map, INFESTATIONS, i)
}

// ---- a new heart

/// Where destroyed hearts of this map stood.
fn old_spots(s: &Save, map: usize) -> Vec<HeartSpot> {
    let dead = on_maps(s, (HEARTS.0, DESTROYED)).into_iter().filter(|x| x.0 == map);
    let places = dead.map(|(_, _, p)| raw_of(part(p, "NodeTransform"), "Translation")).filter(|r| r.len() == 12);
    places.map(|r| HeartSpot { at: vec3(r), turn: [0.0; 3] }).collect()
}

/// A free place: one where the game had a heart, else one of `spots`.
fn choose_spot(s: &Save, map: usize, spots: &[HeartSpot], pick: u64) -> Option<HeartSpot> {
    let live: Vec<[f32; 3]> = hearts(s).0.into_iter().filter(|h| h.map == map).map(|h| h.loc).collect();
    let is_free = |p: &HeartSpot| live.iter().all(|h| (h[0] - p.at[0]).hypot(h[1] - p.at[1]) > APART);
    let choose = |all: &[HeartSpot]| {
        let free: Vec<HeartSpot> = all.iter().copied().filter(is_free).collect();
        let n = pick.checked_rem(free.len() as u64)?;
        free.get(n as usize).copied()
    };
    choose(&old_spots(s, map)).or_else(|| choose(spots))
}

/// Next number of a splitmix64 row: near seeds give quite different numbers.
fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let a = (*state ^ (*state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let b = (a ^ (a >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    b ^ (b >> 31)
}

/// A GUID no heart of the save has, and not the empty one.
fn new_guid(s: &Save, seed: u64) -> Vec<u8> {
    let used: HashSet<&[u8]> = on_maps(s, HEARTS).into_iter().map(|(_, _, p)| raw_of(p, "PlagueNodeGUID")).collect();
    let mut state = seed;
    loop {
        let guid = [next_random(&mut state), next_random(&mut state)].map(u64::to_le_bytes).concat();
        if guid.iter().any(|b| *b != 0) && !used.contains(&guid[..]) {
            return guid;
        }
    }
}

/// A live heart of this map to copy, else the built-in one.
fn sample_heart(s: &Save, map: usize) -> Result<Vec<Prop>, String> {
    let live = on_maps(s, HEARTS).into_iter().find(|(m, _, p)| *m == map && !p.is_empty());
    match live {
        Some((_, _, p)) => Ok(p.to_vec()),
        None => Cur { b: TEMPLATE, p: 0 }.props(),
    }
}

/// Asleep, with nothing that happened to the heart it was copied from.
fn make_new(heart: &mut [Prop], spot: HeartSpot, guid: Vec<u8>) {
    set_val(heart, "Location", vec3_bytes(spot.at));
    set_val(heart, "Rotation", vec3_bytes(spot.turn));
    set_val(heart, "PlagueNodeGUID", Val::Raw(guid));
    set_str(heart, "PlagueNodeState", "EPlagueNodeState::Dormant");
    for (name, v) in [
        ("Health", NEW_HEALTH),
        ("PlagueNodeAwareness", 0.0),
        ("ReinforcementCooldown", 0.0),
        ("PlagueAreaFactor", 1.0),
    ] {
        set_val(heart, name, Val::F32(v));
    }
    set_val(heart, "LifetimeInfestationsSpawned", Val::I32(0));
    set_bool(heart, "bPendingInitialInfestations", false);
    if let Some(events) = entries_mut(heart, "AllTriggeringEvents") {
        events.clear();
    }
    if let Some(slots) = part_mut(heart, "Inventory").and_then(|i| entries_mut(i, "Slots")) {
        slots.clear();
    }
}

/// `spots` = places of the game files; `pick` chooses among the free ones and makes the GUID.
pub(super) fn spawn_heart(s: &mut Save, map: usize, spots: &[HeartSpot], pick: u64) -> Result<(), String> {
    map_part_mut(s, map, HEARTS.0)?;
    let spot = choose_spot(s, map, spots, pick);
    let spot = spot.ok_or_else(|| t("На этой карте нет свободных мест для сердца.").to_string())?;
    let mut heart = sample_heart(s, map)?;
    make_new(&mut heart, spot, new_guid(s, pick));
    let list = entries_mut(map_part_mut(s, map, HEARTS.0)?, HEARTS.1).ok_or("the map has no list of hearts")?;
    list.push(Val::Props(heart));
    Ok(())
}
