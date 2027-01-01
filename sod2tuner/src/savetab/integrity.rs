//! Does every link in the save lead somewhere? A write that would break one is refused (see store.rs).
//! The lines name what is wrong, not where it stands: an edit elsewhere must not change the text of an old problem.
use super::tree::*;
use super::*;
use sod2save::Save;

/// One item library and everything that points into it.
struct Check<'a> {
    name: String,
    lib: &'a [Prop],
    /// index values of all slots, equipment and ammo links
    links: Vec<i32>,
    found: Vec<String>,
}

impl Check<'_> {
    fn new(name: String, lib: &[Prop], links: Vec<i32>) -> Check<'_> {
        Check { name, lib, links, found: vec![] }
    }

    fn report(&mut self, what: String) {
        self.found.push(format!("{}: {what}", self.name));
    }

    fn run(mut self) -> Vec<String> {
        // a library without the order is of an unknown version
        let Some(order) = maybe_entries(self.lib, "ItemOrder") else { return vec![] };
        self.instance_counts(order);
        self.instances();
        self.links(order.len());
        self.found
    }

    /// Every category has as many instances as entries in the order.
    fn instance_counts(&mut self, order: &[Val]) {
        let mut ordered: HashMap<&str, usize> = HashMap::new();
        order.iter().for_each(|v| *ordered.entry(word(str_of(v))).or_default() += 1);
        for cat in categories(self.lib) {
            let have = entries(self.lib, &format!("{cat}ItemInstances")).len();
            let wanted = ordered.get(cat).copied().unwrap_or(0);
            let what = if have > wanted { "is not in the item order" } else { "has no data" };
            // a line for each item: a bigger difference is a new problem
            for _ in 0..have.abs_diff(wanted) {
                self.report(format!("a {cat} item {what}"));
            }
        }
    }

    /// Links inside the items: class, mods, ammo.
    fn instances(&mut self) {
        let lib = self.lib;
        let mods = maybe_entries(lib, "RangedWeaponModItemClasses").map(Vec::len);
        for cat in categories(lib) {
            let classes = maybe_entries(lib, &format!("{cat}ItemClasses")).map(Vec::len);
            for inst in entries(lib, &format!("{cat}ItemInstances")).iter().map(fields) {
                if let Some(i) = int_field(inst, "ClassIndex").filter(|i| is_outside(*i, classes)) {
                    self.report(format!("a {cat} item has the unknown class {i}"));
                }
                for i in entries(inst, "ModClassIndices").iter().filter_map(int_of).filter(|i| is_outside(*i, mods)) {
                    self.report(format!("a {cat} item has the unknown mod {i}"));
                }
                self.links.extend(link(part(inst, "AmmoItemInstance")));
            }
        }
    }

    /// Every link leads to an item, and no item is in two places.
    fn links(&mut self, count: usize) {
        let mut held = vec![false; count];
        for i in std::mem::take(&mut self.links) {
            match usize::try_from(i).ok().and_then(|at| held.get_mut(at)) {
                None => self.report(format!("item {i} is used but not there")),
                Some(taken) if *taken => self.report(format!("item {i} is in two places")),
                Some(taken) => *taken = true,
            }
        }
    }
}

/// Categories that have a list of instances.
fn categories(lib: &[Prop]) -> impl Iterator<Item = &str> {
    lib.iter().filter(|p| matches!(p.val, Val::Arr { .. })).filter_map(|p| p.name.s.strip_suffix("ItemInstances"))
}

/// Past the end of a list; a list the save does not have says nothing.
fn is_outside(i: i32, len: Option<usize>) -> bool {
    len.is_some_and(|len| usize::try_from(i).map_or(true, |i| i >= len))
}

// ---- who uses which library

fn slot_links(holder: &[Prop]) -> impl Iterator<Item = i32> + '_ {
    entries(part(holder, "Inventory"), "Slots").iter().filter_map(|v| link(fields(v)))
}

fn people_links(holder: &[Prop]) -> impl Iterator<Item = i32> + '_ {
    // one person may have the same item in the hand and in the bag
    let own = |v| surv_refs(fields(v)).into_iter().collect::<std::collections::BTreeSet<i32>>();
    entries(holder, "SurvivorSaves").iter().flat_map(own)
}

fn community_problems(s: &Save) -> Vec<String> {
    let ours = enclave(s).unwrap_or(&[]);
    let links = slot_links(ours).chain(people_links(ours)).collect();
    let lib = library(s).map_or(&[][..], Vec::as_slice);
    let mut found = Check::new("community".into(), lib, links).run();
    let mut seen = std::collections::HashSet::new();
    let ids = entries(ours, "SurvivorSaves").iter().filter_map(|v| int_field(fields(v), "ID"));
    found.extend(ids.filter(|id| !seen.insert(*id)).map(|id| format!("community: two survivors have the ID {id}")));
    found
}

fn vehicle_problems(m: usize, fleet: &[Prop]) -> Vec<String> {
    let cars = || entries(fleet, "VehicleSaves").iter().map(fields);
    let links = cars().flat_map(slot_links).collect();
    let mut found = Check::new(format!("vehicles of map {m}"), part(fleet, "ItemLibrary"), links).run();
    let classes = maybe_entries(fleet, "VehicleClasses").map(Vec::len);
    found.extend(cars().filter_map(|car| match int_field(car, "VehicleClassIndex") {
        None => Some(format!("vehicles of map {m}: a vehicle has no class")),
        Some(i) => is_outside(i, classes).then(|| format!("vehicles of map {m}: a vehicle has the unknown class {i}")),
    }));
    found
}

fn enclave_problems(m: usize, coll: &[Prop]) -> Vec<String> {
    let all = entries(coll, "EnclaveSaves").iter().map(fields);
    let links = all.flat_map(|e| people_links(e).chain(slot_links(e))).collect();
    Check::new(format!("enclaves of map {m}"), part(coll, "ItemLibrary"), links).run()
}

/// Everything that is wrong, one short line for each. Parts the save does not have are fine.
pub(super) fn problems(s: &Save) -> Vec<String> {
    let mut found = community_problems(s);
    for (m, map) in map_saves(s).into_iter().enumerate() {
        found.extend(vehicle_problems(m, part(map, "VehicleCollection")));
        found.extend(enclave_problems(m, ecoll(map)));
    }
    found
}

/// What `now` has wrong that `opened` had not; the same line more often counts too.
pub(super) fn worse(opened: &Save, now: &Save) -> Option<String> {
    let mut known: HashMap<String, usize> = HashMap::new();
    for line in problems(opened) {
        *known.entry(line).or_default() += 1;
    }
    let is_new = |line: &String| match known.get_mut(line) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    };
    let new: Vec<String> = problems(now).into_iter().filter(is_new).collect();
    let first = new.first()?;
    Some(if new.len() == 1 { first.clone() } else { format!("{first} (+{})", new.len() - 1) })
}
