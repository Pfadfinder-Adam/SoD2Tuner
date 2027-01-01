//! Every kind of broken link is found.
use super::integrity::{problems, worse};
use super::sample::save;
use super::*;

fn lib(s: &mut sod2save::Save) -> &mut Vec<Prop> { library_mut(s).unwrap() }
fn slot(s: &mut sod2save::Save, i: usize) -> &mut Vec<Prop> { if let Val::Props(p) = &mut items_mut(locker_slots_mut(s).unwrap()).unwrap()[i] { p } else { panic!() } }
fn broken(change: impl FnOnce(&mut sod2save::Save)) -> Vec<String> { let mut s = save(); change(&mut s); problems(&s) }

#[test]
fn a_good_save_has_no_problems() { assert!(problems(&save()).is_empty()); }

#[test]
fn a_slot_without_an_item() { assert!(!broken(|s| set_val(slot(s, 0), "Index", Val::I32(66))).is_empty()); }

#[test]
fn one_item_in_two_slots() { assert!(!broken(|s| set_val(slot(s, 0), "Index", Val::I32(2))).is_empty()); }

#[test]
fn an_item_list_that_does_not_fit_the_order() {
    assert!(!broken(|s| { items_mut(get_mut(lib(s), "ItemOrder").unwrap()).unwrap().pop(); }).is_empty());
    assert!(!broken(|s| { items_mut(get_mut(lib(s), "AmmoItemInstances").unwrap()).unwrap().pop(); }).is_empty());
}

#[test]
fn a_class_or_a_mod_or_ammo_that_is_not_there() {
    assert!(!broken(|s| { items_mut(get_mut(lib(s), "ConsumableItemClasses").unwrap()).unwrap().clear(); }).is_empty());
    assert!(!broken(|s| { items_mut(get_mut(lib(s), "RangedWeaponModItemClasses").unwrap()).unwrap().clear(); }).is_empty());
    assert!(!broken(|s| {
        let Val::Props(gun) = &mut items_mut(get_mut(lib(s), "RangedWeaponItemInstances").unwrap()).unwrap()[0] else { panic!() };
        set_val(kids_mut(get_mut(gun, "AmmoItemInstance").unwrap()).unwrap(), "Index", Val::I32(50));
    }).is_empty());
}

#[test]
fn two_survivors_with_one_id() {
    assert!(!broken(|s| { let v = items_mut(survivors_mut(s).unwrap()).unwrap(); let Val::Props(p) = &mut v[1] else { panic!() }; set_val(p, "ID", Val::I32(41)); }).is_empty());
}

#[test]
fn a_car_of_an_unknown_class() {
    assert!(!broken(|s| vapply(s, &super::sample::db(), VAct::F32(0, 0, "VehicleClassIndex", 0.0)).unwrap()).is_empty(), "the field is no number of a class any more");
}

/// A save that came from the game with an odd link stays editable: only new problems stop a write.
#[test]
fn only_new_problems_count() {
    let mut old = save();
    set_val(slot(&mut old, 0), "Index", Val::I32(66));
    let mut now = old.clone();
    assert_eq!(worse(&old, &now), None);
    set_val(slot(&mut now, 1), "Index", Val::I32(67));
    assert!(worse(&old, &now).is_some());
    assert_eq!(worse(&now, &old), None);
}
