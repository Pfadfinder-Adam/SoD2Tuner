//! Items: the item library of the save, the locker, and the edits of both.
use super::tree::*;
use super::*;
use sod2save::Save;

mod exchange;
pub(super) use exchange::{
    append_items, export_locker, file_body, import_locker, pack_items, read_blob, read_items, write_blob,
};

const ORDER: &str = "ItemOrder";
const NO_ITEM: i32 = -1;
/// its classes stand in "RangedWeaponModItemClasses"
const GUN_MOD: &str = "RangedWeaponMod";

fn classes_name(cat: &str) -> String {
    format!("{cat}ItemClasses")
}

fn instances_name(cat: &str) -> String {
    format!("{cat}ItemInstances")
}

pub(super) enum LAct {
    Count(usize, i32),
    Remove(usize),
    Add(String),
    Dupe(usize),
    ModAdd(usize, String),
    /// item, place in its list of mods
    ModDel(usize, usize),
    Export,
    Import(PathBuf),
    Clear,
}

/// One item in a locker or a trunk.
pub(super) struct Cell {
    pub(super) slot: usize,
    pub(super) class: String,
    pub(super) count: i32,
    pub(super) has_stack: bool,
    pub(super) cat: String,
    /// global index of the item in its library
    pub(super) gi: usize,
}

// ---- where things are

pub(super) fn library(s: &Save) -> Option<&Vec<Prop>> {
    match &get(community(s), "ItemLibrary")?.val {
        Val::Props(lib) => Some(lib),
        _ => None,
    }
}

pub(super) fn library_mut(s: &mut Save) -> Option<&mut Vec<Prop>> {
    part_mut(community_mut(s)?, "ItemLibrary")
}

fn lib_of(s: &mut Save) -> Result<&mut Vec<Prop>, String> {
    library_mut(s).ok_or_else(|| "the save has no item library".into())
}

pub(super) fn locker_slots(s: &Save) -> Option<&Prop> {
    get(part(part(community(s), "Enclave"), "Inventory"), "Slots")
}

pub(super) fn locker_slots_mut(s: &mut Save) -> Option<&mut Prop> {
    let enclave = part_mut(community_mut(s)?, "Enclave")?;
    get_mut(part_mut(enclave, "Inventory")?, "Slots")
}

pub(super) fn ival(ps: &[Prop], name: &str) -> i32 {
    int_field(ps, name).unwrap_or(0)
}

/// Global index that a slot or an ammo link holds; None when it is empty.
pub(super) fn link(ps: &[Prop]) -> Option<i32> {
    int_field(ps, "Index").filter(|i| *i >= 0)
}

/// Category and place in its instance list for the item with this global index.
pub(super) fn resolve(lib: &[Prop], gi: usize) -> Option<(String, usize)> {
    let order = entries(lib, ORDER);
    let cat = word(str_of(order.get(gi)?));
    let k = order[..gi].iter().filter(|v| word(str_of(v)) == cat).count();
    Some((cat.to_string(), k))
}

/// The lists of one category.
#[derive(Clone, Copy)]
struct Category<'a> {
    name: &'a str,
    classes: &'a [Val],
    instances: &'a [Val],
}

/// A library read once: every item is then found without a walk over `ItemOrder`.
pub(super) struct Shelf<'a> {
    items: Vec<(Category<'a>, usize)>,
}

impl<'a> Shelf<'a> {
    pub(super) fn of(lib: &'a [Prop]) -> Shelf<'a> {
        let mut seen: HashMap<&str, (Category, usize)> = HashMap::new();
        let place = |v: &'a Val| {
            let name = word(str_of(v));
            let (cat, count) = seen.entry(name).or_insert_with(|| {
                let (classes, instances) = (classes_name(name), instances_name(name));
                let cat = Category { name, classes: entries(lib, &classes), instances: entries(lib, &instances) };
                (cat, 0)
            });
            *count += 1;
            (*cat, *count - 1)
        };
        Shelf { items: entries(lib, ORDER).iter().map(place).collect() }
    }

    fn item(&self, gi: usize) -> Option<(Category<'a>, &'a [Prop])> {
        let (cat, k) = self.items.get(gi)?;
        match cat.instances.get(*k)? {
            Val::Props(inst) => Some((*cat, inst)),
            _ => None,
        }
    }

    fn class(cat: &Category<'a>, inst: &[Prop]) -> Option<&'a str> {
        let i = usize::try_from(int_field(inst, "ClassIndex")?).ok()?;
        cat.classes.get(i).map(str_of)
    }

    fn cell(&self, slot: usize, v: &Val) -> Option<Cell> {
        let gi = usize::try_from(link(fields(v))?).ok()?;
        let (cat, inst) = self.item(gi)?;
        let class = Self::class(&cat, inst)?.to_string();
        let stack = int_field(part(inst, "StackInfo"), "StackCount");
        Some(Cell { slot, class, count: stack.unwrap_or(1), has_stack: stack.is_some(), cat: cat.name.to_string(), gi })
    }

    pub(super) fn cells(&self, slots: &[Val]) -> Vec<Cell> {
        slots.iter().enumerate().filter_map(|(i, v)| self.cell(i, v)).collect()
    }
}

/// The items of some slots; empty slots and slots that lead nowhere are left out.
pub(super) fn cells_of(lib: &[Prop], slots: &Prop) -> Vec<Cell> {
    Shelf::of(lib).cells(items(slots))
}

pub(super) fn locker_cells(s: &Save) -> Vec<Cell> {
    match (library(s), locker_slots(s)) {
        (Some(lib), Some(slots)) => cells_of(lib, slots),
        _ => vec![],
    }
}

// ---- one item of a library

fn instance(lib: &[Prop], gi: usize) -> Option<&[Prop]> {
    let (cat, k) = resolve(lib, gi)?;
    entries(lib, &instances_name(&cat)).get(k).map(fields).filter(|p| !p.is_empty())
}

fn instance_mut(lib: &mut [Prop], gi: usize) -> Result<&mut Vec<Prop>, String> {
    let found = resolve(lib, gi).and_then(|(cat, k)| entry_mut(lib, &instances_name(&cat), k));
    found.ok_or_else(|| format!("no item {gi} in the library"))
}

/// Number of pieces of an item that comes in stacks.
pub(super) fn set_stack(lib: &mut [Prop], gi: usize, n: i32) -> Result<(), String> {
    let stack = part_mut(instance_mut(lib, gi)?, "StackInfo").and_then(|s| get_mut(s, "StackCount"));
    stack.ok_or_else(|| format!("item {gi} has no stack"))?.val = Val::I32(n.max(1));
    Ok(())
}

pub(super) fn set_count(s: &mut Save, gi: usize, n: i32) -> Result<(), String> {
    set_stack(lib_of(s)?, gi, n)
}

fn ammo_link(inst: &[Prop]) -> Option<i32> {
    link(part(inst, "AmmoItemInstance"))
}

fn set_ammo_link(inst: &mut [Prop], to: i32) {
    if let Some(ammo) = part_mut(inst, "AmmoItemInstance") {
        set_val(ammo, "Index", Val::I32(to));
    }
}

/// Place of the class in the class list of its category; a new class goes to the end.
fn class_index(lib: &mut [Prop], cat: &str, class: &str) -> Result<i32, String> {
    let list =
        entries_mut(lib, &classes_name(cat)).ok_or_else(|| format!("the library has no classes of type {cat}"))?;
    let at = list.iter().position(|v| str_of(v).eq_ignore_ascii_case(class)).unwrap_or(list.len());
    if at == list.len() {
        list.push(string(class));
    }
    i32::try_from(at).map_err(|e| e.to_string())
}

/// Puts an item at the end of the library and gives its global index.
fn append(lib: &mut [Prop], cat: &str, inst: Vec<Prop>) -> Result<i32, String> {
    let order = maybe_entries(lib, ORDER).ok_or("the library has no item order")?;
    let gi = i32::try_from(order.len()).map_err(|e| e.to_string())?;
    let counted = order.iter().filter(|v| word(str_of(v)) == cat).count();
    let list =
        entries_mut(lib, &instances_name(cat)).ok_or_else(|| format!("the library has no items of type {cat}"))?;
    // with a broken order the new item would get the data of another one
    if list.len() != counted {
        return Err(format!("the list of {cat} items does not fit the item order"));
    }
    list.push(Val::Props(inst));
    if let Some(order) = entries_mut(lib, ORDER) {
        order.push(string(&format!("EItemTypeIndex::{cat}")));
    }
    Ok(gi)
}

// ---- new items

/// An existing item to copy: best one of the same class, else any of the category.
fn sample_item(lib: &[Prop], cat: &str, class: &str) -> Option<Vec<Prop>> {
    let index = entries(lib, &classes_name(cat)).iter().position(|v| str_of(v).eq_ignore_ascii_case(class));
    let all = || entries(lib, &instances_name(cat)).iter().map(fields).filter(|p| int_field(p, "ClassIndex").is_some());
    let same = index.and_then(|i| all().find(|p| usize::try_from(ival(p, "ClassIndex")) == Ok(i)));
    same.or_else(|| all().next()).map(<[Prop]>::to_vec)
}

/// A new item of the game data in `lib`. Its sample comes from `lib`, else from `other`. Gives the global index.
pub(super) fn new_item(lib: &mut [Prop], other: Option<&[Prop]>, db: &Db, class: &str) -> Result<i32, String> {
    let item = db.items.get(&class.to_lowercase()).ok_or_else(|| format!("unknown item {class}"))?;
    let sample = sample_item(lib, &item.cat, class).or_else(|| sample_item(other?, &item.cat, class));
    let mut inst = sample
        .ok_or_else(|| f("В сейве нет ни одного предмета типа {}: не из чего взять образец.", &[&cat_ru(&item.cat)]))?;
    let index = class_index(lib, &item.cat, class)?;
    set_val(&mut inst, "ClassIndex", Val::I32(index));
    if let Some(stack) = part_mut(&mut inst, "StackInfo") {
        set_val(stack, "StackCount", Val::I32(item.max_stack.max(1)));
    }
    if let Some(mods) = entries_mut(&mut inst, "ModClassIndices") {
        mods.clear();
    }
    set_ammo_link(&mut inst, NO_ITEM);
    append(lib, &item.cat, inst)
}

/// A slot to copy: the first of the locker, else one from the bag of a survivor.
fn sample_slot(s: &Save) -> Option<Vec<Prop>> {
    let locker = locker_slots(s).map_or(&[][..], items);
    let people = survivors(s).map_or(&[][..], items).iter();
    let bags = people.flat_map(|p| entries(part(fields(p), "Inventory"), "Slots"));
    let slot = locker.iter().chain(bags).map(fields).find(|p| int_field(p, "Index").is_some())?;
    Some(slot.to_vec())
}

/// New locker slots for items of the community library.
fn add_slots(s: &mut Save, items: &[i32]) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let sample = sample_slot(s).ok_or("the save has no slot to copy")?;
    let slots = locker_slots_mut(s).and_then(items_mut).ok_or("the save has no locker")?;
    for gi in items {
        let mut slot = sample.clone();
        set_val(&mut slot, "Index", Val::I32(*gi));
        slots.push(Val::Props(slot));
    }
    Ok(())
}

pub(super) fn add_item(s: &mut Save, db: &Db, class: &str) -> Result<(), String> {
    attempt(s, |s| {
        let gi = new_item(lib_of(s)?, None, db, class)?;
        add_slots(s, &[gi])
    })
}

fn copy_item(lib: &mut [Prop], gi: usize) -> Result<i32, String> {
    let (cat, _) = resolve(lib, gi).ok_or_else(|| format!("no item {gi} in the library"))?;
    let inst = instance(lib, gi).ok_or_else(|| format!("item {gi} has no data"))?.to_vec();
    append(lib, &cat, inst)
}

/// A copy of an item; a gun gets its own copy of its ammo.
fn copy_with_ammo(lib: &mut [Prop], gi: usize) -> Result<i32, String> {
    let ammo = instance(lib, gi).and_then(ammo_link).and_then(|a| usize::try_from(a).ok());
    let new_ammo = match ammo.filter(|a| instance(lib, *a).is_some()) {
        Some(a) => copy_item(lib, a)?,
        None => NO_ITEM,
    };
    let new = copy_item(lib, gi)?;
    let at = usize::try_from(new).map_err(|e| e.to_string())?;
    set_ammo_link(instance_mut(lib, at)?, new_ammo);
    Ok(new)
}

pub(super) fn dupe_slot(s: &mut Save, slot: usize) -> Result<(), String> {
    let index = locker_slots(s).and_then(|p| items(p).get(slot)).and_then(|v| link(fields(v)));
    let gi = index.and_then(|i| usize::try_from(i).ok()).ok_or_else(|| format!("no item in slot {slot}"))?;
    attempt(s, |s| {
        let new = copy_with_ammo(lib_of(s)?, gi)?;
        add_slots(s, &[new])
    })
}

// ---- gun mods

/// Classes of the mods on a gun, in the order of the save. A mod that is not in the class list is an empty text.
fn mods_of(lib: &[Prop], inst: &[Prop]) -> Vec<String> {
    let classes = entries(lib, &classes_name(GUN_MOD));
    let class = |v: &Val| int_of(v).and_then(|i| classes.get(usize::try_from(i).ok()?)).map_or("", str_of);
    entries(inst, "ModClassIndices").iter().map(|v| class(v).to_string()).collect()
}

pub(super) fn gun_mods(s: &Save, gi: usize) -> Vec<String> {
    let lib = library(s).map_or(&[][..], Vec::as_slice);
    instance(lib, gi).map(|inst| mods_of(lib, inst)).unwrap_or_default()
}

pub(super) fn gun_mod_edit(s: &mut Save, gi: usize, add: Option<&str>, del: Option<usize>) -> Result<(), String> {
    let lib = lib_of(s)?;
    let none = || t("У этого предмета нет модов.").to_string();
    let count = instance(lib, gi).and_then(|i| maybe_entries(i, "ModClassIndices")).ok_or_else(none)?.len();
    if del.is_some_and(|k| k >= count) {
        return Err("no such mod on this gun".into());
    }
    let new = add.map(|class| class_index(lib, GUN_MOD, class)).transpose()?;
    let mods = entries_mut(instance_mut(lib, gi)?, "ModClassIndices").ok_or_else(none)?;
    if let Some(k) = del {
        mods.remove(k);
    }
    mods.extend(new.map(Val::I32));
    Ok(())
}

// ---- files

pub(super) fn lock_files() -> Vec<PathBuf> {
    files_with(&crate::exe_dir().join("lockers"), "sod2lock")
}

/// Files of a folder with this extension, sorted; none when there is no folder.
pub(super) fn files_with(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut found: Vec<PathBuf> = all.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))).collect();
    found.sort();
    found
}
