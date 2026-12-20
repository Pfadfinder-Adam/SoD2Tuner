//! Bases of a map as the game shows them: name, text, what it costs to move in, free slots, facilities already there.
//! Source: DaytonMapList `Maps[n].Bases[]` and `RallyPoints[]` -> GameSystems/BaseManagement/<class>; the place is found by its `LocationTag`.
use super::*;

/// one base of the map
#[derive(Default, Clone)]
pub struct Home {
    pub name: Name, pub about: Name,
    /// influence and survivors needed to move in (0 = not needed)
    pub influence: i32, pub members: i32,
    /// free slots: large outdoor, small indoor, small outdoor
    pub free: [usize; 3],
    /// facilities already built, as "radioroom.radioroom_c"
    pub built: Vec<String>,
}

/// slot of a base: (size, shelter, facility already there)
#[derive(Default)]
struct Slot { large: bool, indoor: bool, built: Option<String> }

impl Home {
    fn read(ps: &[Prop]) -> Home {
        let mut h = Home::default();
        let mut slots: Vec<Slot> = vec![];
        for p in ps.iter().filter(|p| p.path.starts_with("Default__")) {
            let field = p.path.split_once("_C.").map_or("", |x| x.1);
            match field {
                "Requirements.CommunityResourceRequirement.Amount" => h.influence = num(&p.val) as i32,
                "Requirements.NumCommunityMembers" => h.members = num(&p.val) as i32,
                _ => {}
            }
            let Some((i, f)) = item(field, "FacilitySlotResources") else { continue };
            if slots.len() <= i { slots.resize_with(i + 1, Slot::default); }
            match f {
                "Size" => slots[i].large = text(&p.val).ends_with("Large"),
                "ShelterType" => slots[i].indoor = text(&p.val).ends_with("Indoor"),
                "Builtins[0].Facility" => slots[i].built = Some(text(&p.val).rsplit('/').next().unwrap_or("").to_lowercase()),
                _ => {}
            }
        }
        for s in slots {
            match s.built { Some(b) => h.built.push(b), None => h.free[if s.large { 0 } else if s.indoor { 1 } else { 2 }] += 1 }
        }
        h
    }
}

/// Bases of map number `at` of the list, by the lower-case tag of their place.
pub(super) fn read(list: &[Prop], at: usize, file: &dyn Fn(&str) -> Option<Vec<Prop>>, name: &dyn Fn(String, &str) -> Name) -> HashMap<String, Home> {
    let mut v = HashMap::new();
    for p in list.iter().filter(|p| item(&p.path, ".Maps").is_some_and(|(i, f)| i == at && (f.starts_with("Bases[") || f.starts_with("RallyPoints[")))) {
        let class = text(&p.val).trim_end_matches("_C");
        let Some(ps) = file(&format!("GameSystems/BaseManagement/{class}")) else { continue };
        let Some(tag) = location_tag(&ps) else { continue };
        let ns = format!("Dayton.BaseSettings.{class}");
        let mut h = Home::read(&ps);
        (h.name, h.about) = (name(ns.clone(), "Name"), name(ns, "Description"));
        v.insert(tag.to_lowercase(), h);
    }
    v
}

impl WorldMap {
    /// the base that stands on place `i`
    pub fn home(&self, i: usize) -> Option<&Home> { self.sites[i].tags.iter().find_map(|t| self.homes.get(&t.to_lowercase())) }
}
