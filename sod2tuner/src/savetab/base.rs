//! The home base: facilities in their slots, mods, slot passives, legacy boons.
use super::tree::*;
use super::*;
use sod2save::prop::{FStr, Head};
use sod2save::Save;

const SLOTS: &str = "FacilitySlotSaves";
const HOMESITE: (&str, &str) = ("HomsiteStateSave", "HomesiteSlots"); // the typo is the game's
const CHOSEN: &str = "ChosenLegacyBoons";
/// how the game writes an empty name or class
const NONE: &str = "None";

/// One slot of the base; `idx` is its place in the save.
pub(super) struct Slot {
    pub(super) idx: usize,
    pub(super) id: String,
    pub(super) class: String,
    /// a word of `FSTATES`
    pub(super) state: String,
    /// classes of the mod items
    pub(super) mods: Vec<String>,
}

/// What a click on the base page does; the first number is the slot's place in the save.
pub(super) enum BAct {
    Fac(usize, String),
    State(usize, String),
    /// class of the item, class of the mod
    AddMod(usize, String, String),
    DelMod(usize, usize),
    Del(usize),
    /// slot ID, facility, passive
    Passive(String, String, String),
    /// which of the two boons, leader type
    Boon(usize, String),
}

/// (word of the save, label)
pub(super) const FSTATES: &[(&str, &str)] = &[
    ("Completed", "Готова"),
    ("Building", "Строится"),
    ("Damaged", "Повреждена"),
    ("Infested", "Заражена"),
    ("Destroyed", "Разрушена"),
];

pub(super) const BOONS: &[(&str, &str)] = &[
    (NONE, "Нет"),
    ("Builder", "Строитель"),
    ("Trader", "Торговец"),
    ("Warlord", "Военачальник"),
    ("Sheriff", "Шериф"),
];

pub(super) fn state_col(state: &str) -> egui::Color32 {
    match state {
        "Completed" | "" => C_GOOD,
        "Building" => C_WARN,
        _ => C_BAD,
    }
}

/// Group of a slot in the list: built-in, large, small, outpost, other.
pub(super) fn slot_group(id: &str) -> usize {
    let id = id.to_lowercase();
    if id.contains("builtin") {
        0
    } else if id.contains("large") {
        1
    } else if id.contains("small") {
        2
    } else if id.starts_with("outpost") {
        3
    } else {
        4
    }
}

// ---- reading

/// A name or class field; "" for the game's "None".
fn name_or_empty(ps: &[Prop], name: &str) -> String {
    Some(sval(ps, name)).filter(|s| s != NONE).unwrap_or_default()
}

/// The value the game writes for a name or class that may be empty.
fn name_or_none(s: &str) -> Val {
    string(if s.is_empty() { NONE } else { s })
}

pub(super) fn base_slots(s: &Save) -> Vec<Slot> {
    let all = entries(part(part(community(s), "BaseSave"), SLOTS), SLOTS).iter().enumerate();
    let read = |(idx, v): (usize, &Val)| {
        let p = fields(v);
        Slot {
            idx,
            id: sval(p, "ID"),
            class: name_or_empty(p, "facility"),
            state: word(&sval(p, "FacilityState")).to_string(),
            mods: entries(p, "ModItems").iter().map(|m| str_of(m).to_string()).collect(),
        }
    };
    all.map(read).collect()
}

fn is_slot(v: &Val, id: &str) -> bool {
    sval(fields(v), "SlotId").eq_ignore_ascii_case(id)
}

/// Class of the passive of a slot; "" without one.
pub(super) fn slot_passive(s: &Save, id: &str) -> String {
    let found = entries(ustruct(s, HOMESITE.0), HOMESITE.1).iter().find(|v| is_slot(v, id));
    found.map_or(String::new(), |v| name_or_empty(fields(v), "SlotPassive"))
}

/// The two legacy boons; None when the save has no list of them.
pub(super) fn boons(s: &Save) -> Option<[String; 2]> {
    let list = maybe_entries(community(s), CHOSEN)?;
    Some([0, 1].map(|i| list.get(i).map_or(NONE, str_of).to_string()))
}

// ---- changing

fn slots_mut(s: &mut Save) -> Option<&mut Vec<Prop>> {
    part_mut(part_mut(community_mut(s)?, "BaseSave")?, SLOTS)
}

fn slot_mut(s: &mut Save, i: usize) -> Option<&mut Vec<Prop>> {
    entry_mut(slots_mut(s)?, SLOTS, i)
}

fn add_mod(slot: &mut [Prop], item: &str, class: &str) {
    if maybe_entries(slot, "ModItems").is_none() || maybe_entries(slot, "Mods").is_none() {
        return;
    }
    for (list, v) in [("ModItems", item), ("Mods", class)] {
        entries_mut(slot, list).into_iter().for_each(|l| l.push(name_or_none(v)));
    }
}

fn delete_mod(slot: &mut [Prop], k: usize) {
    for list in ["ModItems", "Mods"] {
        take_entry(slot, list, k);
    }
}

/// A new homesite entry for a slot without one; None when there is nothing to copy.
fn new_homesite(all: &[Val], id: &str, facility: &str) -> Option<Vec<Prop>> {
    let mut new = fields(all.first()?).to_vec();
    set_str(&mut new, "SlotId", id);
    set_val(&mut new, "facility", name_or_none(facility));
    set_str(&mut new, "State", "EFacilityState::Completed");
    Some(new)
}

fn set_passive(s: &mut Save, id: &str, facility: &str, passive: &str) {
    let Some(all) = ustruct_mut(s, HOMESITE.0).and_then(|h| entries_mut(h, HOMESITE.1)) else { return };
    let at = all.iter().position(|v| is_slot(v, id)).unwrap_or(all.len());
    if at == all.len() {
        let Some(new) = new_homesite(all, id, facility) else { return };
        all.push(Val::Props(new));
    }
    if let Some(home) = all.get_mut(at).and_then(fields_mut) {
        set_val(home, "SlotPassive", name_or_none(passive));
    }
}

/// The list of chosen boons as the game writes it, both empty.
fn empty_boons() -> Prop {
    Prop {
        name: FStr::new(CHOSEN),
        ty: FStr::new("ArrayProperty"),
        idx: 0,
        head: Head::Arr(FStr::new("NameProperty")),
        guid: None,
        val: Val::Arr { tag: None, items: vec![string(NONE), string(NONE)] },
    }
}

fn set_boon(s: &mut Save, i: usize, leader: &str) {
    let Some(ours) = community_mut(s).filter(|_| i < 2) else { return };
    if get(ours, CHOSEN).is_none() {
        ours.push(empty_boons());
    }
    let Some(list) = entries_mut(ours, CHOSEN) else { return };
    while list.len() < 2 {
        list.push(string(NONE));
    }
    list[i] = name_or_none(leader);
}

/// An action on a slot that is not there does nothing.
pub(super) fn apply_base(s: &mut Save, act: BAct) {
    match act {
        BAct::Passive(id, facility, passive) => set_passive(s, &id, &facility, &passive),
        BAct::Boon(i, leader) => set_boon(s, i, &leader),
        BAct::Del(i) => {
            slots_mut(s).and_then(|l| take_entry(l, SLOTS, i));
        }
        BAct::Fac(i, class) => slot_mut(s, i).into_iter().for_each(|p| set_val(p, "facility", name_or_none(&class))),
        BAct::State(i, state) => {
            let state = format!("EFacilityState::{state}");
            slot_mut(s, i).into_iter().for_each(|p| set_str(p, "FacilityState", &state));
        }
        BAct::AddMod(i, item, class) => slot_mut(s, i).into_iter().for_each(|p| add_mod(p, &item, &class)),
        BAct::DelMod(i, k) => slot_mut(s, i).into_iter().for_each(|p| delete_mod(p, k)),
    }
}
