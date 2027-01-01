//! A new plague heart.
use super::sample::save;
use super::*;

const AT: HeartSpot = HeartSpot { at: [9000.0, 9000.0, 50.0], turn: [0.0, 90.0, 0.0] };

#[test]
fn a_new_heart_goes_first_where_the_game_had_one() {
    let mut s = save();
    spawn_heart(&mut s, 0, &[AT], 3).unwrap();
    let h = hearts(&s).0;
    assert_eq!((h.len(), h[1].loc, h[1].health, h[1].awake), (2, [5000.0, 0.0, 100.0], 130.0, false));
    assert_ne!(h[0].guid, h[1].guid);
    assert!(h[1].guid != "0".repeat(32) && h[1].guid.len() == 32);
    assert!(integrity::problems(&s).is_empty());
}

#[test]
fn then_it_goes_to_a_place_from_the_game_files_and_never_on_another_heart() {
    let mut s = save();
    let near = HeartSpot { at: [100.0, 250.0, 0.0], turn: [0.0; 3] };
    spawn_heart(&mut s, 0, &[near, AT], 0).unwrap();
    spawn_heart(&mut s, 0, &[near, AT], 0).unwrap();
    assert_eq!(hearts(&s).0[2].loc, AT.at);
    let before = s.body_bytes();
    assert!(spawn_heart(&mut s, 0, &[near, AT], 0).is_err(), "no free place");
    assert!(spawn_heart(&mut s, 7, &[AT], 0).is_err(), "no such map");
    assert!(s.body_bytes() == before);
}

#[test]
fn a_new_heart_is_asleep_empty_and_turned() {
    let mut s = save();
    for _ in 0..2 { spawn_heart(&mut s, 0, &[AT], 8).unwrap(); }
    let list = get(map_saves(&s)[0], "PlagueNodeCollection").map(kids).and_then(|k| get(k, "PlagueNodes")).map(items).unwrap();
    let Val::Props(h) = &list[2] else { panic!() };
    assert_eq!(vec3(raw_of(h, "Rotation")), [0.0, 90.0, 0.0]);
    assert_eq!(sval(h, "PlagueNodeState"), "EPlagueNodeState::Dormant");
    assert_eq!([fval(h, "PlagueNodeAwareness"), fval(h, "ReinforcementCooldown"), fval(h, "PlagueAreaFactor")], [0.0, 0.0, 1.0]);
    assert_eq!(ival(h, "LifetimeInfestationsSpawned"), 0);
    assert!(matches!(get(h, "bPendingInitialInfestations").unwrap().head, sod2save::prop::Head::Bool(0)));
    assert!(items(get(h, "AllTriggeringEvents").unwrap()).is_empty());
    assert!(items(get(kids(get(h, "Inventory").unwrap()), "Slots").unwrap()).is_empty());
}

#[test]
fn a_map_without_a_live_heart_takes_the_built_in_sample() {
    let mut s = save();
    delete_heart(&mut s, 0, 0).unwrap();
    spawn_heart(&mut s, 0, &[AT], 1).unwrap();
    assert_eq!((hearts(&s).0.len(), hearts(&s).0[0].health), (1, 130.0));
    assert_eq!(sod2save::Save::read(&s.write()).unwrap().body_bytes(), s.body_bytes());
}
