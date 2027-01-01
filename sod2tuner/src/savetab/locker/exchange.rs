//! Files that carry items from one save to another. Locker files and survivor files share the block of items.
use super::*;
use sod2save::prop::{write_props, Cur};
use std::collections::HashSet;

const LOCKER_MAGIC: &[u8] = b"SOD2LOCK1\n";
/// No class path is longer. The save reader refuses a text above 1 MB, so a damaged length must not get into a save.
const TEXT_MAX: u32 = 1 << 16;

/// One item of a file.
pub(in crate::savetab) struct FileItem {
    /// global index in the save it came from
    old: i32,
    cat: String,
    class: String,
    mods: Vec<String>,
    inst: Vec<Prop>,
}

fn damaged() -> String {
    "the file is damaged".into()
}

// ---- writing

fn write_len(out: &mut Vec<u8>, n: usize) {
    out.extend((n as u32).to_le_bytes());
}

fn write_text(out: &mut Vec<u8>, s: &str) {
    write_len(out, s.len());
    out.extend(s.as_bytes());
}

pub(in crate::savetab) fn write_blob(out: &mut Vec<u8>, ps: &[Prop]) {
    let mut blob = vec![];
    write_props(&mut blob, ps);
    write_len(out, blob.len());
    out.extend(blob);
}

/// Collects items for a file; every item goes in once.
struct Packer<'a> {
    lib: &'a [Prop],
    shelf: Shelf<'a>,
    written: HashSet<i32>,
    /// items that a slot or a gun of the file holds
    held: HashSet<i32>,
    count: usize,
    out: Vec<u8>,
}

impl Packer<'_> {
    /// Adds the item and the ammo in it. An index that leads nowhere is left out.
    fn add(&mut self, gi: i32) {
        let Some((cat, inst)) = usize::try_from(gi).ok().and_then(|i| self.shelf.item(i)) else { return };
        let Some(class) = Shelf::class(&cat, inst) else { return };
        if !self.written.insert(gi) {
            return;
        }
        let mut inst = inst.to_vec();
        let ammo = ammo_link(&inst).filter(|a| self.held.insert(*a));
        // no ammo, or somebody else holds it: a reader refuses an item that is used twice
        if ammo.is_none() {
            set_ammo_link(&mut inst, NO_ITEM);
        }
        self.write(gi, (cat.name, class), &inst);
        if let Some(a) = ammo {
            self.add(a);
        }
    }

    fn write(&mut self, gi: i32, (cat, class): (&str, &str), inst: &[Prop]) {
        let mods: Vec<String> = mods_of(self.lib, inst).into_iter().filter(|m| !m.is_empty()).collect();
        self.count += 1;
        self.out.extend(gi.to_le_bytes());
        write_text(&mut self.out, cat);
        write_text(&mut self.out, class);
        write_len(&mut self.out, mods.len());
        mods.iter().for_each(|m| write_text(&mut self.out, m));
        write_blob(&mut self.out, inst);
    }
}

/// The block of items for these global indexes.
pub(in crate::savetab) fn pack_items(lib: &[Prop], wanted: &[i32]) -> Vec<u8> {
    let held = wanted.iter().copied().collect();
    let mut p = Packer { lib, shelf: Shelf::of(lib), written: HashSet::new(), held, count: 0, out: vec![] };
    wanted.iter().for_each(|gi| p.add(*gi));
    let mut block = vec![];
    write_len(&mut block, p.count);
    block.extend(p.out);
    block
}

// ---- reading

/// The bytes after the magic; `wrong` is the message for a file of another kind.
pub(in crate::savetab) fn file_body<'a>(data: &'a [u8], magic: &[u8], wrong: &str) -> Result<Bytes<'a>, String> {
    data.strip_prefix(magic).map(Bytes).ok_or_else(|| t(wrong).to_string())
}

fn read_text(b: &mut Bytes) -> Option<String> {
    let n = b.long().filter(|n| *n <= TEXT_MAX)?;
    String::from_utf8(b.take(n as usize)?.to_vec()).ok()
}

/// Properties that fill their blob exactly.
pub(in crate::savetab) fn read_blob(b: &mut Bytes) -> Result<Vec<Prop>, String> {
    let n = b.long().ok_or_else(damaged)?;
    let bytes = b.take(n as usize).ok_or_else(damaged)?;
    let mut cur = Cur { b: bytes, p: 0 };
    let ps = cur.props()?;
    if cur.p != bytes.len() {
        return Err(damaged());
    }
    Ok(ps)
}

fn read_item(b: &mut Bytes) -> Result<FileItem, String> {
    let old = b.int().filter(|i| *i >= 0).ok_or_else(damaged)?;
    let cat = read_text(b).ok_or_else(damaged)?;
    let class = read_text(b).filter(|c| !c.is_empty()).ok_or_else(damaged)?;
    let count = b.long().ok_or_else(damaged)?;
    let mods = (0..count).map(|_| read_text(b).ok_or_else(damaged)).collect::<Result<Vec<_>, _>>()?;
    let inst = read_blob(b)?;
    let fits = int_field(&inst, "ClassIndex").is_some()
        && (mods.is_empty() || maybe_entries(&inst, "ModClassIndices").is_some());
    if !fits {
        return Err(damaged());
    }
    Ok(FileItem { old, cat, class, mods, inst })
}

/// The block of items.
pub(in crate::savetab) fn read_items(b: &mut Bytes) -> Result<Vec<FileItem>, String> {
    let count = b.long().ok_or_else(damaged)?;
    let mut seen = HashSet::new();
    let mut all = vec![];
    for _ in 0..count {
        let item = read_item(b)?;
        if !seen.insert(item.old) {
            return Err(damaged());
        }
        all.push(item);
    }
    Ok(all)
}

// ---- into the library

/// Old global index -> new one. Every item has one place only.
pub(in crate::savetab) struct Moved {
    new: HashMap<i32, i32>,
    used: HashSet<i32>,
}

impl Moved {
    /// The same for a survivor: one item may be both in the hand and in the bag.
    pub(in crate::savetab) fn of_survivor(&self, old: i32) -> i32 {
        self.new.get(&old).copied().unwrap_or(NO_ITEM)
    }

    /// The new index for a link of the file; an empty or unknown one becomes -1.
    pub(in crate::savetab) fn link(&mut self, old: i32) -> Result<i32, String> {
        let Some(new) = self.new.get(&old) else { return Ok(NO_ITEM) };
        if !self.used.insert(old) {
            return Err(damaged());
        }
        Ok(*new)
    }
}

/// Puts the items of a file at the end of the library. On an error the library is half changed: use it in `attempt`.
pub(in crate::savetab) fn append_items(lib: &mut [Prop], all: Vec<FileItem>) -> Result<Moved, String> {
    let mut moved = Moved { new: HashMap::new(), used: HashSet::new() };
    let mut guns = vec![];
    for FileItem { old, cat, class, mods, mut inst } in all {
        let index = class_index(lib, &cat, &class)?;
        set_val(&mut inst, "ClassIndex", Val::I32(index));
        let mods = mods.iter().map(|m| class_index(lib, GUN_MOD, m).map(Val::I32)).collect::<Result<Vec<_>, _>>()?;
        if let Some(list) = entries_mut(&mut inst, "ModClassIndices") {
            *list = mods;
        }
        let ammo = ammo_link(&inst);
        let new = append(lib, &cat, inst)?;
        moved.new.insert(old, new);
        guns.extend(ammo.map(|a| (new, a)));
    }
    for (gun, ammo) in guns {
        let at = usize::try_from(gun).map_err(|e| e.to_string())?;
        set_ammo_link(instance_mut(lib, at)?, moved.link(ammo)?);
    }
    Ok(moved)
}

// ---- the locker file

pub(in crate::savetab) fn export_locker(s: &Save) -> Result<Vec<u8>, String> {
    let lib = library(s).ok_or("the save has no item library")?;
    let mut held: Vec<i32> = vec![];
    for c in locker_cells(s) {
        let gi = i32::try_from(c.gi).map_err(|e| e.to_string())?;
        if !held.contains(&gi) {
            held.push(gi);
        }
    }
    let mut out = LOCKER_MAGIC.to_vec();
    out.extend(pack_items(lib, &held));
    write_len(&mut out, held.len());
    held.iter().for_each(|gi| out.extend(gi.to_le_bytes()));
    Ok(out)
}

pub(in crate::savetab) fn import_locker(s: &mut Save, data: &[u8]) -> Result<usize, String> {
    let mut b = file_body(data, LOCKER_MAGIC, "Это не файл склада тюнера.")?;
    let all = read_items(&mut b)?;
    let count = b.long().ok_or_else(damaged)?;
    let old = (0..count).map(|_| b.int().ok_or_else(damaged)).collect::<Result<Vec<i32>, _>>()?;
    if !b.is_empty() {
        return Err(damaged());
    }
    attempt(s, |s| {
        let mut moved = append_items(lib_of(s)?, all)?;
        let new = old.iter().map(|i| moved.link(*i)).collect::<Result<Vec<i32>, _>>()?;
        add_slots(s, &new)?;
        Ok(new.len())
    })
}
