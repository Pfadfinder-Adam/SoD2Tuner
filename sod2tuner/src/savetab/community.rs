//! The map as a whole (scouting, loot) and the rewards in the account file.
use super::tree::*;
use super::*;
use sod2save::prop::Head;
use sod2save::Save;
use std::collections::{BTreeMap, BTreeSet, HashSet};

const ADVANCED: &str = "EScoutedLevel::Advanced";
/// (collection of a map, its list) of everything that can be scouted
const SCOUTABLE: [(&str, &str); 2] = [("SiteCollection", "MapSiteSaves"), ("VehicleCollection", "VehicleSaves")];
const DIFFICULTIES: [&str; 5] = ["Easy", "Normal", "Hard", "Nightmare", "Nightmare2"];
const LEADERS: [&str; 5] = ["Builder", "Warlord", "Trader", "Sheriff", "None"];
/// progress that opens every reward of the set
const DAYBREAK: [(&str, i32); 3] = [("DaybreakTier1_CU23", 39), ("DaybreakTier2_CU23", 11), ("DaybreakTier3_CU23", 1)];

/// What a click on the community page does.
pub(super) enum CAct {
    Reveal,
    Loot,
    Outfits,
    Bounties,
    Boons,
    Daybreak,
    Prestige(f32),
    /// map, enclave ID (None = all), relation
    Rel(usize, Option<i32>, &'static str),
    /// the first number is always the map
    DelEncl(usize, usize),
    HeartNew(usize),
    HeartAwake(usize, usize, bool),
    HeartHp(usize, usize, f32),
    HeartDel(usize, usize),
    InfDel(usize, usize),
    InfDelAll,
}

pub(super) fn map_saves(s: &Save) -> Vec<&Vec<Prop>> {
    let all = entries(part(&s.props, "MapSaveCollection"), "MapSaves").iter();
    all.filter_map(|v| if let Val::Props(p) = v { Some(p) } else { None }).collect()
}

/// A struct at the top level of the save or the account file.
pub(super) fn ustruct<'a>(s: &'a Save, name: &str) -> &'a [Prop] {
    part(&s.props, name)
}

pub(super) fn ustruct_mut<'a>(s: &'a mut Save, name: &str) -> Option<&'a mut Vec<Prop>> {
    part_mut(&mut s.props, name)
}

// ---- map

/// (fully scouted, all) places and vehicles of a map
pub(super) fn scout_stats(map: &[Prop]) -> (usize, usize) {
    let all = SCOUTABLE.iter().flat_map(|(coll, list)| entries(part(map, coll), list));
    let levels: Vec<&Prop> = all.filter_map(|v| get(fields(v), "ScoutedLevel")).collect();
    (levels.iter().filter(|p| str_of(&p.val) == ADVANCED).count(), levels.len())
}

/// Scouts one place or vehicle; true when it was not scouted fully before.
fn reveal(v: &mut Val) -> bool {
    match fields_mut(v).and_then(|p| get_mut(p, "ScoutedLevel")) {
        Some(p) if str_of(&p.val) != ADVANCED => {
            p.val = string(ADVANCED);
            true
        }
        _ => false,
    }
}

pub(super) fn reveal_map(s: &mut Save) -> usize {
    let mut changed = 0;
    for m in 0..map_saves(s).len() {
        for (coll, list) in SCOUTABLE {
            let all = map_part_mut(s, m, coll).ok().and_then(|c| entries_mut(c, list));
            changed += all.into_iter().flatten().filter_map(|v| reveal(v).then_some(())).count();
        }
    }
    changed
}

/// Empties a list field; gives the number of entries that were in it.
fn empty(p: &mut Prop) -> usize {
    items_mut(p).map_or(0, |v| std::mem::take(v).len())
}

fn is_list(p: &Prop) -> bool {
    matches!(p.head, Head::Arr(_) | Head::Set(_))
}

/// Everything of a container collection but its first list (the cleared places).
fn forget_containers(coll: &mut [Prop]) -> usize {
    let mut parts: Vec<&mut Prop> = coll.iter_mut().filter(|p| is_list(p) || matches!(p.val, Val::Props(_))).collect();
    // only the known shape: a kept list first, the item library last
    let Some((library, lists)) = parts.split_last_mut() else { return 0 };
    let (Some(kids), Some((_, lists))) = (kids_mut(library), lists.split_first_mut()) else { return 0 };
    lists.iter_mut().map(|p| empty(p)).sum::<usize>() + kids.iter_mut().map(empty).sum::<usize>()
}

/// The game fills a container again when the save does not know it. Gives the number of entries removed.
pub(super) fn reset_loot(s: &mut Save) -> usize {
    let maps = 0..map_saves(s).len();
    maps.map(|m| map_part_mut(s, m, "ContainerCollection").map_or(0, |c| forget_containers(c))).sum()
}

// ---- account file

/// The values of a list in a top level struct of the account file, or the message `missing`.
fn account_list<'a>(u: &'a mut Save, name: &str, list: &str, missing: &str) -> Result<&'a mut Vec<Val>, String> {
    let found = ustruct_mut(u, name).and_then(|p| entries_mut(p, list));
    found.ok_or_else(|| t(missing).to_string())
}

/// The first entry of a list, as the sample for new ones.
fn first_entry(list: &[Val], missing: &str) -> Result<Vec<Prop>, String> {
    match list.first() {
        Some(Val::Props(p)) => Ok(p.clone()),
        _ => Err(t(missing).to_string()),
    }
}

/// Adds the texts the list does not have yet (any letter case); gives their number.
fn add_missing<'a>(list: &mut Vec<Val>, wanted: impl IntoIterator<Item = &'a str>) -> usize {
    let mut have: HashSet<String> = list.iter().map(|v| str_of(v).to_lowercase()).collect();
    let before = list.len();
    list.extend(wanted.into_iter().filter(|w| have.insert(w.to_lowercase())).map(string));
    list.len() - before
}

pub(super) fn unlock_outfits(u: &mut Save, db: &Db) -> Result<usize, String> {
    let list = account_list(u, "Outfits", "UnlockedOutfitItemIDs", "В файле аккаунта нет списка одежды.")?;
    let all: BTreeSet<&str> = db.items.values().map(|i| i.outfit.as_str()).filter(|o| !o.is_empty()).collect();
    Ok(add_missing(list, all))
}

/// Every item of every bounty catalog counts as earned; gives the number of new items.
pub(super) fn complete_bounties(u: &mut Save, db: &Db) -> Result<usize, String> {
    let list = account_list(u, "Bounties", "Catalogs", "В файле аккаунта нет списка наград.")?;
    let mut catalogs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in db.items.values().filter(|i| !matches!(i.catalog.as_str(), "" | "None")) {
        catalogs.entry(&i.catalog).or_default().push(&i.class);
    }
    let mut all = list.clone();
    let mut changed = 0;
    for (id, classes) in catalogs {
        let at = all.iter().position(|c| sval(fields(c), "CatalogID").eq_ignore_ascii_case(id)).unwrap_or(all.len());
        if at == all.len() {
            let mut new = first_entry(&all, "В файле аккаунта нет ни одной награды: не из чего взять образец.")?;
            set_str(&mut new, "CatalogID", id);
            entries_mut(&mut new, "CompletedItems").ok_or("a bounty catalog has no items")?.clear();
            all.push(Val::Props(new));
        }
        let done = fields_mut(&mut all[at]).and_then(|c| entries_mut(c, "CompletedItems"));
        changed += add_missing(done.ok_or("a bounty catalog has no items")?, classes);
    }
    *list = all;
    Ok(changed)
}

fn boon_key(boon: &[Prop]) -> (String, String) {
    (sval(boon, "EarnedScenarioID").to_lowercase(), sval(boon, "LeaderTypeName").to_lowercase())
}

pub(super) fn unlock_boons(u: &mut Save) -> Result<usize, String> {
    let list = account_list(u, "LegacySave", "LegacyBoons", "В файле аккаунта нет бонусов наследия.")?;
    let mut sample = first_entry(list, "В файле аккаунта нет ни одного бонуса наследия: не из чего взять образец.")?;
    set_bool(&mut sample, "IsNew", false);
    set_val(&mut sample, "CompletionCount", Val::I32(0));
    let mut have: HashSet<(String, String)> = list.iter().map(|v| boon_key(fields(v))).collect();
    let before = list.len();
    for (difficulty, leader) in DIFFICULTIES.iter().flat_map(|d| LEADERS.map(|l| (d, l))) {
        let mut boon = sample.clone();
        set_str(&mut boon, "EarnedScenarioID", &format!("Difficulty{difficulty}"));
        set_str(&mut boon, "LeaderTypeName", leader);
        if have.insert(boon_key(&boon)) {
            list.push(Val::Props(boon));
        }
    }
    Ok(list.len() - before)
}

pub(super) fn complete_daybreak(u: &mut Save) -> Result<usize, String> {
    let list =
        account_list(u, "ContentUnlockSave", "ContentUnlockSetProgress", "В файле аккаунта нет прогресса Daybreak.")?;
    let sample = first_entry(list, "В файле аккаунта нет прогресса Daybreak: не из чего взять образец.")?;
    let mut changed = 0;
    for (id, goal) in DAYBREAK {
        let Some(set) = list.iter_mut().filter_map(fields_mut).find(|p| sval(p, "SetId").eq_ignore_ascii_case(id))
        else {
            let mut new = sample.clone();
            set_str(&mut new, "SetId", id);
            set_val(&mut new, "Progress", Val::I32(goal));
            if let Some(unseen) = entries_mut(&mut new, "UnseenContentUnlocks") {
                unseen.clear();
            }
            list.push(Val::Props(new));
            changed += 1;
            continue;
        };
        if int_field(set, "Progress").is_some_and(|x| x < goal) {
            set_val(set, "Progress", Val::I32(goal));
            changed += 1;
        }
    }
    Ok(changed)
}
