//! Game data for the save editor: skills, traits, buffs, stat names, icons. Read from the game paks.
use crate::skillrules::{max_level, SkillOp, TOP_LEVEL};
use sod2pak::uasset::{parse, Prop, Val};
use std::{collections::{BTreeMap, HashMap}, fs, path::PathBuf};

mod gives;
pub use gives::Gives;
mod load;

#[derive(Default, Clone, Debug)]
pub struct Skill {
    pub id: String, pub asset: String, pub name: String, pub desc: String, pub icon: String,
    pub core: bool, pub spec_of: String,
    /// the skill gains XP and has levels 1..7 (quirk and Red Talon skills have no levels: the game keeps 1)
    pub levels: bool,
    /// benefit text per level 0..=7
    pub benefits: Vec<Vec<String>>,
    /// buff rows per level 0..=7 (0 = base)
    pub buffs: Vec<Vec<String>>,
    pub cbuffs: Vec<Vec<String>>,
    /// character buffs for everyone in the community
    pub ebuffs: Vec<Vec<String>>,
}
#[derive(Default, Clone, Debug)]
pub struct Trait {
    pub id: String, pub name: String, pub desc: String,
    pub cbuffs: Vec<String>, pub mbuffs: Vec<String>, pub tags: Vec<String>,
    /// skills it gives, specializations it opens or blocks, level caps
    pub skills: crate::skillrules::TraitSkills,
}
#[derive(Default, Clone, Debug)]
pub struct Item { pub class: String, pub cat: String, pub name: String, pub desc: String, pub fills: String, pub lines: String, pub max_stack: i32, pub modt: String, pub outfit: String, pub catalog: String }
#[derive(Default, Clone, Debug)]
pub struct Fac { pub class: String, pub name: String, pub brief: String, pub icon: String, pub ftype: String, pub fam: String, pub level: String }
#[derive(Default, Clone, Debug)]
pub struct Buff { pub stat: String, pub value: f32 }
/// facility mod type (GameSystems/Facility/FacilityModTypes): full class path and the facility type it needs (empty = any)
#[derive(Default, Clone, Debug)]
pub struct ModType {
    pub class: String, pub req: String, pub desc: String,
    /// what it gives, in the words of the game ("+50% Food Yield (This Facility)"); empty = not in the files
    pub effect: String,
}
/// slot passive (a *Passive* class under FacilityTypes)
#[derive(Default, Clone, Debug)]
pub struct Passive { pub class: String, pub name: String, pub fam: String, pub desc: String, pub cbuffs: Vec<String>, pub sbuffs: Vec<String> }

#[derive(Default)]
pub struct Db {
    pub skills: BTreeMap<String, Skill>,
    pub traits: BTreeMap<String, Trait>,
    pub char_buffs: HashMap<String, Buff>,
    pub comm_buffs: HashMap<String, Buff>,
    /// FacilitySlotBuffs rows; their stat keys start with "fs:"
    pub slot_buffs: HashMap<String, Buff>,
    pub stat_names: HashMap<String, String>,
    /// stats the game shows with an inverted formatter (higher = worse), and stats it hides (BuffResourceManagerBp Formatter)
    pub stat_bad: std::collections::HashSet<String>,
    pub stat_hidden: std::collections::HashSet<String>,
    pub items: BTreeMap<String, Item>,
    pub vehicles: HashMap<String, (String, String, i32)>,
    pub facilities: HashMap<String, Fac>,
    /// lower-case class name ("facilitymod_x_c") -> mod type
    pub modtypes: HashMap<String, ModType>,
    /// lower-case full class -> passive
    pub passives: BTreeMap<String, Passive>,
    /// lower-case class name ("x_passive_c") -> what it gives
    gives: HashMap<String, gives::Gives>,
    /// lower-case full class of a facility -> names of its passives
    fac_passives: HashMap<String, Vec<String>>,
    /// lower-case pak path -> (pak file, entry)
    files: HashMap<String, (usize, usize)>,
    paks: Vec<(PathBuf, Vec<sod2pak::E>)>,
}

fn txt(v: &Val) -> String { match v { Val::Text(s) => unkey(s), Val::F32(f) => f.to_string(), Val::I32(i) => i.to_string(), Val::U8(u) => u.to_string(), Val::Bool(b) => b.to_string() } }
fn short_enum(s: &str) -> String { s.rsplit("::").next().unwrap_or(s).to_string() }

impl Db {
    pub fn read(&self, pak_path: &str) -> Option<Vec<u8>> {
        let &(pi, ei) = self.files.get(&pak_path.to_lowercase())?;
        let (p, es) = &self.paks[pi];
        let mut f = fs::File::open(p).ok()?;
        sod2pak::read(&mut f, &es[ei]).ok()
    }
    /// the same as `read`, but without this Db: for another thread
    pub fn finder(&self) -> impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static {
        let (files, paks) = (self.files.clone(), self.paks.clone());
        move |pak_path| {
            let &(pi, ei) = files.get(&pak_path.to_lowercase())?;
            let mut f = fs::File::open(&paks[pi].0).ok()?;
            sod2pak::read(&mut f, &paks[pi].1[ei]).ok()
        }
    }
    /// "/Game/Art/UI/x/icon.icon" -> pak path of the uasset
    pub fn obj_to_pak(obj: &str) -> String {
        let pkg = obj.split('.').next().unwrap_or(obj);
        format!("StateOfDecay2/Content/{}.uasset", pkg.trim_start_matches("/Game/"))
    }
    fn props_of(&self, pak_path: &str) -> Vec<Prop> { self.read(pak_path).and_then(|d| parse(&d).ok()).unwrap_or_default() }

    /// "Max Stamina +20" lines for character buff rows
    pub fn char_effects(&self, rows: &[String]) -> Vec<String> { self.char_effects_pol(rows).into_iter().map(|x| x.0).collect() }
    pub fn comm_effects(&self, rows: &[String]) -> Vec<String> { self.comm_effects_pol(rows).into_iter().map(|x| x.0).collect() }
    /// effect text and true when it is good for the player (sign and the game's own formatter polarity)
    pub fn char_effects_pol(&self, rows: &[String]) -> Vec<(String, bool)> { rows.iter().filter_map(|r| self.effect(&self.char_buffs, r)).collect() }
    pub fn comm_effects_pol(&self, rows: &[String]) -> Vec<(String, bool)> { rows.iter().filter_map(|r| self.effect(&self.comm_buffs, r)).collect() }
    /// what a slot passive gives: community and facility slot buffs
    pub fn passive_effects(&self, p: &Passive) -> Vec<(String, bool)> { let mut v = self.comm_effects_pol(&p.cbuffs); v.extend(p.sbuffs.iter().filter_map(|r| self.effect(&self.slot_buffs, r))); v.dedup(); v }
    fn effect(&self, m: &HashMap<String, Buff>, row: &str) -> Option<(String, bool)> {
        let b = m.get(&row.to_lowercase())?;
        if b.stat.is_empty() || b.stat == "NA" || self.stat_hidden.contains(&b.stat) { return None; }
        let n = gt(self.stat_names.get(&b.stat)?);
        let v = if b.value.fract() == 0.0 { format!("{:+}", b.value as i64) } else { format!("{:+.2}", b.value) };
        Some((format!("{n} {v}"), (b.value >= 0.0) != self.stat_bad.contains(&b.stat)))
    }
    /// The game's names have no letter case: a save may hold "utilities" for "Utilities".
    pub fn skill(&self, id: &str) -> Option<&Skill> { self.skills.get(id).or_else(|| self.skills.values().find(|s| s.id.eq_ignore_ascii_case(id))) }
    pub fn skill_by_asset(&self, asset_name: &str) -> Option<&Skill> {
        let a = asset_name.to_lowercase();
        self.skills.values().find(|s| s.asset.rsplit('/').next().map(|f| f.trim_end_matches(".uasset") == a).unwrap_or(false))
    }
}

impl ModType {
    /// the effect in the language of the window
    pub fn effect_text(&self) -> String { with_numbers_of(&self.effect, &clean(&self.effect)) }
}

/// "+5 Storage (Fuel)" is "+2 ..." in the game's own Russian text, but the mod gives 5: the English numbers are the right ones.
fn with_numbers_of(en: &str, text: &str) -> String {
    let numbers = |s: &str| -> Vec<String> { s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(String::from).collect() };
    let (right, shown) = (numbers(en), numbers(text));
    let sorted = |v: &[String]| { let mut v = v.to_vec(); v.sort(); v };
    if right.len() != shown.len() || sorted(&right) == sorted(&shown) { return text.to_string(); }
    let (mut o, mut rest) = (String::new(), text);
    for (old, new) in shown.iter().zip(&right) {
        let Some((before, after)) = rest.split_once(old.as_str()) else { break };
        o += before;
        o += new;
        rest = after;
    }
    o + rest
}

/// strip game markup: <p>, {COLOR:x}, {input:x}
pub fn clean(s: &str) -> String {
    let s = &gt(s);
    let mut o = String::new();
    let mut skip: Option<char> = None;
    let mut brace = String::new();
    for c in s.chars() {
        match (skip, c) {
            (Some('}'), '}') => {
                o.push_str(first_form(&brace));
                brace.clear();
                skip = None;
            }
            (Some('}'), _) => brace.push(c),
            (Some(_), '>') => {
                skip = None;
                if !o.ends_with(' ') && !o.is_empty() { o.push(' '); }
            }
            (Some(_), _) => {}
            (None, '<') => skip = Some('>'),
            (None, '{') => skip = Some('}'),
            (None, c) => o.push(c),
        }
    }
    o.trim().to_string()
}

/// Text inside { }: "[1n|1g]form1|form2" (Russian case forms) gives the first form; "!m", "[0,+]s", "COLOR:x" give nothing.
fn first_form(brace: &str) -> &str {
    match brace.split_once(']') {
        Some((_, forms)) if forms.contains('|') => forms.split('|').next().unwrap_or(""),
        _ => "",
    }
}

impl Skill {
    /// What level `n` adds to the base (0 = the base itself). A text or a buff row that the base has too is no news.
    pub fn adds_pol(&self, db: &Db, n: usize) -> Vec<(String, bool)> {
        let fresh = |rows: &[Vec<String>]| -> Vec<String> { rows[n].iter().filter(|r| n == 0 || !rows[0].contains(r)).cloned().collect() };
        let named = |who: &str, v: Vec<(String, bool)>| -> Vec<(String, bool)> { v.into_iter().map(|(e, g)| (format!("{}: {e}", crate::i18n::t(who)), g)).collect() };
        let mut v: Vec<(String, bool)> = fresh(&self.benefits).iter().map(|b| clean(b)).filter(|b| !b.is_empty()).map(|b| (b, true)).collect();
        v.extend(db.char_effects_pol(&fresh(&self.buffs)));
        v.extend(named("Всем", db.char_effects_pol(&fresh(&self.ebuffs))));
        v.extend(named("База", db.comm_effects_pol(&fresh(&self.cbuffs))));
        v.dedup();
        v
    }
    /// what the skill gives now: base + current level (level rows replace the lower ones)
    pub fn now(&self, db: &Db, lvl: i32) -> Vec<String> { self.now_pol(db, lvl).into_iter().map(|x| x.0).collect() }
    /// as now(), with true for good effects (benefit texts count as good)
    pub fn now_pol(&self, db: &Db, lvl: i32) -> Vec<(String, bool)> {
        let l = (lvl.max(0) as usize).min(7);
        let mut v: Vec<(String, bool)> = vec![];
        for i in if l == 0 { vec![0] } else { vec![0, l] } {
            v.extend(self.benefits[i].iter().map(|b| clean(b)).filter(|b| !b.is_empty()).map(|b| (b, true)));
            v.extend(db.char_effects_pol(&self.buffs[i]));
            v.extend(db.char_effects_pol(&self.ebuffs[i]).into_iter().map(|(e, g)| (format!("{}: {e}", crate::i18n::t("Всем")), g)));
            v.extend(db.comm_effects_pol(&self.cbuffs[i]).into_iter().map(|(e, g)| (format!("{}: {e}", crate::i18n::t("База")), g)));
        }
        v.dedup();
        v
    }
}
impl Trait {
    pub fn visible(&self) -> bool {
        !(self.tags.iter().any(|t| t == "Hidden_C" || t == "CharacterDescriptor_C") || self.name.contains("DEBUG") || self.id.starts_with("Filler_") || self.id.starts_with("Descriptor_"))
    }
}

// ---------- game localization (ru-RU from the game's own Game.locres) ----------
static RU: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
thread_local! { static SEEN: std::cell::RefCell<Vec<(String, String, String)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// game text in the UI language: Russian from the game files when RU is on, else the English source
pub fn gt(s: &str) -> String {
    if crate::i18n::en() { return s.to_string(); }
    RU.get().and_then(|m| m.get(s)).cloned().unwrap_or_else(|| s.to_string())
}

/// split a keyed text "\x01ns\x01key\x01source", remember the key, give the source
fn unkey(s: &str) -> String {
    let Some(r) = s.strip_prefix('\u{1}') else { return s.to_string() };
    let mut p = r.splitn(3, '\u{1}');
    let (ns, key, src) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
    SEEN.with(|v| v.borrow_mut().push((ns.to_string(), key.to_string(), src.to_string())));
    src.to_string()
}

/// the texts of a language file whose namespace fits
pub fn texts_of(locres: &[u8], fits: impl Fn(&str) -> bool) -> HashMap<(String, String), String> {
    read_locres(locres).into_iter().filter(|((ns, _), _)| fits(ns)).collect()
}

/// legacy (UE 4.13) locres: u32 ns count; per ns: FString ns, u32 key count; per key: FString key, u32 hash, FString text
fn read_locres(d: &[u8]) -> HashMap<(String, String), String> {
    let mut m = HashMap::new();
    let mut p = 0usize;
    let u32_ = |p: &mut usize| -> Option<u32> { let v = u32::from_le_bytes(d.get(*p..*p + 4)?.try_into().ok()?); *p += 4; Some(v) };
    let fstr = |p: &mut usize| -> Option<String> {
        let n = i32::from_le_bytes(d.get(*p..*p + 4)?.try_into().ok()?); *p += 4;
        if n == 0 { return Some(String::new()); }
        if n > 0 { let b = d.get(*p..*p + n as usize)?; *p += n as usize; Some(String::from_utf8_lossy(&b[..b.len() - 1]).into_owned()) }
        else { let k = (-n) as usize; let b = d.get(*p..*p + k * 2)?; *p += k * 2; let w: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(); Some(String::from_utf16_lossy(&w[..k - 1])) }
    };
    let Some(nns) = u32_(&mut p) else { return m };
    for _ in 0..nns {
        let Some(ns) = fstr(&mut p) else { break };
        let Some(nk) = u32_(&mut p) else { break };
        for _ in 0..nk {
            let (Some(k), Some(_), Some(v)) = (fstr(&mut p), u32_(&mut p), fstr(&mut p)) else { return m };
            m.insert((ns.clone(), k), v);
        }
    }
    m
}

impl Db {
    /// the vehicle Def that fits a class path best: the longest Def stem the class starts with
    fn vdef(&self, class: &str) -> Option<&(String, String, i32)> {
        let pkg = class.split('.').next().unwrap_or(class).trim_start_matches("/Game/").to_lowercase().replace("/vehicle_", "/");
        self.vehicles.iter().filter(|(k, _)| pkg.starts_with(k.as_str())).max_by_key(|(k, _)| k.len()).map(|x| x.1)
            // no prefix match (e.g. RetailerPI packages): the shortest Def in the same folder
            .or_else(|| { let dir = pkg.rsplit_once('/').map(|x| x.0).unwrap_or(""); self.vehicles.iter().filter(|(k, _)| k.rsplit_once('/').map(|x| x.0) == Some(dir)).min_by_key(|(k, _)| k.len()).map(|x| x.1) })
    }
    /// (name, type) of a vehicle class path, in the UI language
    pub fn vehicle_name(&self, class: &str) -> (String, String) {
        match self.vdef(class) {
            Some((n, t, _)) => (clean(n), clean(t)),
            None => (class.rsplit('.').next().unwrap_or(class).trim_end_matches("_C").trim_start_matches("Vehicle_").replace('_', " "), String::new()),
        }
    }
}

impl Fac {
    /// name for the UI: capital first letter, plus the outpost level when the game gives one
    pub fn title(&self) -> String {
        let n = clean(&self.name);
        let mut c = n.chars();
        let n = match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => n };
        if self.level.is_empty() { n } else { format!("{n} · {}", clean(&self.level)) }
    }
}

impl Skill {
    /// the first paragraph of the description
    pub fn first_words(&self) -> String { clean(gt(&self.desc).split("</p>").next().unwrap_or("")) }
    /// "RT_HackingDefinition" (lower case): how traits name the skill
    pub fn asset_name(&self) -> &str { self.asset.rsplit('/').next().unwrap_or("").trim_end_matches(".uasset") }
}
impl Db {
    /// stars the skill can have on a survivor with these traits; an unknown skill is not limited
    pub fn max_level(&self, skill_id: &str, trait_ids: &[String]) -> i32 {
        let Some(s) = self.skill(skill_id) else { return TOP_LEVEL };
        let traits = trait_ids.iter().filter_map(|t| self.traits.get(t)).map(|t| &t.skills);
        max_level(s.asset_name(), s.levels, traits)
    }
    /// a visible trait that gives only this skill (how the game hands out a 5th skill), by name
    pub fn grant_trait(&self, skill_id: &str) -> Option<&Trait> {
        let stem = self.skill(skill_id)?.asset_name();
        let gives_only_this = |t: &Trait| {
            let mut given = t.skills.with(SkillOp::Grant);
            given.next().is_some_and(|s| s.eq_ignore_ascii_case(stem)) && given.next().is_none()
        };
        let mut v: Vec<&Trait> = self.traits.values().filter(|t| t.visible() && !t.name.is_empty() && gives_only_this(t)).collect();
        // prefer a plain career or hobby trait (no side effects), then other common ones; story characters last
        let rank = |id: &str| if id.contains("_Career_") { 0 } else if id.contains("_Hobby_") { 1 } else if id.contains("_After_") || id.contains("_Before_") || id.starts_with("DLC2_RedTalon_") { 2 } else if id.starts_with("Starter_") || id.starts_with("Santos_") || id.contains("Not_Community") || id.contains("_Community") || id.contains("_Experience") { 4 } else { 3 };
        v.sort_by_key(|t| (rank(&t.id), clean(&t.name), t.id.clone()));
        v.into_iter().next()
    }
}

#[cfg(test)]
#[path = "gamedb_tests.rs"]
mod tests;
