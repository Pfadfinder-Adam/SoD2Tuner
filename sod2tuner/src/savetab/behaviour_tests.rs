//! What the edits of the save editor do, on the made-up save of sample.rs.
//! After every edit the save must still read back, and no link between a slot and an item may break.
use super::sample::{account, db, save, AMMO, FOOD, GUN};
use super::*;

fn p(v: &Val) -> &[Prop] { if let Val::Props(p) = v { p } else { panic!("not a struct") } }
fn list<'a>(ps: &'a [Prop], name: &str) -> &'a [Val] { items(get(ps, name).unwrap_or_else(|| panic!("no {name}"))) }
fn names(ps: &[Prop], name: &str) -> Vec<String> { list(ps, name).iter().map(|v| if let Val::Str(s) = v { s.s.clone() } else { panic!() }).collect() }
fn person(s: &sod2save::Save, i: usize) -> &[Prop] { p(&items(survivors(s).unwrap())[i]) }
fn person_mut(s: &mut sod2save::Save, i: usize) -> &mut Vec<Prop> { kids_of(&mut items_mut(survivors_mut(s).unwrap()).unwrap()[i]) }
fn kids_of(v: &mut Val) -> &mut Vec<Prop> { if let Val::Props(p) = v { p } else { panic!() } }
fn count(s: &sod2save::Save) -> usize { items(survivors(s).unwrap()).len() }
fn on(ps: &[Prop], name: &str) -> bool { matches!(get(ps, name).unwrap().head, sod2save::prop::Head::Bool(1)) }
fn order(s: &sod2save::Save) -> usize { list(library(s).unwrap(), "ItemOrder").len() }
fn field<'a>(s: &'a sod2save::Save, part: &str, name: &str) -> &'a Prop { get(ustruct(s, part), name).unwrap() }
fn map_part<'a>(s: &'a sod2save::Save, name: &str) -> &'a [Prop] { kids(get(map_saves(s)[0], name).unwrap()) }

/// the item a library index means: class, its own properties
fn item(s: &sod2save::Save, gi: i32) -> (String, &[Prop]) {
    let lib = library(s).unwrap();
    let (cat, k) = resolve(lib, gi as usize).unwrap();
    let inst = p(&list(lib, &format!("{cat}ItemInstances"))[k]);
    (names(lib, &format!("{cat}ItemClasses"))[ival(inst, "ClassIndex") as usize].clone(), inst)
}
fn ammo_of(s: &sod2save::Save, gun: i32) -> i32 { ival(kids(get(item(s, gun).1, "AmmoItemInstance").unwrap()), "Index") }
fn stack(s: &sod2save::Save, gi: i32) -> i32 { ival(kids(get(item(s, gi).1, "StackInfo").unwrap()), "StackCount") }

/// the save is written, read again, is the same, and has no broken links
fn sound(s: &sod2save::Save) {
    let again = sod2save::Save::read(&s.write()).expect("reads back");
    assert_eq!(again.body_bytes(), s.body_bytes());
    assert_eq!(integrity::problems(s), Vec::<String>::new());
}

#[test]
fn the_sample_is_sound_and_an_open_and_write_changes_no_byte() {
    sound(&save());
    assert_eq!(save().write(), save().opened());
    assert_eq!(account().write(), account().opened());
}

// ---- survivors as a whole

#[test]
fn a_survivor_file_goes_into_a_save_with_new_items() {
    let (mut s, n) = (save(), order(&save()));
    let data = export_survivor(&s, 0).unwrap();
    assert!(data.starts_with(b"SOD2SURV1\n"));
    assert_eq!(import_survivor(&mut s, &data, 900).unwrap(), "Ann Smith");
    assert_eq!((count(&s), order(&s), ival(person(&s, 2), "ID")), (3, n + 2, 900));
    let refs = surv_refs(person(&s, 2));
    assert_eq!(refs.len(), 2);
    assert!(refs.iter().all(|i| *i as usize >= n), "{refs:?}");
    assert_eq!(item(&s, refs[0]).0, GUN);
    assert_eq!((item(&s, refs[1]).0.as_str(), stack(&s, refs[1])), (AMMO, 5));
    sound(&s);
}

#[test]
fn a_damaged_survivor_or_locker_file_changes_nothing() {
    let s = save();
    for (data, surv) in [(export_survivor(&s, 0).unwrap(), true), (export_locker(&s).unwrap(), false)] {
        for cut in 0..data.len() {
            let mut c = s.clone();
            let failed = if surv { import_survivor(&mut c, &data[..cut], 900).is_err() } else { import_locker(&mut c, &data[..cut]).is_err() };
            assert!(failed, "cut at {cut}");
            assert!(c.body_bytes() == s.body_bytes(), "cut at {cut} changed the save");
        }
        for at in 0..data.len() {
            let (mut c, mut d) = (s.clone(), data.clone());
            d[at] ^= 0xFF;
            let done = if surv { import_survivor(&mut c, &d, 900).is_ok() } else { import_locker(&mut c, &d).is_ok() };
            if done { assert!(sod2save::Save::read(&c.write()).is_ok(), "byte {at}"); } else { assert!(c.body_bytes() == s.body_bytes(), "byte {at} changed the save"); }
        }
    }
}

#[test]
fn a_clone_has_a_new_id_from_the_account_and_its_own_things() {
    let mut t = SaveTab::new();
    (t.save, t.user) = (Some(save()), Some(account()));
    t.surv_op(SAct::Clone(0), &Arc::new(Mutex::new(None))).unwrap();
    let s = t.save.as_ref().unwrap();
    assert_eq!((count(s), t.surv, ival(person(s, 2), "ID")), (3, 2, 500));
    assert_eq!(ival(&t.user.as_ref().unwrap().props, "NextAvailableSurvivorID"), 501);
    assert!(t.dirty && t.user_dirty);
    assert!(surv_refs(person(s, 2)).iter().all(|i| !surv_refs(person(s, 0)).contains(i)));
    sound(s);
}

#[test]
fn without_an_account_file_the_new_id_is_the_highest_plus_one() {
    let mut t = SaveTab::new();
    t.save = Some(save());
    t.surv_op(SAct::Clone(1), &Arc::new(Mutex::new(None))).unwrap();
    assert_eq!(ival(person(t.save.as_ref().unwrap(), 2), "ID"), 43);
    assert!(!t.user_dirty);
}

#[test]
fn a_survivor_is_deleted() {
    let mut t = SaveTab::new();
    (t.save, t.surv) = (Some(save()), 1);
    t.surv_op(SAct::Delete(0), &Arc::new(Mutex::new(None))).unwrap();
    let s = t.save.as_ref().unwrap();
    assert_eq!((count(s), t.surv, text_of(person(s, 0), "FirstName")), (1, 0, "Борис".to_string()));
    sound(s);
    assert!(t.surv_op(SAct::Delete(7), &Arc::new(Mutex::new(None))).is_err());
}

#[test]
fn a_dead_survivor_comes_back_healthy_with_the_things_of_the_body() {
    let mut t = SaveTab::new();
    t.save = Some(save());
    assert_eq!(gone_list(t.save.as_ref().unwrap(), 0), [(0, "Dan Smith".to_string())]);
    t.surv_op(SAct::Back(0, 0), &Arc::new(Mutex::new(None))).unwrap();
    let s = t.save.as_ref().unwrap();
    assert!(gone_list(s, 0).is_empty());
    let d = person(s, 2);
    assert!(!on(d, "bIsDead"));
    for (k, v) in [("CurrentHealth", 100.0), ("CurrentStamina", 100.0), ("FatigueCounter", 0.0), ("SicknessCounter", 0.0), ("TraumaCounter", 0.0)] { assert_eq!(fval(d, k), v, "{k}"); }
    assert_eq!(trait_ids(d), ["Default", "Chef"], "the plague trait is gone");
    let bag = list(kids(get(d, "Inventory").unwrap()), "Slots");
    assert_eq!(bag.iter().map(|x| ival(p(x), "Index")).collect::<Vec<_>>(), [-1, 6], "item 5 is in the locker by now");
    sound(s);
}

#[test]
fn a_departed_survivor_comes_back_as_they_were() {
    let mut t = SaveTab::new();
    t.save = Some(save());
    assert_eq!(gone_list(t.save.as_ref().unwrap(), 1), [(0, "Eve Smith".to_string())]);
    t.surv_op(SAct::Back(1, 0), &Arc::new(Mutex::new(None))).unwrap();
    let s = t.save.as_ref().unwrap();
    let e = person(s, 2);
    assert!(!on(e, "bIsDeparted"));
    assert_eq!((fval(e, "FatigueCounter"), trait_ids(e).len()), (1.5, 3));
    assert!(t.surv_op(SAct::Back(1, 0), &Arc::new(Mutex::new(None))).is_err());
}

#[test]
fn a_file_name_has_only_plain_signs() { assert_eq!(safe_name(" Борис \"Bo\" Smith-2/3 "), "Борис _Bo_ Smith-2_3"); }

// ---- one survivor

fn skills(ps: &[Prop]) -> Vec<(String, i32)> { list(ps, "Skills").iter().map(|x| (sval(p(x), "SkillResourceID"), ival(p(x), "CurrentLevel"))).collect() }

#[test]
fn skills_keep_the_order_of_the_game() {
    let (mut s, db) = (save(), db());
    let ps = person_mut(&mut s, 0);
    apply(ps, Act::DelSkill(1), &db);
    for id in ["Medicine", "Fighting", "Cardio_Marathon", "cooking"] { apply(ps, Act::AddSkill(id.into()), &db); }
    let want = [("Cardio", 3), ("Cardio_Marathon", 1), ("Fighting", 1), ("Shooting", 7), ("Cooking", 1), ("Medicine", 1)];
    assert_eq!(skills(ps), want.map(|(a, b)| (a.to_string(), b)));
    let new = p(&list(ps, "Skills")[1]);
    assert_eq!((fval(new, "CurrentXP"), sval(new, "GrantingTraitID")), (0.0, "None".to_string()));
    add_skill(ps, "Wits", "Chef");
    assert_eq!(sval(p(&list(ps, "Skills")[2]), "GrantingTraitID"), "Chef");
    apply(ps, Act::Level(2, 6), &db);
    assert_eq!(skills(ps)[2], ("Wits".to_string(), 6));
    sound(&s);
}

#[test]
fn a_new_trait_has_the_buffs_of_the_game_data() {
    let (mut s, db) = (save(), db());
    let ps = person_mut(&mut s, 0);
    apply(ps, Act::AddTrait("Strong".into()), &db);
    apply(ps, Act::AddTrait("Nothing".into()), &db);
    assert_eq!(trait_ids(ps), ["Default", "Chef", "Strong"]);
    let recs = list(p(&list(ps, "Traits")[2]), "CharacterBuffRecords");
    let of = |r: &Val| (sval(p(r), "BuffResourceID"), sval(p(r), "StatType"), fval(p(r), "BuffDeltaOverride"));
    assert_eq!(recs.iter().map(of).collect::<Vec<_>>(), [("HP_Up".to_string(), "ECharacterStatType::HealthMax".to_string(), f32::MAX), ("calm".to_string(), "ECharacterStatType::CharacterMorale".to_string(), f32::MAX)]);
    apply(ps, Act::DelTrait(1), &db);
    apply(ps, Act::DelTrait(9), &db);
    assert_eq!(trait_ids(ps), ["Default", "Strong"]);
    sound(&s);
}

#[test]
fn simple_fields_of_a_survivor() {
    let (mut s, db) = (save(), db());
    let ps = person_mut(&mut s, 0);
    for a in [Act::Cure, Act::Flags(0b11), Act::F32("CurrentHealth", 55.0), Act::Str("LeaderTypeID", "Builder".into())] { apply(ps, a, &db); }
    for (k, _) in CURE { assert_eq!(fval(ps, k), 0.0, "{k}"); }
    assert!(matches!(get(ps, "MortalityFlags").unwrap().val, Val::U8(3)));
    assert_eq!((fval(ps, "CurrentHealth"), sval(ps, "LeaderTypeID")), (55.0, "Builder".to_string()));
    sound(&s);
}

// ---- locker

fn cells(s: &sod2save::Save) -> Vec<(String, i32, usize)> { locker_cells(s).into_iter().map(|c| (c.class, c.count, c.gi)).collect() }

#[test]
fn the_locker_shows_its_items() {
    let s = save();
    assert_eq!(cells(&s), [(GUN.to_string(), 1, 1), (FOOD.to_string(), 3, 2), (FOOD.to_string(), 1, 5)]);
    let c = &locker_cells(&s)[1];
    assert_eq!((c.slot, c.has_stack, c.cat.as_str()), (1, true, "Consumable"));
    assert!(!locker_cells(&s)[0].has_stack);
}

#[test]
fn an_item_is_added_with_a_full_stack() {
    let (mut s, db) = (save(), db());
    let soda = "/Game/Items/Consumables/Soda.Soda_C";
    for c in [FOOD, soda, GUN] { add_item(&mut s, &db, c).unwrap(); }
    assert_eq!(cells(&s)[3..], [(FOOD.to_string(), 5, 7), (soda.to_string(), 1, 8), (GUN.to_string(), 1, 9)]);
    assert!(gun_mods(&s, 9).is_empty());
    sound(&s);
    let before = s.body_bytes();
    assert!(add_item(&mut s, &db, "/Game/Nothing.Nothing_C").is_err());
    assert!(add_item(&mut s, &db, "/Game/Items/Melee/Bat.Bat_C").is_err(), "no sample of this kind");
    assert!(s.body_bytes() == before);
}

/// The ammo in a gun of the sample must not be shared by a new gun made from it.
#[test]
fn a_new_gun_does_not_share_ammo() {
    let (mut s, db) = (save(), db());
    add_item(&mut s, &db, GUN).unwrap();
    assert_eq!(ammo_of(&s, 7), -1);
}

#[test]
fn a_copy_of_a_gun_has_its_own_ammo_and_mods() {
    let mut s = save();
    dupe_slot(&mut s, 0).unwrap();
    let new = locker_cells(&s).pop().unwrap().gi;
    assert_eq!(item(&s, new as i32).0, GUN);
    let ammo = ammo_of(&s, new as i32);
    assert!(ammo >= 7 && stack(&s, ammo) == 10);
    assert_eq!(gun_mods(&s, new), gun_mods(&s, 1));
    assert!(dupe_slot(&mut s, 99).is_err());
    sound(&s);
}

#[test]
fn the_number_of_an_item_is_set() {
    let mut s = save();
    set_count(&mut s, 2, 44).unwrap();
    assert_eq!(cells(&s)[1].1, 44);
    assert!(set_count(&mut s, 77, 1).is_err());
    sound(&s);
}

#[test]
fn a_locker_file_goes_into_another_save() {
    let (mut s, data) = (save(), export_locker(&save()).unwrap());
    assert!(data.starts_with(b"SOD2LOCK1\n"));
    assert_eq!(import_locker(&mut s, &data).unwrap(), 3);
    let c = cells(&s);
    assert_eq!(c.len(), 6);
    assert_eq!(c[3..].iter().map(|x| (&x.0, x.1)).collect::<Vec<_>>(), c[..3].iter().map(|x| (&x.0, x.1)).collect::<Vec<_>>());
    sound(&s);
    assert!(import_locker(&mut s, &export_survivor(&save(), 0).unwrap()).is_err(), "another kind of file");
}

#[test]
fn gun_mods_go_on_and_off() {
    let mut s = save();
    gun_mod_edit(&mut s, 1, Some("/Game/Items/Mods/Grip.Grip_C"), None).unwrap();
    assert_eq!(gun_mods(&s, 1), ["/Game/Items/Mods/Scope.Scope_C", "/Game/Items/Mods/Grip.Grip_C"]);
    gun_mod_edit(&mut s, 1, None, Some(0)).unwrap();
    assert_eq!(gun_mods(&s, 1), ["/Game/Items/Mods/Grip.Grip_C"]);
    assert!(gun_mod_edit(&mut s, 2, Some("x"), None).is_err(), "a bandage has no mods");
    sound(&s);
}

// ---- enclaves

#[test]
fn relations_are_read_and_set() {
    let mut s = save();
    let of = |s: &sod2save::Save| enclaves(s).into_iter().map(|e| (e.id, e.name, e.kind, e.people, e.rel)).collect::<Vec<_>>();
    let row = |id, name: &str, rel: &str| (id, name.to_string(), "Trader_Food".to_string(), 1, rel.to_string());
    assert_eq!(of(&s), [row(5, "Farmers", "Friendly"), row(9, "Raiders", "Neutral")]);
    assert_eq!(set_rel(&mut s, 0, Some(9), "Allied").unwrap(), 1);
    assert_eq!(of(&s), [row(5, "Farmers", "Friendly"), row(9, "Raiders", "Allied")]);
    assert_eq!(set_rel(&mut s, 0, None, "Hostile").unwrap(), 2);
    assert!(of(&s).iter().all(|e| e.4 == "Hostile"));
    sound(&s);
}

#[test]
fn the_table_of_relations_is_written_as_it_was_and_a_strange_one_is_left_alone() {
    let mut s = save();
    let raw = raw_of(ecoll(map_saves(&s)[0]), "EnclaveRelationships").to_vec();
    assert_eq!(rel_write(&rel_parse(&raw).unwrap()), raw);
    for cut in 0..raw.len() { assert!(rel_parse(&raw[..cut]).is_none(), "cut at {cut}"); }
    let maps = items_mut(get_mut(kids_mut(get_mut(&mut s.props, "MapSaveCollection").unwrap()).unwrap(), "MapSaves").unwrap()).unwrap();
    let coll = kids_mut(get_mut(kids_of(&mut maps[0]), "EnclaveCollection").unwrap()).unwrap();
    get_mut(coll, "EnclaveRelationships").unwrap().val = Val::Raw(vec![1, 2, 3]);
    let before = s.body_bytes();
    assert!(set_rel(&mut s, 0, None, "Allied").is_err());
    assert!(s.body_bytes() == before);
}

#[test]
fn an_enclave_goes_with_its_relations() {
    let mut s = save();
    delete_enclave(&mut s, 0, 0).unwrap();
    assert_eq!(enclaves(&s).iter().map(|e| e.id).collect::<Vec<_>>(), [9]);
    assert_eq!(rel_parse(raw_of(ecoll(map_saves(&s)[0]), "EnclaveRelationships")).unwrap(), [(1, vec![])]);
    assert!(delete_enclave(&mut s, 0, 5).is_err());
    assert!(delete_enclave(&mut s, 3, 0).is_err());
    sound(&s);
}

// ---- map

#[test]
fn the_whole_map_is_scouted() {
    let mut s = save();
    assert_eq!(scout_stats(map_saves(&s)[0]), (1, 5));
    assert_eq!(reveal_map(&mut s), 4);
    assert_eq!(scout_stats(map_saves(&s)[0]), (5, 5));
    assert_eq!(reveal_map(&mut s), 0);
    sound(&s);
}

#[test]
fn new_loot_keeps_the_cleared_places() {
    let mut s = save();
    assert_eq!(reset_loot(&mut s), 2 + 3 + 7 + 4 + 7);
    let c = map_part(&s, "ContainerCollection");
    assert_eq!((ival(c, "Version"), names(c, "ClearedSites")), (1, vec!["kept".to_string()]));
    for l in ["ContainerSaves", "OpenedContainers"] { assert!(list(c, l).is_empty(), "{l}"); }
    let lib = kids(get(c, "ItemLibrary").unwrap());
    assert!(lib.iter().all(|l| items(l).is_empty()));
    assert_eq!(reset_loot(&mut s), 0);
    sound(&s);
}

#[test]
fn hearts_are_read_changed_and_deleted() {
    let mut s = save();
    let (h, dead) = hearts(&s);
    assert_eq!((h.len(), dead, h[0].loc, h[0].health, h[0].awake), (1, 1, [100.0, 200.0, 300.0], 99.0, true));
    assert_eq!(h[0].guid, "01010101".repeat(4));
    heart_set(&mut s, 0, 0, |p| set_val(p, "Health", Val::F32(5.0))).unwrap();
    assert_eq!(hearts(&s).0[0].health, 5.0);
    assert!(heart_set(&mut s, 0, 4, |_| ()).is_err());
    delete_heart(&mut s, 0, 0).unwrap();
    assert!(delete_heart(&mut s, 0, 0).is_err() && hearts(&s).0.is_empty());
    sound(&s);
}

#[test]
fn infestations_are_read_and_deleted() {
    let mut s = save();
    let i = infestations(&s);
    assert_eq!((i.len(), i[1].loc, i[1].sev, i[1].z), (2, [4.0, 5.0, 6.0], 2, [8, 1, 0, 2, 0]));
    delete_infestation(&mut s, 0, 0).unwrap();
    assert_eq!(infestations(&s)[0].sev, 2);
    assert!(delete_infestation(&mut s, 0, 1).is_err());
    sound(&s);
}

// ---- account

#[test]
fn account_rewards() {
    let (mut u, db) = (account(), db());
    assert_eq!(unlock_outfits(&mut u, &db).unwrap(), 1);
    assert_eq!(items(field(&u, "Outfits", "UnlockedOutfitItemIDs")).len(), 2);
    assert_eq!(unlock_boons(&mut u).unwrap(), 24);
    let boons = items(field(&u, "LegacySave", "LegacyBoons"));
    assert_eq!((boons.len(), ival(p(&boons[0]), "CompletionCount"), ival(p(&boons[9]), "CompletionCount"), on(p(&boons[9]), "IsNew")), (25, 2, 0, false));
    assert_eq!(complete_daybreak(&mut u).unwrap(), 3);
    let sets: Vec<(String, i32)> = items(field(&u, "ContentUnlockSave", "ContentUnlockSetProgress")).iter().map(|x| (sval(p(x), "SetId"), ival(p(x), "Progress"))).collect();
    assert_eq!(sets, [("DaybreakTier1_CU23".to_string(), 39), ("DaybreakTier2_CU23".to_string(), 11), ("DaybreakTier3_CU23".to_string(), 1)]);
    assert!(items(get(p(&items(field(&u, "ContentUnlockSave", "ContentUnlockSetProgress"))[1]), "UnseenContentUnlocks").unwrap()).is_empty());
    assert_eq!((unlock_outfits(&mut u, &db), unlock_boons(&mut u), complete_daybreak(&mut u)), (Ok(0), Ok(0), Ok(0)));
    sod2save::Save::read(&u.write()).unwrap();
}

/// A catalog the account does not have yet must not take the finished items of the one it is made from.
#[test]
fn every_reward_of_every_catalog_is_earned() {
    let (mut u, db) = (account(), db());
    assert_eq!(complete_bounties(&mut u, &db).unwrap(), 2);
    let all = items(field(&u, "Bounties", "Catalogs"));
    assert_eq!(all.iter().map(|x| sval(p(x), "CatalogID")).collect::<Vec<_>>(), ["Pack_A", "Pack_B"]);
    assert_eq!(names(p(&all[0]), "CompletedItems"), ["/Game/Items/A1.A1_C", "/Game/Items/A2.A2_C"]);
    assert_eq!(names(p(&all[1]), "CompletedItems"), ["/Game/Items/B1.B1_C"]);
    assert_eq!(complete_bounties(&mut u, &db), Ok(0));
    sod2save::Save::read(&u.write()).unwrap();
}

#[test]
fn a_save_without_an_account_part_is_refused_not_changed() {
    let (mut s, db) = (save(), db());
    let before = s.body_bytes();
    assert!(unlock_outfits(&mut s, &db).is_err() && complete_bounties(&mut s, &db).is_err() && unlock_boons(&mut s).is_err() && complete_daybreak(&mut s).is_err());
    assert!(s.body_bytes() == before);
}

// ---- base

#[test]
fn facilities_of_the_base() {
    let mut s = save();
    let of = |s: &sod2save::Save| base_slots(s).into_iter().map(|x| (x.idx, x.id, x.class, x.state, x.mods.len())).collect::<Vec<_>>();
    assert_eq!(of(&s)[0], (0, "SmallIndoor_1".to_string(), "/Game/Fac/Garden.Garden_C".to_string(), "Completed".to_string(), 0));
    apply_base(&mut s, BAct::Fac(0, "/Game/Fac/Kitchen.Kitchen_C".into()));
    apply_base(&mut s, BAct::State(0, "Damaged".into()));
    for n in 1..4 { apply_base(&mut s, BAct::AddMod(0, format!("item{n}"), format!("mod{n}"))); }
    apply_base(&mut s, BAct::DelMod(0, 1));
    apply_base(&mut s, BAct::DelMod(0, 8));
    assert_eq!(of(&s)[0], (0, "SmallIndoor_1".to_string(), "/Game/Fac/Kitchen.Kitchen_C".to_string(), "Damaged".to_string(), 2));
    assert_eq!(base_slots(&s)[0].mods, ["item1", "item3"]);
    apply_base(&mut s, BAct::Del(1));
    assert_eq!(of(&s).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["SmallIndoor_1", "Outpost1"]);
    sound(&s);
}

#[test]
fn passives_and_boons() {
    let mut s = save();
    apply_base(&mut s, BAct::Passive("SmallIndoor_1".into(), "x".into(), "/P1".into()));
    apply_base(&mut s, BAct::Passive("LargeOutdoor_2".into(), "/Workshop".into(), "/P2".into()));
    assert_eq!([slot_passive(&s, "SmallIndoor_1"), slot_passive(&s, "LargeOutdoor_2"), slot_passive(&s, "no")], ["/P1", "/P2", ""]);
    let home = items(field(&s, "HomsiteStateSave", "HomesiteSlots"));
    assert_eq!((home.len(), sval(p(&home[0]), "facility"), sval(p(&home[1]), "facility"), sval(p(&home[1]), "State")), (2, "/Game/Fac/Garden.Garden_C".to_string(), "/Workshop".to_string(), "EFacilityState::Completed".to_string()));
    assert_eq!(boons(&s), None);
    apply_base(&mut s, BAct::Boon(1, "Trader".into()));
    assert_eq!(boons(&s), Some(["None".to_string(), "Trader".to_string()]));
    sound(&s);
}

#[test]
fn groups_of_slots() { assert_eq!(["BuiltIn_1", "LargeOutdoor", "smallindoor", "Outpost3", "Parking"].map(slot_group), [0, 1, 2, 3, 4]); }

// ---- vehicles

#[test]
fn vehicles_of_the_map() {
    let (mut s, db) = (save(), db());
    let v = vehicles(&s);
    assert_eq!((v.len(), v[0].class.as_str(), v[0].fuel, v[0].engine, v[0].frame, v[0].tank, v[0].body), (2, "/Game/Vehicles/Van/Vehicle_Van.Vehicle_Van_C", 0.25, 0.5, 0.75, 1.0, 0.5));
    assert_eq!((v[0].slots, v[0].cells.len(), v[0].cells[0].count), (3, 1, 3));
    vapply(&mut s, &db, VAct::F32(0, 0, "FuelRatio", 0.9)).unwrap();
    vapply(&mut s, &db, VAct::Count(0, 2, 2)).unwrap();
    vapply(&mut s, &db, VAct::Add(0, 0, GUN.into(), 3)).unwrap();
    let v = vehicles(&s);
    assert_eq!((v[0].fuel, v[0].cells[0].count, v[0].cells[1].slot, v[0].cells[1].class.as_str()), (0.9, 2, 1, GUN));
    vapply(&mut s, &db, VAct::Remove(0, 0, 0)).unwrap();
    vapply(&mut s, &db, VAct::FixAll).unwrap();
    let v = vehicles(&s);
    assert!(v.iter().all(|v| [v.fuel, v.engine, v.frame, v.tank, v.body] == [1.0; 5]));
    assert_eq!((v[0].slots, v[0].cells.len()), (3, 1));
    sound(&s);
    vapply(&mut s, &db, VAct::Del(0, 0)).unwrap();
    assert_eq!(vehicles(&s).len(), 1);
    sound(&s);
}

#[test]
fn a_full_trunk_takes_nothing() {
    let (mut s, db) = (save(), db());
    vapply(&mut s, &db, VAct::Add(0, 1, FOOD.into(), 1)).unwrap();
    let before = s.body_bytes();
    assert!(vapply(&mut s, &db, VAct::Add(0, 1, FOOD.into(), 1)).is_err());
    assert!(vapply(&mut s, &db, VAct::Add(0, 0, FOOD.into(), 1)).is_err(), "the first slot is taken and the car has one");
    assert!(s.body_bytes() == before);
}
