//! Developer check of the save tab without the window.
use super::*;
mod stores;
mod world;

/// survivors as text + write == read check
pub fn selftest(game_paks: &str, sav: &str) -> String {
    let db = match Db::load(game_paks) { Ok(d) => d, Err(e) => return format!("db: {e}") };
    let mut o = format!("db: {} skills, {} traits, {} char buffs, {} comm buffs, {} stat names\n", db.skills.len(), db.traits.len(), db.char_buffs.len(), db.comm_buffs.len(), db.stat_names.len());
    let b = match fs::read(sav) { Ok(b) => b, Err(e) => return format!("{o}read: {e}") };
    let mut s = match sod2save::Save::read(&b) { Ok(s) => s, Err(e) => return format!("{o}parse: {e}") };
    o += &grants(&db);
    let body = sod2save::Save::body(&b).map(|x| x.2).unwrap_or_default();
    o += &format!("roundtrip body same: {}\n", s.body_bytes() == body);
    o += &world::community(&b, sav, &db);
    o += &world::plague(&b);
    o += &world::neighbours(&b);
    o += &world::clone_survivor(&b, &db);
    o += &stores::locker_ops(&b, &db);
    o += &stores::base_ops(&b, &db);
    o += &people(&s, &db);
    o += &first_skills(&mut s, &db);
    o += &stores::slot_list(&s, &db);
    o += &stores::car_list(&mut s, &db);
    if let Some(Val::Props(ps)) = survivors_mut(&mut s).and_then(items_mut).and_then(|v| v.get_mut(0)) {
        apply(ps, Act::AddTrait("Stamina_Attribute_CompetitiveEater_V2".into()), &db);
        apply(ps, Act::AddSkill("Medicine".into()), &db);
    }
    o += &stores::locker_list(&mut s, &db);
    o + &added(&s.write())
}

fn props_of(v: &Val) -> &[Prop] { if let Val::Props(p) = v { p } else { &[] } }
fn list<'a>(ps: &'a [Prop], name: &str) -> &'a [Val] { get(ps, name).map(items).unwrap_or(&[]) }

/// skills that a trait gives
fn grants(db: &Db) -> String {
    let ids = ["Medicine", "Chemistry", "Comedy", "Tattoos", "RT_Hacking", "Gardening", "Cooking", "Cardio_Marathon", "Wits_Veterancy", "Wits_Resourceful", "RT_GutPacking"];
    let line = |sk: &str| format!("GRANT {sk} levels={:?} trait={:?}\n", db.skills.get(sk).map(|d| d.levels), db.grant_trait(sk).map(|t| (t.id.clone(), clean(&t.name))));
    ids.into_iter().map(line).collect()
}

/// every survivor: skills and traits with their effects
fn people(s: &sod2save::Save, db: &Db) -> String {
    let (mut o, mut icons) = (String::new(), 0);
    for ps in survivors(s).map(items).unwrap_or(&[]).iter().map(props_of) {
        o += &format!("== {} {}\n", text_of(ps, "FirstName"), text_of(ps, "LastName"));
        for x in list(ps, "Skills").iter().map(props_of) {
            let d = db.skills.get(&sval(x, "SkillResourceID"));
            if d.and_then(|d| db.read(&Db::obj_to_pak(&d.icon))).is_some_and(|b| crate::tex::decode(&b).is_ok()) { icons += 1; }
            o += &skill_line(x, db);
        }
        for x in list(ps, "Traits").iter().map(props_of) { o += &trait_line(x, db); }
    }
    o + &format!("skill icons decoded: {icons}\n")
}

fn skill_line(x: &[Prop], db: &Db) -> String {
    let id = sval(x, "SkillResourceID");
    let lvl = if let Some(Val::I32(l)) = get(x, "CurrentLevel").map(|p| &p.val) { *l } else { 0 };
    let d = db.skills.get(&id);
    let effects: Vec<String> = d.map(|d| d.now(db, lvl)).unwrap_or_default();
    format!("  skill {id} ({}) lvl {lvl}: {}\n", d.map_or("?", |d| d.name.as_str()), effects.join("; "))
}

fn trait_line(x: &[Prop], db: &Db) -> String {
    let id = sval(x, "TraitResourceID");
    match db.traits.get(&id) {
        Some(d) if !d.visible() => String::new(),
        Some(d) => format!("  trait {id} = {}: {} | {}\n", d.name, db.char_effects(&d.cbuffs).join("; "), db.comm_effects(&d.mbuffs).join("; ")),
        None => format!("  trait {id} = ?\n"),
    }
}

/// skill groups of the first survivor; then skill 2 goes away and "Wits" is added
fn first_skills(s: &mut sod2save::Save, db: &Db) -> String {
    let mut o = String::new();
    if let Some(v) = survivors(s).map(items).and_then(|v| v.first()) {
        let sk: Vec<(usize, String, i32)> = list(props_of(v), "Skills").iter().map(props_of).enumerate().map(|(i, x)| (i, sval(x, "SkillResourceID"), ival(x, "CurrentLevel"))).collect();
        for g in skill_groups(db, &sk) { o += &format!("GROUP {} core={} base={:?} spec={:?} has_specs={}\n", g.id, g.core, g.base, g.spec, g.has_specs); }
    }
    let Some(Val::Props(ps)) = survivors_mut(s).and_then(items_mut).and_then(|v| v.first_mut()) else { return o };
    apply(ps, Act::DelSkill(2), db);
    apply(ps, Act::AddSkill("Wits".into()), db);
    let ids: Vec<String> = list(ps, "Skills").iter().map(props_of).map(|x| format!("{}:{}", sval(x, "SkillResourceID"), ival(x, "CurrentLevel"))).collect();
    o + &format!("READD Wits -> {}\n", ids.join(" "))
}

/// the trait and the skill added to the first survivor, read back from the written save
fn added(bytes: &[u8]) -> String {
    let s = match sod2save::Save::read(bytes) { Ok(s) => s, Err(e) => return format!("re-read FAILED: {e}\n") };
    let Some(ps) = survivors(&s).map(items).and_then(|v| v.first()).map(props_of) else { return String::new() };
    let mut o = String::new();
    if let Some(p) = list(ps, "Traits").last().map(props_of) {
        let recs = list(p, "CharacterBuffRecords");
        o += &format!("added trait: {} recs {}\n", sval(p, "TraitResourceID"), recs.len());
        for r in recs.iter().map(props_of) { o += &format!("   {} {}\n", sval(r, "BuffResourceID"), sval(r, "StatType")); }
    }
    if let Some(p) = list(ps, "Skills").last().map(props_of) { o += &format!("added skill: {}\n", sval(p, "SkillResourceID")); }
    o
}
