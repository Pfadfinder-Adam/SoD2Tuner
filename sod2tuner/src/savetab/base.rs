//! Facilities, slots and passives in the save.
use super::*;

pub(super) fn slot_saves(s: &sod2save::Save) -> Option<&Prop> { get(&s.props, "CommunitySave").map(kids).and_then(|k| get(k, "BaseSave")).map(kids).and_then(|k| get(k, "FacilitySlotSaves")).map(kids).and_then(|k| get(k, "FacilitySlotSaves")) }
pub(super) fn slot_saves_mut(s: &mut sod2save::Save) -> Option<&mut Vec<Val>> { get_mut(&mut s.props, "CommunitySave").and_then(kids_mut).and_then(|k| get_mut(k, "BaseSave")).and_then(kids_mut).and_then(|k| get_mut(k, "FacilitySlotSaves")).and_then(kids_mut).and_then(|k| get_mut(k, "FacilitySlotSaves")).and_then(items_mut) }

pub struct Slot { pub(super) idx: usize, pub(super) id: String, pub(super) class: String, pub(super) state: String, pub(super) mods: Vec<String> }

pub(super) fn base_slots(s: &sod2save::Save) -> Vec<Slot> {
    let mut v = vec![];
    for (i, x) in slot_saves(s).map(items).unwrap_or(&[]).iter().enumerate() {
        let Val::Props(p) = x else { continue };
        let mods = get(p, "ModItems").map(items).unwrap_or(&[]).iter().filter_map(|m| if let Val::Str(s) = m { Some(s.s.clone()) } else { None }).collect();
        v.push(Slot { idx: i, id: sval(p, "ID"), class: sval(p, "facility"), state: sval(p, "FacilityState").rsplit("::").next().unwrap_or("").to_string(), mods });
    }
    v
}

/// slot group by its id: 0 built-in, 1 large, 2 small, 3 outpost, 4 other
pub(super) fn slot_group(id: &str) -> usize {
    let l = id.to_lowercase();
    if l.contains("builtin") { 0 } else if l.contains("large") { 1 } else if l.contains("small") { 2 } else if l.starts_with("outpost") { 3 } else { 4 }
}

/// facility states of the save (EFacilityState) with labels
pub(super) const FSTATES: &[(&str, &str)] = &[("Completed", "Готова"), ("Building", "Строится"), ("Damaged", "Повреждена"), ("Infested", "Заражена"), ("Destroyed", "Разрушена")];
/// legacy boon values (save CommunitySave.ChosenLegacyBoons, NameProperty x2)
pub(super) const BOONS: &[(&str, &str)] = &[("None", "Нет"), ("Builder", "Строитель"), ("Trader", "Торговец"), ("Warlord", "Военачальник"), ("Sheriff", "Шериф")];

pub(super) fn state_col(s: &str) -> egui::Color32 { match s { "Completed" | "" => C_GOOD, "Building" => C_WARN, _ => C_BAD } }

pub(super) fn homesite_slots(s: &sod2save::Save) -> &[Val] { get(&s.props, "HomsiteStateSave").map(kids).and_then(|k| get(k, "HomesiteSlots")).map(items).unwrap_or(&[]) }
pub(super) fn homesite_slots_mut(s: &mut sod2save::Save) -> Option<&mut Vec<Val>> { get_mut(&mut s.props, "HomsiteStateSave").and_then(kids_mut).and_then(|k| get_mut(k, "HomesiteSlots")).and_then(items_mut) }
pub(super) fn slot_passive(s: &sod2save::Save, id: &str) -> String {
    homesite_slots(s).iter().find_map(|v| if let Val::Props(p) = v { (sval(p, "SlotId") == id).then(|| sval(p, "SlotPassive")) } else { None }).unwrap_or_default()
}
pub(super) fn boons(s: &sod2save::Save) -> Option<[String; 2]> {
    let a = get(&s.props, "CommunitySave").map(kids).and_then(|k| get(k, "ChosenLegacyBoons")).map(items)?;
    let g = |i: usize| match a.get(i) { Some(Val::Str(x)) => x.s.clone(), _ => "None".into() };
    Some([g(0), g(1)])
}

pub(super) enum BAct { Fac(usize, String), State(usize, String), AddMod(usize, String, String), DelMod(usize, usize), Del(usize), Passive(String, String, String), Boon(usize, String) }

fn name_val(v: &str) -> Val { Val::Str(sod2save::prop::FStr::new(v)) }

fn slot_mut(s: &mut sod2save::Save, i: usize) -> Option<&mut Vec<Prop>> {
    match slot_saves_mut(s)?.get_mut(i) { Some(Val::Props(p)) => Some(p), _ => None }
}

fn add_mod(slot: &mut [Prop], item: &str, class: &str) {
    for (list, v) in [("ModItems", item), ("Mods", class)] { if let Some(a) = get_mut(slot, list).and_then(items_mut) { a.push(name_val(v)) } }
}

fn set_passive(s: &mut sod2save::Save, id: &str, fac: &str, passive: &str) {
    let Some(v) = homesite_slots_mut(s) else { return };
    if let Some(Val::Props(p)) = v.iter_mut().find(|x| matches!(x, Val::Props(p) if sval(p, "SlotId") == id)) { set_str(p, "SlotPassive", passive); return; }
    // no entry for this slot: copy an entry and fill it (the game keeps one per slot)
    let Some(Val::Props(mut e)) = v.first().cloned() else { return };
    for (k, x) in [("SlotId", id), ("facility", fac), ("State", "EFacilityState::Completed"), ("SlotPassive", passive)] { set_str(&mut e, k, x); }
    v.push(Val::Props(e));
}

fn set_boon(s: &mut sod2save::Save, i: usize, boon: &str) {
    use sod2save::prop::{FStr, Head};
    let Some(cs) = get_mut(&mut s.props, "CommunitySave").and_then(kids_mut) else { return };
    if get(cs, "ChosenLegacyBoons").is_none() {
        cs.push(Prop { name: FStr::new("ChosenLegacyBoons"), ty: FStr::new("ArrayProperty"), idx: 0, head: Head::Arr(FStr::new("NameProperty")), guid: None, val: Val::Arr { tag: None, items: vec![name_val("None"), name_val("None")] } });
    }
    let Some(v) = get_mut(cs, "ChosenLegacyBoons").and_then(items_mut) else { return };
    while v.len() < 2 { v.push(name_val("None")) }
    v[i] = name_val(boon);
}

pub(super) fn apply_base(s: &mut sod2save::Save, a: BAct) {
    match a {
        BAct::Fac(i, c) => if let Some(p) = slot_mut(s, i) { set_str(p, "facility", &c) },
        BAct::State(i, st) => if let Some(p) = slot_mut(s, i) { set_str(p, "FacilityState", &format!("EFacilityState::{st}")) },
        BAct::AddMod(i, item, m) => if let Some(p) = slot_mut(s, i) { add_mod(p, &item, &m) },
        BAct::DelMod(i, k) => if let Some(p) = slot_mut(s, i) { for n in ["ModItems", "Mods"] { remove_at(p, n, k) } },
        BAct::Del(i) => if let Some(v) = slot_saves_mut(s).filter(|v| i < v.len()) { v.remove(i); },
        BAct::Passive(id, fac, pv) => set_passive(s, &id, &fac, &pv),
        BAct::Boon(i, b) => set_boon(s, i, &b),
    }
}
