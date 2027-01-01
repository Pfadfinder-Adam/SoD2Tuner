//! Writing to the disk: a save is either the old one or the new one, never half of each.
use super::sample::{account, save};
use super::store::{backup_list, commit, commit_with, put_back, save_files, Change};
use super::*;
use std::cell::Cell as Count;

/// an empty folder for one test
fn place(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sod2tuner-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("saves")).unwrap();
    d
}
/// the save with one survivor less
fn smaller() -> sod2save::Save { let mut s = save(); items_mut(survivors_mut(&mut s).unwrap()).unwrap().pop(); s }
fn names(d: &Path) -> Vec<String> { let mut v: Vec<String> = fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
fn two(d: &Path) -> Vec<Change> {
    let (a, b) = (d.join("saves/SaveGame_1.sav"), d.join("saves/SaveUser.sav"));
    fs::write(&a, save().opened()).unwrap();
    fs::write(&b, account().opened()).unwrap();
    let mut user = account();
    set_val(&mut user.props, "NextAvailableSurvivorID", Val::I32(501));
    vec![Change { file: a, before: Some(save().opened().to_vec()), after: smaller().write() }, Change { file: b, before: Some(account().opened().to_vec()), after: user.write() }]
}

#[test]
fn a_write_makes_a_backup_and_leaves_no_other_file() {
    let d = place("write");
    let c = two(&d);
    fs::write(d.join("saves/other.bin"), b"x").unwrap();
    let bak = commit(&c, &d.join("bak"), 77).unwrap();
    for x in &c {
        assert!(fs::read(&x.file).unwrap() == x.after);
        assert!(fs::read(bak.join(x.file.file_name().unwrap())).unwrap() == *x.before.as_ref().unwrap());
    }
    assert_eq!(names(&d.join("saves")), ["SaveGame_1.sav", "SaveUser.sav", "other.bin"]);
    assert_eq!(names(&bak), names(&d.join("saves")));
    assert_eq!(bak, d.join("bak/77"));
}

#[test]
fn two_writes_in_one_second_keep_two_backups() {
    let d = place("second");
    let c = two(&d);
    let first = commit(&c, &d.join("bak"), 77).unwrap();
    let back: Vec<Change> = c.iter().map(|x| Change { file: x.file.clone(), before: Some(x.after.clone()), after: x.before.clone().unwrap() }).collect();
    let second = commit(&back, &d.join("bak"), 77).unwrap();
    assert_ne!(first, second);
    assert!(fs::read(first.join("SaveGame_1.sav")).unwrap() == *c[0].before.as_ref().unwrap());
}

#[test]
fn a_file_the_game_has_changed_since_is_not_overwritten() {
    let d = place("changed");
    let c = two(&d);
    fs::write(&c[1].file, b"newer").unwrap();
    assert!(commit(&c, &d.join("bak"), 1).is_err());
    assert!(fs::read(&c[0].file).unwrap() == *c[0].before.as_ref().unwrap());
    assert_eq!(fs::read(&c[1].file).unwrap(), b"newer");
}

#[test]
fn bytes_that_are_no_save_are_not_written() {
    let d = place("bad");
    let mut c = two(&d);
    let n = c[1].after.len();
    c[1].after.truncate(n / 2);
    assert!(commit(&c, &d.join("bak"), 1).is_err());
    for x in &c { assert!(fs::read(&x.file).unwrap() == *x.before.as_ref().unwrap()); }
    assert_eq!(names(&d.join("saves")).len(), 2);
}

/// The save and the account file belong together: when one cannot be written, the other goes back.
#[test]
fn a_failure_at_any_step_leaves_the_old_files() {
    for fail_at in 0..2 {
        let d = place(&format!("fail{fail_at}"));
        let c = two(&d);
        let n = Count::new(0);
        let r = commit_with(&c, &d.join("bak"), 1, &|a, b| { n.set(n.get() + 1); if n.get() == fail_at + 1 { Err(std::io::Error::other("no")) } else { fs::rename(a, b) } });
        assert!(r.is_err(), "step {fail_at}");
        for x in &c { assert!(fs::read(&x.file).unwrap() == *x.before.as_ref().unwrap(), "step {fail_at}"); }
        assert_eq!(names(&d.join("saves")).len(), 2, "step {fail_at}: a temporary file stays");
    }
}

#[test]
fn a_backup_comes_back() {
    let d = place("restore");
    let c = two(&d);
    let bak = commit(&c, &d.join("bak"), 5).unwrap();
    fs::write(d.join("saves/SaveGame_2.sav"), save().opened()).unwrap();
    let (n, second) = put_back(&bak, &d.join("saves"), &d.join("bak"), 6).unwrap();
    assert_eq!(n, 2);
    for x in &c { assert!(fs::read(&x.file).unwrap() == *x.before.as_ref().unwrap()); }
    assert!(d.join("saves/SaveGame_2.sav").exists(), "a file the backup does not have stays");
    assert!(fs::read(second.join("SaveGame_1.sav")).unwrap() == c[0].after);
    let list = backup_list(&d.join("bak"));
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|x| x.1 == ["SaveGame_1.sav", "SaveUser.sav"]));
}

#[test]
fn a_backup_with_a_damaged_save_is_refused() {
    let d = place("badbackup");
    let c = two(&d);
    fs::create_dir_all(d.join("bak/1")).unwrap();
    fs::write(d.join("bak/1/SaveGame_1.sav"), smaller().write()).unwrap();
    fs::write(d.join("bak/1/SaveUser.sav"), b"half a file").unwrap();
    assert!(put_back(&d.join("bak/1"), &d.join("saves"), &d.join("bak"), 6).is_err());
    for x in &c { assert!(fs::read(&x.file).unwrap() == *x.before.as_ref().unwrap()); }
}

#[test]
fn saves_of_all_accounts_are_found() {
    let d = place("find");
    for (a, n) in [("111/222", "SaveGame_A.sav"), ("111/222", "SaveUser.sav"), ("333/444", "SaveGame_B.sav"), ("333/444", "SaveGame_B.bak")] {
        let p = d.join("StateOfDecay2/Saved/Steam").join(a).join("Release/v2");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join(n), b"").unwrap();
    }
    let mut v: Vec<String> = save_files(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    v.sort();
    assert_eq!(v, ["SaveGame_A.sav", "SaveGame_B.sav"]);
}

/// The whole way: open, edit, write, open again.
#[test]
fn the_tab_writes_both_files_and_opens_them_again() {
    let d = place("tab");
    two(&d);
    let mut t = SaveTab::new();
    (t.files, t.sel) = (vec![d.join("saves/SaveGame_1.sav")], 0);
    t.open();
    t.surv_op(SAct::Clone(0), &Arc::new(Mutex::new(None))).unwrap();
    t.write_to(&d.join("bak"), 9).unwrap();
    assert!(!t.dirty && !t.user_dirty);
    set_count(t.save.as_mut().unwrap(), 2, 9).unwrap();
    t.write_to(&d.join("bak"), 10).expect("a second write goes on from the first");
    t.open();
    assert_eq!(items(survivors(t.save.as_ref().unwrap()).unwrap()).len(), 3);
    assert_eq!(ival(&t.user.as_ref().unwrap().props, "NextAvailableSurvivorID"), 501);
}

#[test]
fn an_edit_that_breaks_links_is_not_written() {
    let d = place("links");
    two(&d);
    let mut t = SaveTab::new();
    (t.files, t.sel) = (vec![d.join("saves/SaveGame_1.sav")], 0);
    t.open();
    items_mut(get_mut(library_mut(t.save.as_mut().unwrap()).unwrap(), "ItemOrder").unwrap()).unwrap().pop();
    assert!(t.write_to(&d.join("bak"), 9).is_err());
    assert!(fs::read(d.join("saves/SaveGame_1.sav")).unwrap() == save().opened());
}
