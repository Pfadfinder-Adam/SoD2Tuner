//! Base slot layout against the game's own files. Nothing is written to the game folder.
//! `LOCALAPPDATA=<copy with base_maps.txt> <test exe> game_tests --ignored --test-threads=1`
use super::*;
use crate::basemap::{self, stem};
use crate::{find_game_paks, find_mod_paks, load, read_from_paks, write_layout};

fn only_on_a_copy() -> (String, Data) {
    assert!(!find_mod_paks().contains(r"AppData\Local\StateOfDecay2"), "only on a copy");
    let _ = std::fs::remove_file(menu_path());
    save(&[]).unwrap();
    save_new(&[]).unwrap();
    let gp = find_game_paks();
    let d = load(&gp).unwrap();
    (gp, d)
}

fn same(a: [f32; 3], b: [f32; 3]) -> bool { (0..3).all(|k| (a[k] - b[k]).abs() < 0.01) }

/// a line for every slot of the game that is not built in: each must match one place in the map and one in each of the
/// two prefabs of its own base
#[test]
#[ignore]
fn every_game_slot_can_be_moved() {
    let (gp, d) = only_on_a_copy();
    let bases = basemap::bases(&d);
    let rows = basemap::read_cache().unwrap();
    let mut lines = vec![];
    for r in &rows {
        let b = bases.iter().find(|b| b.short == r.0).unwrap();
        let s = b.slots.iter().find(|s| s.id == r.3).unwrap();
        if s.builtin { continue; }
        lines.push((r, Line { o: s.pos, n: [s.pos[0] + 11.0, s.pos[1] + 22.0, s.pos[2] + 33.0, 0.0, 77.0, 0.0], name: r.2.clone(), pkg: Some(r.1.clone()) }));
    }
    save(&lines.iter().map(|(_, l)| Line { o: l.o, n: l.n, name: l.name.clone(), pkg: l.pkg.clone() }).collect::<Vec<_>>()).unwrap();
    let mut out = BTreeMap::new();
    assert_eq!(apply(&d, &mut out, Of::Game), (lines.len(), 0));
    let new = quat(0.0, 77.0, 0.0);
    for (r, l) in &lines {
        // both prefabs of the base hold the new place and turn once
        let mut n = 0;
        for (&ai, b) in out.iter().filter(|(&ai, _)| stem(&d.assets[ai].short).eq_ignore_ascii_case(stem(&r.0))) {
            let pr = parse(b).unwrap();
            let found = slots(&pr).values().filter(|f| {
                let g = |k: &str| match f.get(k).map(|&i| &pr[i].val) { Some(Val::F32(x)) => *x, _ => f32::NAN };
                same([g("Translation.x"), g("Translation.y"), g("Translation.z")], [l.n[0], l.n[1], l.n[2]]) && (g("Rotation.b") - new[2]).abs() < 0.001 && (g("Rotation.a") - new[3]).abs() < 0.001
            }).count();
            assert_eq!(found, 1, "{} {} in {}", r.0, r.3, d.assets[ai].short);
            n += 1;
        }
        // the homesite police station has no art prefab
        let art = d.assets.iter().any(|a| a.short.starts_with("Art/") && stem(&a.short).eq_ignore_ascii_case(stem(&r.0)));
        assert!(n == 2 || n == 1 && !art, "{n} prefabs: {} {}", r.0, r.3);
    }
    for m in maps_of(Of::Game) {
        let (b, _, bad) = apply_map(&m, &read_from_paks(&gp, &m).unwrap(), Of::Game).unwrap();
        assert_eq!(bad, 0, "{m}");
        for (r, l) in lines.iter().filter(|(r, _)| map_pak(&r.1).as_deref() == Some(&m)) {
            let (id, at, turn) = sod2pak::clone::actor_info(&b, &r.2).unwrap();
            assert!(id == r.3 && same(at, [l.n[0], l.n[1], l.n[2]]) && turn.is_some_and(|t| (t[1] - 77.0).abs() < 0.01), "{m} {} {at:?} {turn:?}", r.2);
        }
    }
    println!("{} slots of {} rows", lines.len(), rows.len());
}

/// all built paks: file name -> bytes
fn built(dir: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    let mut f = std::fs::File::open(dir.join("920-SoD2TunerLayout_P.pak")).unwrap();
    let (_, es) = sod2pak::index(&mut f).unwrap();
    es.iter().map(|e| (e.name.clone(), sod2pak::read(&mut f, e).unwrap())).collect()
}

/// A slot of the game goes away, a new one is put where it was, and the base is filled up to `total` slots.
fn moved_and_new(total: usize, menu: bool) -> Result<String, String> {
    let (gp, d) = only_on_a_copy();
    if menu { std::fs::write(menu_path(), "").unwrap(); }
    let rows = basemap::read_cache().unwrap();
    let bases = basemap::bases(&d);
    let b = bases.iter().find(|b| b.short.contains("Firehouse")).unwrap();
    let (actor, pkg, s) = basemap::source(b, &rows, false, None).unwrap();
    let old = s.pos;
    let to = [old[0] + 700.0, old[1], old[2]];
    save(&[Line { o: old, n: [to[0], to[1], to[2], 0.0, 30.0, 0.0], name: actor.clone(), pkg: Some(pkg.clone()) }]).unwrap();
    let place = |i: usize| [old[0], old[1] + 700.0 * i as f32, old[2]];
    let news: Vec<New> = (0..total - b.slots.len()).map(|i| { let p = place(i); New { actor: actor.clone(), pkg: pkg.clone(), n: [p[0], p[1], p[2], 0.0, 45.0, 0.0], shelter: None, dead: false } }).collect();
    save_new(&news).unwrap();
    let dir = dir_path().join(format!("test_pak_{total}_{menu}"));
    std::fs::create_dir_all(&dir).unwrap();
    let rep = write_layout(&d, &gp, &dir.to_string_lossy());
    let _ = std::fs::remove_file(menu_path());
    let rep = rep?;
    let files = built(&dir);
    let umap = &files[&map_pak(&pkg).unwrap()];
    assert!(same(sod2pak::clone::actor_info(umap, &actor).unwrap().1, to), "moved slot of the game");
    let data = parse(files.iter().find(|f| f.0.ends_with(&b.short)).unwrap().1).unwrap();
    let list = basemap::slots(&data);
    assert_eq!(list.len(), total);
    assert!(same(list.iter().find(|x| x.id == s.id).unwrap().pos, to));
    let mut ids: Vec<&str> = list.iter().map(|x| x.id.as_str()).collect();
    ids.sort(); ids.dedup();
    assert_eq!(ids.len(), total, "every slot has its own ID");
    for i in 0..news.len() {
        let (id, at, turn) = sod2pak::clone::actor_info(umap, &clone_name(&actor, 1000 + (b.slots.len() + i) as i32)).unwrap();
        let x = &list[b.slots.len() + i];
        assert!(same(at, place(i)) && (turn.unwrap()[1] - 45.0).abs() < 0.01 && same(x.pos, place(i)) && x.id == id, "new slot {i}: {id} {at:?}, {x:?}");
    }
    assert_eq!(files.keys().any(|k| k.ends_with("base_layouts.uasset")), menu);
    Ok(rep)
}

#[test]
#[ignore]
fn new_slot_where_a_moved_one_was() { println!("{}", moved_and_new(24, false).unwrap()); }

#[test]
#[ignore]
fn base_with_64_slots() {
    let r = moved_and_new(64, true);
    if slots_max(&find_game_paks()) == BASE_SLOTS_PATCHED { println!("{}", r.unwrap()); } else { assert!(r.is_err()); }
    assert!(moved_and_new(65, false).is_err(), "65 never");
    assert_eq!(slots_max("C:/no such game"), BASE_SLOTS_MAX);
}

/// lists empty -> the pak of an earlier list goes; pak cannot be written -> no map that says it holds the slots
#[test]
#[ignore]
fn old_pak_and_map_do_not_stay() {
    let (gp, d) = only_on_a_copy();
    moved_and_new(24, false).unwrap();
    assert!(!std::fs::read_to_string(map_path()).unwrap().is_empty());
    let dir = std::env::temp_dir().join(format!("sod2_no_dir_{}", std::process::id()));
    assert!(write_layout(&d, &gp, &dir.join("none").to_string_lossy()).is_err());
    assert!(!std::path::Path::new(&map_path()).exists());
    std::fs::create_dir_all(&dir).unwrap();
    let pak = dir.join("920-SoD2TunerLayout_P.pak"); std::fs::write(&pak, "old").unwrap();
    for p in [new_path(), path()] { std::fs::write(p, "").unwrap(); }
    println!("{}", write_layout(&d, &gp, &dir.to_string_lossy()).unwrap());
    assert!(!pak.exists()); assert_eq!(std::fs::read_to_string(map_path()).unwrap(), "");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// one new button in every base: the patched file loads again, no button is deeper than the limit of its sprite
#[test]
#[ignore]
fn menu_buttons_of_every_base() {
    use sod2pak::iggy::{patch_base_layouts, BaseMenu, Iggy};
    let (gp, d) = only_on_a_copy();
    let u = read_from_paks(&gp, "StateOfDecay2/Content/Art/UI/base_layouts.uasset").unwrap();
    let (mut ok, mut no) = (0, vec![]);
    for a in d.assets.iter().filter(|a| is_data_prefab(&a.short)) {
        let mut slots: Vec<_> = slot_list(&a.props).into_values().filter(|s| !s.1.is_empty()).map(|s| (s.1, s.2, s.3, s.4)).collect();
        let Some(src) = slots.first().cloned() else { continue };
        let name = "test_new_button99".to_string();
        slots.push((name.clone(), src.1, src.2 + 700.0, src.3));
        match patch_base_layouts(&u, &[BaseMenu { slots, new: vec![(name.clone(), src.0.clone())], boxes: vec![] }]) {
            Err(e) => no.push(format!("{}: {e}", a.short)),
            Ok((n, log)) => {
                let len = u32::from_le_bytes(n[615..619].try_into().unwrap()) as usize;
                let g = Iggy::load(n[631..631 + len].to_vec()).unwrap();
                let c = g.places_named(&name);
                assert_eq!(c.len(), 1, "{}", a.short);
                let start = g.list_start(c[0]);
                let chain = g.chain(start);
                let depths: Vec<u16> = chain.iter().filter(|&&c| g.is_place(c)).map(|&c| g.u16at(c + 40)).collect();
                assert!(depths.iter().all(|&x| x < g.u16at(start - 30)), "{}: {log}", a.short);
                assert_eq!(g.target(start - 8), chain.last().copied(), "{}", a.short);
                ok += 1;
                println!("{}: {}", stem(&a.short), log.trim().replace('\n', "; "));
            }
        }
    }
    println!("{ok} ok, {} not: {}", no.len(), no.join("\n"));
}
