//! Mod 906 "knowledge v3" (2026-12-13, one star rule 2026-12-20): 16 survivors hold all 52 knowledges once.
//! - 8 base community skills keep their own knowledge (vanilla).
//! - 8 Red Talon skills become uncommon specializations of the 8 base skills, 2 own knowledges each
//!   (a specialist also gives the parent's knowledge = 3). They get the bonuses of the normal specializations
//!   of the same parent. Normal specializations give no knowledge any more.
//! - 4 big hobbies x 4 hobby knowledges, the bonuses of the emptied hobbies merged in.
//! - 4 Heartland skills x 3 Heartland knowledges, standalone (no parent skill), bonuses merged in.
//! - Every other skill gives no knowledge.
//! - New trait "Red Talon Training" (row DLC2_RedTalon_Outsider_0): no debuff, opens the 4 Red Talon combat
//!   specializations and the 8 Red Talon community specializations.
//! - Tactics (DLC2_Veterancy) gets the second pocket of Resourcefulness.
//! - Spartan Barracks: no morale penalty.
//! - One star rule: a skill whose level bonuses all lie at star 7 and that opens no specialization gives them at once
//!   and is capped at 1 star. These are the 36 skills of ONE_STAR_COUNT: 16 normal + 8 Red Talon specializations, 12 Heartland.
//!   Exe facts (build 16535856): base rows work from star 0 (0x1401aa130); the cap is the lowest CapLevels of the
//!   survivor's traits, also for a skill not held yet (0x1401d02a0, 0x1401d7b70). So the caps go into the trait "Default",
//!   which every survivor has. A chosen specialization starts at star 0, so its first star costs 1 XP.
use sod2pak::props::{array_items, array_value, find, find_mut, remap, text_ns, text_value, Pkg, Reader, Tag, N, V};
use std::{collections::BTreeMap, fs, path::PathBuf};

const SK: &str = "StateOfDecay2/Content/GameSystems/Skills/";
const CS: &str = "CommunitySkills/";

/// (Red Talon skill, parent, knowledges, Heartland specialization of the same parent = template, bonus donors)
const RT: &[(&str, &str, [&str; 2], &str, &[&str])] = &[
    ("QuirkSkills/DLC2/RT_DemolitionsDefinition", "Chemistry", ["KnowledgeMunitions", "KnowledgePharmacology"], "HL_AnarchyDefinition", &["ChemistrySpecialties/MunitionsDefinition", "ChemistrySpecialties/PharmacologyDefinition"]),
    ("QuirkSkills/DLC2/RT_HackingDefinition", "Computers", ["KnowledgeElectronics", "KnowledgeProgramming"], "HL_AIDefinition", &["ComputersSpecialties/ElectronicsDefinition", "ComputersSpecialties/ProgrammingDefinition"]),
    ("QuirkSkills/DLC2/RT_GutPackingDefinition", "Cooking", ["KnowledgeCuisine", "KnowledgeNutrition"], "HL_CulinaryArtsDefinition", &["CookingSpecialties/CuisineDefinition", "CookingSpecialties/NutritionDefinition"]),
    ("QuirkSkills/DLC2/RT_FortificationsDefinition", "Craftsmanship", ["KnowledgeConstruction", "KnowledgeMetalwork"], "HL_WeaponsmithingDefinition", &["CraftsmanshipSpecialties/ConstructionDefinition", "CraftsmanshipSpecialties/MetalworkDefinition", "../QuirkSkills/DLC2/RT_LogisticsDefinition"]),
    ("QuirkSkills/DLC2/RT_ForagingDefinition", "Gardening", ["KnowledgeAgriculture", "KnowledgeHerbalism"], "HL_SubsistenceDefinition", &["GardeningSpecialties/AgricultureDefinition", "GardeningSpecialties/HerbalismDefinition"]),
    ("QuirkSkills/DLC2/RT_MobileOperationsDefinition", "Mechanics", ["KnowledgeAutomechanics", "KnowledgeEngineering"], "HL_AutomechanicsDefinition", &["MechanicsSpecialties/AutomechanicsDefinition", "MechanicsSpecialties/EngineeringDefinition", "../QuirkSkills/DLC2/RT_FirearmMaintenanceDefinition"]),
    ("QuirkSkills/DLC2/RT_CombatMedicineDefinition", "Medicine", ["KnowledgePathology", "KnowledgeSurgery"], "HL_PathologyDefinition", &["MedicineSpecialties/PathologyDefinition", "MedicineSpecialties/SurgeryDefinition"]),
    ("QuirkSkills/DLC2/RT_InfrastructureDefinition", "Utilities", ["KnowledgeElectricity", "KnowledgePlumbing"], "HL_PioneeringDefinition", &["UtilitiesSpecialties/ElectricalDefinition", "UtilitiesSpecialties/PlumbingDefinition"]),
];

/// (carrier, new name, description, knowledges, donors). Paths relative to Skills/.
const BIG: &[(&str, &str, &str, &[&str], &[&str])] = &[
    ("QuirkSkills/PaintingDefinition", "Arts & Culture", "Painting, music, books, movies and TV. Knowledge of Art, Music, Literature and Pop Culture.",
        &["KnowledgeArt", "KnowledgeMusic", "KnowledgeLiterature", "KnowledgePopCulture"],
        &["QuirkSkills/MusicDefinition", "QuirkSkills/LiteratureDefinition", "QuirkSkills/ActingDefinition", "QuirkSkills/ComedyDefinition", "QuirkSkills/GeekTriviaDefinition", "QuirkSkills/MovieTriviaDefinition", "QuirkSkills/TVTriviaDefinition", "QuirkSkills/DesignDefinition", "QuirkSkills/IkebanaDefinition", "QuirkSkills/TattoosDefinition"]),
    ("QuirkSkills/PeopleDefinition", "Diplomacy", "Talking people into things. Knowledge of Influence, Persuasion, Business and Law.",
        &["KnowledgeInfluence", "KnowledgePersuasion", "KnowledgeBusiness", "KnowledgeLaw"],
        &["QuirkSkills/SelfPromotionDefinition", "QuirkSkills/BusinessDefinition", "QuirkSkills/PokerFaceDefinition", "QuirkSkills/PoliticalDefinition", "QuirkSkills/LawDefinition", "QuirkSkills/HairdressingDefinition"]),
    ("QuirkSkills/BartendingDefinition", "Leisure", "Drinks, coffee, games and jokes. Knowledge of Alcohol, Coffee, Sports and Humor.",
        &["KnowledgeAlcohol", "KnowledgeCoffee", "KnowledgeSports", "KnowledgeHumor"],
        &["QuirkSkills/CoffeeDefinition", "QuirkSkills/SportsTriviaDefinition"]),
    ("QuirkSkills/PinballDefinition", "Field Ops", "Planning, supply and getting around. Knowledge of Hacking, Logistics, Driving and Tactics.",
        &["KnowledgeHacking", "KnowledgeLogistics", "KnowledgeDriving", "KnowledgeTactics"],
        &["QuirkSkills/SewingDefinition", "QuirkSkills/LichenologyDefinition", "QuirkSkills/DrivingDefinition", "QuirkSkills/Deprecated/LogisticsDefinition", "QuirkSkills/Deprecated/TacticsDefinition"]),
    ("CommunitySkills/HeartlandCommunitySkills/HL_AIDefinition", "Tech Lab", "Machines, bombs and stripped cars. Knowledge of AI, Invention and Car Chopping.",
        &["KnowledgeAI", "KnowledgeInvention", "KnowledgeCarChopping"],
        &["CommunitySkills/HeartlandCommunitySkills/HL_InventionDefinition", "CommunitySkills/HeartlandCommunitySkills/HL_AutomechanicsDefinition"]),
    ("CommunitySkills/HeartlandCommunitySkills/HL_EmergencyDefinition", "Field Medicine", "Emergency care, plague research and outlaw chemistry. Knowledge of Paramedicine, Plague Pathology and Anarchy.",
        &["KnowledgeParamedicine", "KnowledgePathologyHeartland", "KnowledgeAnarchy"],
        &["CommunitySkills/HeartlandCommunitySkills/HL_PathologyDefinition", "CommunitySkills/HeartlandCommunitySkills/HL_AnarchyDefinition"]),
    ("CommunitySkills/HeartlandCommunitySkills/HL_SubsistenceDefinition", "Homesteading", "Living off the land. Knowledge of Subsistence, Culinary Arts and Pioneering.",
        &["KnowledgeSubsistence", "KnowledgeCulinaryArts", "KnowledgePioneering"],
        &["CommunitySkills/HeartlandCommunitySkills/HL_CulinaryArtsDefinition", "CommunitySkills/HeartlandCommunitySkills/HL_PioneeringDefinition"]),
    ("CommunitySkills/HeartlandCommunitySkills/HL_InstructionDefinition", "Drill & Armory", "Training, weapons and gear. Knowledge of Instruction, Weaponsmithing and Textiles.",
        &["KnowledgeInstruction", "KnowledgeWeaponsmithing", "KnowledgeTextiles"],
        &["CommunitySkills/HeartlandCommunitySkills/HL_WeaponsmithingDefinition", "CommunitySkills/HeartlandCommunitySkills/HL_CostumingDefinition"]),
];

const BASE8: &[&str] = &["Chemistry", "Computers", "Cooking", "Craftsmanship", "Gardening", "Mechanics", "Medicine", "Utilities"];
const BUFF_KINDS: &[&str] = &["BaseBuffs", "BaseEnclaveWideBuffs", "BaseCommunityBuffs", "LevelBuffs", "LevelEnclaveWideBuffs", "LevelCommunityBuffs"];
const TRAITS: &str = "StateOfDecay2/Content/GameSystems/Traits/Traits.uasset";
const BARRACKS: &[&str] = &[
    "StateOfDecay2/Content/GameSystems/Facility/FacilityTypes/Bunkhouse/Dormitory/Barracks/Barracks.uasset",
    "StateOfDecay2/Content/GameSystems/Facility/FacilityTypes/DLC_Heartland/BaseGameReplacements/Bunkhouse/Heartland_DLC_Barracks.uasset",
];

const ONE_STAR_COUNT: usize = 36;
const LEVEL_TO_BASE: [(&str, &str); 3] = [("LevelBuffs", "BaseBuffs"), ("LevelEnclaveWideBuffs", "BaseEnclaveWideBuffs"), ("LevelCommunityBuffs", "BaseCommunityBuffs")];
const XP_TABLE: &str = "StateOfDecay2/Content/GameSystems/Skills/ExperienceRequirements/SpecializedCommunitySkillExperienceRequirements.uasset";

type Res<T> = Result<T, String>;
fn e<E: std::fmt::Display>(c: &str) -> impl Fn(E) -> String + '_ { move |x| format!("{c}: {x}") }

/// All game paks, indexed once; the last pak wins.
struct Paks { map: BTreeMap<String, (PathBuf, usize)>, ents: Vec<Vec<sod2pak::E>> , files: Vec<PathBuf> }
impl Paks {
    fn open(dir: &str) -> Res<Paks> {
        let mut files: Vec<PathBuf> = fs::read_dir(dir).map_err(|x| x.to_string())?.filter_map(|x| x.ok().map(|x| x.path())).filter(|p| p.extension().is_some_and(|x| x == "pak")).collect();
        files.sort();
        let (mut map, mut ents) = (BTreeMap::new(), vec![]);
        for (i, p) in files.iter().enumerate() {
            let mut f = fs::File::open(p).map_err(|x| x.to_string())?;
            let (_, es) = sod2pak::index(&mut f).map_err(|x| x.to_string())?;
            for (k, en) in es.iter().enumerate() { map.insert(en.name.to_lowercase(), (p.clone(), i * 1_000_000 + k)); }
            ents.push(es);
        }
        Ok(Paks { map, ents, files })
    }
    fn get(&self, name: &str) -> Res<Vec<u8>> {
        let (p, k) = self.map.get(&name.to_lowercase()).ok_or(format!("{name} not in game paks"))?;
        let en = &self.ents[k / 1_000_000][k % 1_000_000];
        let _ = &self.files;
        let mut f = fs::File::open(p).map_err(|x| x.to_string())?;
        sod2pak::read(&mut f, en).map_err(|x| x.to_string())
    }
    fn names_under(&self, pre: &str) -> Vec<String> {
        let pre = pre.to_lowercase();
        self.ents.iter().flatten().map(|x| x.name.clone()).filter(|n| n.to_lowercase().starts_with(&pre)).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }
}

fn nm(names: &[String], t: &Tag) -> String { names[t.name.0 as usize].clone() }

/// The buff-list struct tags of a skill definition, without Knowledge rows when `drop_knowledge`.
fn buff_tags(p: &Pkg, tags: &[Tag]) -> Res<Vec<Tag>> {
    let names = p.names().map_err(|x| x.to_string())?;
    Ok(tags.iter().filter(|t| BUFF_KINDS.contains(&nm(&names, t).as_str())).cloned().collect())
}

/// Name strings of the Buffs array inside one buff-list struct tag.
fn buff_rows(names: &[String], t: &Tag) -> Vec<String> {
    let V::Struct(inner) = &t.val else { return vec![] };
    let Some(b) = find(inner, names, "Buffs", 0) else { return vec![] };
    let V::Raw(raw) = &b.val else { return vec![] };
    let i32_at = |x: &[u8], o: usize| i32::from_le_bytes(x[o..o + 4].try_into().unwrap());
    array_items(raw, 8).iter().map(|x| { let s = &names[i32_at(x, 0) as usize]; match i32_at(x, 4) { 0 => s.clone(), n => format!("{s}_{}", n - 1) } }).collect()
}

/// A row name as the engine stores it: "degradation_7" = ("degradation", 8). Without the number the row does not exist.
fn split_number(row: &str) -> (&str, i32) {
    match row.rsplit_once('_') {
        Some((s, d)) if !s.is_empty() && (d == "0" || !d.starts_with('0')) && d.bytes().all(|c| c.is_ascii_digit()) => d.parse::<i32>().map_or((row, 0), |n| (s, n.saturating_add(1))),
        _ => (row, 0),
    }
}

/// Set the Buffs array of a buff-list struct tag.
fn set_buff_rows(p: &mut Pkg, t: &mut Tag, rows: &[String], pool: &[&[u8]]) -> Res<()> {
    let names = p.names().map_err(|x| x.to_string())?;
    let mut items = vec![];
    for r in rows { let (s, number) = split_number(r); let mut v = p.name(s, pool).map_err(e(r))?.to_le_bytes().to_vec(); v.extend(number.to_le_bytes()); items.push(v); }
    let V::Struct(inner) = &mut t.val else { return Err("buff list is not a struct".into()) };
    let b = find_mut(inner, &names, "Buffs", 0).ok_or("no Buffs in buff list")?;
    b.val = V::Raw(array_value(&items));
    Ok(())
}

/// One skill definition being rebuilt.
struct Def { path: String, p: Pkg, off: usize, end: usize, tags: Vec<Tag> }
impl Def {
    fn load(paks: &Paks, rel: &str) -> Res<Def> {
        let path = format!("{SK}{rel}.uasset");
        let p = Pkg::new(&paks.get(&path)?);
        let (off, tags, end) = p.read_export(None).map_err(e(rel))?;
        Ok(Def { path, p, off, end, tags })
    }
    fn names(&self) -> Vec<String> { self.p.names().unwrap_or_default() }
    fn knowledges(&self) -> Vec<String> {
        let n = self.names();
        find(&self.tags, &n, "BaseCommunityBuffs", 0).map(|t| buff_rows(&n, t)).unwrap_or_default().into_iter().filter(|x| x.starts_with("Knowledge")).collect()
    }
    /// BaseCommunityBuffs.Buffs = its non-knowledge rows + `ks`.
    fn set_knowledges(&mut self, ks: &[&str], pool: &[&[u8]]) -> Res<()> {
        let n = self.names();
        let i = self.tags.iter().position(|t| nm(&n, t) == "BaseCommunityBuffs" && t.idx == 0).ok_or(format!("{}: no BaseCommunityBuffs", self.path))?;
        let mut rows: Vec<String> = buff_rows(&n, &self.tags[i]).into_iter().filter(|x| !x.starts_with("Knowledge")).collect();
        rows.extend(ks.iter().map(|s| s.to_string()));
        let mut t = self.tags[i].clone();
        set_buff_rows(&mut self.p, &mut t, &rows, pool)?;
        self.tags[i] = t;
        Ok(())
    }
    /// Add the buff rows of `donor` (all buff lists, knowledge rows left out), no duplicates.
    fn merge_bonuses(&mut self, donor: &Def, pool: &[&[u8]]) -> Res<()> {
        let dn = donor.names();
        let mut pl: Vec<&[u8]> = vec![&donor.p.d]; pl.extend_from_slice(pool);
        let pool = &pl[..];
        for dt in buff_tags(&donor.p, &donor.tags)? {
            let rows: Vec<String> = buff_rows(&dn, &dt).into_iter().filter(|x| !x.starts_with("Knowledge")).collect();
            if rows.is_empty() { continue; }
            let kind = nm(&dn, &dt);
            let n = self.names();
            let mut t = match self.tags.iter().position(|t| nm(&n, t) == kind && t.idx == dt.idx) {
                Some(i) => self.tags.remove(i),
                None => { let mut c = remap(std::slice::from_ref(&dt), &donor.p, &mut self.p, pool).map_err(e(&kind))?.remove(0); set_buff_rows(&mut self.p, &mut c, &[], pool)?; c }
            };
            let n = self.names();
            let mut have = buff_rows(&n, &t);
            for r in rows { if !have.contains(&r) { have.push(r); } }
            set_buff_rows(&mut self.p, &mut t, &have, pool)?;
            self.tags.push(t);
        }
        Ok(())
    }
    /// Level bonuses that all lie at star 7 become base bonuses. False: the skill has none, or has some on lower stars.
    fn last_star_to_base(&mut self, pool: &[&[u8]]) -> Res<bool> {
        let n = self.names();
        let level: Vec<Tag> = self.tags.iter().filter(|t| nm(&n, t).starts_with("Level")).cloned().collect();
        if level.is_empty() || level.iter().any(|t| t.idx != 7) { return Ok(false); }
        self.tags.retain(|t| !nm(&n, t).starts_with("Level"));
        for mut t in level {
            let kind = nm(&n, &t);
            let base = LEVEL_TO_BASE.iter().find(|k| k.0 == kind).ok_or(format!("{}: {kind} cannot move to the base", self.path))?.1;
            let extra = buff_rows(&n, &t);
            let mut rows = match self.tags.iter().position(|x| nm(&n, x) == base) { Some(i) => buff_rows(&n, &self.tags.remove(i)), None => vec![] };
            if let Some(twice) = extra.iter().find(|r| rows.contains(r)) { return Err(format!("{}: {twice} is in the base already", self.path)); }
            rows.extend(extra);
            set_buff_rows(&mut self.p, &mut t, &rows, pool)?;
            (t.name, t.idx) = (N(self.p.name(base, pool).map_err(e(base))?, 0), 0);
            self.tags.push(t);
        }
        Ok(true)
    }
    fn stem(&self) -> String { self.path.rsplit('/').next().unwrap_or("").trim_end_matches(".uasset").to_string() }
    fn drop_tag(&mut self, name: &str) {
        let n = self.names();
        self.tags.retain(|t| nm(&n, t) != name);
    }
    fn set_text(&mut self, prop: &str, key: &str, text: &str) -> Res<()> {
        let n = self.names();
        let t = find_mut(&mut self.tags, &n, prop, 0).ok_or(format!("{}: no {prop}", self.path))?;
        let V::Raw(b) = &t.val else { return Err("text".into()) };
        t.val = V::Raw(text_value(&text_ns(b), key, text));
        Ok(())
    }
    fn finish(mut self) -> Res<(String, Vec<u8>)> {
        // names / imports added since load moved the export: read its place again (its bytes are unchanged)
        let (off, old, end) = self.p.read_export(None).map_err(e(&self.path))?;
        if end - off != self.end - self.off || old.len() == 0 { return Err(format!("{}: export moved oddly", self.path)); }
        self.p.write_export(off, end, &self.tags).map_err(e(&self.path))?;
        Ok((self.path, self.p.d))
    }
}

pub fn build(game_paks: &str) -> Res<Vec<(String, Vec<u8>)>> {
    let paks = Paks::open(game_paks)?;
    let stats = paks.get("StateOfDecay2/Content/GameSystems/Buff/CommunityStatBuffsData.uasset")?;
    let resourceful = paks.get(&format!("{SK}WitsSpecialties/ResourcefulDefinition.uasset"))?;
    let charbuffs = paks.get("StateOfDecay2/Content/GameSystems/Buff/CharacterBuffs.uasset")?;
    // these three hold the names of the Base* lists
    let named = |rel: &str| paks.get(&format!("{SK}{rel}Definition.uasset"));
    let (personal, community, enclave) = (named("CardioSpecialties/Acrobatics")?, named("CommunitySkills/ChemistrySpecialties/Munitions")?, named("QuirkSkills/Bartending")?);
    let pool_owned = [stats, resourceful, charbuffs, personal, community, enclave];
    let pool: Vec<&[u8]> = pool_owned.iter().map(|v| v.as_slice()).collect();
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut done = std::collections::BTreeSet::new();
    let mut one_star: Vec<String> = vec![];

    // Red Talon specializations
    for (rel, parent, ks, tmpl, donors) in RT {
        let mut d = Def::load(&paks, rel)?;
        let t = Def::load(&paks, &format!("{CS}HeartlandCommunitySkills/{tmpl}"))?;
        let tn = t.names();
        d.drop_tag("ExperienceRequirements");
        for want in ["ExperienceRequirements", "SpecializationOf", "bIsUncommonSpecialization", "ExperienceGainStat"] {
            let src = find(&t.tags, &tn, want, 0).ok_or(format!("{tmpl}: no {want}"))?;
            let c = remap(std::slice::from_ref(src), &t.p, &mut d.p, &pool).map_err(e(want))?;
            d.tags.extend(c);
        }
        // check the parent
        let n = d.names();
        let so = find(&d.tags, &n, "SpecializationOf", 0).ok_or("no SpecializationOf")?;
        let V::Raw(b) = &so.val else { return Err("SpecializationOf".into()) };
        let idx = i32::from_le_bytes(b[..4].try_into().unwrap());
        let im = d.p.imports().map_err(|x| x.to_string())?[(-idx - 1) as usize];
        if n[im.3 .0 as usize] != format!("{parent}Definition") { return Err(format!("{rel}: parent is {}", n[im.3 .0 as usize])); }
        d.set_knowledges(ks, &pool)?;
        for dr in *donors {
            let dd = Def::load(&paks, &format!("{CS}{dr}").replace("CommunitySkills/../", ""))?;
            d.merge_bonuses(&dd, &pool)?;
        }
        if d.last_star_to_base(&pool)? { one_star.push(d.stem()); }
        done.insert(d.path.to_lowercase());
        let (p, b) = d.finish()?;
        out.insert(p, b);
    }

    // big hobbies and Heartland skills
    for (rel, name, desc, ks, donors) in BIG {
        let mut d = Def::load(&paks, rel)?;
        d.set_knowledges(ks, &pool)?;
        for dr in *donors { let dd = Def::load(&paks, dr)?; d.merge_bonuses(&dd, &pool)?; }
        d.drop_tag("SpecializationOf");
        d.drop_tag("bIsUncommonSpecialization");
        let key = format!("SoD2Tuner_{}", rel.rsplit('/').next().unwrap());
        d.set_text("DisplayName", &format!("{key}_Name"), name)?;
        d.set_text("Description", &format!("{key}_Desc"), desc)?;
        if d.last_star_to_base(&pool)? { one_star.push(d.stem()); }
        done.insert(d.path.to_lowercase());
        let (p, b) = d.finish()?;
        out.insert(p, b);
    }

    // Tactics: the second pocket of Resourcefulness
    {
        let mut d = Def::load(&paks, "WitsSpecialties/DLC2_VeterancyDefinition")?;
        let n = d.names();
        let i = d.tags.iter().position(|t| nm(&n, t) == "LevelBuffs" && t.idx == 7).ok_or("Tactics: no LevelBuffs 7")?;
        let mut rows = buff_rows(&n, &d.tags[i]);
        if !rows.iter().any(|r| r == "skill_wits_resourcefulness_itemslot_perk2") { rows.push("skill_wits_resourcefulness_itemslot_perk2".into()); }
        let mut t = d.tags[i].clone();
        set_buff_rows(&mut d.p, &mut t, &rows, &pool)?;
        d.tags[i] = t;
        let (p, b) = d.finish()?;
        out.insert(p, b);
    }

    // every other skill: no knowledge (base 8 keep theirs)
    for path in paks.names_under(SK) {
        if !path.ends_with(".uasset") || done.contains(&path.to_lowercase()) || out.contains_key(&path) { continue; }
        let rel = path.trim_start_matches(SK).trim_end_matches(".uasset").to_string();
        if BASE8.iter().any(|b| rel == format!("{CS}{b}Definition")) { continue; }
        let Ok(mut d) = Def::load(&paks, &rel) else { continue };
        if d.knowledges().is_empty() { continue; }
        d.set_knowledges(&[], &pool)?;
        if d.last_star_to_base(&pool)? { one_star.push(d.stem()); }
        let (p, b) = d.finish()?;
        out.insert(p, b);
    }

    if one_star.len() != ONE_STAR_COUNT { return Err(format!("{} skills with one star, not {ONE_STAR_COUNT}: {one_star:?}", one_star.len())); }
    out.insert(TRAITS.into(), cap_for_everyone(&trait_red_talon_training(&paks.get(TRAITS)?)?, &one_star)?);
    out.insert(XP_TABLE.into(), first_star_for_one_xp(&paks.get(XP_TABLE)?)?);
    for b in BARRACKS { out.insert(b.to_string(), barracks_no_morale(&paks.get(b)?).map_err(e(b))?); }

    let mut files: Vec<(String, Vec<u8>)> = out.into_iter().collect();
    let meta = serde_json::json!({"author": "SoD2 Tuner", "display_name": "SoD2 Tuner Knowledge v3", "pak_name": "SoD2TunerKnowledge", "version": "3.0",
        "description": "16 survivors hold all knowledges once; Red Talon specializations; Red Talon Training trait; Spartan Barracks without morale penalty; specializations of the 5th skill have one star and give all at once"});
    files.push(("StateOfDecay2/metadata.json".into(), serde_json::to_vec_pretty(&meta).unwrap()));
    Ok(files)
}

/// New trait row "DLC2_RedTalon_Outsider_0" = Red Talon Training, cloned from Red Talon Contractor:
/// no debuff, no blacklist, no outsider/nickname tags, weight 0 (not rolled at random); opens 12 specializations.
pub fn trait_red_talon_training(d: &[u8]) -> Res<Vec<u8>> {
    let mut p = Pkg::new(d);
    let (_, _, end) = p.read_export(None).map_err(|x| x.to_string())?;
    let names = p.names().map_err(|x| x.to_string())?;
    let rd = |o: usize| i32::from_le_bytes(p.d[o..o + 4].try_into().unwrap());
    let count = rd(end + 4) as usize;
    let r = Reader::new(&p.d).map_err(|x| x.to_string())?;
    let mut q = end + 8;
    let mut src = None;
    for _ in 0..count {
        let rn = N(rd(q), rd(q + 4));
        let (tags, e2) = r.props(q + 8).map_err(|x| x.to_string())?;
        if names[rn.0 as usize] == "DLC2_RedTalon_Outsider" {
            if rn.1 == 0 { src = Some((rn, tags)); } else { return Err("Red Talon Training row exists already".into()); }
        }
        q = e2;
    }
    let rows_end = q;
    let (rn, mut tags) = src.ok_or("no DLC2_RedTalon_Outsider row")?;
    let imp = |p: &Pkg, s: &str| p.import_of(s).map_err(|x| x.to_string());
    // tags: drop outsider + nickname
    let drop: Vec<i32> = ["SurnameAsNickname_C", "RT_Outsider_C"].iter().filter_map(|s| p.import_of(s).ok()).collect();
    if let Some(t) = find_mut(&mut tags, &names, "Tags", 0) {
        let V::Raw(b) = &t.val else { return Err("Tags".into()) };
        let keep: Vec<Vec<u8>> = array_items(b, 4).into_iter().filter(|x| !drop.contains(&i32::from_le_bytes(x[..4].try_into().unwrap()))).collect();
        t.val = V::Raw(array_value(&keep));
    }
    tags.retain(|t| names[t.name.0 as usize] != "CharacterBuffs");
    if let Some(t) = find_mut(&mut tags, &names, "Weight", 0) { t.val = V::Raw(0f32.to_le_bytes().to_vec()); }
    for (prop, key, text) in [("DisplayName", "SoD2Tuner_RedTalonTraining_Name", "Red Talon Training"),
        ("Description", "SoD2Tuner_RedTalonTraining_Desc", "Red Talon shared their training with us. Opens all Red Talon specializations.")] {
        let t = find_mut(&mut tags, &names, prop, 0).ok_or(prop)?;
        let V::Raw(b) = &t.val else { return Err(prop.into()) };
        t.val = V::Raw(text_value(&text_ns(b), key, text));
    }
    let specs = ["DLC2_TrainingDefinition", "DLC2_VeterancyDefinition", "DLC2_HeroismDefinition", "DLC2_WarfightingDefinition",
        "RT_DemolitionsDefinition", "RT_HackingDefinition", "RT_GutPackingDefinition", "RT_FortificationsDefinition",
        "RT_ForagingDefinition", "RT_MobileOperationsDefinition", "RT_CombatMedicineDefinition", "RT_InfrastructureDefinition"];
    let ops = find_mut(&mut tags, &names, "SkillOperations", 0).ok_or("SkillOperations")?;
    let V::StructArray(_, els) = &mut ops.val else { return Err("SkillOperations is not a struct array".into()) };
    let first = els[0].clone();
    let mut new_els = vec![];
    for s in specs {
        let mut el = first.clone();
        let sk = find_mut(&mut el, &names, "Skill", 0).ok_or("Skill")?;
        sk.val = V::Raw(imp(&p, s)?.to_le_bytes().to_vec());
        new_els.push(el);
    }
    *els = new_els;
    let none = p.ni("None").map_err(|x| x.to_string())?;
    let mut row = vec![];
    row.extend(rn.0.to_le_bytes());
    row.extend(1i32.to_le_bytes());
    row.extend(sod2pak::props::write_props(&tags, none));
    p.splice(rows_end, 0, &row).map_err(|x| x.to_string())?;
    let c = end + 4;
    p.d[c..c + 4].copy_from_slice(&(count as i32 + 1).to_le_bytes());
    Ok(p.d)
}

/// The Traits rows: (start of the properties, end, name, tags).
fn trait_rows(p: &Pkg) -> Res<Vec<(usize, usize, N, Vec<Tag>)>> {
    let (_, _, end) = p.read_export(None).map_err(e("Traits"))?;
    let rd = |o: usize| i32::from_le_bytes(p.d[o..o + 4].try_into().unwrap());
    let r = Reader::new(&p.d).map_err(e("Traits"))?;
    let mut at = end + 8;
    let mut rows = vec![];
    for _ in 0..rd(end + 4) {
        let name = N(rd(at), rd(at + 4));
        let (tags, next) = r.props(at + 8).map_err(e("trait row"))?;
        rows.push((at + 8, next, name, tags));
        at = next;
    }
    Ok(rows)
}

/// The trait "Default" (every survivor has it) caps these skills at one star.
fn cap_for_everyone(d: &[u8], skills: &[String]) -> Res<Vec<u8>> {
    let mut p = Pkg::new(d);
    let names = p.names().map_err(e("Traits"))?;
    let rows = trait_rows(&p)?;
    let row = |id: &str| rows.iter().find(|r| r.2 .1 == 0 && names[r.2 .0 as usize] == id).ok_or(format!("no trait {id}"));
    // the list of a Red Talon recruit: [0] AddLevels 1, [1] CapLevels 1
    let mut list = find(&row("DLC2_RedTalon_Hacker")?.3, &names, "SkillModifications", 0).ok_or("no SkillModifications")?.clone();
    let V::StructArray(_, els) = &mut list.val else { return Err("SkillModifications is not a struct array".into()) };
    let cap = els.get(1).ok_or("no CapLevels element")?.clone();
    els.clear();
    for s in skills {
        let mut el = cap.clone();
        find_mut(&mut el, &names, "Skill", 0).ok_or("Skill")?.val = V::Raw(p.import_of(s).map_err(e(s))?.to_le_bytes().to_vec());
        els.push(el);
    }
    let (from, to, _, tags) = row("Default")?;
    let (from, to, mut tags) = (*from, *to, tags.clone());
    tags.retain(|t| nm(&names, t) != "SkillModifications");
    // the game writes the list right after SkillOperations
    let at = tags.iter().position(|t| nm(&names, t) == "SkillOperations").ok_or("Default: no SkillOperations")? + 1;
    tags.insert(at, list);
    let none = p.ni("None").map_err(e("None"))?;
    p.splice(from, to - from, &sod2pak::props::write_props(&tags, none)).map_err(e("Default"))?;
    Ok(p.d)
}

fn first_star_for_one_xp(d: &[u8]) -> Res<Vec<u8>> {
    let mut p = Pkg::new(d);
    let (off, mut tags, end) = p.read_export(None).map_err(e("XP table"))?;
    let names = p.names().map_err(e("XP table"))?;
    find_mut(&mut tags, &names, "Requirements", 1).ok_or("XP table: no star 1")?.val = V::Raw(1i32.to_le_bytes().to_vec());
    p.write_export(off, end, &tags).map_err(e("XP table"))?;
    Ok(p.d)
}

/// Spartan Barracks: the "Close Quarters" morale passive is taken off, the short text says beds only.
pub fn barracks_no_morale(d: &[u8]) -> Res<Vec<u8>> {
    let mut p = Pkg::new(d);
    let pen = p.import_of("Barracks_Passive_MoralePenalty_C").map_err(|x| x.to_string())?;
    let mut hit = false;
    for (_, _, _, ename) in p.exports().map_err(|x| x.to_string())? {
        let Ok((_, mut tags, end)) = p.read_export(Some(&ename)) else { continue };
        let names = p.names().map_err(|x| x.to_string())?;
        if !drop_passive(&mut tags, &names, pen) { continue; }
        set_brief(&mut tags, &names, "SoD2Tuner_Barracks_Brief", "Provides eight beds.");
        let (off2, _, end2) = p.read_export(Some(&ename)).map_err(|x| x.to_string())?;
        debug_assert_eq!(end, end2);
        p.write_export(off2, end2, &tags).map_err(|x| x.to_string())?;
        hit = true;
    }
    if !hit { return Err("no Passives with the morale penalty".into()); }
    Ok(p.d)
}

/// Take the import `passive` out of the Passives list; false when it is not there.
fn drop_passive(tags: &mut [Tag], names: &[String], passive: i32) -> bool {
    let Some(t) = find_mut(tags, names, "Passives", 0) else { return false };
    let V::Raw(b) = &t.val else { return false };
    let items = array_items(b, 4);
    let keep: Vec<Vec<u8>> = items.iter().filter(|x| i32::from_le_bytes(x[..4].try_into().unwrap()) != passive).cloned().collect();
    if keep.len() == items.len() { return false; }
    t.val = V::Raw(array_value(&keep));
    true
}

/// Replace DisplayInfo.BriefDescription, when the export has one.
fn set_brief(tags: &mut [Tag], names: &[String], key: &str, text: &str) {
    let Some(di) = find_mut(tags, names, "DisplayInfo", 0) else { return };
    let V::Struct(inner) = &mut di.val else { return };
    let Some(bd) = find_mut(inner, names, "BriefDescription", 0) else { return };
    let V::Raw(b) = &bd.val else { return };
    bd.val = V::Raw(text_value(&text_ns(b), key, text));
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
