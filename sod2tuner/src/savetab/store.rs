//! The only place that writes saves. A write is checked first, backed up, and then done for all files or for none.
use super::*;
use sod2save::Save;
use std::io::{ErrorKind, Write};

const ACCOUNT_FILE: &str = "SaveUser.sav";

/// One file to write.
pub(super) struct Change {
    pub(super) file: PathBuf,
    /// bytes when it was opened; None = there was no file
    pub(super) before: Option<Vec<u8>>,
    pub(super) after: Vec<u8>,
}

fn at_path(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

// ---- finding saves

fn folder(d: &Path) -> Vec<PathBuf> {
    fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn is_sav(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sav"))
}

/// Saves of all Steam accounts, newest first.
pub(super) fn save_files(local_app_data: &Path) -> Vec<PathBuf> {
    let steam = local_app_data.join("StateOfDecay2").join("Saved").join("Steam");
    let games = folder(&steam).into_iter().flat_map(|account| folder(&account));
    let files = games.flat_map(|game| folder(&game.join("Release").join("v2")));
    let mut found: Vec<PathBuf> = files.filter(|p| is_sav(p) && file_name(p).starts_with("SaveGame_")).collect();
    found.sort_by_cached_key(|p| std::cmp::Reverse(fs::metadata(p).and_then(|m| m.modified()).ok()));
    found
}

pub(super) fn save_dir_files() -> Vec<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| save_files(Path::new(&d))).unwrap_or_default()
}

// ---- writing

fn read_if_there(p: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at_path(p)(e)),
    }
}

/// The game may have written a file while it was open here.
fn check_unchanged(changes: &[Change]) -> Result<(), String> {
    for c in changes {
        if read_if_there(&c.file)? != c.before {
            let text = "Игра изменила этот сейв, пока он был открыт здесь. Нажми «⟳ Перечитать» и повтори правку.";
            return Err(t(text).to_string());
        }
    }
    Ok(())
}

/// The folder all changes are in.
fn common_folder(changes: &[Change]) -> Result<&Path, String> {
    let dir = changes.first().and_then(|c| c.file.parent()).ok_or("nothing to write")?;
    if changes.iter().any(|c| c.file.parent() != Some(dir)) {
        return Err("the files are in different folders".into());
    }
    Ok(dir)
}

/// Writes a file, to the disk and not only to its cache, and reads it back.
fn write_checked(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::File::create(p).map_err(at_path(p))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(at_path(p))?;
    drop(file);
    if fs::read(p).map_err(at_path(p))? != bytes {
        return Err(format!("{}: the written file is different", p.display()));
    }
    Ok(())
}

/// A new folder `<backups>/<stamp>`, or the next free name.
fn new_backup_folder(backups: &Path, stamp: u64) -> Result<PathBuf, String> {
    fs::create_dir_all(backups).map_err(at_path(backups))?;
    let mut dir = backups.join(stamp.to_string());
    let mut n = 1;
    loop {
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                n += 1;
                dir = backups.join(format!("{stamp}-{n}"));
            }
            Err(e) => return Err(at_path(&dir)(e)),
        }
    }
}

/// Copies all plain files of the save folder. A copy that fails does not stay: it would look like a backup.
fn back_up(dir: &Path, backups: &Path, stamp: u64) -> Result<PathBuf, String> {
    let to = new_backup_folder(backups, stamp)?;
    match copy_files(dir, &to) {
        Ok(()) => Ok(to),
        Err(e) => {
            let _ = fs::remove_dir_all(&to);
            Err(e)
        }
    }
}

fn copy_files(from: &Path, to: &Path) -> Result<(), String> {
    for entry in fs::read_dir(from).map_err(at_path(from))? {
        let file = entry.map_err(at_path(from))?.path();
        if file.is_file() {
            write_checked(&to.join(file_name(&file)), &fs::read(&file).map_err(at_path(&file))?)?;
        }
    }
    Ok(())
}

/// Name of the temporary file next to the target.
fn temp_of(target: &Path) -> PathBuf {
    target.with_file_name(format!("{}.{}.tmp", file_name(target), std::process::id()))
}

/// Puts the old bytes of a replaced file back.
fn undo(c: &Change) -> Result<(), String> {
    let Some(old) = &c.before else { return fs::remove_file(&c.file).map_err(at_path(&c.file)) };
    let temp = temp_of(&c.file);
    write_checked(&temp, old)?;
    fs::rename(&temp, &c.file).map_err(at_path(&c.file))
}

type Rename<'a> = &'a dyn Fn(&Path, &Path) -> std::io::Result<()>;

/// Writes all temporary files, then renames each over its target.
fn replace_all(changes: &[Change], rename: Rename) -> Result<(), String> {
    for c in changes {
        write_checked(&temp_of(&c.file), &c.after)?;
    }
    check_unchanged(changes)?;
    for (i, c) in changes.iter().enumerate() {
        let Err(e) = rename(&temp_of(&c.file), &c.file) else { continue };
        let mut text = at_path(&c.file)(e);
        for failed in changes[..i].iter().filter_map(|done| undo(done).err()) {
            text += &format!("; not put back: {failed}");
        }
        return Err(text);
    }
    Ok(())
}

pub(super) fn commit(changes: &[Change], backups: &Path, stamp: u64) -> Result<PathBuf, String> {
    commit_with(changes, backups, stamp, &|a, b| fs::rename(a, b))
}

/// Writes all changes or none of them. Gives the folder of the backup.
pub(super) fn commit_with(changes: &[Change], backups: &Path, stamp: u64, rename: Rename) -> Result<PathBuf, String> {
    for c in changes {
        Save::read(&c.after).map_err(|e| format!("{}: {e}", file_name(&c.file)))?;
    }
    let dir = common_folder(changes)?;
    check_unchanged(changes)?;
    let backup = back_up(dir, backups, stamp)?;
    let done = replace_all(changes, rename);
    for c in changes {
        let _ = fs::remove_file(temp_of(&c.file)); // after a success there is none
    }
    done.map(|()| backup)
}

// ---- backups

/// When a backup was made: the number in its name, else the time of the folder; then the number behind the "-".
fn backup_age(dir: &Path) -> (u64, u64) {
    let name = file_name(dir);
    let (stamp, n) = name.split_once('-').unwrap_or((&name, "1"));
    let written = || {
        let time = fs::metadata(dir).and_then(|m| m.modified()).ok();
        time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
    };
    (stamp.parse().unwrap_or_else(|_| written()), n.parse().unwrap_or(0))
}

/// Backup folders with their .sav files, newest first.
pub(super) fn backup_list(backups: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let saves = |dir: PathBuf| {
        let mut names: Vec<String> = folder(&dir).iter().filter(|p| is_sav(p)).map(|p| file_name(p)).collect();
        names.sort();
        (!names.is_empty()).then_some((dir, names))
    };
    let mut all: Vec<(PathBuf, Vec<String>)> = folder(backups).into_iter().filter_map(saves).collect();
    all.sort_by_cached_key(|x| std::cmp::Reverse(backup_age(&x.0)));
    all
}

/// The saves of a backup replace the files in `to`. Gives their number and the backup of the files before.
pub(super) fn put_back(from: &Path, to: &Path, backups: &Path, stamp: u64) -> Result<(usize, PathBuf), String> {
    let mut changes = vec![];
    for p in folder(from).into_iter().filter(|p| is_sav(p)) {
        let file = to.join(file_name(&p));
        let (before, after) = (read_if_there(&file)?, fs::read(&p).map_err(at_path(&p))?);
        changes.push(Change { file, before, after });
    }
    let backup = commit(&changes, backups, stamp)?;
    Ok((changes.len(), backup))
}

// ---- the open save

fn read_save(p: &Path) -> Result<Save, String> {
    Save::read(&fs::read(p).map_err(at_path(p))?)
}

fn change_of(file: PathBuf, s: &Save) -> Change {
    Change { file, before: Some(s.opened().to_vec()), after: s.write() }
}

impl SaveTab {
    /// Reads the chosen save and the account file beside it. Edits that were not written are gone.
    pub(super) fn open(&mut self) {
        (self.save, self.user) = (None, None);
        (self.dirty, self.user_dirty, self.surv, self.heart_wait) = (false, false, 0, None);
        let Some(path) = self.files.get(self.sel) else { return };
        self.status = match read_save(path) {
            Ok(s) => {
                self.save = Some(s);
                self.user = read_save(&path.with_file_name(ACCOUNT_FILE)).ok();
                f("Открыт: {}", &[&save_name(&file_name(path))])
            }
            Err(e) => f("Ошибка: {}", &[&e]),
        };
    }

    pub(super) fn write(&mut self) -> Result<String, String> {
        if crate::game::game_running() {
            return Err(t("Игра запущена. Закрой её и запиши снова.").into());
        }
        self.write_to(&crate::backups().join("saves"), crate::now())
    }

    /// Writes the save, and the account file when it changed.
    pub(super) fn write_to(&mut self, backups: &Path, stamp: u64) -> Result<String, String> {
        let save = self.save.as_ref().ok_or("no save is open")?;
        let path = self.files.get(self.sel).ok_or("no save is open")?;
        if let Some(what) = integrity::worse(&Save::read(save.opened())?, save) {
            return Err(f("Правка испортила бы сейв, поэтому он не записан: {}", &[&what]));
        }
        let mut changes = vec![change_of(path.clone(), save)];
        if let Some(user) = self.user.as_ref().filter(|_| self.user_dirty) {
            changes.push(change_of(path.with_file_name(ACCOUNT_FILE), user));
        }
        let backup = commit(&changes, backups, stamp)?;
        // the written bytes are what the next write starts from
        let mut written = changes.iter().map(|c| Save::read(&c.after));
        self.save = written.next().transpose()?;
        if let Some(user) = written.next() {
            self.user = Some(user?);
        }
        (self.dirty, self.user_dirty) = (false, false);
        Ok(f("Записано. Бэкап: {}", &[&backup.display()]))
    }
}
