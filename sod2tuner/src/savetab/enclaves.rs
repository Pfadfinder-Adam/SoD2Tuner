//! Enclaves and their relations, ported from Community Editor.
use super::*;

/// EnclaveRelationships: Map<Int, {Entries: Map<Int, EEnclaveRelationship>}>. SoD2 stores no map types, so sod2save
/// keeps it raw; this reads and writes exactly that shape (ASCII names only), else None.
pub(super) type Rel = Vec<(i32, Vec<(i32, String)>)>;
pub(super) struct RC<'a> { pub(super) b: &'a [u8], pub(super) p: usize }
impl RC<'_> {
    pub(super) fn take(&mut self, n: usize) -> Option<&[u8]> { let s = self.b.get(self.p..self.p + n)?; self.p += n; Some(s) }
    pub(super) fn i32(&mut self) -> Option<i32> { Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    pub(super) fn s(&mut self) -> Option<String> { let n = self.i32()?; if n <= 0 { return if n == 0 { Some(String::new()) } else { None } } let b = self.take(n as usize)?; let (z, t) = b.split_last()?; if *z != 0 || !t.is_ascii() { return None } Some(String::from_utf8(t.to_vec()).ok()?) }
}
pub(super) fn rel_parse(raw: &[u8]) -> Option<Rel> {
    let mut c = RC { b: raw, p: 0 };
    if c.i32()? != 0 { return None }
    let n = c.i32()?; let mut out = vec![];
    for _ in 0..n {
        let k = c.i32()?;
        if c.s()? != "Entries" || c.s()? != "MapProperty" { return None }
        let size = c.i32()? as usize; if c.i32()? != 0 || c.take(1)? != [0] { return None }
        let st = c.p;
        if c.i32()? != 0 { return None }
        let m = c.i32()?; let mut e = vec![];
        for _ in 0..m { let a = c.i32()?; e.push((a, c.s()?)); }
        if c.p - st != size || c.s()? != "None" { return None }
        out.push((k, e));
    }
    (c.p == raw.len()).then_some(out)
}
pub(super) fn rel_write(r: &Rel) -> Vec<u8> {
    let ws = |w: &mut Vec<u8>, s: &str| { w.extend(((s.len() + 1) as i32).to_le_bytes()); w.extend(s.as_bytes()); w.push(0); };
    let mut w = vec![]; w.extend(0i32.to_le_bytes()); w.extend((r.len() as i32).to_le_bytes());
    for (k, e) in r {
        w.extend(k.to_le_bytes()); ws(&mut w, "Entries"); ws(&mut w, "MapProperty");
        let mut d = vec![]; d.extend(0i32.to_le_bytes()); d.extend((e.len() as i32).to_le_bytes());
        for (a, s) in e { d.extend(a.to_le_bytes()); ws(&mut d, s); }
        w.extend((d.len() as i32).to_le_bytes()); w.extend(0i32.to_le_bytes()); w.push(0); w.extend(d); ws(&mut w, "None");
    }
    w
}
pub(super) const RELS: [&str; 7] = ["Allied", "Friendly", "Neutral", "Cold", "Upset", "Hostile", "Unaware"];
pub(super) fn rel_ru(s: &str) -> String { t(match s { "Allied" => "Союзники", "Friendly" => "Друзья", "Neutral" => "Нейтральные", "Cold" => "Холодные", "Upset" => "Недовольные", "Hostile" => "Враги", "Unaware" => "Не знакомы", x => x }).to_string() }
pub(super) fn rel_col(s: &str) -> egui::Color32 { match s { "Allied" | "Friendly" => C_GOOD, "Hostile" | "Upset" => C_BAD, "Cold" => C_WARN, _ => C_DIM } }

pub(super) struct Encl { pub(super) map: usize, pub(super) i: usize, pub(super) id: i32, pub(super) name: String, pub(super) kind: String, pub(super) people: usize, pub(super) rel: String }
pub(super) fn ecoll(m: &[Prop]) -> &[Prop] { get(m, "EnclaveCollection").map(kids).unwrap_or(&[]) }
pub(super) fn my_enclave_id(s: &sod2save::Save) -> i32 { enclave(s).map(|e| ival(e, "ID")).unwrap_or(1) }
pub(super) fn enclaves(s: &sod2save::Save) -> Vec<Encl> {
    let me = my_enclave_id(s);
    let mut v = vec![];
    for (mi, m) in map_saves(s).into_iter().enumerate() {
        let ec = ecoll(m);
        let rel = match get(ec, "EnclaveRelationships").map(|p| &p.val) { Some(Val::Raw(r)) => rel_parse(r).unwrap_or_default(), _ => vec![] };
        let mine: HashMap<i32, String> = rel.iter().find(|x| x.0 == me).map(|x| x.1.iter().map(|(a, s)| (*a, s.rsplit("::").next().unwrap_or("").to_string())).collect()).unwrap_or_default();
        for (i, e) in get(ec, "EnclaveSaves").map(items).unwrap_or(&[]).iter().enumerate() {
            let Val::Props(p) = e else { continue };
            let id = ival(p, "ID");
            let kind = sval(p, "SchemaPath").rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("").to_string();
            v.push(Encl { map: mi, i, id, name: text_of(p, "DisplayName"), kind, people: get(p, "SurvivorSaves").map(items).map(|x| x.len()).unwrap_or(0), rel: mine.get(&id).cloned().unwrap_or_else(|| "Neutral".into()) });
        }
    }
    v
}
/// set our community's relation to the enclave `id` (None = to every enclave of that map)
pub(super) fn set_rel(s: &mut sod2save::Save, map: usize, id: Option<i32>, r: &str) -> Result<usize, String> {
    let me = my_enclave_id(s);
    let mut ms = map_saves_mut(s);
    let m = ms.get_mut(map).ok_or("map")?;
    let ec = get_mut(m, "EnclaveCollection").and_then(kids_mut).ok_or("no EnclaveCollection")?;
    let ids: Vec<i32> = match id { Some(i) => vec![i], None => get(ec, "EnclaveSaves").map(items).unwrap_or(&[]).iter().filter_map(|e| if let Val::Props(p) = e { Some(ival(p, "ID")) } else { None }).collect() };
    let p = get_mut(ec, "EnclaveRelationships").ok_or(t("В сейве нет таблицы отношений."))?;
    let Val::Raw(raw) = &p.val else { return Err(t("Таблица отношений в неизвестном формате.").into()) };
    let mut rel = rel_parse(raw).ok_or(t("Таблица отношений в неизвестном формате."))?;
    if !rel.iter().any(|x| x.0 == me) { rel.push((me, vec![])); }
    let e = &mut rel.iter_mut().find(|x| x.0 == me).unwrap().1;
    let val = format!("EEnclaveRelationship::{r}");
    for i in &ids { match e.iter_mut().find(|x| x.0 == *i) { Some(x) => x.1 = val.clone(), None => e.push((*i, val.clone())) } }
    let w = rel_write(&rel);
    if rel_parse(&w).as_ref() != Some(&rel) { return Err("relations write check".into()) }
    p.val = Val::Raw(w);
    Ok(ids.len())
}
/// removes an enclave from the table of relations
fn forget_relations(ec: &mut [Prop], id: i32) {
    let Some(p) = get_mut(ec, "EnclaveRelationships") else { return };
    let Val::Raw(raw) = &p.val else { return };
    let Some(mut rel) = rel_parse(raw) else { return };
    rel.retain(|x| x.0 != id);
    for x in &mut rel { x.1.retain(|y| y.0 != id) }
    p.val = Val::Raw(rel_write(&rel));
}
pub(super) fn delete_enclave(s: &mut sod2save::Save, map: usize, i: usize) -> Result<(), String> {
    let mut ms = map_saves_mut(s);
    let ec = ms.get_mut(map).and_then(|m| get_mut(m, "EnclaveCollection")).and_then(kids_mut).ok_or("no EnclaveCollection")?;
    let v = get_mut(ec, "EnclaveSaves").and_then(items_mut).ok_or("no EnclaveSaves")?;
    if i >= v.len() { return Err("index".into()) }
    let id = if let Val::Props(p) = &v[i] { ival(p, "ID") } else { -1 };
    v.remove(i);
    forget_relations(ec, id);
    Ok(())
}
