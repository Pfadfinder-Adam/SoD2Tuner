//! Survivor operations ported from Community Editor: delete, clone, export/import, revive, return, traits.
use super::*;

pub(super) const SURV_MAGIC: &[u8] = b"SOD2SURV1\n";

pub(super) fn enclave_mut(s: &mut sod2save::Save) -> Option<&mut Vec<Prop>> { get_mut(&mut s.props, "CommunitySave").and_then(kids_mut).and_then(|k| get_mut(k, "Enclave")).and_then(kids_mut) }
pub(super) fn enclave(s: &sod2save::Save) -> Option<&[Prop]> { get(&s.props, "CommunitySave").map(kids).and_then(|k| get(k, "Enclave")).map(kids) }

/// item indexes a survivor holds: equipment and inventory slots
pub(super) fn surv_refs(ps: &[Prop]) -> Vec<i32> {
    let mut v = vec![];
    for e in get(ps, "Equipment").map(kids).unwrap_or(&[]) { if let Val::Props(x) = &e.val { v.push(ival(x, "Index")); } }
    for s in get(ps, "Inventory").map(kids).and_then(|k| get(k, "Slots")).map(items).unwrap_or(&[]) { if let Val::Props(x) = s { v.push(ival(x, "Index")); } }
    v.into_iter().filter(|i| *i >= 0).collect()
}
pub(super) fn surv_remap(ps: &mut [Prop], m: &HashMap<i32, i32>) {
    let fix = |x: &mut Vec<Prop>| if let Some(p) = get_mut(x, "Index") { if let Val::I32(i) = p.val { if i >= 0 { p.val = Val::I32(*m.get(&i).unwrap_or(&-1)); } } };
    if let Some(eq) = get_mut(ps, "Equipment").and_then(kids_mut) { for e in eq.iter_mut() { if let Val::Props(x) = &mut e.val { fix(x); } } }
    if let Some(sl) = get_mut(ps, "Inventory").and_then(kids_mut).and_then(|k| get_mut(k, "Slots")).and_then(items_mut) { for s in sl.iter_mut() { if let Val::Props(x) = s { fix(x); } } }
}

pub(super) fn wstr(w: &mut Vec<u8>, s: &str) { w.extend((s.len() as u32).to_le_bytes()); w.extend(s.as_bytes()); }
pub(super) fn wblob(w: &mut Vec<u8>, ps: &[Prop]) { let mut b = vec![]; sod2save::prop::write_props(&mut b, ps); w.extend((b.len() as u32).to_le_bytes()); w.extend(b); }
pub(super) struct Rd<'a> { pub(super) b: &'a [u8], pub(super) p: usize }
impl Rd<'_> {
    pub(super) fn u32(&mut self) -> Result<u32, String> { let s = self.b.get(self.p..self.p + 4).ok_or("file too short")?; self.p += 4; Ok(u32::from_le_bytes(s.try_into().unwrap())) }
    pub(super) fn bytes(&mut self) -> Result<&[u8], String> { let n = self.u32()? as usize; let s = self.b.get(self.p..self.p + n).ok_or("file too short")?; self.p += n; Ok(s) }
    pub(super) fn str(&mut self) -> Result<String, String> { Ok(String::from_utf8_lossy(self.bytes()?).into_owned()) }
    pub(super) fn props(&mut self) -> Result<Vec<Prop>, String> { let b = self.bytes()?.to_vec(); let mut c = sod2save::prop::Cur { b: &b, p: 0 }; c.props() }
}

/// survivor + every item it holds (with the ammo inside guns), as a file that any save can take
pub(super) fn export_survivor(s: &sod2save::Save, i: usize) -> Result<Vec<u8>, String> {
    let Some(Val::Props(ps)) = survivors(s).map(items).and_then(|v| v.get(i)) else { return Err("no survivor".into()) };
    let lib = library(s).ok_or("no library")?;
    let mut w = SURV_MAGIC.to_vec();
    export_items(lib, surv_refs(ps), &mut w)?;
    wblob(&mut w, ps);
    Ok(w)
}

/// items with these library indexes (and the ammo inside guns): count, then entries (index, category, class, mod classes, instance)
pub(super) fn export_items(lib: &[Prop], mut todo: Vec<i32>, w: &mut Vec<u8>) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut body = vec![];
    let mut n = 0u32;
    while let Some(gi) = todo.pop() {
        if !seen.insert(gi) { continue; }
        let (cat, k) = resolve(lib, gi as usize).ok_or("bad item index")?;
        let Some(Val::Props(inst)) = get(lib, &format!("{cat}ItemInstances")).map(items).and_then(|a| a.get(k)) else { return Err("missing item".into()) };
        let class = match get(lib, &format!("{cat}ItemClasses")).map(items).and_then(|a| a.get(ival(inst, "ClassIndex") as usize)) { Some(Val::Str(x)) => x.s.clone(), _ => String::new() };
        let mods: Vec<String> = get(inst, "ModClassIndices").map(items).unwrap_or(&[]).iter().filter_map(|m| if let Val::I32(mi) = m { get(lib, "RangedWeaponModItemClasses").map(items).and_then(|a| a.get(*mi as usize)).and_then(|v| if let Val::Str(x) = v { Some(x.s.clone()) } else { None }) } else { None }).collect();
        if let Some(a) = get(inst, "AmmoItemInstance").map(kids) { let ai = ival(a, "Index"); if ai >= 0 { todo.push(ai); } }
        body.extend(gi.to_le_bytes()); wstr(&mut body, &cat); wstr(&mut body, &class);
        body.extend((mods.len() as u32).to_le_bytes()); for m in &mods { wstr(&mut body, m); }
        wblob(&mut body, inst);
        n += 1;
    }
    w.extend(n.to_le_bytes()); w.extend(body);
    Ok(())
}

pub(super) fn class_index(lib: &mut [Prop], list: &str, class: &str) -> Result<i32, String> {
    let a = get_mut(lib, list).and_then(items_mut).ok_or_else(|| format!("no {list}"))?;
    Ok(match a.iter().position(|v| matches!(v, Val::Str(x) if x.s.eq_ignore_ascii_case(class))) { Some(i) => i as i32, None => { a.push(Val::Str(sod2save::prop::FStr::new(class))); a.len() as i32 - 1 } })
}

/// add an exported survivor to the save: new items in the library, new survivor ID from the account file
pub(super) fn import_survivor(s: &mut sod2save::Save, data: &[u8], id: i32) -> Result<String, String> {
    if !data.starts_with(SURV_MAGIC) { return Err(t("Это не файл выжившего тюнера.").into()); }
    let mut r = Rd { b: data, p: SURV_MAGIC.len() };
    let lib = library_mut(s).ok_or("no library")?;
    let map = import_items(lib, &mut r)?;
    let mut ps = r.props()?;
    surv_remap(&mut ps, &map);
    if let Some(p) = get_mut(&mut ps, "ID") { p.val = Val::I32(id) }
    let name = format!("{} {}", text_of(&ps, "FirstName"), text_of(&ps, "LastName"));
    survivors_mut(s).and_then(items_mut).ok_or("no survivor list")?.push(Val::Props(ps));
    Ok(name)
}

/// next free survivor ID: the account file (SaveUser.sav) keeps it, as the game does; else max ID in this save + 1
pub(super) fn take_id(user: Option<&mut sod2save::Save>, s: &sod2save::Save) -> i32 {
    if let Some(p) = user.and_then(|u| get_mut(&mut u.props, "NextAvailableSurvivorID")) { if let Val::I32(i) = p.val { p.val = Val::I32(i + 1); return i; } }
    survivors(s).map(items).unwrap_or(&[]).iter().filter_map(|v| if let Val::Props(p) = v { Some(ival(p, "ID")) } else { None }).max().unwrap_or(0) + 1
}

pub(super) fn set_bool(ps: &mut [Prop], k: &str, b: bool) { if let Some(p) = get_mut(ps, k) { p.head = sod2save::prop::Head::Bool(b as u8); } }

/// dead (list 0) or departed (list 1) survivors: (entry index, name)
pub(super) fn gone_list(s: &sod2save::Save, list: usize) -> Vec<(usize, String)> {
    let key = ["DeadSurvivors", "DepartedSurvivors"][list];
    enclave(s).and_then(|e| get(e, key)).map(items).unwrap_or(&[]).iter().enumerate().filter_map(|(i, v)| {
        let Val::Props(w) = v else { return None };
        let inner = w.iter().find_map(|p| if let Val::Props(x) = &p.val { get(x, "FirstName").is_some().then_some(x) } else { None })?;
        Some((i, format!("{} {}", text_of(inner, "FirstName"), text_of(inner, "LastName"))))
    }).collect()
}

/// back to the community. Dead: as Community Editor does it (full health, no sickness, dead body items in the bag)
pub(super) fn bring_back(s: &mut sod2save::Save, list: usize, i: usize) -> Result<(), String> {
    let key = ["DeadSurvivors", "DepartedSurvivors"][list];
    let en = enclave_mut(s).ok_or("no enclave")?;
    let arr = get_mut(en, key).and_then(items_mut).ok_or("no list")?;
    if i >= arr.len() { return Err("bad index".into()); }
    let Val::Props(w) = arr.remove(i) else { return Err("bad entry".into()) };
    let body_slots: Vec<Val> = get(&w, "DeadBodyInventory").map(kids).and_then(|k| get(k, "Slots")).map(items).unwrap_or(&[]).to_vec();
    let mut ps = w.into_iter().find_map(|p| if let Val::Props(x) = p.val { get(&x, "FirstName").is_some().then_some(x) } else { None }).ok_or("unknown entry layout")?;
    if list == 0 {
        set_bool(&mut ps, "bIsDead", false);
        for (k, v) in [("CurrentHealth", 100.0), ("CurrentStamina", 100.0), ("FatigueCounter", 0.0), ("SicknessCounter", 0.0), ("TraumaCounter", 0.0)] { if let Some(p) = get_mut(&mut ps, k) { p.val = Val::F32(v) } }
        if let Some(t) = get_mut(&mut ps, "Traits").and_then(items_mut) { t.retain(|v| !matches!(v, Val::Props(x) if ["Sickness", "BloodPlague"].contains(&sval(x, "TraitResourceID").as_str()))); }
        if let Some(sl) = get_mut(&mut ps, "Inventory").and_then(kids_mut).and_then(|k| get_mut(k, "Slots")).and_then(items_mut) { sl.extend(body_slots); }
    } else {
        set_bool(&mut ps, "bIsDeparted", false);
    }
    get_mut(en, "SurvivorSaves").and_then(items_mut).ok_or("no survivor list")?.push(Val::Props(ps));
    Ok(())
}

pub(super) fn surv_dir() -> PathBuf { crate::exe_dir().join("survivors") }
pub(super) fn surv_files(ext: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(surv_dir()).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == ext).unwrap_or(false)).collect()).unwrap_or_default();
    v.sort(); v
}
pub(super) fn safe_name(s: &str) -> String { s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>().trim().to_string() }

pub(super) enum SAct { Delete(usize), Clone(usize), Export(usize), Import(PathBuf), Back(usize, usize), TraitsOut(usize), TraitsIn(usize, PathBuf) }

impl SaveTab {
    pub(super) fn surv_op(&mut self, a: SAct, dbg: &Arc<Mutex<Option<Result<Db, String>>>>) -> Result<String, String> {
        let s = self.save.as_mut().ok_or("no save")?;
        let name_at = |s: &sod2save::Save, i: usize| match survivors(s).map(items).and_then(|v| v.get(i)) { Some(Val::Props(p)) => format!("{} {}", text_of(p, "FirstName"), text_of(p, "LastName")), _ => String::new() };
        let msg = match a {
            SAct::Delete(i) => { let n = name_at(s, i); let v = survivors_mut(s).and_then(items_mut).ok_or("no list")?; if i < v.len() { v.remove(i); } self.surv = 0; f("Удалён: {}", &[&n]) }
            SAct::Clone(i) => {
                let data = export_survivor(s, i)?;
                let id = take_id(self.user.as_mut(), s);
                self.user_dirty |= self.user.is_some();
                let n = import_survivor(s, &data, id)?;
                self.surv = survivors(s).map(items).map(|v| v.len() - 1).unwrap_or(0);
                f("Клон добавлен: {}", &[&n])
            }
            SAct::Export(i) => {
                let data = export_survivor(s, i)?;
                fs::create_dir_all(surv_dir()).map_err(|e| e.to_string())?;
                let p = surv_dir().join(format!("{}.sod2surv", safe_name(&name_at(s, i))));
                fs::write(&p, data).map_err(|e| e.to_string())?;
                return Ok(f("Записано в файл: {}", &[&p.display()]));
            }
            SAct::Import(p) => {
                let data = fs::read(&p).map_err(|e| e.to_string())?;
                let id = take_id(self.user.as_mut(), s);
                self.user_dirty |= self.user.is_some();
                let n = import_survivor(s, &data, id)?;
                self.surv = survivors(s).map(items).map(|v| v.len() - 1).unwrap_or(0);
                f("Добавлен: {}", &[&n])
            }
            SAct::Back(l, k) => { bring_back(s, l, k)?; t("Выживший снова в сообществе.").to_string() }
            SAct::TraitsOut(i) => {
                let Some(Val::Props(p)) = survivors(s).map(items).and_then(|v| v.get(i)) else { return Err("no survivor".into()) };
                let ids: Vec<String> = get(p, "Traits").map(items).unwrap_or(&[]).iter().filter_map(|v| if let Val::Props(x) = v { Some(sval(x, "TraitResourceID")) } else { None }).collect();
                fs::create_dir_all(surv_dir()).map_err(|e| e.to_string())?;
                let fp = surv_dir().join(format!("{} traits.txt", safe_name(&name_at(s, i))));
                fs::write(&fp, ids.join("\n")).map_err(|e| e.to_string())?;
                return Ok(f("Записано в файл: {}", &[&fp.display()]));
            }
            SAct::TraitsIn(i, fp) => {
                let txt = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
                let g = dbg.lock().unwrap();
                let Some(Ok(db)) = g.as_ref() else { return Err("no data".into()) };
                let Some(Val::Props(p)) = survivors_mut(s).and_then(items_mut).and_then(|v| v.get_mut(i)) else { return Err("no survivor".into()) };
                let have: Vec<String> = get(p, "Traits").map(items).unwrap_or(&[]).iter().filter_map(|v| if let Val::Props(x) = v { Some(sval(x, "TraitResourceID")) } else { None }).collect();
                let mut n = 0;
                for id in txt.lines().map(str::trim).filter(|l| !l.is_empty()) { if !have.iter().any(|h| h == id) && db.traits.contains_key(id) { apply(p, Act::AddTrait(id.to_string()), db); n += 1; } }
                f("Трейтов добавлено: {}", &[&n])
            }
        };
        self.dirty = true;
        Ok(msg)
    }
}
