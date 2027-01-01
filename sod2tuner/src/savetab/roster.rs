//! Survivors as a whole: delete, clone, files, and the people who died or left.
use super::tree::*;
use super::*;
use sod2save::prop::Head;
use sod2save::Save;
use std::collections::HashSet;

const SURVIVOR_MAGIC: &[u8] = b"SOD2SURV1\n";
const NEXT_ID: &str = "NextAvailableSurvivorID";
const DEAD: usize = 0;
/// lists of the enclave with people who are gone, in the order of `gone_list`
const GONE: [&str; 2] = ["DeadSurvivors", "DepartedSurvivors"];

type GameData = Arc<Mutex<Option<Result<Db, String>>>>;

pub(super) enum SAct {
    Delete(usize),
    Clone(usize),
    Export(usize),
    Import(PathBuf),
    /// list (see `gone_list`), entry of it
    Back(usize, usize),
    TraitsOut(usize),
    TraitsIn(usize, PathBuf),
}

// ---- fields of a survivor

pub(super) fn enclave(s: &Save) -> Option<&[Prop]> {
    get(community(s), "Enclave").map(kids)
}

fn enclave_mut(s: &mut Save) -> Result<&mut Vec<Prop>, String> {
    community_mut(s).and_then(|c| part_mut(c, "Enclave")).ok_or_else(|| "the save has no community".into())
}

pub(super) fn set_bool(ps: &mut [Prop], name: &str, on: bool) {
    if let Some(p) = get_mut(ps, name) {
        p.head = Head::Bool(on as u8);
    }
}

fn person(s: &Save, i: usize) -> Result<&[Prop], String> {
    let found = survivors(s).and_then(|p| items(p).get(i)).map(fields).filter(|p| !p.is_empty());
    found.ok_or_else(|| format!("no survivor {i}"))
}

fn full_name(ps: &[Prop]) -> String {
    format!("{} {}", text_of(ps, "FirstName"), text_of(ps, "LastName")).trim().to_string()
}

fn equipment(ps: &[Prop]) -> impl Iterator<Item = &[Prop]> {
    part(ps, "Equipment").iter().map(kids)
}

fn bag(ps: &[Prop]) -> &[Val] {
    entries(part(ps, "Inventory"), "Slots")
}

/// Library indexes of everything the survivor holds: equipment first, then the bag.
pub(super) fn surv_refs(ps: &[Prop]) -> Vec<i32> {
    equipment(ps).chain(bag(ps).iter().map(fields)).filter_map(link).collect()
}

// ---- files

pub(super) fn export_survivor(s: &Save, i: usize) -> Result<Vec<u8>, String> {
    let ps = person(s, i)?;
    let lib = library(s).ok_or("the save has no item library")?;
    let mut out = SURVIVOR_MAGIC.to_vec();
    out.extend(pack_items(lib, &surv_refs(ps)));
    write_blob(&mut out, ps);
    Ok(out)
}

/// Gives every slot of the survivor a new index.
fn relink(ps: &mut [Prop], mut to: impl FnMut(i32) -> Result<i32, String>) -> Result<(), String> {
    let mut change = |slot: &mut Vec<Prop>| -> Result<(), String> {
        if let Some(old) = int_field(slot, "Index") {
            set_val(slot, "Index", Val::I32(to(old)?));
        }
        Ok(())
    };
    for p in part_mut(ps, "Equipment").into_iter().flatten() {
        kids_mut(p).map_or(Ok(()), &mut change)?;
    }
    let bag = part_mut(ps, "Inventory").and_then(|b| entries_mut(b, "Slots"));
    for v in bag.into_iter().flatten() {
        fields_mut(v).map_or(Ok(()), &mut change)?;
    }
    Ok(())
}

/// The survivor of a file joins the community with this ID. Gives the name.
pub(super) fn import_survivor(s: &mut Save, data: &[u8], id: i32) -> Result<String, String> {
    let mut b = file_body(data, SURVIVOR_MAGIC, "Это не файл выжившего тюнера.")?;
    let (all, mut ps) = (read_items(&mut b)?, read_blob(&mut b)?);
    if !b.is_empty() || int_field(&ps, "ID").is_none() {
        return Err("the file is damaged".into());
    }
    attempt(s, |s| {
        let moved = append_items(library_mut(s).ok_or("the save has no item library")?, all)?;
        relink(&mut ps, |old| Ok(moved.of_survivor(old)))?;
        set_val(&mut ps, "ID", Val::I32(id));
        let name = full_name(&ps);
        survivors_mut(s).and_then(items_mut).ok_or("the save has no survivors")?.push(Val::Props(ps));
        Ok(name)
    })
}

pub(super) fn surv_dir() -> PathBuf {
    crate::exe_dir().join("survivors")
}

pub(super) fn surv_files(ext: &str) -> Vec<PathBuf> {
    files_with(&surv_dir(), ext)
}

/// A name that every file system takes.
pub(super) fn safe_name(s: &str) -> String {
    let plain = |c: char| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' };
    s.trim().chars().map(plain).collect::<String>().trim().to_string()
}

fn write_file(name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let dir = surv_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    fs::write(&path, data).map_err(|e| e.to_string())?;
    Ok(path)
}

// ---- people who are gone

/// The survivor inside an entry: the struct field that has a first name.
fn is_survivor(p: &Prop) -> bool {
    get(kids(p), "FirstName").is_some()
}

/// (place in the list, name); list 0 = the dead, 1 = those who left.
pub(super) fn gone_list(s: &Save, list: usize) -> Vec<(usize, String)> {
    let Some(name) = GONE.get(list) else { return vec![] };
    let all = entries(enclave(s).unwrap_or(&[]), name).iter().enumerate();
    all.filter_map(|(i, v)| Some((i, full_name(kids(fields(v).iter().find(|p| is_survivor(p))?))))).collect()
}

fn heal(ps: &mut [Prop]) {
    set_bool(ps, "bIsDead", false);
    for (name, v) in [
        ("CurrentHealth", 100.0),
        ("CurrentStamina", 100.0),
        ("FatigueCounter", 0.0),
        ("SicknessCounter", 0.0),
        ("TraumaCounter", 0.0),
    ] {
        set_val(ps, name, Val::F32(v));
    }
    if let Some(traits) = entries_mut(ps, "Traits") {
        traits.retain(|v| !matches!(sval(fields(v), "TraitResourceID").as_str(), "Sickness" | "BloodPlague"));
    }
}

/// Items in the locker and with the living.
fn items_in_use(s: &Save) -> HashSet<i32> {
    let people = entries(enclave(s).unwrap_or(&[]), "SurvivorSaves").iter().flat_map(|v| surv_refs(fields(v)));
    let locker = locker_slots(s).map_or(&[][..], items).iter().filter_map(|v| link(fields(v)));
    people.chain(locker).collect()
}

/// Things of the body go into the bag. What somebody has taken since then stays with them.
fn take_back(ps: &mut [Prop], body: &[Val], mut held: HashSet<i32>) -> Result<(), String> {
    relink(ps, |i| Ok(if held.contains(&i) { -1 } else { i }))?;
    held.extend(surv_refs(ps));
    let found: Vec<Val> = body.iter().filter(|v| link(fields(v)).is_some_and(|i| held.insert(i))).cloned().collect();
    if found.is_empty() {
        return Ok(());
    }
    let bag = part_mut(ps, "Inventory").and_then(|b| entries_mut(b, "Slots"));
    bag.ok_or("the survivor has no bag")?.extend(found);
    Ok(())
}

fn bring_back(s: &mut Save, list: usize, entry: usize) -> Result<(), String> {
    let name = GONE.get(list).ok_or("no such list")?;
    let held = items_in_use(s);
    attempt(s, |s| {
        let mut gone = match take_entry(enclave_mut(s)?, name, entry) {
            Some(Val::Props(p)) => p,
            _ => return Err(format!("no entry {entry} in {name}")),
        };
        let body = entries(part(&gone, "DeadBodyInventory"), "Slots").to_vec();
        let found = gone.iter_mut().find(|p| is_survivor(p)).and_then(kids_mut);
        let mut ps = std::mem::take(found.ok_or("the entry has no survivor")?);
        if list == DEAD {
            heal(&mut ps);
            take_back(&mut ps, &body, held)?;
        } else {
            set_bool(&mut ps, "bIsDeparted", false);
        }
        survivors_mut(s).and_then(items_mut).ok_or("the save has no survivors")?.push(Val::Props(ps));
        Ok(())
    })
}

// ---- IDs

/// IDs of our people: the living, the dead and those who left.
fn our_ids(s: &Save) -> Vec<i32> {
    let ours = enclave(s).unwrap_or(&[]);
    let gone =
        GONE.iter().flat_map(|l| entries(ours, l)).flat_map(|v| fields(v).iter().filter(|p| is_survivor(p)).map(kids));
    let here = entries(ours, "SurvivorSaves").iter().map(fields);
    here.chain(gone).filter_map(|p| int_field(p, "ID")).collect()
}

/// IDs of the people in the other enclaves.
fn other_ids(s: &Save) -> Vec<i32> {
    let enclaves = map_saves(s).into_iter().flat_map(|m| entries(ecoll(m), "EnclaveSaves"));
    let people = enclaves.flat_map(|e| entries(fields(e), "SurvivorSaves"));
    people.filter_map(|p| int_field(fields(p), "ID")).collect()
}

/// The first ID from `first` on (without it: after our highest one) that nobody in the save has.
fn free_id(s: &Save, first: Option<i32>) -> Result<i32, String> {
    let mut used = our_ids(s);
    let start = first.unwrap_or_else(|| used.iter().max().map_or(1, |m| m.saturating_add(1)));
    used.extend(other_ids(s));
    let used: HashSet<i32> = used.into_iter().collect();
    // the last number stays free: the account file has to hold the one after the new ID
    (start.max(1)..i32::MAX).find(|i| !used.contains(i)).ok_or_else(|| "no free survivor ID".into())
}

impl SaveTab {
    fn open_save(&self) -> Result<&Save, String> {
        self.save.as_ref().ok_or_else(|| "no save is open".into())
    }

    /// A survivor from file bytes, with a new ID. The ID is used up only when the survivor is in.
    fn take_in(&mut self, data: &[u8]) -> Result<String, String> {
        let from_account = self.user.as_ref().and_then(|u| int_field(&u.props, NEXT_ID));
        let id = free_id(self.open_save()?, from_account)?;
        let save = self.save.as_mut().ok_or("no save is open")?;
        let name = import_survivor(save, data, id)?;
        self.surv = survivors(save).map_or(0, |p| items(p).len()).saturating_sub(1);
        self.dirty = true;
        if let Some(user) = self.user.as_mut().filter(|_| from_account.is_some()) {
            set_val(&mut user.props, NEXT_ID, Val::I32(id + 1));
            self.user_dirty = true;
        }
        Ok(name)
    }

    fn delete_survivor(&mut self, i: usize) -> Result<String, String> {
        let name = full_name(person(self.open_save()?, i)?);
        if let Some(all) = self.save.as_mut().and_then(survivors_mut).and_then(items_mut) {
            all.remove(i);
        }
        (self.surv, self.dirty) = (0, true);
        Ok(f("Удалён: {}", &[&name]))
    }

    fn survivor_to_file(&self, i: usize) -> Result<String, String> {
        let s = self.open_save()?;
        let name = safe_name(&full_name(person(s, i)?));
        let path = write_file(&format!("{name}.sod2surv"), &export_survivor(s, i)?)?;
        Ok(f("Записано в файл: {}", &[&path.display()]))
    }

    fn traits_to_file(&self, i: usize) -> Result<String, String> {
        let ps = person(self.open_save()?, i)?;
        let lines: String = trait_ids(ps).iter().map(|id| format!("{id}\n")).collect();
        let path = write_file(&format!("{} traits.txt", safe_name(&full_name(ps))), lines.as_bytes())?;
        Ok(f("Записано в файл: {}", &[&path.display()]))
    }

    fn traits_from_file(&mut self, i: usize, path: &Path, data: &GameData) -> Result<String, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let guard = data.lock().map_err(|e| e.to_string())?;
        let Some(Ok(db)) = guard.as_ref() else { return Err("the game data is not read yet".into()) };
        let people =
            self.save.as_mut().and_then(survivors_mut).and_then(items_mut).ok_or("the save has no survivors")?;
        let ps = people.get_mut(i).and_then(fields_mut).ok_or_else(|| format!("no survivor {i}"))?;
        let before = trait_ids(ps).len();
        for id in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if db.traits.contains_key(id) && !trait_ids(ps).iter().any(|x| x == id) {
                apply(ps, Act::AddTrait(id.to_string()), db);
            }
        }
        let added = trait_ids(ps).len().saturating_sub(before);
        self.dirty |= added > 0;
        Ok(f("Трейтов добавлено: {}", &[&added]))
    }

    /// Does one action of the survivor page; gives the message for the status line.
    pub(super) fn surv_op(&mut self, act: SAct, data: &GameData) -> Result<String, String> {
        match act {
            SAct::Delete(i) => self.delete_survivor(i),
            SAct::Clone(i) => {
                let copy = export_survivor(self.open_save()?, i)?;
                self.take_in(&copy).map(|name| f("Клон добавлен: {}", &[&name]))
            }
            SAct::Import(path) => {
                let copy = fs::read(&path).map_err(|e| e.to_string())?;
                self.take_in(&copy).map(|name| f("Добавлен: {}", &[&name]))
            }
            SAct::Export(i) => self.survivor_to_file(i),
            SAct::Back(list, entry) => {
                bring_back(self.save.as_mut().ok_or("no save is open")?, list, entry)?;
                self.dirty = true;
                Ok(t("Выживший снова в сообществе.").into())
            }
            SAct::TraitsOut(i) => self.traits_to_file(i),
            SAct::TraitsIn(i, path) => self.traits_from_file(i, &path, data),
        }
    }
}
