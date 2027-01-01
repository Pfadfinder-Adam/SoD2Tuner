//! Other enclaves on the map and the table of relations between all enclaves.
use super::tree::*;
use super::*;
use sod2save::prop::{wfstr, FStr};
use sod2save::Save;

const TABLE: &str = "EnclaveRelationships";
const WORD_PREFIX: &str = "EEnclaveRelationship::";
const NEUTRAL: &str = "Neutral";

pub(super) const RELS: [&str; 7] = ["Allied", "Friendly", NEUTRAL, "Cold", "Upset", "Hostile", "Unaware"];

/// The table: enclave ID -> (other enclave ID, word) for every one it has an opinion about.
type Relations = Vec<(i32, Vec<(i32, String)>)>;

/// One enclave; `map` and `i` are its place in the save.
pub(super) struct Encl {
    pub(super) map: usize,
    pub(super) i: usize,
    pub(super) id: i32,
    pub(super) name: String,
    pub(super) kind: String,
    pub(super) people: usize,
    /// what we are to it, a word of `RELS`
    pub(super) rel: String,
}

pub(super) fn rel_ru(rel: &str) -> String {
    t(match rel {
        "Allied" => "Союзники",
        "Friendly" => "Друзья",
        NEUTRAL => "Нейтральные",
        "Cold" => "Холодные",
        "Upset" => "Недовольные",
        "Hostile" => "Враги",
        "Unaware" => "Не знакомы",
        other => other,
    })
    .to_string()
}

pub(super) fn rel_col(rel: &str) -> egui::Color32 {
    match rel {
        "Allied" | "Friendly" => C_GOOD,
        "Hostile" | "Upset" => C_BAD,
        "Cold" => C_WARN,
        _ => C_DIM,
    }
}

// ---- the raw table

/// A text with its length and its 0, plain ASCII.
fn read_text<'a>(b: &mut Bytes<'a>) -> Option<&'a str> {
    let n = usize::try_from(b.int()?).ok()?;
    let (zero, text) = b.take(n)?.split_last()?;
    if *zero != 0 || !text.is_ascii() || text.contains(&0) {
        return None;
    }
    std::str::from_utf8(text).ok()
}

fn read_opinions(mut b: Bytes) -> Option<Vec<(i32, String)>> {
    let count = b.int().filter(|x| *x == 0).and_then(|_| b.int()).filter(|n| *n >= 0)?;
    let one = |_| Some((b.int()?, read_text(&mut b)?.strip_prefix(WORD_PREFIX)?.to_string()));
    let all = (0..count).map(one).collect::<Option<Vec<_>>>()?;
    b.is_empty().then_some(all)
}

fn read_row(b: &mut Bytes) -> Option<(i32, Vec<(i32, String)>)> {
    let id = b.int()?;
    if read_text(b)? != "Entries" || read_text(b)? != "MapProperty" {
        return None;
    }
    let size = usize::try_from(b.int()?).ok()?;
    if b.int()? != 0 || b.byte()? != 0 {
        return None;
    }
    let all = read_opinions(Bytes(b.take(size)?))?;
    (read_text(b)? == "None").then_some((id, all))
}

/// None when the bytes have any other shape than the known one.
pub(super) fn rel_parse(raw: &[u8]) -> Option<Relations> {
    let mut b = Bytes(raw);
    let count = b.int().filter(|x| *x == 0).and_then(|_| b.int()).filter(|n| *n >= 0)?;
    let rows = (0..count).map(|_| read_row(&mut b)).collect::<Option<Relations>>()?;
    b.is_empty().then_some(rows)
}

fn write_text(out: &mut Vec<u8>, s: &str) {
    wfstr(out, &FStr::new(s));
}

fn write_opinions(all: &[(i32, String)]) -> Vec<u8> {
    let mut out = vec![];
    out.extend(0i32.to_le_bytes());
    out.extend((all.len() as i32).to_le_bytes());
    for (id, rel) in all {
        out.extend(id.to_le_bytes());
        write_text(&mut out, &format!("{WORD_PREFIX}{rel}"));
    }
    out
}

pub(super) fn rel_write(rows: &Relations) -> Vec<u8> {
    let mut out = vec![];
    out.extend(0i32.to_le_bytes());
    out.extend((rows.len() as i32).to_le_bytes());
    for (id, all) in rows {
        let data = write_opinions(all);
        out.extend(id.to_le_bytes());
        write_text(&mut out, "Entries");
        write_text(&mut out, "MapProperty");
        out.extend((data.len() as i32).to_le_bytes());
        out.extend([0; 5]); // i32 0 and u8 0
        out.extend(data);
        write_text(&mut out, "None");
    }
    out
}

// ---- reading the save

pub(super) fn ecoll(map: &[Prop]) -> &[Prop] {
    part(map, "EnclaveCollection")
}

fn our_id(s: &Save) -> i32 {
    enclave(s).and_then(|e| int_field(e, "ID")).unwrap_or(1)
}

fn our_word(rows: &Relations, ours: i32, other: i32) -> Option<&String> {
    let (_, all) = rows.iter().find(|r| r.0 == ours)?;
    all.iter().find(|x| x.0 == other).map(|x| &x.1)
}

/// "/Game/Enclaves/Trader_Food.Trader_Food_C" -> "Trader_Food"
fn kind_of(schema: &str) -> String {
    let file = schema.rsplit('/').next().unwrap_or("");
    file.split('.').next().unwrap_or("").to_string()
}

pub(super) fn enclaves(s: &Save) -> Vec<Encl> {
    let ours = our_id(s);
    let mut out = vec![];
    for (map, m) in map_saves(s).into_iter().enumerate() {
        let rows = rel_parse(raw_of(ecoll(m), TABLE)).unwrap_or_default();
        for (i, v) in entries(ecoll(m), "EnclaveSaves").iter().enumerate() {
            let e = fields(v);
            let id = ival(e, "ID");
            let rel = our_word(&rows, ours, id).map_or(NEUTRAL, String::as_str).to_string();
            let people = entries(e, "SurvivorSaves").len();
            out.push(Encl {
                map,
                i,
                id,
                name: text_of(e, "DisplayName"),
                kind: kind_of(&sval(e, "SchemaPath")),
                people,
                rel,
            });
        }
    }
    out
}

// ---- changing

fn read_table(coll: &[Prop]) -> Result<Relations, String> {
    let table = get(coll, TABLE).ok_or_else(|| t("В сейве нет таблицы отношений.").to_string())?;
    let rows = if let Val::Raw(r) = &table.val { rel_parse(r) } else { None };
    rows.ok_or_else(|| t("Таблица отношений в неизвестном формате.").to_string())
}

/// The bytes of the table, read back before anybody stores them.
fn table_bytes(rows: &Relations) -> Result<Val, String> {
    let raw = rel_write(rows);
    if rel_parse(&raw).as_ref() != Some(rows) {
        return Err("the new table of relations does not read back".into());
    }
    Ok(Val::Raw(raw))
}

/// Our relation to one enclave of the map, or to all of them. Gives the number of enclaves.
pub(super) fn set_rel(s: &mut Save, map: usize, id: Option<i32>, rel: &str) -> Result<usize, String> {
    if !RELS.contains(&rel) {
        return Err(format!("unknown relation {rel}"));
    }
    let ours = our_id(s);
    let coll = map_part_mut(s, map, "EnclaveCollection")?;
    let all = entries(coll, "EnclaveSaves").iter().filter_map(|e| int_field(fields(e), "ID"));
    let wanted: Vec<i32> = all.filter(|x| id.is_none_or(|id| id == *x)).collect();
    if let Some(id) = id.filter(|_| wanted.is_empty()) {
        return Err(format!("no enclave {id} on map {map}"));
    }
    let mut rows = read_table(coll)?;
    let at = rows.iter().position(|r| r.0 == ours).unwrap_or(rows.len());
    if at == rows.len() {
        rows.push((ours, vec![]));
    }
    let row = &mut rows[at].1;
    for other in &wanted {
        match row.iter_mut().find(|x| x.0 == *other) {
            Some(x) => x.1 = rel.to_string(),
            None => row.push((*other, rel.to_string())),
        }
    }
    set_val(coll, TABLE, table_bytes(&rows)?);
    Ok(wanted.len())
}

/// The enclave goes with its people, its row and what the others think of it.
pub(super) fn delete_enclave(s: &mut Save, map: usize, i: usize) -> Result<(), String> {
    let coll = map_part_mut(s, map, "EnclaveCollection")?;
    let entry = entries(coll, "EnclaveSaves").get(i).ok_or_else(|| format!("no enclave number {i} on map {map}"))?;
    let id = int_field(fields(entry), "ID");
    if let Some(id) = id.filter(|_| get(coll, TABLE).is_some()) {
        let mut rows = read_table(coll)?;
        rows.retain(|r| r.0 != id);
        rows.iter_mut().for_each(|r| r.1.retain(|x| x.0 != id));
        set_val(coll, TABLE, table_bytes(&rows)?);
    }
    take_entry(coll, "EnclaveSaves", i);
    Ok(())
}
