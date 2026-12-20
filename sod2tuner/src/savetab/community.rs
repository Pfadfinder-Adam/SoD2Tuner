//! Map and account, ported from Community Editor.
use super::*;

pub(super) fn map_saves_mut(s: &mut sod2save::Save) -> Vec<&mut Vec<Prop>> {
    get_mut(&mut s.props, "MapSaveCollection").and_then(kids_mut).and_then(|k| get_mut(k, "MapSaves")).and_then(items_mut).map(|v| v.iter_mut().filter_map(|x| if let Val::Props(p) = x { Some(p) } else { None }).collect()).unwrap_or_default()
}
pub(super) fn map_saves(s: &sod2save::Save) -> Vec<&Vec<Prop>> {
    get(&s.props, "MapSaveCollection").map(kids).and_then(|k| get(k, "MapSaves")).map(items).map(|v| v.iter().filter_map(|x| if let Val::Props(p) = x { Some(p) } else { None }).collect()).unwrap_or_default()
}
/// lists of a map that have a scouted level
const SCOUTED: [(&str, &str); 2] = [("SiteCollection", "MapSiteSaves"), ("VehicleCollection", "VehicleSaves")];
fn is_scouted(p: &[Prop]) -> bool { sval(p, "ScoutedLevel").ends_with("Advanced") }

/// sites and vehicles of a map: (scouted fully, all)
pub(super) fn scout_stats(m: &[Prop]) -> (usize, usize) {
    let lists = SCOUTED.iter().filter_map(|(c, a)| get(m, c).map(kids).and_then(|k| get(k, a)).map(items));
    let all: Vec<bool> = lists.flatten().filter_map(|x| if let Val::Props(p) = x { Some(is_scouted(p)) } else { None }).collect();
    (all.iter().filter(|x| **x).count(), all.len())
}
/// returns how many entries of the list changed
fn scout_all(list: &mut [Val]) -> usize {
    let mut n = 0;
    for x in list {
        let Val::Props(p) = x else { continue };
        if is_scouted(p) { continue; }
        set_str(p, "ScoutedLevel", "EScoutedLevel::Advanced");
        n += 1;
    }
    n
}
/// Community Editor "Unlock map": every site and vehicle scouted (EScoutedLevel::Advanced)
pub(super) fn reveal_map(s: &mut sod2save::Save) -> usize {
    let mut n = 0;
    for m in map_saves_mut(s) {
        for (c, a) in SCOUTED { n += get_mut(m, c).and_then(kids_mut).and_then(|k| get_mut(k, a)).and_then(items_mut).map_or(0, |v| scout_all(v)); }
    }
    n
}
/// empties a list field; returns how many entries it had
fn empty(p: &mut Prop) -> usize { items_mut(p).map_or(0, |v| std::mem::take(v).len()) }
/// Community Editor "Reset loot": in ContainerCollection empties every list after the first one, and the lists of the
/// container item library (the last part). The game then fills the containers again.
pub(super) fn reset_loot(s: &mut sod2save::Save) -> usize {
    let mut n = 0;
    for m in map_saves_mut(s) {
        let Some(cc) = get_mut(m, "ContainerCollection").and_then(kids_mut) else { continue };
        let subs: Vec<usize> = cc.iter().enumerate().filter(|(_, p)| matches!(p.val, Val::Arr { .. } | Val::Props(_))).map(|(i, _)| i).collect();
        let Some((&last, mid)) = subs.split_last() else { continue };
        for &i in mid.iter().skip(1) { n += empty(&mut cc[i]); }
        n += kids_mut(&mut cc[last]).map_or(0, |lib| lib.iter_mut().map(empty).sum());
    }
    n
}

pub(super) fn ustruct<'a>(u: &'a sod2save::Save, k: &str) -> &'a [Prop] { get(&u.props, k).map(kids).unwrap_or(&[]) }
pub(super) fn ustruct_mut<'a>(u: &'a mut sod2save::Save, k: &str) -> Option<&'a mut Vec<Prop>> { get_mut(&mut u.props, k).and_then(kids_mut) }

/// all outfits of the game (OutfitItemID of the outfit items) into the account's unlocked set
pub(super) fn unlock_outfits(u: &mut sod2save::Save, db: &Db) -> Result<usize, String> {
    let all: std::collections::BTreeSet<String> = db.items.values().filter(|i| !i.outfit.is_empty()).map(|i| i.outfit.clone()).collect();
    let set = ustruct_mut(u, "Outfits").and_then(|o| get_mut(o, "UnlockedOutfitItemIDs")).and_then(items_mut).ok_or(t("В файле аккаунта нет списка одежды."))?;
    let have: std::collections::HashSet<String> = set.iter().filter_map(|v| if let Val::Str(s) = v { Some(s.s.clone()) } else { None }).collect();
    let mut n = 0;
    for o in all { if !have.contains(&o) { set.push(Val::Str(sod2save::prop::FStr::new(&o))); n += 1; } }
    Ok(n)
}

/// Community Editor bounty table: catalog ID and cycle (used only for catalogs the account file does not have yet)
pub(super) const BOUNTY_CYCLES: &[(&str, i32)] = &[("CU11_CriticalResponsePack", 54), ("CU12_TrumbullPack", 44), ("CU14_BundleUplPack", 25), ("CU16_PawnBroker", 22), ("CU17_Anniversary", 47), ("CU18_Plunder", 21), ("CU21_OpenRange", 45), ("CU23_Holiday", 36), ("CU8_WorldWar2Pack", 47), ("Pack03_GoBag", 51), ("Pack04_HorrorMovie", 48), ("Pack12_VarietyPack", -975702), ("Pack14_RedTalon", -999999), ("ItemCatalog_Pack15_TheNetwork", -999999)];

/// every bounty reward as earned: items whose CatalogID names the catalog go into CompletedItems
pub(super) fn complete_bounties(u: &mut sod2save::Save, db: &Db) -> Result<usize, String> {
    let mut by: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for i in db.items.values().filter(|i| !i.catalog.is_empty() && i.catalog != "None") { by.entry(i.catalog.clone()).or_default().push(i.class.clone()); }
    let cats = ustruct_mut(u, "Bounties").and_then(|b| get_mut(b, "Catalogs")).and_then(items_mut).ok_or(t("В файле аккаунта нет списка наград."))?;
    let Some(Val::Props(tmpl)) = cats.first().cloned() else { return Err(t("В файле аккаунта нет ни одной награды: не из чего взять образец.").into()) };
    for (id, cyc) in BOUNTY_CYCLES {
        if by.contains_key(*id) && !cats.iter().any(|v| matches!(v, Val::Props(p) if sval(p, "CatalogID") == *id)) {
            let mut e = tmpl.clone(); set_str(&mut e, "CatalogID", id); if let Some(p) = get_mut(&mut e, "CatalogCycle") { p.val = Val::I32(*cyc) }
            cats.push(Val::Props(e));
        }
    }
    let mut n = 0;
    for v in cats.iter_mut() {
        let Val::Props(p) = v else { continue };
        let Some(list) = by.get(&sval(p, "CatalogID")) else { continue };
        let Some(ci) = get_mut(p, "CompletedItems").and_then(items_mut) else { continue };
        for c in list { if !ci.iter().any(|x| matches!(x, Val::Str(s) if s.s.eq_ignore_ascii_case(c))) { ci.push(Val::Str(sod2save::prop::FStr::new(c))); n += 1; } }
    }
    Ok(n)
}

/// legacy boons for every leader type on every difficulty (as Community Editor: 5 x 5)
pub(super) fn unlock_boons(u: &mut sod2save::Save) -> Result<usize, String> {
    let v = ustruct_mut(u, "LegacySave").and_then(|l| get_mut(l, "LegacyBoons")).and_then(items_mut).ok_or(t("В файле аккаунта нет бонусов наследия."))?;
    let Some(Val::Props(tmpl)) = v.first().cloned() else { return Err(t("В файле аккаунта нет ни одного бонуса наследия: не из чего взять образец.").into()) };
    let mut n = 0;
    for d in ["DifficultyEasy", "DifficultyNormal", "DifficultyHard", "DifficultyNightmare", "DifficultyNightmare2"] {
        for b in ["Builder", "Warlord", "Trader", "Sheriff", "None"] {
            if v.iter().any(|x| matches!(x, Val::Props(p) if sval(p, "LeaderTypeName") == b && sval(p, "EarnedScenarioID") == d)) { continue; }
            let mut e = tmpl.clone(); set_str(&mut e, "LeaderTypeName", b); set_str(&mut e, "EarnedScenarioID", d); set_bool(&mut e, "IsNew", false);
            if let Some(p) = get_mut(&mut e, "CompletionCount") { p.val = Val::I32(0) }
            v.push(Val::Props(e)); n += 1;
        }
    }
    Ok(n)
}

/// Daybreak rewards: tier progress as Community Editor sets it (1: 39, 2: 11, 3: 1)
pub(super) fn complete_daybreak(u: &mut sod2save::Save) -> Result<usize, String> {
    let v = ustruct_mut(u, "ContentUnlockSave").and_then(|l| get_mut(l, "ContentUnlockSetProgress")).and_then(items_mut).ok_or(t("В файле аккаунта нет прогресса Daybreak."))?;
    let Some(Val::Props(tmpl)) = v.first().cloned() else { return Err(t("В файле аккаунта нет прогресса Daybreak: не из чего взять образец.").into()) };
    let mut n = 0;
    for (tier, prog) in [(1, 39), (2, 11), (3, 1)] {
        let id = format!("DaybreakTier{tier}_CU23");
        match v.iter_mut().find_map(|x| if let Val::Props(p) = x { (sval(p, "SetId") == id).then_some(p) } else { None }) {
            Some(p) => { if ival(p, "Progress") < prog { if let Some(x) = get_mut(p, "Progress") { x.val = Val::I32(prog) } n += 1; } }
            None => { let mut e = tmpl.clone(); set_str(&mut e, "SetId", &id); if let Some(x) = get_mut(&mut e, "Progress") { x.val = Val::I32(prog) } if let Some(a) = get_mut(&mut e, "UnseenContentUnlocks").and_then(items_mut) { a.clear() } v.push(Val::Props(e)); n += 1; }
        }
    }
    Ok(n)
}

pub(super) enum CAct { Reveal, Loot, Outfits, Bounties, Boons, Daybreak, Prestige(f32), Rel(usize, Option<i32>, &'static str), DelEncl(usize, usize), HeartNew(usize), HeartAwake(usize, usize, bool), HeartHp(usize, usize, f32), HeartDel(usize, usize), InfDel(usize, usize), InfDelAll }
