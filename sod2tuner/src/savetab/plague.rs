//! Plague hearts and infestations, ported from Community Editor.
use super::*;

/// Community Editor heart site table: map archetype, site GUID (heart GUID), x y z, pitch yaw roll (as CE lists them)
pub(super) const HEART_SITES: &str = include_str!("../heartsites.txt");
pub(super) fn guid_hex(r: &[u8]) -> String { r.chunks(4).map(|c| format!("{:08X}", u32::from_le_bytes(c.try_into().unwrap_or([0; 4])))).collect() }
pub(super) fn hex_guid(s: &str) -> Option<Vec<u8>> { (s.len() == 32).then_some(())?; (0..4).map(|i| u32::from_str_radix(&s[i * 8..i * 8 + 8], 16).ok().map(|x| x.to_le_bytes())).collect::<Option<Vec<_>>>().map(|v| v.concat()) }
pub(super) fn raw_of<'a>(ps: &'a [Prop], k: &str) -> &'a [u8] { match get(ps, k).map(|p| &p.val) { Some(Val::Raw(r)) => r, _ => &[] } }
pub(super) fn vec3(r: &[u8]) -> [f32; 3] { let f = |i: usize| r.get(i * 4..i * 4 + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0.0); [f(0), f(1), f(2)] }

pub(super) struct Heart { pub(super) map: usize, pub(super) i: usize, pub(super) guid: String, pub(super) loc: [f32; 3], pub(super) health: f32, pub(super) awake: bool }
pub(super) struct Infest { pub(super) map: usize, pub(super) i: usize, pub(super) loc: [f32; 3], pub(super) sev: i32, pub(super) z: [i32; 5] }
pub(super) fn plague_mut(s: &mut sod2save::Save, map: usize) -> Option<&mut Vec<Prop>> { map_saves_mut(s).into_iter().nth(map).and_then(|m| get_mut(m, "PlagueNodeCollection")).and_then(kids_mut) }
pub(super) fn infest_mut(s: &mut sod2save::Save, map: usize) -> Option<&mut Vec<Prop>> { map_saves_mut(s).into_iter().nth(map).and_then(|m| get_mut(m, "InfestationCollection")).and_then(kids_mut) }
pub(super) fn hearts(s: &sod2save::Save) -> (Vec<Heart>, usize) {
    let (mut v, mut dead) = (vec![], 0);
    for (mi, m) in map_saves(s).into_iter().enumerate() {
        let pc = get(m, "PlagueNodeCollection").map(kids).unwrap_or(&[]);
        dead += get(pc, "DeadPlagueNodeSaves").map(items).map(|x| x.len()).unwrap_or(0);
        for (i, h) in get(pc, "PlagueNodes").map(items).unwrap_or(&[]).iter().enumerate() {
            let Val::Props(p) = h else { continue };
            v.push(Heart { map: mi, i, guid: guid_hex(raw_of(p, "PlagueNodeGUID")), loc: vec3(raw_of(p, "Location")), health: fval(p, "Health"), awake: sval(p, "PlagueNodeState").ends_with("Awakened") });
        }
    }
    (v, dead)
}
pub(super) fn infestations(s: &sod2save::Save) -> Vec<Infest> {
    let mut v = vec![];
    for (mi, m) in map_saves(s).into_iter().enumerate() {
        for (i, x) in get(m, "InfestationCollection").map(kids).and_then(|k| get(k, "InfestationSaves")).map(items).unwrap_or(&[]).iter().enumerate() {
            let Val::Props(p) = x else { continue };
            v.push(Infest { map: mi, i, loc: vec3(raw_of(p, "Location")), sev: ival(p, "SeverityIndex"), z: [ival(p, "ActiveZombies"), ival(p, "ActiveScreamers"), ival(p, "ActiveFerals"), ival(p, "ActiveBloaters"), ival(p, "ActiveJuggernauts")] });
        }
    }
    v
}
pub(super) fn heart_set(s: &mut sod2save::Save, map: usize, i: usize, f: impl FnOnce(&mut Vec<Prop>)) -> Result<(), String> {
    let v = plague_mut(s, map).and_then(|k| get_mut(k, "PlagueNodes")).and_then(items_mut).ok_or("no PlagueNodes")?;
    match v.get_mut(i) { Some(Val::Props(p)) => { f(p); Ok(()) } _ => Err("index".into()) }
}
pub(super) fn delete_heart(s: &mut sod2save::Save, map: usize, i: usize) -> Result<(), String> {
    let v = plague_mut(s, map).and_then(|k| get_mut(k, "PlagueNodes")).and_then(items_mut).ok_or("no PlagueNodes")?;
    if i < v.len() { v.remove(i); Ok(()) } else { Err("index".into()) }
}
pub(super) fn delete_infestation(s: &mut sod2save::Save, map: usize, i: usize) -> Result<(), String> {
    let v = infest_mut(s, map).and_then(|k| get_mut(k, "InfestationSaves")).and_then(items_mut).ok_or("no InfestationSaves")?;
    if i < v.len() { v.remove(i); Ok(()) } else { Err("index".into()) }
}
/// new dormant heart on a free heart site of this map (Community Editor table), copied from a live heart of the
/// save, else from the built-in sample; returns the site GUID
pub(super) fn spawn_heart(s: &mut sod2save::Save, map: usize, pick: usize) -> Result<String, String> {
    let arch = map_saves(s).get(map).map(|m| sval(m, "MapArchetype")).ok_or("map")?;
    // sites are matched by position: real hearts have their own GUID (checked on a save: same x y as the CE site, z + 100)
    let key = |x: f32, y: f32| ((x / 10.0).round() as i64, (y / 10.0).round() as i64);
    let mut used: std::collections::HashSet<(i64, i64)> = hearts(s).0.iter().filter(|h| h.map == map).map(|h| key(h.loc[0], h.loc[1])).collect();
    if let Some(m) = map_saves(s).get(map) { for x in get(m, "PlagueNodeCollection").map(kids).and_then(|k| get(k, "DeadPlagueNodeSaves")).map(items).unwrap_or(&[]) { if let Val::Props(p) = x { let t = vec3(raw_of(get(p, "NodeTransform").map(kids).unwrap_or(&[]), "Translation")); used.insert(key(t[0], t[1])); } } }
    let free: Vec<Vec<&str>> = HEART_SITES.lines().map(|l| l.split(' ').collect::<Vec<_>>()).filter(|w| w.len() == 8 && w[0] == arch && !used.contains(&key(w[2].parse().unwrap_or(0.0), w[3].parse().unwrap_or(0.0)))).collect();
    if free.is_empty() { return Err(t("На этой карте нет свободных мест для сердца.").into()) }
    let w = &free[pick % free.len()];
    let n: Vec<f32> = w[2..].iter().map(|x| x.parse().unwrap_or(0.0)).collect();
    let pc = plague_mut(s, map).ok_or("no PlagueNodeCollection")?;
    let list = get_mut(pc, "PlagueNodes").and_then(items_mut).ok_or("no PlagueNodes")?;
    let mut h = match list.first() { Some(Val::Props(p)) => p.clone(), _ => { let b = include_bytes!("../heart_tmpl.bin"); let mut c = sod2save::prop::Cur { b, p: 0 }; c.props()? } };
    let f3 = |a: f32, b: f32, c: f32| [a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes()].concat();
    if let Some(p) = get_mut(&mut h, "Location") { p.val = Val::Raw(f3(n[0], n[1], n[2] + 100.0)) }
    // Rotator is stored pitch, yaw, roll: the real heart had (0, -165, 0) for the CE row "0 -164.9998 0"
    if let Some(p) = get_mut(&mut h, "Rotation") { p.val = Val::Raw(f3(n[3], n[4], n[5])) }
    // as Community Editor: the heart takes the site GUID (game hearts have their own GUIDs; this is not verified in game)
    if let Some(p) = get_mut(&mut h, "PlagueNodeGUID") { p.val = Val::Raw(hex_guid(w[1]).ok_or("guid")?) }
    if let Some(p) = get_mut(&mut h, "Health") { p.val = Val::F32(130.0) }
    set_str(&mut h, "PlagueNodeState", "EPlagueNodeState::Dormant");
    for k in ["PlagueNodeAwareness", "ReinforcementCooldown"] { if let Some(p) = get_mut(&mut h, k) { p.val = Val::F32(0.0) } }
    if let Some(p) = get_mut(&mut h, "PlagueAreaFactor") { p.val = Val::F32(1.0) }
    if let Some(p) = get_mut(&mut h, "LifetimeInfestationsSpawned") { p.val = Val::I32(0) }
    set_bool(&mut h, "bPendingInitialInfestations", false);
    if let Some(a) = get_mut(&mut h, "AllTriggeringEvents").and_then(items_mut) { a.clear() }
    if let Some(a) = get_mut(&mut h, "Inventory").and_then(kids_mut).and_then(|k| get_mut(k, "Slots")).and_then(items_mut) { a.clear() }
    list.push(Val::Props(h));
    Ok(w[1].to_string())
}
