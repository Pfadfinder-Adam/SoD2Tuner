//! Hundreds of random edits in a row: the save stays readable, no link breaks, and an edit that fails changes nothing.
use super::sample::*;
use super::*;
use sod2save::Save;

const EDITS: usize = 32;

/// xorshift: the same seed gives the same edits
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }
}

fn on_survivor(s: &mut Save, i: usize, act: Act, db: &Db) -> Result<(), String> {
    match survivors_mut(s).and_then(items_mut).and_then(|v| v.get_mut(i)) {
        Some(Val::Props(p)) => { apply(p, act, db); Ok(()) }
        _ => Err("no survivor".into()),
    }
}

/// One edit of the save. Numbers may point past the end of a list: such an edit has to fail or do nothing.
fn edit(s: &mut Save, db: &Db, d: &mut Dice, id: i32) -> Result<(), String> {
    let classes = [GUN, AMMO, FOOD, "/Game/Items/Consumables/Soda.Soda_C", "/Game/Items/Melee/Bat.Bat_C", "/Game/No.No_C"];
    let class = classes[d.roll(classes.len())];
    let people = survivors(s).map_or(0, |p| items(p).len());
    let (who, item, few, n) = (d.roll(people + 1), d.roll(20), d.roll(4), d.roll(50) as i32);
    let spot = HeartSpot { at: [n as f32 * 900.0, 0.0, 0.0], turn: [0.0; 3] };
    match d.roll(EDITS) {
        0 => set_count(s, item, n),
        1 => add_item(s, db, class),
        2 => dupe_slot(s, item),
        3 => gun_mod_edit(s, item, Some("/Game/Items/Mods/Scope.Scope_C"), None),
        4 => gun_mod_edit(s, item, None, Some(few)),
        5 => export_locker(s).and_then(|file| import_locker(s, &file)).map(drop),
        6 => export_survivor(s, who).and_then(|file| import_survivor(s, &file, id)).map(drop),
        7 => on_survivor(s, who, Act::Flags(n as u8), db),
        8 => on_survivor(s, who, Act::Cure, db),
        9 => on_survivor(s, who, Act::Level(few, n % 8), db),
        10 => on_survivor(s, who, Act::DelSkill(few), db),
        11 => on_survivor(s, who, Act::AddSkill(["Wits", "Fighting", "Medicine", "Cardio_Marathon"][few].into()), db),
        12 => on_survivor(s, who, Act::DelTrait(few), db),
        13 => on_survivor(s, who, Act::AddTrait(["Strong", "Chef", "Unknown", "Default"][few].into()), db),
        14 => set_rel(s, 0, [None, Some(5), Some(9), Some(77)][few], RELS[item % RELS.len()]).map(drop),
        15 => delete_enclave(s, 0, few),
        16 => { reveal_map(s); Ok(()) }
        17 => { reset_loot(s); Ok(()) }
        18 => delete_infestation(s, 0, few),
        19 => delete_heart(s, 0, few),
        20 => spawn_heart(s, 0, &[spot], n as u64),
        21 => { apply_base(s, BAct::Fac(few, "/Game/Fac/New.New_C".into())); Ok(()) }
        22 => { apply_base(s, BAct::AddMod(few, "/Game/M/A.A_C".into(), "/Game/M/T.T_C".into())); Ok(()) }
        23 => { apply_base(s, BAct::DelMod(few, 0)); Ok(()) }
        24 => { apply_base(s, BAct::Del(few)); Ok(()) }
        25 => { apply_base(s, BAct::Passive("LargeOutdoor_2".into(), "/Game/Fac/Workshop.Workshop_C".into(), "/Game/P/X.X_C".into())); Ok(()) }
        26 => { apply_base(s, BAct::Boon(few, "Trader".into())); Ok(()) }
        27 => vapply(s, db, VAct::Del(0, few)),
        28 => vapply(s, db, VAct::Fix(0, few)),
        29 => vapply(s, db, VAct::Count(0, item, n)),
        30 => vapply(s, db, VAct::Remove(0, few, 0)),
        _ => vapply(s, db, VAct::Add(0, few, class.into(), 3)),
    }
}

#[test]
fn random_edits_never_break_a_save() {
    let db = db();
    let (mut done, mut failed) = (0, 0);
    for seed in 1..=60u64 {
        let (mut s, mut d) = (save(), Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        for step in 0..40 {
            let before = s.body_bytes();
            let result = edit(&mut s, &db, &mut d, 1000 + step);
            if let Err(e) = &result { assert!(s.body_bytes() == before, "seed {seed} step {step}: \"{e}\" changed the save"); }
            if result.is_ok() { done += 1 } else { failed += 1 }
            assert_eq!(integrity::problems(&s), Vec::<String>::new(), "seed {seed} step {step}");
            s = Save::read(&s.write()).unwrap_or_else(|e| panic!("seed {seed} step {step}: {e}"));
        }
    }
    assert!(done > 1000 && failed > 100, "the test reaches both: {done} done, {failed} failed");
}
