//! Check of locker, base and vehicles.
use super::super::*;

/// locker actions: copy a gun, its mods, export/import
pub(super) fn locker_ops(b: &[u8], db: &Db) -> String {
    let mut c = sod2save::Save::read(b).unwrap();
    let n0 = locker_cells(&c).len();
    let gun = locker_cells(&c).into_iter().find(|x| x.cat == "RangedWeapon");
    let dupe = gun.as_ref().map(|g| dupe_slot(&mut c, g.slot));
    let mods = gun.as_ref().map(|g| gun_mod_ops(&mut c, g.gi));
    let ex = export_locker(&c);
    let n1 = locker_cells(&c).len();
    if let Some(v) = locker_slots_mut(&mut c).and_then(items_mut) { v.clear(); }
    let im = ex.as_ref().map_err(|e| e.clone()).and_then(|d| import_locker(&mut c, d));
    let vdel = vapply(&mut c, db, VAct::Del(0, 0));
    let r = sod2save::Save::read(&c.write());
    let ammo_ok = r.as_ref().map(guns_have_ammo).ok();
    let cars = r.as_ref().map(|r| (vehicles(&sod2save::Save::read(b).unwrap()).len(), vehicles(r).len())).ok();
    format!(
        "LOCK cells {n0} gun {:?} dupe {dupe:?} mods {mods:?} after {n1} export {} import {im:?} vdel {vdel:?} reread {} cells {:?} guns ammo ok {ammo_ok:?} veh {cars:?}\n",
        gun.as_ref().map(|g| &g.class), ex.as_ref().map(|d| d.len()).unwrap_or(0), r.is_ok(), r.as_ref().map(|r| locker_cells(r).len()).ok()
    )
}

/// adds a mod and takes it off: numbers of mods before, with it, after
fn gun_mod_ops(c: &mut sod2save::Save, gi: usize) -> (usize, Result<(), String>, usize, Result<(), String>, usize) {
    let before = gun_mods(c, gi).len();
    let add = gun_mod_edit(c, gi, Some("/Game/Items/Mods/Test.Test_C"), None);
    let with = gun_mods(c, gi).len();
    let del = gun_mod_edit(c, gi, None, Some(with - 1));
    (before, add, with, del, gun_mods(c, gi).len())
}

/// the ammo link of every gun in the locker leads to ammo, or is empty
fn guns_have_ammo(s: &sod2save::Save) -> bool {
    let lib = library(s).unwrap();
    let ok = |gi: usize| {
        let (cat, k) = resolve(lib, gi).unwrap();
        let Some(Val::Props(i)) = get(lib, &format!("{cat}ItemInstances")).map(items).and_then(|a| a.get(k)) else { return false };
        let Some(ai) = get(i, "AmmoItemInstance").map(|a| ival(kids(a), "Index")) else { return true };
        ai < 0 || resolve(lib, ai as usize).is_some_and(|r| r.0 == "Ammo")
    };
    locker_cells(s).iter().filter(|x| x.cat == "RangedWeapon").all(|x| ok(x.gi))
}

/// base actions on the first small slot: apply, write, read back
pub(super) fn base_ops(b: &[u8], db: &Db) -> String {
    let mut c = sod2save::Save::read(b).unwrap();
    let Some(x) = base_slots(&c).into_iter().find(|x| slot_group(&x.id) == 2) else { return String::new() };
    let fd = db.facilities.get(&x.class.to_lowercase()).cloned().unwrap_or_default();
    let facility_mods = || db.items.values().filter(|i| i.cat == "FacilityMod").filter_map(|i| db.modtypes.get(&i.modt.to_lowercase()).map(|m| (i, m)));
    let md = facility_mods().find(|(_, m)| m.req == fd.ftype || m.req.is_empty());
    let passive = db.passives.values().next().map(|p| p.class.clone()).unwrap_or_default();
    let mut o = format!("BASE db: {} modtypes, {} passives, {} facility mod items with type\n", db.modtypes.len(), db.passives.len(), facility_mods().count());
    o += &effect_colors(db);
    o += &format!("BASE slot {} {} type {} mods {}\n", x.id, x.class, fd.ftype, x.mods.len());
    apply_base(&mut c, BAct::State(x.idx, "Damaged".into()));
    if let Some((i, m)) = md { apply_base(&mut c, BAct::AddMod(x.idx, i.class.clone(), m.class.clone())); }
    apply_base(&mut c, BAct::Passive(x.id.clone(), x.class.clone(), passive.clone()));
    apply_base(&mut c, BAct::Boon(1, "Trader".into()));
    o + &sod2save::Save::read(&c.write()).map(|r| base_after(r, &x, &passive)).unwrap_or_else(|e| format!("BASE reread FAIL {e}\n"))
}

/// which effects are shown as good or bad
fn effect_colors(db: &Db) -> String {
    let with_effects = db.passives.values().filter(|p| !db.passive_effects(p).is_empty()).count();
    let mut o = format!("POL bad {} hidden {} BedsConsumed bad {} Beds bad {} passives with effects {with_effects}\n", db.stat_bad.len(), db.stat_hidden.len(), db.stat_bad.contains("BedsConsumed"), db.stat_bad.contains("Beds"));
    let known = ["firehousekitchen_storage", "bunkroom_passive_addbeds", "stockpile_storagepassive"];
    for p in db.passives.values().filter(|p| known.iter().any(|k| p.class.to_lowercase().contains(k))) {
        o += &format!("POL {} [{}] {:?}\n", clean(&p.name), p.fam, db.passive_effects(p));
    }
    for d in db.traits.values().filter(|d| d.visible()) {
        let (g, b) = trait_effects(db, d);
        let beds = b.iter().chain(g.iter()).any(|x| ["Bed", "ойк", "роват"].iter().any(|w| x.contains(w)));
        if beds { o += &format!("POLT {} good {g:?} bad {b:?}\n", clean(&d.name)); }
    }
    let mut req: std::collections::BTreeMap<String, usize> = Default::default();
    for m in db.modtypes.values() { *req.entry(m.req.clone()).or_default() += 1; }
    o + &format!("BASE req: {req:?}\n")
}

fn base_after(mut r: sod2save::Save, x: &Slot, passive: &str) -> String {
    let y = base_slots(&r).into_iter().find(|y| y.idx == x.idx).unwrap();
    let o = format!(
        "BASE after: state {} mods {} last {:?} passive ok {} boons {:?} slots {}\n",
        y.state, y.mods.len(), y.mods.last(), slot_passive(&r, &x.id) == passive, boons(&r), base_slots(&r).len()
    );
    apply_base(&mut r, BAct::DelMod(x.idx, y.mods.len() - 1));
    apply_base(&mut r, BAct::Del(x.idx));
    let again = sod2save::Save::read(&r.write());
    o + &format!("BASE del: reread ok {} slots {}\n", again.is_ok(), again.map(|z| base_slots(&z).len()).unwrap_or(0))
}

pub(super) fn slot_list(s: &sod2save::Save, db: &Db) -> String {
    let bs = base_slots(s);
    let fac = |x: &Slot| db.facilities.get(&x.class.to_lowercase());
    let mut o = format!("facilities db {}, base slots {}, known {}\n", db.facilities.len(), bs.len(), bs.iter().filter(|x| fac(x).is_some()).count());
    for x in &bs {
        let name = fac(x).map_or_else(|| x.class.clone(), |d| clean(&d.name));
        let (fam, same) = fac(x).map_or(("?", 0), |d| (d.fam.as_str(), db.facilities.values().filter(|y| y.fam == d.fam).count()));
        o += &format!("  SLOT g{} {} = {name} [{fam}] fam {same} mods {}\n", slot_group(&x.id), x.id, x.mods.len());
    }
    o
}

pub(super) fn car_list(s: &mut sod2save::Save, db: &Db) -> String {
    let vs = vehicles(s);
    let dir = |class: &str| class.split('.').next().unwrap_or("").trim_start_matches("/Game/").to_lowercase().rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
    let mut o = format!("vehicles: {}, names known {}\n", vs.len(), vs.iter().filter(|v| db.vehicles.contains_key(&dir(&v.class))).count());
    for v in vs.iter().take(30) {
        let (n, k) = db.vehicle_name(&v.class);
        o += &format!("  VEH {n} ({k}) fuel {:.2} eng {:.2} trunk {}/{} {}\n", v.fuel, v.engine, v.cells.len(), v.slots, v.class);
    }
    let Some(v) = vs.iter().find(|v| v.cells.len() < v.slots) else { return o };
    let add = vapply(s, db, VAct::Add(v.map, v.idx, "/Game/Items/Consumables/Bandage.Bandage_C".into(), 3));
    let fix = vapply(s, db, VAct::FixAll);
    let after = vehicles(s).into_iter().find(|x| x.map == v.map && x.idx == v.idx).map(|x| (x.cells.len(), x.fuel, x.engine));
    o + &format!("VEH add bandage: {add:?} fixall {fix:?} trunk {} -> {after:?}\n", v.cells.len())
}

pub(super) fn locker_list(s: &mut sod2save::Save, db: &Db) -> String {
    let cells = locker_cells(s);
    let name = |c: &str| db.items.get(&c.to_lowercase()).map(|i| i.name.clone()).unwrap_or_default();
    let mut o = format!("locker: {} cells, items db {}\n", cells.len(), db.items.len());
    o += &format!("locker named: {}\n", cells.iter().filter(|c| !name(&c.class).is_empty()).count());
    for c in cells.iter().take(6) { o += &format!("  {} {} x{} [{}]\n", c.cat, name(&c.class), c.count, c.class); }
    if let Err(e) = add_item(s, db, "/Game/Items/Ammo/Ammo_22.Ammo_22_C") { o += &format!("add item err {e}\n"); }
    o + &format!("locker after add: {}\n", locker_cells(s).len())
}
