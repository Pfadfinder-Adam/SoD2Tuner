//! A small made-up save and account file for the tests: every list the save editor works on, in the shape of the game's saves.
//! It is packed and read once, so a test starts from a save that came from a file.
use super::*;
use sod2save::prop::{FStr, Head, InnerTag};

fn prop(name: &str, ty: &str, head: Head, val: Val) -> Prop { Prop { name: FStr::new(name), ty: FStr::new(ty), idx: 0, head, guid: None, val } }
pub(super) fn int(name: &str, v: i32) -> Prop { prop(name, "IntProperty", Head::Plain, Val::I32(v)) }
pub(super) fn float(name: &str, v: f32) -> Prop { prop(name, "FloatProperty", Head::Plain, Val::F32(v)) }
pub(super) fn flag(name: &str, v: bool) -> Prop { prop(name, "BoolProperty", Head::Bool(v as u8), Val::None) }
pub(super) fn name(n: &str, v: &str) -> Prop { prop(n, "NameProperty", Head::Plain, Val::Str(FStr::new(v))) }
fn asset(n: &str, v: &str) -> Prop { prop(n, "AssetObjectProperty", Head::Plain, Val::Str(FStr::new(v))) }
fn choice(n: &str, group: &str, v: &str) -> Prop { prop(n, "ByteProperty", Head::Byte(FStr::new(group)), Val::Str(FStr::new(&format!("{group}::{v}")))) }
fn bits(n: &str, v: u8) -> Prop { prop(n, "ByteProperty", Head::Byte(FStr::new("None")), Val::U8(v)) }
pub(super) fn part(n: &str, kind: &str, inside: Vec<Prop>) -> Prop { prop(n, "StructProperty", Head::Struct { sname: FStr::new(kind), sguid: [0; 16] }, Val::Props(inside)) }
fn native(n: &str, kind: &str, raw: Vec<u8>) -> Prop { prop(n, "StructProperty", Head::Struct { sname: FStr::new(kind), sguid: [0; 16] }, Val::Raw(raw)) }
pub(super) fn structs(n: &str, kind: &str, v: Vec<Vec<Prop>>) -> Prop {
    let tag = InnerTag { name: FStr::new(n), ty: FStr::new("StructProperty"), idx: 0, sname: FStr::new(kind), sguid: [0; 16], guid: None };
    prop(n, "ArrayProperty", Head::Arr(FStr::new("StructProperty")), Val::Arr { tag: Some(tag), items: v.into_iter().map(Val::Props).collect() })
}
pub(super) fn texts(n: &str, ty: &str, v: &[&str]) -> Prop { prop(n, "ArrayProperty", Head::Arr(FStr::new(ty)), Val::Arr { tag: None, items: v.iter().map(|x| Val::Str(FStr::new(x))).collect() }) }
fn numbers(n: &str, v: &[i32]) -> Prop { prop(n, "ArrayProperty", Head::Arr(FStr::new("IntProperty")), Val::Arr { tag: None, items: v.iter().map(|x| Val::I32(*x)).collect() }) }
fn floats(n: &str, v: &[f32]) -> Prop { prop(n, "ArrayProperty", Head::Arr(FStr::new("FloatProperty")), Val::Arr { tag: None, items: v.iter().map(|x| Val::F32(*x)).collect() }) }
/// FText without a translation: flags, history -1, has a string, the string
fn words(n: &str, v: &str) -> Prop {
    let mut r = vec![0, 0, 0, 0, 255, 1, 0, 0, 0];
    sod2save::prop::wfstr(&mut r, &FStr::new(v));
    prop(n, "TextProperty", Head::Plain, Val::Raw(r))
}
fn vector(v: [f32; 3]) -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }

pub(super) const GUN: &str = "/Game/Items/Guns/Rifle.Rifle_C";
pub(super) const AMMO: &str = "/Game/Items/Ammo/Ammo_22.Ammo_22_C";
pub(super) const FOOD: &str = "/Game/Items/Consumables/Bandage.Bandage_C";

fn stack(class: i32, n: i32) -> Vec<Prop> { vec![int("ClassIndex", class), part("StackInfo", "StackSave", vec![int("StackCount", n)])] }
fn gun(ammo: i32, mods: &[i32]) -> Vec<Prop> { vec![int("ClassIndex", 0), part("AmmoItemInstance", "ItemInstanceSave", vec![int("Index", ammo)]), numbers("ModClassIndices", mods), float("Durability", 50.0)] }

/// library items: 0 ammo x10, 1 gun (ammo 0, one mod), 2 bandage x3, 3 ammo x5, 4 gun (no ammo), 5 bandage x1, 6 bandage x2 (on a body)
fn library(items: bool) -> Prop {
    let order: &[&str] = if items { &["EItemTypeIndex::Ammo", "EItemTypeIndex::RangedWeapon", "EItemTypeIndex::Consumable", "EItemTypeIndex::Ammo", "EItemTypeIndex::RangedWeapon", "EItemTypeIndex::Consumable", "EItemTypeIndex::Consumable"] } else { &[] };
    let some = |v: Vec<Vec<Prop>>| if items { v } else { vec![] };
    part("ItemLibrary", "ItemLibrarySave", vec![
        texts("AmmoItemClasses", "AssetObjectProperty", if items { &[AMMO] } else { &[] }),
        structs("AmmoItemInstances", "AmmoSave", some(vec![stack(0, 10), stack(0, 5)])),
        texts("RangedWeaponItemClasses", "AssetObjectProperty", if items { &[GUN] } else { &[] }),
        structs("RangedWeaponItemInstances", "RangedWeaponSave", some(vec![gun(0, &[0]), gun(-1, &[])])),
        texts("RangedWeaponModItemClasses", "AssetObjectProperty", if items { &["/Game/Items/Mods/Scope.Scope_C"] } else { &[] }),
        structs("RangedWeaponModItemInstances", "ItemSave", vec![]),
        texts("ConsumableItemClasses", "AssetObjectProperty", if items { &[FOOD] } else { &[] }),
        structs("ConsumableItemInstances", "ConsumableSave", some(vec![stack(0, 3), stack(0, 1), stack(0, 2)])),
        texts("ItemOrder", "ByteProperty", order),
    ])
}
fn slot(i: i32) -> Vec<Prop> { vec![int("Index", i)] }
fn bag(v: &[i32]) -> Prop { part("Inventory", "InventorySave", vec![structs("Slots", "ItemInstanceSave", v.iter().map(|i| slot(*i)).collect())]) }

fn survivor(id: i32, first: &str, weapon: i32, pocket: &[i32]) -> Vec<Prop> {
    let buff = vec![name("BuffResourceID", "old_buff"), choice("StatType", "ECharacterStatType", "HealthMax"), float("BuffDeltaOverride", f32::MAX)];
    let skill = |id: &str, by: &str, level| vec![name("SkillResourceID", id), name("GrantingTraitID", by), int("CurrentLevel", level), float("CurrentXP", 12.0)];
    vec![
        int("ID", id), words("FirstName", first), words("LastName", "Smith"),
        flag("bIsDead", false), flag("bIsDeparted", false), bits("MortalityFlags", 0),
        choice("StandingLevel", "ECharacterStanding", "Citizen"), name("LeaderTypeID", "None"),
        float("CurrentHealth", 80.0), float("CurrentStamina", 70.0), float("PlagueTimer", 3.0), float("SicknessCounter", 2.0), float("FatigueCounter", 1.5),
        float("TraumaCounter", 4.0), float("PainkillerAddictionCounter", 0.0), float("StimulantAddictionCounter", 1.0),
        structs("Skills", "SkillSave", vec![skill("Cardio", "Default", 3), skill("Wits", "Default", 2), skill("Shooting", "Default", 7), skill("Cooking", "Chef", 1)]),
        structs("Traits", "TraitSave", vec![vec![name("TraitResourceID", "Default"), structs("CharacterBuffRecords", "BuffSave", vec![])], vec![name("TraitResourceID", "Chef"), structs("CharacterBuffRecords", "BuffSave", vec![buff])]]),
        part("Equipment", "EquipmentSave", vec![part("RangedWeapon", "ItemInstanceSave", slot(weapon)), part("Sidearm", "ItemInstanceSave", slot(-1))]),
        bag(pocket),
    ]
}
/// someone who died or left: the survivor in a wrapper
fn gone(id: i32, first: &str, what: &str, body: Option<&[i32]>) -> Vec<Prop> {
    let mut s = survivor(id, first, -1, &[-1]);
    for p in &mut s {
        if p.name.s == what { p.head = Head::Bool(1); }
        if p.name.s == "CurrentHealth" { p.val = Val::F32(0.0); }
    }
    if let Some(v) = get_mut(&mut s, "Traits").and_then(items_mut) { let mut x = v[0].clone(); if let Val::Props(t) = &mut x { t[0].val = Val::Str(FStr::new("BloodPlague")); } v.push(x); }
    let mut w = vec![int("DayOfDeath", 4), part("Survivor", "SurvivorSave", s)];
    if let Some(b) = body { w.push(prop("DeadBodyInventory", "StructProperty", Head::Struct { sname: FStr::new("InventorySave"), sguid: [0; 16] }, bag(b).val)); }
    w
}

fn relations(rows: &[(i32, &[(i32, &str)])]) -> Prop {
    let s = |w: &mut Vec<u8>, t: &str| sod2save::prop::wfstr(w, &FStr::new(t));
    let mut w = vec![];
    for x in [0, rows.len() as i32] { w.extend(x.to_le_bytes()); }
    for (who, list) in rows {
        let mut d = vec![];
        for x in [0, list.len() as i32] { d.extend(x.to_le_bytes()); }
        for (id, r) in *list { d.extend(id.to_le_bytes()); s(&mut d, &format!("EEnclaveRelationship::{r}")); }
        w.extend(who.to_le_bytes()); s(&mut w, "Entries"); s(&mut w, "MapProperty");
        for x in [d.len() as i32, 0] { w.extend(x.to_le_bytes()); }
        w.push(0); w.extend(d); s(&mut w, "None");
    }
    prop("EnclaveRelationships", "MapProperty", Head::Map(FStr { s: String::new(), wide: false, zero_len: true }, FStr { s: String::new(), wide: false, zero_len: true }), Val::Raw(w))
}
fn neighbour(id: i32, title: &str) -> Vec<Prop> { vec![int("ID", id), words("DisplayName", title), asset("SchemaPath", "/Game/Enclaves/Trader_Food.Trader_Food_C"), structs("SurvivorSaves", "SurvivorSave", vec![survivor(100 + id, "Nell", -1, &[])])] }

fn car(body: f32, trunk: &[i32]) -> Vec<Prop> {
    vec![int("VehicleClassIndex", 0), choice("ScoutedLevel", "EScoutedLevel", "Hidden"), float("FuelRatio", 0.25), float("EngineHealthRatio", 0.5), float("FrameHealthRatio", 0.75), float("GasTankHealthRatio", 1.0), floats("ZoneHealthRatios", &[body, 1.0]), bag(trunk)]
}
fn heart(at: [f32; 3], id: u8) -> Vec<Prop> {
    vec![native("Location", "Vector", vector(at)), native("Rotation", "Rotator", vector([0.0, -165.0, 0.0])), float("Health", 99.0), bag(&[-1]), native("PlagueNodeGUID", "Guid", vec![id; 16]),
        choice("PlagueNodeState", "EPlagueNodeState", "Awakened"), float("PlagueNodeAwareness", 5.0), float("ReinforcementCooldown", 6.0), flag("bPendingInitialInfestations", true), int("LifetimeInfestationsSpawned", 2),
        texts("AllTriggeringEvents", "ByteProperty", &["EPlagueNodeTriggeringEvent::HeartDamaged"]), float("PlagueAreaFactor", 2.0)]
}
fn infested(at: [f32; 3], level: i32) -> Vec<Prop> { vec![native("Location", "Vector", vector(at)), int("SeverityIndex", level), int("ActiveZombies", 8), int("ActiveScreamers", 1), int("ActiveFerals", 0), int("ActiveBloaters", 2), int("ActiveJuggernauts", 0)] }

fn map() -> Vec<Prop> {
    let site = |l: &str| vec![native("Guid", "Guid", vec![7; 16]), choice("ScoutedLevel", "EScoutedLevel", l)];
    vec![
        name("MapArchetype", "danburite"),
        part("SiteCollection", "SiteCollectionSave", vec![structs("MapSiteSaves", "MapSiteSave", vec![site("Hidden"), site("Advanced"), site("Scouted")])]),
        part("VehicleCollection", "VehicleCollectionSave", vec![texts("VehicleClasses", "AssetObjectProperty", &["/Game/Vehicles/Van/Vehicle_Van.Vehicle_Van_C"]), structs("VehicleSaves", "VehicleSave", vec![car(0.0, &[2, -1, -1]), car(1.0, &[-1])]), library(true)]),
        part("EnclaveCollection", "EnclaveCollectionSave", vec![structs("EnclaveSaves", "EnclaveSave", vec![neighbour(5, "Farmers"), neighbour(9, "Raiders")]), relations(&[(1, &[(5, "Friendly")]), (5, &[(1, "Friendly"), (9, "Hostile")])]), library(false)]),
        part("PlagueNodeCollection", "PlagueNodeCollectionSave", vec![structs("PlagueNodes", "PlagueNodeSave", vec![heart([100.0, 200.0, 300.0], 1)]), structs("DeadPlagueNodeSaves", "DeadPlagueNodeSave", vec![vec![part("NodeTransform", "Transform", vec![native("Translation", "Vector", vector([5000.0, 0.0, 100.0]))])]])]),
        part("InfestationCollection", "InfestationCollectionSave", vec![structs("InfestationSaves", "InfestationSave", vec![infested([1.0, 2.0, 3.0], 0), infested([4.0, 5.0, 6.0], 2)])]),
        part("ContainerCollection", "ContainerCollectionSave", vec![int("Version", 1), texts("ClearedSites", "NameProperty", &["kept"]), structs("ContainerSaves", "ContainerSave", vec![slot(1), slot(2)]), texts("OpenedContainers", "NameProperty", &["a", "b", "c"]), library(true)]),
    ]
}
fn place(id: &str, fac: &str) -> Vec<Prop> { vec![name("ID", id), asset("facility", fac), choice("FacilityState", "EFacilityState", "Completed"), texts("ModItems", "AssetObjectProperty", &[]), texts("Mods", "AssetObjectProperty", &[])] }

fn packed(class: &str, props: Vec<Prop>) -> sod2save::Save {
    let s = sod2save::Save { header: format!("GVAS {class}\0").into_bytes(), kind: 3, tail: vec![0; 40], props, body_tail: vec![0; 4], origin: Default::default() };
    sod2save::Save::read(&s.write()).expect("the sample is a save")
}

pub(super) fn save() -> sod2save::Save {
    let community = vec![
        library(true),
        part("Enclave", "EnclaveSave", vec![int("ID", 1), bag(&[1, 2, 5]), structs("SurvivorSaves", "SurvivorSave", vec![survivor(41, "Ann", 4, &[3, -1]), survivor(42, "Борис", -1, &[])]),
            structs("DeadSurvivors", "DeadSurvivorSave", vec![gone(30, "Dan", "bIsDead", Some(&[6, 5]))]), structs("DepartedSurvivors", "DepartedSurvivorSave", vec![gone(31, "Eve", "bIsDeparted", None)])]),
        part("BaseSave", "BaseSave", vec![part("FacilitySlotSaves", "FacilitySlotCollectionSave", vec![structs("FacilitySlotSaves", "FacilitySlotSave", vec![place("SmallIndoor_1", "/Game/Fac/Garden.Garden_C"), place("LargeOutdoor_2", "/Game/Fac/Workshop.Workshop_C"), place("Outpost1", "/Game/Fac/Post.Post_C")])])]),
    ];
    let home = vec![structs("HomesiteSlots", "HomesiteSlotSave", vec![vec![name("SlotId", "SmallIndoor_1"), asset("facility", "/Game/Fac/Garden.Garden_C"), choice("State", "EFacilityState", "Completed"), asset("SlotPassive", "None")]])];
    packed("DaytonSaveGame", vec![part("CommunitySave", "CommunitySave", community), part("HomsiteStateSave", "HomesiteStateSave", home), part("MapSaveCollection", "MapSaveCollection", vec![structs("MapSaves", "MapSave", vec![map()])])])
}

pub(super) fn account() -> sod2save::Save {
    let catalog = vec![name("CatalogID", "Pack_A"), int("CatalogCycle", 12), choice("LastSeenCatalogState", "ECatalogState", "Standard"), texts("CompletedItems", "AssetObjectProperty", &["/Game/Items/A1.A1_C"])];
    let boon = vec![name("LeaderTypeName", "Builder"), flag("IsNew", true), int("CompletionCount", 2), name("EarnedScenarioID", "DifficultyNormal")];
    let set = vec![name("SetId", "DaybreakTier1_CU23"), int("Progress", 4), prop("UnseenContentUnlocks", "ArrayProperty", Head::Arr(FStr::new("UInt32Property")), Val::Arr { tag: None, items: vec![Val::U32(77)] })];
    packed("DaytonSaveUser", vec![
        int("NextAvailableSurvivorID", 500),
        part("Outfits", "OutfitSave", vec![texts("UnlockedOutfitItemIDs", "NameProperty", &["Hat_1"])]),
        part("Bounties", "BountiesSave", vec![structs("Catalogs", "CatalogProgressSave", vec![catalog])]),
        part("LegacySave", "LegacySave", vec![structs("LegacyBoons", "LegacyBoonSave", vec![boon])]),
        part("ContentUnlockSave", "ContentUnlockSave", vec![structs("ContentUnlockSetProgress", "ContentUnlockSetSave", vec![set])]),
        part("AccountResources", "AccountResourcesSave", vec![float("Prestige", 100.0)]),
    ])
}

/// game data that fits the sample
pub(super) fn db() -> Db {
    use crate::gamedb::{Buff, Item, Skill, Trait};
    let mut db = Db::default();
    let item = |class: &str, cat: &str, max| Item { class: class.into(), cat: cat.into(), name: class.into(), max_stack: max, ..Default::default() };
    for i in [item(GUN, "RangedWeapon", 1), item(AMMO, "Ammo", 30), item(FOOD, "Consumable", 5), item("/Game/Items/Consumables/Soda.Soda_C", "Consumable", 0), item("/Game/Items/Melee/Bat.Bat_C", "MeleeWeapon", 1),
        Item { catalog: "Pack_A".into(), outfit: "Hat_1".into(), ..item("/Game/Items/A1.A1_C", "Miscellaneous", 1) }, Item { catalog: "Pack_A".into(), outfit: "Hat_2".into(), ..item("/Game/Items/A2.A2_C", "Miscellaneous", 1) }, Item { catalog: "Pack_B".into(), ..item("/Game/Items/B1.B1_C", "Miscellaneous", 1) }] {
        db.items.insert(i.class.to_lowercase(), i);
    }
    for (row, stat) in [("hp_up", "HealthMax"), ("calm", "CharacterMorale")] { db.char_buffs.insert(row.into(), Buff { stat: stat.into(), value: 5.0 }); }
    for id in ["Cardio", "Wits", "Fighting", "Shooting", "Cooking", "Medicine", "Cardio_Marathon"] { db.skills.insert(id.into(), Skill { id: id.into(), asset: format!("x/{}definition.uasset", id.to_lowercase()), levels: true, ..Default::default() }); }
    db.traits.insert("Strong".into(), Trait { id: "Strong".into(), name: "Strong".into(), cbuffs: vec!["HP_Up".into(), "unknown".into(), "calm".into()], ..Default::default() });
    db
}
