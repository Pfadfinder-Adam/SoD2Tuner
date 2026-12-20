//! Fence for the loader: all game data as text, to compare two versions of the code.
//! SOD2_DUMP=<file> cargo test --release game_data_as_text -- --ignored
use super::*;

fn lines<V: std::fmt::Debug>(name: &str, rows: impl IntoIterator<Item = (String, V)>) -> String {
    let mut v: Vec<String> = rows.into_iter().map(|(k, v)| format!("{name} {k} {v:?}\n")).collect();
    v.sort();
    v.concat()
}

#[test]
#[ignore]
fn game_data_as_text() {
    let db = Db::load(&crate::find_game_paks()).unwrap();
    let flags = |s: &std::collections::HashSet<String>| s.iter().map(|x| (x.clone(), ())).collect::<Vec<_>>();
    let texts = RU.get().cloned().unwrap_or_default();
    assert!(db.skills.len() > 100 && db.traits.len() > 500 && db.items.len() > 500 && texts.len() > 1000);
    let all = [
        lines("skill", db.skills.clone()),
        lines("trait", db.traits.clone()),
        lines("char_buff", db.char_buffs.clone()),
        lines("comm_buff", db.comm_buffs.clone()),
        lines("slot_buff", db.slot_buffs.clone()),
        lines("stat", db.stat_names.clone()),
        lines("stat_bad", flags(&db.stat_bad)),
        lines("stat_hidden", flags(&db.stat_hidden)),
        lines("item", db.items.clone()),
        lines("vehicle", db.vehicles.clone()),
        lines("facility", db.facilities.clone()),
        lines("modtype", db.modtypes.clone()),
        lines("passive", db.passives.clone()),
        lines("ru", texts.iter().map(|(k, v)| (k.clone(), (v.clone(), clean(v))))),
    ];
    if let Ok(f) = std::env::var("SOD2_DUMP") {
        fs::write(f, all.concat()).unwrap();
    }
}

#[test]
fn wrong_numbers_of_the_russian_text() {
    assert_eq!(with_numbers_of("+5 Storage (Fuel)", "+2 ед. хранения для топлива"), "+5 ед. хранения для топлива");
    assert_eq!(with_numbers_of("Crafts .22, 9mm, .45 Rounds", "калибров 9 мм, .22 и .45"), "калибров 9 мм, .22 и .45");
    assert_eq!(with_numbers_of("Resting Removes Injuries", "+30% к лечению ран"), "+30% к лечению ран");
}

/// Every mod a person can install has its effect line; prints them all.
#[test]
#[ignore]
fn effects_of_facility_mods() {
    let db = Db::load(&crate::find_game_paks()).unwrap();
    let mut nothing = vec![];
    for i in db.items.values().filter(|i| i.cat == "FacilityMod") {
        let Some(m) = db.modtypes.get(&i.modt.to_lowercase()) else { println!("NO TYPE {}", i.class); continue };
        println!("MOD {} | {} | {} | {}", clean(&i.name), m.effect, m.effect_text(), clean(&m.desc));
        if m.effect.is_empty() { nothing.push(clean(&i.name)); }
    }
    println!("WITHOUT {nothing:?}");
    // the test mod and the cut textbook set
    assert!(nothing.len() <= 2, "{nothing:?}");
}

/// What the stars of every skill with levels give, as the skill panel shows it (mods of LOCALAPPDATA included).
#[test]
#[ignore]
fn what_levels_give() {
    crate::i18n::set_en(true);
    let db = Db::load(&crate::find_game_paks()).unwrap();
    let mut nothing = vec![];
    for s in db.skills.values().filter(|s| s.levels) {
        let shown: Vec<String> = (1..=7).flat_map(|l| s.adds_pol(&db, l).into_iter().map(move |e| format!("{l}★ {}", e.0))).collect();
        let rows: usize = (1..=7).map(|l| s.buffs[l].len() + s.cbuffs[l].len() + s.ebuffs[l].len() + s.benefits[l].len()).sum();
        let kids = db.skills.values().filter(|x| !x.spec_of.is_empty() && db.skill_by_asset(&x.spec_of).is_some_and(|p| p.id == s.id)).count();
        println!("LEVELS {} | spec {} | specs of it {kids} | rows {rows} | shown {} | {}", s.id, !s.spec_of.is_empty(), shown.len(), shown.last().cloned().unwrap_or_default());
        if shown.is_empty() { nothing.push(s.id.as_str()); }
    }
    // with mod 906 v3 a skill capped at one star for everyone has no more star bonuses: that is right
    nothing.retain(|id| db.max_level(id, &["Default".to_string()]) > 1);
    assert_eq!(nothing, ["Chemistry", "Computers", "Cooking", "Craftsmanship", "Gardening", "Mechanics", "Medicine", "Utilities"]);
}

/// What every facility and every slot passive gives; prints them all.
#[test]
#[ignore]
fn what_facilities_give() {
    let start = std::time::Instant::now();
    let db = Db::load(&crate::find_game_paks()).unwrap();
    println!("LOADED in {:?}", start.elapsed());
    let show = |g: &gives::Gives| format!("{} | {:?} | needs: {} | {} | icon {}", clean(&g.name), g.effects(&db), g.needs(&db), clean(&g.desc), g.icon.rsplit('/').next().unwrap_or(""));
    let mut f: Vec<_> = db.facilities.values().collect();
    f.sort_by_key(|f| &f.class);
    for x in &f {
        println!("FAC {} | {} | {}", x.title(), x.class.rsplit('/').next().unwrap(), clean(&x.brief));
        for g in db.facility_gives(&x.class) { println!("    {}", show(g)); }
    }
    for p in db.passives.values() { println!("PAS {} | {}", p.class.rsplit('/').next().unwrap(), db.passive_gives(&p.class).map(show).unwrap_or("MISSING".into())); }
    assert!(db.passives.values().all(|p| db.passive_gives(&p.class).is_some()));
    assert!(f.iter().filter(|x| !db.facility_gives(&x.class).is_empty()).count() > 150);
}
