//! Reads the game data from the paks, one function per kind. The order of the steps counts: texts are remembered as
//! they are read, and the first Russian text of two for the same English one wins.
use super::*;

const SKILLS: &str = "stateofdecay2/content/gamesystems/skills/";
const ITEMS: &str = "stateofdecay2/content/items/";
const FACILITIES: &str = "stateofdecay2/content/gamesystems/facility/facilitytypes/";
const MODTYPES: &str = "stateofdecay2/content/gamesystems/facility/facilitymodtypes/";
const VEHICLES: &str = "stateofdecay2/content/art/driveables/";

/// The default values of one class asset.
struct Class {
    /// "FacilityMod_X_C"
    name: String,
    /// "/Game/.../FacilityMod_X.FacilityMod_X_C", in the case the game writes it
    path: String,
    props: Vec<Prop>,
}

/// Parent classes read so far: package -> default values and the next parent.
type Parents = HashMap<String, (Vec<Prop>, Option<String>)>;

/// "a/b/File.uasset" -> "File.uasset"
fn file_name(f: &str) -> &str { f.rsplit('/').next().unwrap_or("") }
/// "EFacilityType::Beds" -> "Beds"
fn enum_text(p: &Prop) -> String { short_enum(&txt(&p.val)) }
/// text of the property whose path ends with `end`; empty when there is none
pub(super) fn text_at(props: &[Prop], end: &str) -> String { props.iter().find(|p| p.path.ends_with(end)).map(|p| txt(&p.val)).unwrap_or_default() }
/// "...DataTable.[Row].Field" -> (row, field)
fn table_cell(path: &str) -> Option<(&str, &str)> { path.split("DataTable.[").nth(1)?.split_once("].") }

impl Item {
    /// one default value of a class: name, text, pictures, stack size
    fn take(&mut self, p: &Prop) {
        let is = |end: &str| p.path.ends_with(end);
        if is(".DisplayInfo.DisplayName") { self.name = txt(&p.val) }
        else if is(".DisplayInfo.DisplayDescription") { self.desc = txt(&p.val) }
        else if is(".DisplayInfo.IconFills") { self.fills = txt(&p.val) }
        else if is(".DisplayInfo.IconLines") { self.lines = txt(&p.val) }
        else if let (true, Val::I32(n)) = (is(".StackingInfo.MaxStackCount"), &p.val) { self.max_stack = *n }
    }

    /// values this item does not set itself
    fn fill_from(&mut self, up: Item) {
        for (own, new) in [(&mut self.name, up.name), (&mut self.desc, up.desc), (&mut self.fills, up.fills), (&mut self.lines, up.lines)] {
            if own.is_empty() { *own = new; }
        }
        if self.max_stack == 0 { self.max_stack = up.max_stack; }
    }
}

impl Db {
    pub fn load(game_paks: &str) -> Result<Db, String> {
        let mut db = Db::default();
        sod2pak::uasset::TEXT_KEYS.with(|k| k.set(true));
        db.open_paks(game_paks)?;
        let mut names: Vec<String> = db.files.keys().cloned().collect();
        // one order for every start: the first of two translations of the same text wins
        names.sort();
        let dir = |d: &'static str| names.iter().map(String::as_str).filter(move |n| n.starts_with(d) && n.ends_with(".uasset"));
        db.load_buffs();
        db.load_stats();
        for f in dir(SKILLS) { db.load_skill(f); }
        db.load_traits();
        let mut parents = Parents::new();
        for f in dir(ITEMS) { db.load_item(f, &mut parents); }
        for f in dir(FACILITIES) { db.load_facility(f); }
        for f in dir(MODTYPES) { db.load_modtype(f); }
        for f in dir(FACILITIES).filter(|f| file_name(f).contains("passive")) { db.load_passive(f); }
        db.load_gives(&names);
        for f in dir(VEHICLES).filter(|f| f.ends_with("_def.uasset")) { db.load_vehicle(f); }
        sod2pak::uasset::TEXT_KEYS.with(|k| k.set(false));
        db.load_russian();
        Ok(db)
    }

    fn open_paks(&mut self, game_paks: &str) -> Result<(), String> {
        let files = fs::read_dir(game_paks).map_err(|e| e.to_string())?;
        let mut list: Vec<PathBuf> = files.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "pak")).collect();
        list.sort();
        // the knowledge mod adds a trait (Red Talon Training) and renames skills: read it last, so it wins
        if let Ok(la) = std::env::var("LOCALAPPDATA") {
            let k = PathBuf::from(la).join("StateOfDecay2/Saved/Paks/906-SoD2TunerKnowledge_P.pak");
            if k.exists() { list.push(k); }
        }
        for p in list {
            let mut f = fs::File::open(&p).map_err(|e| e.to_string())?;
            let Ok((_, es)) = sod2pak::index(&mut f) else { continue };
            let pi = self.paks.len();
            for (ei, e) in es.iter().enumerate() { self.files.insert(e.name.to_lowercase(), (pi, ei)); }
            self.paks.push((p, es));
        }
        Ok(())
    }

    /// None when the asset cannot be read or holds no class.
    fn class(&self, f: &str) -> Option<Class> {
        let mut props = parse(&self.read(f)?).ok()?;
        props.retain(|p| p.path.starts_with("Default__"));
        let name = props.first()?.path.split(':').next()?.trim_start_matches("Default__").to_string();
        let &(pi, ei) = self.files.get(f)?;
        let pkg = self.paks[pi].1[ei].name.trim_start_matches("StateOfDecay2/Content/").trim_end_matches(".uasset");
        Some(Class { path: format!("/Game/{pkg}.{name}"), name, props })
    }

    fn load_buffs(&mut self) {
        self.char_buffs = self.buff_table("CharacterBuffs", "");
        self.comm_buffs = self.buff_table("CommunityStatBuffsData", "");
        self.slot_buffs = self.buff_table("FacilitySlotBuffs", "fs:");
    }

    fn buff_table(&self, table: &str, stat_prefix: &str) -> HashMap<String, Buff> {
        let mut rows: HashMap<String, Buff> = HashMap::new();
        for p in self.props_of(&format!("StateOfDecay2/Content/GameSystems/Buff/{table}.uasset")) {
            let Some((row, field)) = table_cell(&p.path) else { continue };
            let b = rows.entry(row.to_lowercase()).or_default();
            match (field, &p.val) {
                ("StatType", _) => b.stat = format!("{stat_prefix}{}", enum_text(&p)),
                ("Value", Val::F32(v)) => b.value = *v,
                _ => {}
            }
        }
        rows
    }

    /// Display names of the stats, and which ones the game shows as bad or hides.
    fn load_stats(&mut self) {
        #[derive(Default)]
        struct Row { name: String, stat: String, formatter: String }
        let mut rows: BTreeMap<(&str, u32), Row> = BTreeMap::new();
        for p in self.props_of("StateOfDecay2/Content/GameSystems/Buff/BuffResourceManagerBp.uasset") {
            for (k, pre) in [("FormattableCharacterStatBuffs", ""), ("FormattableCommunityStatBuffs", ""), ("FormattableFacilitySlotStatBuffs", "fs:")] {
                let Some(i) = p.path.find(k) else { continue };
                let Some((key, field)) = p.path[i..].split_once('.') else { continue };
                let number = key.split_once('#').and_then(|(_, n)| n.parse().ok()).unwrap_or(0);
                let row = rows.entry((k, number)).or_default();
                match field {
                    "StatName" => row.name = txt(&p.val),
                    "EnumName" => row.stat = format!("{pre}{}", enum_text(&p)),
                    "Formatter" => row.formatter = txt(&p.val),
                    _ => {}
                }
            }
        }
        let mut bad: HashMap<String, bool> = HashMap::new();
        for r in rows.values().filter(|r| !r.formatter.is_empty()) {
            bad.entry(r.formatter.clone()).or_insert_with(|| self.is_inverted(&r.formatter));
        }
        // the game file labels three later rows with the stat of an earlier one (#245 "Trade Influence Sell Price"
        // says CommunityMorale, as #231 "Community Morale" does): the first row of a stat is the right one
        let mut seen = std::collections::HashSet::new();
        for r in rows.into_values().filter(|r| !r.stat.is_empty()) {
            if !seen.insert(r.stat.clone()) { continue; }
            if bad.get(&r.formatter).copied().unwrap_or(false) { self.stat_bad.insert(r.stat.clone()); }
            if r.formatter.contains("_HideStat_") { self.stat_hidden.insert(r.stat.clone()); }
            if !r.name.is_empty() && r.name != "N/A" { self.stat_names.insert(r.stat, r.name); }
        }
    }

    /// red/green as the game: formatter asset flag bInvertPolarityHighlights (child assets may inherit it: then the name says it)
    fn is_inverted(&self, formatter: &str) -> bool {
        let f = format!("StateOfDecay2/Content/GameSystems/Buff/StatBuffFormatters/{}.uasset", formatter.trim_end_matches("_C"));
        let flag = self.props_of(&f).iter().find(|p| p.path.ends_with(".bInvertPolarityHighlights")).map(|p| matches!(p.val, Val::Bool(true)));
        flag.unwrap_or(formatter.contains("Invert") && !formatter.contains("NoInverted"))
    }

    fn load_skill(&mut self, f: &str) {
        let mut s = Skill { asset: f.to_string(), benefits: vec![vec![]; 8], buffs: vec![vec![]; 8], cbuffs: vec![vec![]; 8], ebuffs: vec![vec![]; 8], ..Default::default() };
        for p in self.props_of(f) {
            if let Some((_, field)) = p.path.split_once("CharacterSkillDefinition.") { s.take(field, txt(&p.val)); }
        }
        if !s.id.is_empty() { self.skills.insert(s.id.clone(), s); }
    }

    fn load_traits(&mut self) {
        for p in self.props_of("StateOfDecay2/Content/GameSystems/Traits/Traits.uasset") {
            let Some((row, field)) = table_cell(&p.path) else { continue };
            let t = self.traits.entry(row.to_string()).or_insert_with(|| Trait { id: row.to_string(), ..Default::default() });
            let v = txt(&p.val);
            if field == "DisplayName" { t.name = v }
            else if field == "Description" { t.desc = v }
            else if field.starts_with("CharacterBuffs[") && field.ends_with(".Name") { t.cbuffs.push(v) }
            else if field.starts_with("CommunityBuffs[") { t.mbuffs.push(v) }
            else if field.starts_with("Tags[") { t.tags.push(v) }
            else { t.skills.take(field, &v) }
        }
    }

    /// default values and parent of a class asset; empty when it cannot be read
    fn with_parent(&self, pak_path: &str) -> (Vec<Prop>, Option<String>) {
        let Some(d) = self.read(pak_path) else { return Default::default() };
        let mut props = parse(&d).unwrap_or_default();
        props.retain(|p| p.path.starts_with("Default__"));
        let name = props.first().and_then(|p| p.path.split(':').next()).map(|n| n.trim_start_matches("Default__").to_string());
        let up = name.and_then(|n| sod2pak::uasset::parent(&d, &n).ok().flatten());
        (props, up)
    }

    /// A class file holds only what differs from its parent: take the rest (name, picture, stack) from the parents.
    fn inherit(&self, it: &mut Item, f: &str, parents: &mut Parents) {
        let mut next = self.with_parent(f).1;
        for _ in 0..8 {
            let Some(up) = next else { return };
            let (props, above) = parents.entry(up.clone()).or_insert_with(|| self.with_parent(&Db::obj_to_pak(&up)));
            let mut base = Item::default();
            for p in props.iter() { base.take(p); }
            it.fill_from(base);
            next = above.clone();
        }
    }

    fn load_item(&mut self, f: &str, parents: &mut Parents) {
        let Some(cat) = item_category(f) else { return };
        let Some(c) = self.class(f) else { return };
        let mut it = Item { class: c.path, cat: cat.into(), ..Default::default() };
        for p in &c.props {
            let v = txt(&p.val);
            let is = |end: &str| p.path.ends_with(end);
            it.take(p);
            if is(".Mod") { it.modt = v }
            else if is(".OutfitItemID") { it.outfit = v }
            else if is(".CatalogID") { it.catalog = v }
        }
        self.inherit(&mut it, f, parents);
        it.max_stack = it.max_stack.max(1);
        self.items.insert(it.class.to_lowercase(), it);
    }

    /// Every class under FacilityTypes that has a FacilityType (actions and passives have none).
    fn load_facility(&mut self, f: &str) {
        if is_part_of_facility(f) { return; }
        let Some(c) = self.class(f) else { return };
        let mut fc = Fac { class: c.path, ..Default::default() };
        for p in &c.props {
            let is = |end: &str| p.path.ends_with(end);
            if is(".DisplayInfo.DisplayName") { fc.name = txt(&p.val) }
            else if is(".DisplayInfo.BriefDescription") { fc.brief = txt(&p.val) }
            else if is(".DisplayInfo.Icon") { fc.icon = txt(&p.val) }
            else if is(".DisplayInfo.OutpostLevelName") { fc.level = txt(&p.val) }
            else if is(".FacilityType") { fc.ftype = enum_text(p) }
        }
        let nothing_known = fc.ftype.is_empty() && fc.brief.is_empty() && !f.contains("/legacyboons/");
        if fc.name.is_empty() || fc.name.contains("DEPRECATED") || nothing_known { return; }
        // family = folder under FacilityTypes; for mixed folders (built-ins, DLC rewards, outposts) the own folder
        let rel = f.trim_start_matches(FACILITIES);
        let top = rel.split('/').next().unwrap_or("");
        let mixed = ["built-in-onlys", "daybreak", "specialoutposts"].contains(&top);
        fc.fam = if mixed { rel.rsplit_once('/').map_or(rel, |x| x.0) } else { top }.to_string();
        self.facilities.insert(fc.class.to_lowercase(), fc);
    }

    /// What a mod item installs (save field Mods) and the facility type it needs.
    fn load_modtype(&mut self, f: &str) {
        if is_part_of_facility(f) { return; }
        let Some(c) = self.class(f) else { return };
        let own = c.props.iter().filter(|p| p.path.ends_with(".RequiredFacilityType")).map(enum_text).last().unwrap_or_default();
        let req = if own.is_empty() { self.type_by_folder(f) } else { own };
        let desc = text_at(&c.props, ".DisplayInfo.Description");
        let effect = self.mod_effect(f, &c.props);
        self.modtypes.insert(c.name.to_lowercase(), ModType { class: c.path, req, desc, effect });
    }

    /// The effect line the game shows when you install the mod: it is in the install action, in the folder of the mod.
    fn mod_effect(&self, f: &str, props: &[Prop]) -> String {
        let action = text_at(props, ".InstallAction").to_lowercase();
        let folder = f.rsplit_once('/').map_or("", |x| x.0);
        let file = format!("{folder}/{}.uasset", action.trim_end_matches("_c"));
        self.class(&file).map(|a| text_at(&a.props, ".DisplayInfo.EffectsOverrideText")).filter(|e| !e.contains("DEPRECATED")).unwrap_or_default()
    }

    /// The type is not set in the asset (inherited): the folder "<Type>Types" names the facility type.
    fn type_by_folder(&self, f: &str) -> String {
        let folder = f.trim_start_matches(MODTYPES).split('/').next().unwrap_or("");
        match folder.strip_suffix("types") {
            None | Some("skillprovider") => String::new(),
            Some("sleeping") => "Beds".into(),
            Some(x) => self.facilities.values().map(|f| &f.ftype).find(|y| y.eq_ignore_ascii_case(x)).cloned().unwrap_or_default(),
        }
    }

    /// Slot passives (save HomsiteStateSave.HomesiteSlots[].SlotPassive).
    fn load_passive(&mut self, f: &str) {
        let Some(c) = self.class(f) else { return };
        let mut pv = Passive { class: c.path, ..Default::default() };
        for p in &c.props {
            let has = |a: &str, b: &str| p.path.contains(a) && p.path.contains(b);
            if p.path.ends_with(".DisplayInfo.DisplayName") { pv.name = txt(&p.val) }
            else if p.path.ends_with(".DisplayInfo.Description") { pv.desc = txt(&p.val) }
            else if has(".CommunityBuffLevels[", "].CommunityBuffs[") { pv.cbuffs.push(txt(&p.val)) }
            else if has(".FacilitySlotBuffLevels[", "].FacilitySlotBuffs[") { pv.sbuffs.push(txt(&p.val)) }
        }
        if pv.name.is_empty() { return; }
        pv.fam = f.trim_start_matches(FACILITIES).rsplit_once('/').map_or("", |x| x.0).to_string();
        self.passives.insert(pv.class.to_lowercase(), pv);
    }

    /// Display name, type and trunk size from the *_Def asset in each vehicle folder.
    fn load_vehicle(&mut self, f: &str) {
        let (mut name, mut kind, mut trunk) = (String::new(), String::new(), 0);
        for p in self.props_of(f) {
            if p.path.ends_with(".DisplayInfo.DisplayName") { name = txt(&p.val) }
            else if p.path.ends_with(".DisplayInfo.DisplayType") { kind = txt(&p.val) }
            else if let (true, Val::I32(x)) = (p.path.ends_with(".InventorySize"), &p.val) { trunk = *x }
        }
        if name.is_empty() { return; }
        let stem = f.trim_start_matches("stateofdecay2/content/").trim_end_matches("_def.uasset").replace("/vehicle_", "/");
        self.vehicles.insert(stem, (name, kind, trunk));
    }

    /// Russian for every text remembered above, from the game's own file.
    fn load_russian(&self) {
        let Some(d) = self.read("StateOfDecay2/Content/Localization/Game/ru-RU/Game.locres") else { return };
        let lr = read_locres(&d);
        let mut m = HashMap::new();
        for (ns, key, src) in SEEN.with(|v| v.take()) {
            if let Some(ru) = lr.get(&(ns, key)) { m.entry(src).or_insert(ru.clone()); }
        }
        let _ = RU.set(m);
    }
}

impl Skill {
    /// One property of the skill definition: "LevelBuffs#3[0].Name" belongs to level 3.
    fn take(&mut self, field: &str, v: String) {
        let lvl = || field.split_once('#').and_then(|(_, r)| r.split('.').next()).and_then(|n| n.parse().ok()).unwrap_or(0).min(7);
        match field.split(['#', '.', '[']).next().unwrap_or("") {
            "ID" => self.id = v,
            "DisplayName" => self.name = v,
            "Description" => self.desc = v,
            "Icon" => self.icon = v,
            "bIsCoreSkill" => self.core = v == "true",
            "SpecializationOf" => self.spec_of = v,
            "ExperienceGainStat" => self.levels = true,
            "BaseBenefitStrings" => self.benefits[0].push(v),
            "LevelBenefitStrings" => self.benefits[lvl()].push(v),
            "BaseBuffs" => self.buffs[0].push(v),
            "LevelBuffs" => self.buffs[lvl()].push(v),
            "BaseCommunityBuffs" => self.cbuffs[0].push(v),
            "LevelCommunityBuffs" => self.cbuffs[lvl()].push(v),
            "BaseEnclaveWideBuffs" => self.ebuffs[0].push(v),
            "LevelEnclaveWideBuffs" => self.ebuffs[lvl()].push(v),
            _ => {}
        }
    }
}

/// Actions, passives and recipes lie in the facility folders but are no facilities and no mods.
fn is_part_of_facility(f: &str) -> bool { ["action", "passive", "recipe"].iter().any(|k| file_name(f).contains(k)) }

/// Locker category by the folder under Items.
fn item_category(f: &str) -> Option<&'static str> {
    Some(match f.trim_start_matches(ITEMS).split('/').next()? {
        "ammo" => "Ammo",
        "backpackitems" => "Backpack",
        "closecombatitems" => "CloseCombat",
        "consumables" => "Consumable",
        "meleeweapons" => "MeleeWeapon",
        "miscellaneousitems" => "Miscellaneous",
        "rangedweapons" => "RangedWeapon",
        "mods" => "RangedWeaponMod",
        "facilitymoditems" => "FacilityMod",
        _ => return None,
    })
}
