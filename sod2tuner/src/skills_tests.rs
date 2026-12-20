//! The whole mod is built from the real game files in memory and read back:
//! `cargo test --release knowledge_mod -- --ignored --nocapture`
use super::*;
use crate::skillrules::TraitSkills;
use sod2pak::uasset::{parse, Prop, Val};
use std::collections::HashMap;

type Files = HashMap<String, Vec<Prop>>;

fn text(p: &Prop) -> String { match &p.val { Val::Text(s) => s.clone(), Val::I32(i) => i.to_string(), Val::U8(u) => u.to_string(), _ => String::new() } }

/// skill file -> (field, value), the mod's file over the game's
fn skills(paks: &Paks, built: &Files) -> BTreeMap<String, Vec<(String, String)>> {
    let mut out = BTreeMap::new();
    for path in paks.names_under(SK) {
        let props = match built.get(&path) { Some(p) => p.clone(), None => parse(&paks.get(&path).unwrap()).unwrap_or_default() };
        let rows: Vec<(String, String)> = props.iter().filter_map(|p| Some((p.path.split_once("CharacterSkillDefinition.")?.1.to_string(), text(p)))).collect();
        if rows.iter().any(|r| r.0 == "ID") { out.insert(path.rsplit('/').next().unwrap().trim_end_matches(".uasset").to_string(), rows); }
    }
    out
}

/// trait row -> its skill part
fn traits(props: &[Prop]) -> HashMap<String, TraitSkills> {
    let mut out: HashMap<String, TraitSkills> = HashMap::new();
    for p in props {
        let Some((row, field)) = p.path.split_once(".[").and_then(|x| x.1.split_once("].")) else { continue };
        out.entry(row.into()).or_default().take(field, &text(p));
    }
    out
}

#[test]
fn row_numbers() {
    assert_eq!(split_number("degradation_7"), ("degradation", 8));
    for whole in ["a_perk2", "a_07", "_7", "a_", "KnowledgeArt"] { assert_eq!(split_number(whole), (whole, 0)); }
}

#[test]
#[ignore]
fn knowledge_mod() {
    let game = crate::find_game_paks();
    let paks = Paks::open(&game).unwrap();
    let files = build(&game).unwrap();
    let mut built: Files = HashMap::new();
    for (path, d) in files.iter().filter(|f| f.0.ends_with(".uasset")) {
        for (off, size, _, name) in exports_of(d) { assert!(off + size <= d.len(), "{path}: {name} ends behind the file"); }
        built.insert(path.clone(), parse(d).unwrap_or_else(|x| panic!("{path}: {x}")));
    }
    let all = skills(&paks, &built);

    // every knowledge has one carrier
    let mut carriers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (skill, rows) in &all { for (_, v) in rows.iter().filter(|r| r.0.contains("Buffs") && r.1.starts_with("Knowledge")) { carriers.entry(v.clone()).or_default().push(skill.clone()); } }
    let twice: Vec<_> = carriers.iter().filter(|c| c.1.len() != 1).collect();
    assert!(twice.is_empty(), "{twice:?}");
    assert_eq!(carriers.len(), 52);
    let vanilla = skills(&paks, &HashMap::new());
    for (_, v) in vanilla.values().flatten().filter(|r| r.0.contains("Buffs") && r.1.starts_with("Knowledge")) { assert!(carriers.contains_key(v), "{v} is lost"); }
    let mut per: BTreeMap<&String, usize> = BTreeMap::new();
    for c in carriers.values() { *per.entry(&c[0]).or_default() += 1; }
    for (skill, n) in &per {
        let want = if skill.starts_with("RT_") { 2 } else if skill.starts_with("HL_") { 3 } else if BASE8.iter().any(|b| **skill == format!("{b}Definition")) { 1 } else { 4 };
        assert_eq!(*n, want, "{skill}");
    }
    assert_eq!(per.len(), 24);

    // every bonus of every skill is a real row
    let mut known = std::collections::HashSet::new();
    for table in ["CharacterBuffs", "CommunityStatBuffsData"] {
        for p in parse(&paks.get(&format!("StateOfDecay2/Content/GameSystems/Buff/{table}.uasset")).unwrap()).unwrap() {
            if let Some((row, _)) = p.path.split_once(".[").and_then(|x| x.1.split_once("].")) { known.insert(row.to_lowercase()); }
        }
    }
    let unknown = |all: &BTreeMap<String, Vec<(String, String)>>| all.iter().flat_map(|(s, rows)| rows.iter().filter(|r| r.0.contains(".Buffs[") && !known.contains(&r.1.to_lowercase())).map(move |r| format!("{s}: {}", r.1))).collect::<Vec<_>>();
    assert_eq!(unknown(&all), unknown(&vanilla));
    println!("rows missing in the game itself: {:?}", unknown(&vanilla));

    // one star: capped for everyone, no level rows left; the other skills keep their levels
    let t = traits(&built[TRAITS]);
    let old = traits(&parse(&paks.get(TRAITS).unwrap()).unwrap());
    let capped: Vec<&String> = all.keys().filter(|s| t["Default"].cap_of(s) == Some(1)).collect();
    assert_eq!(capped.len(), ONE_STAR_COUNT);
    let level_rows = |rows: &[(String, String)]| rows.iter().filter(|r| r.0.starts_with("Level")).cloned().collect::<Vec<_>>();
    for (skill, rows) in &all {
        if capped.contains(&skill) {
            assert!(level_rows(rows).is_empty(), "{skill}");
            let had: Vec<_> = level_rows(&vanilla[skill]);
            for (_, v) in &had { assert!(rows.iter().any(|r| r.0.starts_with("Base") && r.1 == *v), "{skill} lost {v}"); }
            println!("ONE STAR {skill}: {}", rows.iter().filter(|r| r.0.starts_with("Base")).map(|r| r.1.as_str()).collect::<Vec<_>>().join(", "));
        } else if !skill.contains("Veterancy") { assert_eq!(level_rows(rows), level_rows(&vanilla[skill]), "{skill}"); }
    }
    // the other traits did not change
    assert_eq!(t.len(), old.len() + 1);
    for (id, x) in &old { if id != "Default" { assert_eq!(&t[id], x, "{id}"); } }
    for op in [crate::skillrules::SkillOp::Grant] { assert_eq!(t["Default"].with(op).collect::<Vec<_>>(), old["Default"].with(op).collect::<Vec<_>>()); }
    let xp: Vec<String> = built[XP_TABLE].iter().filter(|p| p.path.contains("Requirements")).map(text).collect();
    assert_eq!(xp, ["1", "100", "150", "150", "200", "200", "250"]);
    for (skill, rows) in &all { if capped.contains(&skill) { println!("XP {skill}: {:?}", rows.iter().find(|r| r.0 == "ExperienceRequirements").map(|r| &r.1)); } }
}

fn exports_of(d: &[u8]) -> Vec<(usize, usize, usize, String)> { Pkg::new(d).exports().unwrap() }
