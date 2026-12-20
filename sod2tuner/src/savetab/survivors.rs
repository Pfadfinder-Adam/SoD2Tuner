//! Edits of one survivor in the save.
use super::*;

pub enum Act { Flags(u8), Cure, Level(usize, i32), DelSkill(usize), AddSkill(String), DelTrait(usize), AddTrait(String), F32(&'static str, f32), Str(&'static str, String) }

/// ids of the survivor's traits
pub(super) fn trait_ids(ps: &[Prop]) -> Vec<String> {
    let list = get(ps, "Traits").map(items).unwrap_or(&[]);
    list.iter().filter_map(|v| if let Val::Props(s) = v { Some(sval(s, "TraitResourceID")) } else { None }).collect()
}

/// lines of a trait card: skills it gives, specializations it opens or blocks
pub(super) fn trait_skill_lines(ui: &mut egui::Ui, db: &Db, d: &crate::gamedb::Trait) {
    let rows = [
        (SkillOp::Grant, "Даёт навык", C_GOOD),
        (SkillOp::OpenAll, "Открывает все специализации навыка", C_GOOD),
        (SkillOp::Open, "Можно выбрать специализацию", C_GOOD),
        (SkillOp::Block, "Нельзя выбрать специализацию", C_BAD),
    ];
    for (op, title, color) in rows {
        let names: Vec<String> = d.skills.with(op).filter_map(|a| db.skill_by_asset(a)).map(|s| clean(&s.name)).collect();
        if names.is_empty() { continue; }
        ui.label(egui::RichText::new(format!("➜ {}: {}", t(title), names.join(", "))).color(color));
    }
}

pub(super) fn set_str(ps: &mut [Prop], k: &str, v: &str) { if let Some(p) = get_mut(ps, k) { p.val = Val::Str(sod2save::prop::FStr::new(v)); } }

pub(super) fn set_val(ps: &mut [Prop], k: &str, v: Val) { if let Some(p) = get_mut(ps, k) { p.val = v } }

/// removes one entry of a list field; nothing happens when there is no such entry
pub(super) fn remove_at(ps: &mut [Prop], list: &str, i: usize) {
    if let Some(v) = get_mut(ps, list).and_then(items_mut).filter(|v| i < v.len()) { v.remove(i); }
}

fn cure(ps: &mut [Prop]) {
    for (field, _) in CURE {
        if let Some(p) = get_mut(ps, field).filter(|p| matches!(p.val, Val::F32(_))) { p.val = Val::F32(0.0) }
    }
}

pub(super) fn apply(ps: &mut Vec<Prop>, a: Act, db: &Db) {
    match a {
        Act::F32(k, v) => set_val(ps, k, Val::F32(v)),
        Act::Str(k, v) => set_str(ps, k, &v),
        Act::Level(si, l) => if let Some(Val::Props(x)) = get_mut(ps, "Skills").and_then(items_mut).and_then(|v| v.get_mut(si)) { set_val(x, "CurrentLevel", Val::I32(l)) },
        Act::DelSkill(si) => remove_at(ps, "Skills", si),
        Act::DelTrait(ti) => remove_at(ps, "Traits", ti),
        Act::Flags(b) => set_val(ps, "MortalityFlags", Val::U8(b)),
        Act::Cure => cure(ps),
        Act::AddSkill(id) => add_skill(ps, &id, "None"),
        Act::AddTrait(id) => add_trait(ps, &id, db),
    }
}

/// a buff record of a trait, made from another record
fn buff_record(tmpl: &[Prop], buff: &str, db: &Db) -> Option<Val> {
    let stat = &db.char_buffs.get(&buff.to_lowercase())?.stat;
    let mut r = tmpl.to_vec();
    set_str(&mut r, "BuffResourceID", buff);
    set_str(&mut r, "StatType", &format!("ECharacterStatType::{stat}"));
    set_val(&mut r, "BuffDeltaOverride", Val::F32(f32::MAX));
    Some(Val::Props(r))
}

fn add_trait(ps: &mut Vec<Prop>, id: &str, db: &Db) {
    let Some(d) = db.traits.get(id) else { return };
    let Some(v) = get_mut(ps, "Traits").and_then(items_mut) else { return };
    // templates from this survivor: a trait element, and a buff record
    let Some(Val::Props(mut el)) = v.first().cloned() else { return };
    let rec = v.iter().find_map(|x| if let Val::Props(p) = x { get(p, "CharacterBuffRecords").and_then(|r| items(r).first().cloned()) } else { None });
    set_str(&mut el, "TraitResourceID", id);
    if let Some(recs) = get_mut(&mut el, "CharacterBuffRecords").and_then(items_mut) {
        recs.clear();
        if let Some(Val::Props(r)) = rec { recs.extend(d.cbuffs.iter().filter_map(|b| buff_record(&r, b, db))); }
    }
    v.push(Val::Props(el));
    // only granted skills: opened specializations are offered by the game at the last star of the base skill
    for s in d.skills.with(SkillOp::Grant).filter_map(|g| db.skill_by_asset(g)) { add_skill(ps, &s.id, id); }
}

pub(super) fn add_skill(ps: &mut Vec<Prop>, id: &str, by: &str) {
    let Some(v) = get_mut(ps, "Skills").and_then(items_mut) else { return };
    if v.iter().any(|x| matches!(x, Val::Props(p) if sval(p, "SkillResourceID").eq_ignore_ascii_case(id))) { return; }
    let Some(Val::Props(mut el)) = v.first().cloned() else { return };
    set_str(&mut el, "SkillResourceID", id);
    set_str(&mut el, "GrantingTraitID", by);
    if let Some(p) = get_mut(&mut el, "CurrentLevel") { p.val = Val::I32(1) }
    if let Some(p) = get_mut(&mut el, "CurrentXP") { p.val = Val::F32(0.0) }
    // keep the game order: Cardio, Wits, Fighting, Shooting (each with its specialization), then the rest
    let rank = |s: &str| ["Cardio", "Wits", "Fighting", "Shooting"].iter().position(|c| s == *c || s.starts_with(&format!("{c}_"))).unwrap_or(4);
    let r = rank(id);
    let at = v.iter().position(|x| matches!(x, Val::Props(p) if rank(&sval(p, "SkillResourceID")) > r)).unwrap_or(v.len());
    v.insert(at, Val::Props(el));
}

/// survivor conditions that a cure sets to 0 (field, label)
pub(super) const CURE: &[(&str, &str)] = &[("PlagueTimer", "Кровавая чума"), ("SicknessCounter", "Болезнь"), ("FatigueCounter", "Усталость"), ("TraumaCounter", "Травма"), ("PainkillerAddictionCounter", "Зависимость от обезболивающих"), ("StimulantAddictionCounter", "Зависимость от стимуляторов")];
