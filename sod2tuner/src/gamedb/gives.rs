//! What a passive gives and under which condition. A facility gives what its passives give.
use super::load::text_at;
use super::*;

const ROOT: &str = "stateofdecay2/content/gamesystems/facility/";

/// One passive of the game, as the game shows it.
#[derive(Default, Clone, Debug)]
pub struct Gives {
    pub name: String, pub icon: String, pub desc: String,
    /// the effect in the words of the game; empty = only the buffs below
    pub text: String,
    /// the game itself does not show it
    pub hidden: bool,
    needs: Vec<Need>,
    levels: Vec<Level>,
}
#[derive(Default, Clone, Debug)]
struct Level { needs: Vec<Need>, buffs: Vec<(Table, String)> }
#[derive(Clone, Copy, Debug, PartialEq)]
enum Table { Everyone, Community, Place }
#[derive(Clone, Debug, PartialEq)]
enum Need { Water, Power, Supply(String), Facility(String), Stat }

impl Need {
    fn read(field: &str, v: &Val) -> Option<Need> {
        let text = txt(v);
        match field {
            "bRequiresWater" if text == "true" => Some(Need::Water),
            "bRequiresPower" if text == "true" => Some(Need::Power),
            "CommunityResourceSupplyNotEmpty" => Some(short_enum(&text)).filter(|s| s != "Count").map(Need::Supply),
            f if f.starts_with("FacilityRequirement.Facilities[") => Some(Need::Facility(text)),
            f if f.starts_with("CommunityStatValueRequirements[") && f.ends_with(".StatType") => Some(Need::Stat),
            _ => None,
        }
    }
    fn label(&self, db: &Db) -> String {
        let t = crate::i18n::t;
        match self {
            Need::Water => t("нужна вода").into(),
            Need::Power => t("нужно электричество").into(),
            Need::Supply(s) => match s.as_str() {
                "Ammo" => t("нужны патроны на складе"), "Fuel" => t("нужно топливо на складе"), "Meds" => t("нужны медикаменты на складе"),
                "Influence" => t("нужно влияние"), _ => t("нужно условие игры"),
            }.into(),
            Need::Facility(c) => db.facilities.get(&c.to_lowercase()).map_or(String::new(), |f| f.title()),
            Need::Stat => t("нужно условие игры").into(),
        }
    }
}

impl Gives {
    fn read(props: &[Prop]) -> Gives {
        let mut g = Gives { name: text_at(props, ".DisplayInfo.DisplayName"), icon: text_at(props, ".DisplayInfo.Icon"), desc: text_at(props, ".DisplayInfo.Description"), text: text_at(props, ".DisplayInfo.EffectTextOverride"), ..Default::default() };
        // notes of the developers, the game never shows them
        if g.desc.starts_with("DNL") || g.desc.to_lowercase().starts_with("deprecated") { g.desc.clear(); }
        g.hidden = text_at(props, ".DisplayInfo.bHiddenInFacilityPanelUI") == "true";
        for p in props {
            let field = p.path.split_once("_C.").map_or("", |x| x.1);
            if let Some(n) = field.strip_prefix("ActivationRequirements.").and_then(|f| Need::read(f, &p.val)) { if !g.needs.contains(&n) { g.needs.push(n); } }
            let tables = [("CharacterBuffLevels[", Table::Everyone), ("CommunityBuffLevels[", Table::Community), ("FacilitySlotBuffLevels[", Table::Place)];
            if let Some((rest, table)) = tables.iter().find_map(|(start, t)| field.strip_prefix(start).map(|r| (r, *t))) { g.level(rest, table, &p.val); }
        }
        g
    }

    /// "1].CommunityBuffs[0]" or "1].RequirementsForTheseValues.bRequiresWater"
    fn level(&mut self, rest: &str, table: Table, v: &Val) {
        let Some((n, field)) = rest.split_once("].") else { return };
        let Ok(n) = n.parse::<usize>() else { return };
        if self.levels.len() <= n { self.levels.resize_with(n + 1, Level::default); }
        if let Some(need) = field.strip_prefix("RequirementsForTheseValues.").and_then(|f| Need::read(f, v)) {
            if !self.levels[n].needs.contains(&need) { self.levels[n].needs.push(need); }
        } else if field.contains("Buffs[") { self.levels[n].buffs.push((table, txt(v))); }
    }

    /// Effects with true = good for the player. A level that depends on a hidden number of the community is left out.
    pub fn effects(&self, db: &Db) -> Vec<(String, bool)> {
        let mut v = vec![];
        for l in self.levels.iter().filter(|l| !l.needs.contains(&Need::Stat)) {
            for (table, row) in &l.buffs {
                let Some((text, good)) = (match table { Table::Everyone => db.effect(&db.char_buffs, row), Table::Community => db.effect(&db.comm_buffs, row), Table::Place => db.effect(&db.slot_buffs, row) }) else { continue };
                let text = if *table == Table::Everyone { format!("{}: {text}", crate::i18n::t("Всем")) } else { text };
                let needs = needs_text(&l.needs, db);
                let line = (if needs.is_empty() { text } else { format!("{text} ({needs})") }, good);
                if !v.contains(&line) { v.push(line); }
            }
        }
        if self.text.is_empty() || self.text.contains("DEPRECATED") { return v; }
        let good = if v.is_empty() { !self.text.starts_with('-') } else { v.iter().all(|x| x.1) };
        vec![(with_numbers_of(&self.text, &clean(&self.text)), good)]
    }
    /// what it needs to work; empty = always on
    pub fn needs(&self, db: &Db) -> String { needs_text(&self.needs, db) }
    /// the game shows it and it has a real name
    pub fn is_shown(&self) -> bool { !self.hidden && !self.name.is_empty() && !self.name.contains("DEPRECATED") }
}
/// Facilities are one condition: any of them is enough.
fn needs_text(n: &[Need], db: &Db) -> String {
    let (fac, other): (Vec<&Need>, Vec<&Need>) = n.iter().partition(|n| matches!(n, Need::Facility(_)));
    let mut v: Vec<String> = other.iter().map(|n| n.label(db)).collect();
    let mut names: Vec<String> = fac.iter().map(|n| n.label(db)).filter(|s| !s.is_empty()).collect();
    names.sort();
    names.dedup();
    if !names.is_empty() { v.push(crate::i18n::f("нужна постройка: {}", &[&names.join(crate::i18n::t(" или "))])); }
    v.join(", ")
}

fn short(class: &str) -> String { class.rsplit('.').next().unwrap_or(class).to_lowercase() }

impl Db {
    /// Passives of all facilities and all passives a slot can have. `names` = all files of the game.
    pub(super) fn load_gives(&mut self, names: &[String]) {
        let files: HashMap<&str, &String> = names.iter().filter(|n| n.starts_with(ROOT) && n.ends_with(".uasset")).map(|n| (n.rsplit('/').next().unwrap_or("").trim_end_matches(".uasset"), n)).collect();
        let mut wanted: Vec<String> = self.passives.keys().map(|k| short(k)).collect();
        for class in self.facilities.values().map(|f| f.class.clone()).collect::<Vec<_>>() {
            let own: Vec<String> = self.props_of(&Db::obj_to_pak(&class)).iter().filter(|p| p.path.starts_with("Default__") && p.path.contains("_C.Passives[")).map(|p| short(&txt(&p.val))).collect();
            wanted.extend(own.iter().cloned());
            self.fac_passives.insert(class.to_lowercase(), own);
        }
        for w in wanted {
            if self.gives.contains_key(&w) { continue; }
            let Some(f) = files.get(w.trim_end_matches("_c")) else { continue };
            let props: Vec<Prop> = self.props_of(f).into_iter().filter(|p| p.path.starts_with("Default__")).collect();
            self.gives.insert(w, Gives::read(&props));
        }
    }
    /// what a facility gives, in the order of the game
    pub fn facility_gives(&self, class: &str) -> Vec<&Gives> {
        self.fac_passives.get(&class.to_lowercase()).into_iter().flatten().filter_map(|p| self.gives.get(p)).filter(|g| g.is_shown()).collect()
    }
    pub fn passive_gives(&self, class: &str) -> Option<&Gives> { self.gives.get(&short(class)) }
}
