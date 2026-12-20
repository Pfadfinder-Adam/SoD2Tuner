//! Checks on the real game files and a COPY of a save:
//! `SOD2_SAVE=<copy.sav> cargo test --release -- --ignored --nocapture`
use super::*;

#[path = "savetab_screens.rs"]
mod screens;

const TRAINING: &str = "DLC2_RedTalon_Outsider_0";

fn skill_ids(ps: &[Prop]) -> Vec<String> {
    let list = get(ps, "Skills").map(items).unwrap_or(&[]);
    list.iter().filter_map(|v| if let Val::Props(s) = v { Some(sval(s, "SkillResourceID")) } else { None }).collect()
}

fn open() -> (Db, sod2save::Save) {
    let db = Db::load(&crate::find_game_paks()).expect("game files");
    let path = std::env::var("SOD2_SAVE").expect("SOD2_SAVE = a copy of a save");
    let save = sod2save::Save::read(&fs::read(path).expect("save file")).expect("save");
    (db, save)
}

#[test]
#[ignore]
fn red_talon_training_adds_no_skill_and_stays_after_write() {
    let (db, mut save) = open();
    let n = survivors(&save).map(items).map_or(0, <[Val]>::len);
    assert!(n > 0);
    for i in 0..n {
        let Some(Val::Props(ps)) = survivors_mut(&mut save).and_then(items_mut).and_then(|v| v.get_mut(i)) else { continue };
        let before = skill_ids(ps);
        apply(ps, Act::AddTrait(TRAINING.into()), &db);
        assert_eq!(skill_ids(ps), before, "survivor {i}");
    }
    let again = sod2save::Save::read(&save.write()).expect("read back");
    for v in survivors(&again).map(items).unwrap_or(&[]) {
        let Val::Props(ps) = v else { continue };
        assert!(trait_ids(ps).iter().any(|t| t == TRAINING));
    }
    println!("survivors checked: {n}");
}

#[test]
#[ignore]
fn a_trait_that_gives_a_skill_still_gives_it() {
    let (db, mut save) = open();
    let Some(Val::Props(ps)) = survivors_mut(&mut save).and_then(items_mut).and_then(|v| v.first_mut()) else { panic!("no survivor") };
    if let Some(v) = get_mut(ps, "Skills").and_then(items_mut) { v.retain(|x| !matches!(x, Val::Props(p) if sval(p, "SkillResourceID") == "RT_Hacking")) }
    apply(ps, Act::AddTrait("DLC2_RedTalon_Hacker".into()), &db);
    assert!(skill_ids(ps).contains(&"RT_Hacking".to_string()));
}

/// every star above the game's limit in the save, and the limits the game data gives
#[test]
#[ignore]
fn star_limits_on_real_data() {
    let (db, save) = open();
    let max = |skill: &str, t: &[&str]| db.max_level(skill, &t.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    assert_eq!(max("RT_Hacking", &["Default", "DLC2_RedTalon_Hacker"]), 1);
    assert_eq!(max("Law", &["Default"]), 1);
    assert_eq!(max("Cardio", &["Default"]), 7);
    assert_eq!(max("Medicine", &["Default", "Medicine_Career_HospitalAdmin"]), 7);
    for v in survivors(&save).map(items).unwrap_or(&[]) {
        let Val::Props(ps) = v else { continue };
        let ids = trait_ids(ps);
        for s in get(ps, "Skills").map(items).unwrap_or(&[]) {
            let Val::Props(s) = s else { continue };
            let (id, lvl) = (sval(s, "SkillResourceID"), ival(s, "CurrentLevel"));
            let top = db.max_level(&id, &ids);
            if lvl > top { println!("over: {id} {lvl} > {top}, by {}", sval(s, "GrantingTraitID")); }
        }
    }
}

/// the one star rule of mod 906 v3 needs the trait "Default" on every survivor
#[test]
#[ignore]
fn every_survivor_has_the_default_trait() {
    let (_, save) = open();
    let all = survivors(&save).map(items).unwrap_or(&[]);
    let without: Vec<_> = all.iter().filter_map(|v| if let Val::Props(ps) = v { Some(trait_ids(ps)) } else { None }).filter(|t| !t.iter().any(|x| x == "Default")).collect();
    println!("survivors {}, without Default: {without:?}", all.len());
    assert!(without.is_empty());
}

/// for app_pictures.rs: the game files are read
pub(crate) fn ready(t: &SaveTab) -> bool { t.db.lock().unwrap().is_some() }
/// for app_pictures.rs: page 0..=4, 5 = survivors with an opened skill, 6 = a survivor whose 5th skill has no levels; + 10 * opened window
/// three mods in the first slot of the list (only in memory)
fn add_mods(s: &mut sod2save::Save) {
    let mut v = base_slots(s);
    v.sort_by_key(|x| slot_group(&x.id));
    let Some(i) = v.iter().find(|x| !x.id.contains("LegacyBoon")).map(|x| x.idx) else { return };
    let dir = "/Game/Items/FacilityModItems/";
    for m in ["GardenMods/FacilityMod_Garden_EnrichedSeeds", "FacilityMod_Generic_SmallTank", "FacilityMod_Generic_Minifridge"] {
        let name = m.rsplit('/').next().unwrap();
        apply_base(s, BAct::AddMod(i, format!("{dir}{m}.{name}_C"), String::new()));
    }
}

pub(crate) fn show(t: &mut SaveTab, view: u8) {
    if let Some(i) = t.files.iter().position(|p| p.to_string_lossy().contains("Heartland_0")).filter(|i| *i != t.sel) { t.sel = i; t.open(); }
    let (picker, view) = (view / 10, view % 10);
    (t.view, t.picker, t.sel_item, t.veh) = (if view == 7 { 5 } else if view < 5 { view } else { 0 }, picker, Some(1), 0);
    if view == 3 { if let Some(s) = t.save.as_mut().filter(|s| base_slots(s).iter().all(|x| x.mods.is_empty())) { add_mods(s); } }
    t.sel_skill = if view == 5 { "Cardio".into() } else { String::new() };
    t.surv = if view == 6 { no_level_skill(t).expect("nobody has a 5th skill without levels") } else { 0 };
}

/// for app_pictures.rs: the map files are read
pub(crate) fn map_ready(t: &SaveTab) -> bool { t.map.ready() }

/// for app_pictures.rs: the first survivor gets this 5th skill (and specialization), only in memory
pub(crate) fn show_fifth(t: &mut SaveTab, skills: &[(&str, i32)]) {
    show(t, 0);
    let guard = t.db.lock().unwrap();
    let Some(Ok(db)) = guard.as_ref() else { panic!("no game data") };
    let Some(Val::Props(ps)) = t.save.as_mut().and_then(survivors_mut).and_then(items_mut).and_then(|v| v.first_mut()) else { panic!("no survivor") };
    let core = |id: &str| ["Cardio", "Wits", "Fighting", "Shooting"].iter().any(|c| id.starts_with(c));
    if let Some(v) = get_mut(ps, "Skills").and_then(items_mut) { v.retain(|x| matches!(x, Val::Props(p) if core(&sval(p, "SkillResourceID")))) }
    for (id, lvl) in skills {
        add_skill(ps, id, "Default");
        let at = skill_ids(ps).iter().position(|x| x == id).unwrap();
        apply(ps, Act::Level(at, *lvl), db);
    }
    t.sel_skill = skills.last().map_or(String::new(), |s| s.0.to_string());
}

fn no_level_skill(t: &SaveTab) -> Option<usize> {
    let guard = t.db.lock().unwrap();
    let Some(Ok(db)) = guard.as_ref() else { return None };
    items(survivors(t.save.as_ref()?)?).iter().position(|v| {
        let Val::Props(ps) = v else { return false };
        skill_ids(ps).iter().any(|id| db.skills.get(id).is_some_and(|d| !d.core) && db.max_level(id, &trait_ids(ps)) == 1)
    })
}

/// Every picture the window may show: what the game files name and what the decoder says.
#[test]
#[ignore]
fn pictures_of_items() {
    let db = Db::load(&crate::find_game_paks()).expect("game files");
    let state = |obj: &str| match obj {
        "" | "None" => "no name in the item".to_string(),
        _ => match db.read(&Db::obj_to_pak(obj)) {
            None => format!("no file {obj}"),
            Some(d) => crate::tex::decode(&d).map_or_else(|e| format!("{e}: {obj}"), |_| "ok".into()),
        },
    };
    let mut bad = 0;
    for it in db.items.values() {
        println!("ROW {} | {} | {} | {} | {}", it.class, it.name, crate::gamedb::gt(&it.name), it.max_stack, it.desc.replace(['\r', '\n'], " "));
        let (a, b) = (state(&it.fills), state(&it.lines));
        if a == "ok" && b == "ok" { continue; }
        bad += 1;
        println!("ITEM {} | {} | {} | fills: {a} | lines: {b}", it.cat, it.class, it.name);
    }
    for (kind, name, obj) in db.facilities.values().map(|x| ("FAC", &x.name, &x.icon)).chain(db.skills.values().map(|x| ("SKILL", &x.name, &x.icon))) {
        let s = state(obj);
        if s != "ok" { println!("{kind} {name} | {s}"); }
    }
    for x in db.skills.values().filter(|x| !x.spec_of.is_empty()) {
        println!("SPEC {} | {} | {}", x.name, x.icon, db.skill_by_asset(&x.spec_of).map_or("", |b| &b.icon));
    }
    println!("{bad} of {} items without a full picture", db.items.len());
}

/// Every object of every save on the real maps: how many were found and how many are in the save.
#[test]
#[ignore]
fn map_objects() {
    let db = Db::load(&crate::find_game_paks()).expect("game files");
    for p in save_dir_files() {
        let s = sod2save::Save::read(&fs::read(&p).unwrap()).unwrap();
        for (i, m) in map_saves(&s).iter().enumerate() {
            let a = sval(m, "MapArchetype");
            let w = match crate::worldmap::load(&db.files(), &a) { Ok(w) => w, Err(e) => { println!("{:?} {a}: {e}", p.file_name()); continue } };
            let v = map_data::objects(&s, i, &w, &db);
            let n = |k| v.iter().filter(|o| o.kind == k).count();
            println!("{:?} {a} {}", p.file_name().unwrap(), map_data::KINDS.map(|k| format!("{} {}", k.1, n(k.0))).join(", "));
            for o in v.iter().filter(|o| map_data::KINDS[..map_data::OBJECTS].iter().any(|k| k.0 == o.kind)) { println!("   {:?} {} {:?} {:?}", o.kind, o.title, o.pos, o.rows); }
            let saved = get(m, "SiteCollection").map(kids).and_then(|k| get(k, "MapSiteSaves")).map_or(0, |x| items(x).len());
            let shown: usize = map_data::KINDS[map_data::OBJECTS..].iter().map(|k| n(k.0)).sum();
            println!("   places in the save {saved}, on the map {shown}");
            let land = |o: &&map_data::Obj| (0..2).all(|k| o.pos[k] > w.land[0][k] - 30000.0 && o.pos[k] < w.land[1][k] + 30000.0);
            for o in v.iter().filter(|o| !land(o)) { println!("   OFF THE MAP {:?} {} {:?}", o.kind, o.title, o.pos); }
            assert_eq!(saved, shown, "places of the save without a place on the map");
        }
    }
}
