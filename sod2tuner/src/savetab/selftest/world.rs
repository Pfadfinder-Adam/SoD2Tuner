//! Check of map, account file, plague hearts and enclaves.
use super::super::*;
use super::props_of;

/// map and account file
pub(super) fn community(b: &[u8], sav: &str, db: &Db) -> String {
    let mut c = sod2save::Save::read(b).unwrap();
    let before: Vec<(usize, usize)> = map_saves(&c).iter().map(|m| scout_stats(m)).collect();
    let (revealed, loot) = (reveal_map(&mut c), reset_loot(&mut c));
    let r = sod2save::Save::read(&c.write());
    let after = r.as_ref().map(|r| map_saves(r).iter().map(|m| scout_stats(m)).collect::<Vec<_>>()).ok();
    let mut o = format!("COMM map {before:?} reveal {revealed} loot {loot} reread {} after {after:?}\n", r.is_ok());
    if let Ok(ub) = fs::read(Path::new(sav).with_file_name("SaveUser.sav")) { o += &account(&ub, db); }
    o
}

fn account(b: &[u8], db: &Db) -> String {
    let mut u = sod2save::Save::read(b).unwrap();
    let outfits = db.items.values().filter(|i| !i.outfit.is_empty()).count();
    let catalog = db.items.values().filter(|i| !i.catalog.is_empty() && i.catalog != "None").count();
    let (a, b, c, d) = (unlock_outfits(&mut u, db), complete_bounties(&mut u, db), unlock_boons(&mut u), complete_daybreak(&mut u));
    let reread = sod2save::Save::read(&u.write()).is_ok();
    format!("COMM db outfits {outfits} catalog items {catalog}\nCOMM outfits {a:?} bounties {b:?} boons {c:?} daybreak {d:?}\nCOMM user reread {reread}\n")
}

/// hearts of one map: "PlagueNodes" or "DeadPlagueNodeSaves"
fn nodes<'a>(m: &'a [Prop], name: &str) -> &'a [Val] { get(m, "PlagueNodeCollection").map(kids).and_then(|k| get(k, name)).map(items).unwrap_or(&[]) }

pub(super) fn plague(b: &[u8]) -> String {
    let c = sod2save::Save::read(b).unwrap();
    let (hs, dead) = hearts(&c);
    let mut o = String::new();
    for h in &hs {
        let site = HEART_SITES.lines().find(|l| l.split(' ').nth(1) == Some(h.guid.as_str()));
        o += &format!("HEART {} {:?} hp {} awake {} site {site:?}\n", h.guid, h.loc, h.health, h.awake);
    }
    for m in map_saves(&c) { for x in nodes(m, "PlagueNodes") { o += &live_heart(x); } }
    for m in map_saves(&c) { for x in nodes(m, "DeadPlagueNodeSaves") { o += &dead_heart(x); } }
    o + &format!("HEART live {} dead {dead} inf {}\n", hs.len(), infestations(&c).len()) + &heart_ops(c)
}

/// also writes the heart as the template file (heart_tmpl.bin in the temp folder)
fn live_heart(x: &Val) -> String {
    let Val::Props(p) = x else { return String::new() };
    let mut w = vec![];
    sod2save::prop::write_props(&mut w, p);
    let _ = fs::write(std::env::temp_dir().join("heart_tmpl.bin"), &w);
    format!("HEART rot {:?}\n", vec3(raw_of(p, "Rotation")))
}

/// height of a dead heart over its site
fn dead_heart(x: &Val) -> String {
    let Val::Props(p) = x else { return String::new() };
    let t = vec3(raw_of(get(p, "NodeTransform").map(kids).unwrap_or(&[]), "Translation"));
    let here = |l: &&str| {
        let w: Vec<f32> = l.split(' ').skip(2).filter_map(|x| x.parse().ok()).collect();
        w.len() == 6 && (w[0] - t[0]).abs() < 5.0 && (w[1] - t[1]).abs() < 5.0
    };
    let height = |l: &str| t[2] - l.split(' ').nth(4).unwrap().parse::<f32>().unwrap();
    format!("DEADHEART dz {:?}\n", HEART_SITES.lines().filter(here).map(height).collect::<Vec<_>>())
}

fn heart_ops(mut c: sod2save::Save) -> String {
    let spawned = spawn_heart(&mut c, 0, 7);
    let toggled = heart_set(&mut c, 0, 0, |p| set_str(p, "PlagueNodeState", "EPlagueNodeState::Dormant"));
    let cleared = if infestations(&c).is_empty() { Ok(()) } else { delete_infestation(&mut c, 0, 0) };
    let r = sod2save::Save::read(&c.write());
    let now = r.as_ref().map(|r| (hearts(r).0.iter().map(|h| (h.guid.clone(), h.loc, h.awake, h.health)).collect::<Vec<_>>(), infestations(r).len())).ok();
    let o = format!("HEART spawn {spawned:?} toggle {toggled:?} delinf {cleared:?} reread {} now {now:?}\n", r.is_ok());
    let deleted = delete_heart(&mut c, 0, 0);
    o + &format!("HEART del {deleted:?} left {}\n", hearts(&c).0.len())
}

pub(super) fn neighbours(b: &[u8]) -> String {
    let mut c = sod2save::Save::read(b).unwrap();
    let mut o = String::new();
    for m in map_saves(&c) {
        let Some(Val::Raw(r)) = get(ecoll(m), "EnclaveRelationships").map(|p| &p.val) else { continue };
        let p = rel_parse(r);
        o += &format!("ENCL rel {p:?} same {}\n", p.as_ref().map(|p| rel_write(p) == *r).unwrap_or(false));
    }
    for e in enclaves(&c) { o += &format!("ENCL {} {} {:?} {} ppl {} rel {}\n", e.map, e.id, e.name, e.kind, e.people, e.rel); }
    let set = set_rel(&mut c, 0, None, "Allied");
    let del = delete_enclave(&mut c, 0, 0);
    let r = sod2save::Save::read(&c.write());
    let now = r.as_ref().map(|r| enclaves(r).iter().map(|e| (e.id, e.rel.clone())).collect::<Vec<_>>()).ok();
    o + &format!("ENCL set {set:?} del {del:?} reread {} now {now:?}\n", r.is_ok())
}

/// clone with items, export/import, flags
pub(super) fn clone_survivor(b: &[u8], db: &Db) -> String {
    let mut c = sod2save::Save::read(b).unwrap();
    let count = survivors(&c).map(items).map_or(0, <[Val]>::len);
    let lib = library_len(&c);
    let refs = survivors(&c).map(items).and_then(|v| v.first()).map_or(0, |p| surv_refs(props_of(p)).len());
    let mut o = match export_survivor(&c, 0).and_then(|d| import_survivor(&mut c, &d, 99999)) {
        Err(e) => format!("SURV clone FAIL {e}\n"),
        Ok(n) => format!("SURV clone {n}: refs0 {refs}; {}\n", sod2save::Save::read(&c.write()).map(|r| clone_text(&r, count, lib)).unwrap_or_else(|e| e)),
    };
    if let Some(Val::Props(p)) = survivors_mut(&mut c).and_then(items_mut).and_then(|v| v.get_mut(0)) { apply(p, Act::Flags(1 | 16), db); }
    let r = sod2save::Save::read(&c.write()).unwrap();
    let flags = survivors(&r).map(items).and_then(|v| v.first()).and_then(|v| get(props_of(v), "MortalityFlags")).map(|x| format!("{:?}", x.val));
    o += &format!("SURV flags {flags:?}\n");
    o
}

fn library_len(s: &sod2save::Save) -> usize { items(get(library(s).unwrap(), "ItemOrder").unwrap()).len() }

/// the first survivor and its copy (the last one)
fn clone_text(r: &sod2save::Save, count: usize, lib: usize) -> String {
    let v = survivors(r).map(items).unwrap();
    let (a, z) = (props_of(&v[0]), props_of(v.last().unwrap()));
    let (ra, rz) = (surv_refs(a), surv_refs(z));
    let distinct = ra.iter().all(|x| !rz.contains(x));
    format!("count {count} -> {}, refs {} vs {}, ids {} {}, lib {lib} -> {}, distinct {distinct}", v.len(), ra.len(), rz.len(), ival(a, "ID"), ival(z, "ID"), library_len(r))
}
