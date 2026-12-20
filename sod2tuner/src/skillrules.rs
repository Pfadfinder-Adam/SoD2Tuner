//! Skill rules of the game, read from the Traits table: what a trait does with skills and how far a skill can grow.
//! Pure functions, no files and no window.

/// Stars a skill can have when no trait caps it.
pub const TOP_LEVEL: i32 = 7;

/// `ECharacterSkillOp` of the game.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SkillOp {
    /// the survivor has the skill
    Grant,
    /// the specialization is offered when the base skill is full
    Open,
    /// the specialization is never offered
    Block,
    /// every specialization of the base skill is offered
    OpenAll,
}

impl SkillOp {
    fn parse(word: &str) -> Option<SkillOp> {
        match word.rsplit("::").next().unwrap_or(word) {
            "GrantSkill" => Some(SkillOp::Grant),
            "AddSpecialization" => Some(SkillOp::Open),
            "BlacklistSpecialization" => Some(SkillOp::Block),
            "UnlockAllSpecializationsOfBase" => Some(SkillOp::OpenAll),
            _ => None,
        }
    }
}

/// One element of a trait's `SkillOperations`; `skill` is the asset name ("RT_HackingDefinition").
#[derive(Default, Clone, PartialEq, Debug)]
pub struct SkillLink {
    pub op: Option<SkillOp>,
    pub skill: String,
}

/// One element of a trait's `SkillModifications`.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct SkillMod {
    cap: bool,
    skill: String,
    levels: i32,
}

/// What one trait does with skills.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct TraitSkills {
    links: Vec<SkillLink>,
    mods: Vec<SkillMod>,
}

/// "SkillOperations[3].Skill" -> (3, "Skill") for `list` = "SkillOperations".
fn element<'a>(field: &'a str, list: &str) -> Option<(usize, &'a str)> {
    let (index, name) = field.strip_prefix(list)?.strip_prefix('[')?.split_once("].")?;
    Some((index.parse().ok()?, name))
}

/// The element `i` of a list whose elements come in order.
fn slot<T: Default>(list: &mut Vec<T>, i: usize) -> Option<&mut T> {
    if i == list.len() {
        list.push(T::default());
    }
    list.get_mut(i)
}

impl TraitSkills {
    /// Take one property of the trait row; fields that are not about skills are ignored.
    pub fn take(&mut self, field: &str, value: &str) {
        if let Some((i, name)) = element(field, "SkillOperations") {
            let Some(link) = slot(&mut self.links, i) else { return };
            match name {
                "Operation" => link.op = SkillOp::parse(value),
                "Skill" => link.skill = value.to_string(),
                _ => {}
            }
        } else if let Some((i, name)) = element(field, "SkillModifications") {
            let Some(m) = slot(&mut self.mods, i) else { return };
            match name {
                "Modification" => m.cap = value.ends_with("CapLevels"),
                "Skill" => m.skill = value.to_string(),
                "Levels" => m.levels = value.parse().unwrap_or(0),
                _ => {}
            }
        }
    }

    /// Asset names of the skills the trait uses with this operation.
    pub fn with(&self, op: SkillOp) -> impl Iterator<Item = &str> {
        self.links.iter().filter(move |l| l.op == Some(op)).map(|l| l.skill.as_str())
    }

    /// The cap the trait puts on a skill.
    pub fn cap_of(&self, asset_name: &str) -> Option<i32> {
        let caps = self.mods.iter().filter(|m| m.cap && m.skill.eq_ignore_ascii_case(asset_name));
        caps.map(|m| m.levels).min()
    }
}

/// How many stars the skill can have: the lowest cap of the survivor's traits, 7 without a cap
/// (exe build 16535856: 0x1401d7b70 takes the lowest cap, 0x1401b9d30 cuts the level down to it).
/// A specialization is offered only at 7 of 7 (0x1401aeb00).
/// A skill that gains no XP stays at one star: every hobby in the game data.
pub fn max_level<'a>(asset_name: &str, gains_xp: bool, traits: impl Iterator<Item = &'a TraitSkills>) -> i32 {
    if !gains_xp {
        return 1;
    }
    let lowest = traits.filter_map(|t| t.cap_of(asset_name)).min();
    lowest.unwrap_or(TOP_LEVEL).clamp(1, TOP_LEVEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trait_of(rows: &[(&str, &str)]) -> TraitSkills {
        let mut t = TraitSkills::default();
        for (field, value) in rows {
            t.take(field, value);
        }
        t
    }

    /// DLC2_RedTalon_Hacker as it is in the game file.
    fn hacker() -> TraitSkills {
        trait_of(&[
            ("SkillOperations[0].Operation", "ECharacterSkillOp::GrantSkill"),
            ("SkillOperations[0].Skill", "RT_HackingDefinition"),
            ("SkillModifications[0].Modification", "ECharacterSkillMod::AddLevels"),
            ("SkillModifications[0].Skill", "RT_HackingDefinition"),
            ("SkillModifications[0].Levels", "1"),
            ("SkillModifications[1].Modification", "ECharacterSkillMod::CapLevels"),
            ("SkillModifications[1].Skill", "RT_HackingDefinition"),
            ("SkillModifications[1].Levels", "1"),
        ])
    }

    #[test]
    fn opened_and_blocked_specializations_are_not_granted() {
        let t = trait_of(&[
            ("SkillOperations[0].Operation", "ECharacterSkillOp::AddSpecialization"),
            ("SkillOperations[0].Skill", "DLC2_TrainingDefinition"),
            ("SkillOperations[1].Operation", "ECharacterSkillOp::BlacklistSpecialization"),
            ("SkillOperations[1].Skill", "StealthDefinition"),
        ]);
        assert_eq!(t.with(SkillOp::Grant).count(), 0);
        assert_eq!(t.with(SkillOp::Open).collect::<Vec<_>>(), ["DLC2_TrainingDefinition"]);
        assert_eq!(t.with(SkillOp::Block).collect::<Vec<_>>(), ["StealthDefinition"]);
    }

    #[test]
    fn a_granted_skill_is_granted() {
        assert_eq!(hacker().with(SkillOp::Grant).collect::<Vec<_>>(), ["RT_HackingDefinition"]);
    }

    #[test]
    fn a_red_talon_recruit_has_one_star() {
        assert_eq!(max_level("rt_hackingdefinition", true, [hacker()].iter()), 1);
    }

    #[test]
    fn add_levels_is_not_a_cap() {
        let t = trait_of(&[
            ("SkillModifications[0].Modification", "ECharacterSkillMod::AddLevels"),
            ("SkillModifications[0].Skill", "CookingDefinition"),
            ("SkillModifications[0].Levels", "3"),
        ]);
        assert_eq!(max_level("CookingDefinition", true, [t].iter()), TOP_LEVEL);
    }

    #[test]
    fn a_cap_holds_only_for_its_own_skill() {
        assert_eq!(max_level("CookingDefinition", true, [hacker()].iter()), TOP_LEVEL);
    }

    #[test]
    fn a_hobby_without_xp_has_one_star() {
        assert_eq!(max_level("LawDefinition", false, [].iter()), 1);
    }
}
