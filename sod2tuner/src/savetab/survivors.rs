//! One survivor: simple fields, skills, traits.
use super::tree::*;
use super::*;

/// What a click on the survivor page does to the survivor.
pub enum Act {
    Flags(u8),
    Cure,
    Level(usize, i32),
    DelSkill(usize),
    AddSkill(String),
    DelTrait(usize),
    AddTrait(String),
    F32(&'static str, f32),
    Str(&'static str, String),
}

/// Conditions that Cure sets to 0, with their labels.
pub(super) const CURE: &[(&str, &str)] = &[
    ("PlagueTimer", "Кровавая чума"),
    ("SicknessCounter", "Болезнь"),
    ("FatigueCounter", "Усталость"),
    ("TraumaCounter", "Травма"),
    ("PainkillerAddictionCounter", "Зависимость от обезболивающих"),
    ("StimulantAddictionCounter", "Зависимость от стимуляторов"),
];

/// The game keeps the core skills in this order, each followed by its specializations; then come the others.
const SKILL_ORDER: [&str; 4] = ["Cardio", "Wits", "Fighting", "Shooting"];

pub(super) fn apply(ps: &mut [Prop], act: Act, db: &Db) {
    match act {
        Act::Flags(bits) => set_val(ps, "MortalityFlags", Val::U8(bits)),
        Act::Cure => cure(ps),
        Act::Level(i, level) => {
            if let Some(skill) = entry_mut(ps, "Skills", i) {
                set_val(skill, "CurrentLevel", Val::I32(level));
            }
        }
        Act::DelSkill(i) => remove_at(ps, "Skills", i),
        Act::AddSkill(id) => add_skill(ps, &id, "None"),
        Act::DelTrait(i) => remove_at(ps, "Traits", i),
        Act::AddTrait(id) => add_trait(ps, &id, db),
        Act::F32(name, v) => set_val(ps, name, Val::F32(v)),
        Act::Str(name, v) => set_str(ps, name, &v),
    }
}

/// Only a field that exists gets the value.
pub(super) fn set_val(ps: &mut [Prop], name: &str, v: Val) {
    if let Some(p) = get_mut(ps, name) {
        p.val = v;
    }
}

pub(super) fn set_str(ps: &mut [Prop], name: &str, s: &str) {
    set_val(ps, name, string(s));
}

pub(super) fn remove_at(ps: &mut [Prop], list: &str, i: usize) {
    take_entry(ps, list, i);
}

fn cure(ps: &mut [Prop]) {
    for (name, _) in CURE {
        if let Some(Val::F32(x)) = get_mut(ps, name).map(|p| &mut p.val) {
            *x = 0.0;
        }
    }
}

// ---- skills

/// Place of the skill's group in the order of the game.
fn skill_rank(id: &str) -> usize {
    let group = id.split('_').next().unwrap_or(id);
    SKILL_ORDER.iter().position(|core| core.eq_ignore_ascii_case(group)).unwrap_or(SKILL_ORDER.len())
}

/// Where a new skill goes: behind the last one of its group, else behind the groups before it.
fn skill_place(all: &[Val], id: &str) -> usize {
    let rank = skill_rank(id);
    let ranks: Vec<usize> = all.iter().map(|v| skill_rank(&sval(fields(v), "SkillResourceID"))).collect();
    let behind = ranks.iter().rposition(|r| *r == rank).or_else(|| ranks.iter().rposition(|r| *r < rank));
    behind.map_or(0, |i| i + 1)
}

/// `by` = the trait that gives the skill. A survivor who has the skill keeps it as it is.
pub(super) fn add_skill(ps: &mut [Prop], id: &str, by: &str) {
    let Some(all) = entries_mut(ps, "Skills") else { return };
    if all.iter().any(|v| sval(fields(v), "SkillResourceID").eq_ignore_ascii_case(id)) {
        return;
    }
    let Some(Val::Props(sample)) = all.first() else { return };
    let mut skill = sample.clone();
    set_str(&mut skill, "SkillResourceID", id);
    set_str(&mut skill, "GrantingTraitID", by);
    set_val(&mut skill, "CurrentLevel", Val::I32(1));
    set_val(&mut skill, "CurrentXP", Val::F32(0.0));
    let at = skill_place(all, id);
    all.insert(at, Val::Props(skill));
}

// ---- traits

pub(super) fn trait_ids(ps: &[Prop]) -> Vec<String> {
    let all = entries(ps, "Traits").iter().filter(|v| matches!(v, Val::Props(_)));
    all.map(|v| sval(fields(v), "TraitResourceID")).collect()
}

/// Buff records of a new trait, one for each buff the game data knows. Without a record to copy there are none.
fn buff_records(ps: &[Prop], rows: &[String], db: &Db) -> Vec<Val> {
    let mut old = entries(ps, "Traits").iter().flat_map(|v| entries(fields(v), "CharacterBuffRecords"));
    let Some(Val::Props(sample)) = old.next() else { return vec![] };
    let record = |row: &String| {
        let buff = db.char_buffs.get(&row.to_lowercase())?;
        let mut r = sample.clone();
        set_str(&mut r, "BuffResourceID", row);
        set_str(&mut r, "StatType", &format!("ECharacterStatType::{}", buff.stat));
        // the game then takes the value of its table
        set_val(&mut r, "BuffDeltaOverride", Val::F32(f32::MAX));
        Some(Val::Props(r))
    };
    rows.iter().filter_map(record).collect()
}

/// A trait of the game data, and the skills it gives. A trait the survivor has is not added twice.
fn add_trait(ps: &mut [Prop], id: &str, db: &Db) {
    let Some(data) = db.traits.get(id) else { return };
    if !trait_ids(ps).contains(&data.id) {
        let records = buff_records(ps, &data.cbuffs, db);
        let Some(all) = entries_mut(ps, "Traits") else { return };
        let Some(Val::Props(sample)) = all.first() else { return };
        let mut new = sample.clone();
        set_str(&mut new, "TraitResourceID", &data.id);
        if let Some(list) = entries_mut(&mut new, "CharacterBuffRecords") {
            *list = records;
        }
        all.push(Val::Props(new));
    }
    for skill in data.skills.with(SkillOp::Grant).filter_map(|asset| db.skill_by_asset(asset)) {
        add_skill(ps, &skill.id, &data.id);
    }
}

/// What a trait does with skills: one label for each kind of operation.
pub(super) fn trait_skill_lines(ui: &mut egui::Ui, db: &Db, d: &crate::gamedb::Trait) {
    let kinds = [
        (SkillOp::Grant, "Даёт навык", C_GOOD),
        (SkillOp::OpenAll, "Открывает все специализации навыка", C_GOOD),
        (SkillOp::Open, "Можно выбрать специализацию", C_GOOD),
        (SkillOp::Block, "Нельзя выбрать специализацию", C_BAD),
    ];
    let name = |asset: &str| db.skill_by_asset(asset).map_or_else(|| asset.to_string(), |s| clean(&s.name));
    for (op, title, color) in kinds {
        let names: Vec<String> = d.skills.with(op).map(name).collect();
        if !names.is_empty() {
            ui.label(colored(format!("➜ {}: {}", t(title), names.join(", ")), color));
        }
    }
}
