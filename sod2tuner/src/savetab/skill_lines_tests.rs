use super::*;
use crate::savetab::{skill_cards::skill_groups, survivors_ui::known_ids};
use crate::gamedb::Buff;

fn skill(id: &str, levels: bool, spec_of: &str) -> Skill {
    let e = || vec![vec![]; 8];
    Skill { id: id.into(), asset: format!("x/{}definition.uasset", id.to_lowercase()), levels, spec_of: spec_of.into(), benefits: e(), buffs: e(), cbuffs: e(), ebuffs: e(), ..Default::default() }
}

fn db() -> Db {
    let mut db = Db::default();
    for (row, stat, value) in [("hp", "HealthMax", 10.0), ("morale", "CharacterMorale", 2.0), ("morale_more", "CharacterMorale", 2.0)] { db.char_buffs.insert(row.into(), Buff { stat: stat.into(), value }); }
    for s in ["HealthMax", "CharacterMorale"] { db.stat_names.insert(s.into(), s.into()); }
    let mut hobby = skill("Painting", false, "");
    hobby.buffs[0].push("morale".into());
    let mut cooking = skill("Cooking", true, "");
    cooking.cbuffs[0].push("KnowledgeCooking".into());
    cooking.desc = "<p>Unlocks Kitchen 2.</p><p>Improve at Kitchens.</p>".into();
    let mut nutrition = skill("Cooking_Nutrition", true, "CookingDefinition");
    nutrition.ebuffs[7].push("hp".into());
    let mut cardio = skill("Cardio", true, "");
    for n in [2, 5] { cardio.benefits[n].push(format!("bonus {n}")); }
    let mut foraging = skill("Foraging", true, "GardeningDefinition");
    foraging.buffs[0].push("morale".into());
    foraging.buffs[7] = vec!["morale".into(), "morale_more".into()];
    for s in [foraging, hobby, cooking, nutrition, cardio, skill("Utilities", true, "")] { db.skills.insert(s.id.clone(), s); }
    db
}

fn lines(id: &str, lvl: i32, max: i32) -> Vec<String> {
    let db = db();
    gives(&db, db.skill(id).unwrap(), lvl, max).iter().map(|g| format!("{}{}: {}", if g.on { "+" } else { "-" }, g.at, g.what.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join("; "))).collect()
}

#[test]
fn a_hobby_gives_all_at_once() { assert_eq!(lines("Painting", 1, 1), [format!("+{}: CharacterMorale +2", t("Сразу"))]); }

#[test]
fn a_base_skill_tells_its_knowledge_and_the_choice_at_the_last_star() {
    assert_eq!(lines("Cooking", 3, 7), [format!("+{}: Unlocks Kitchen 2.", t("Сразу")), format!("-7★: {}", t("выбор специализации"))]);
}

#[test]
fn a_bonus_for_everyone_is_read_and_nothing_at_once_gives_no_line() {
    assert_eq!(lines("Cooking_Nutrition", 1, 7), [format!("-7★: {}: HealthMax +10", t("Всем"))]);
    assert_eq!(lines("Cooking_Nutrition", 7, 7), [format!("+7★: {}: HealthMax +10", t("Всем"))]);
    assert!(lines("Cooking_Nutrition", 1, 1).is_empty(), "a trait keeps the skill at one star");
}

#[test]
fn a_second_buff_with_the_same_text_is_kept() {
    assert_eq!(lines("Foraging", 1, 7)[1], "-7★: CharacterMorale +2");
}

#[test]
fn of_many_bonuses_the_nearest_is_shown() {
    assert_eq!(lines("Cardio", 0, 7), ["-2★: bonus 2"]);
    assert_eq!(lines("Cardio", 2, 7), ["-5★: bonus 5"]);
    assert_eq!(lines("Cardio", 7, 7), ["+5★: bonus 5"]);
}

#[test]
fn a_skill_is_found_in_any_letter_case() {
    let db = db();
    assert_eq!(db.skill("utilities").unwrap().id, "Utilities");
    assert!(db.skill("Nothing").is_none());
    let groups = skill_groups(&db, &known_ids(&db, vec![(0, "utilities".into(), 7)]));
    let g = groups.iter().find(|g| !g.core).unwrap();
    assert_eq!((g.id.as_str(), g.base), ("Utilities", Some((0, 7))));
}
