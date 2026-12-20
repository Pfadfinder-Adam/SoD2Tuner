//! Backups: list and restore, ported from Community Editor.
use super::*;

/// backup folders made before each write: newest first, with their .sav files
pub(super) fn backup_list() -> Vec<(PathBuf, Vec<String>)> {
    let mut v: Vec<(PathBuf, Vec<String>)> = fs::read_dir(crate::backups().join("saves")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).map(|p| {
        let mut f: Vec<String> = fs::read_dir(&p).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".sav")).collect()).unwrap_or_default();
        f.sort(); (p, f)
    }).filter(|x| !x.1.is_empty()).collect()).unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(fs::metadata(&x.0).and_then(|m| m.modified()).ok()));
    v
}
pub(super) fn backup_folder(dir: &std::path::Path) -> Result<PathBuf, String> {
    let bak = crate::backups().join("saves").join(format!("{}", crate::now()));
    fs::create_dir_all(&bak).map_err(|e| e.to_string())?;
    for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() { if e.path().is_file() { fs::copy(e.path(), bak.join(e.file_name())).map_err(|e| e.to_string())?; } }
    Ok(bak)
}
impl SaveTab {
    /// put the .sav files of a backup back into the save folder; the current files get their own backup first
    pub(super) fn restore(&mut self, from: &std::path::Path) -> Result<String, String> {
        if crate::game::game_running() { return Err(t("Игра запущена. Закрой её и повтори.").into()) }
        let dir = self.files.get(self.sel).and_then(|p| p.parent()).map(|p| p.to_path_buf()).or_else(|| save_dir_files().first().and_then(|p| p.parent()).map(|p| p.to_path_buf())).ok_or("no save folder")?;
        for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
            if e.path().extension().map(|x| x == "sav").unwrap_or(false) { sod2save::Save::read(&fs::read(e.path()).map_err(|e| e.to_string())?).map_err(|x| format!("{}: {x}", e.file_name().to_string_lossy()))?; }
        }
        let bak = backup_folder(&dir)?;
        let mut n = 0;
        for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
            if e.path().extension().map(|x| x == "sav").unwrap_or(false) { fs::copy(e.path(), dir.join(e.file_name())).map_err(|e| e.to_string())?; n += 1; }
        }
        self.files = save_dir_files(); self.open();
        Ok(f("Возвращено файлов: {}. Текущие файлы сохранены в бэкап: {}", &[&n, &bak.display()]))
    }
    pub(super) fn backups_window(&mut self, ctx: &egui::Context) {
        if self.picker != 9 { return; }
        let mut open = true;
        let mut go = None;
        popup(ctx, t("Бэкапы сейвов"), &mut open).show(ctx, |ui| {
            ui.label(dim(t("Тюнер делает бэкап всей папки сейвов перед каждой записью. Вернуть: файлы бэкапа заменят текущие. Текущие файлы сначала тоже уйдут в бэкап.")));
            ui.separator();
            let list = backup_list();
            if list.is_empty() { ui.label(t("Бэкапов пока нет.")); }
            go = egui::ScrollArea::vertical().id_salt("baks").show(ui, |ui| self.backup_rows(ui, &list)).inner;
        });
        if let Some(p) = go { self.status = self.restore(&p).unwrap_or_else(|e| f("Ошибка: {}", &[&e])); self.bak_ask = None; self.picker = 0; }
        if !open { self.picker = 0; }
    }

    /// returns the backup to put back
    fn backup_rows(&mut self, ui: &mut egui::Ui, list: &[(PathBuf, Vec<String>)]) -> Option<PathBuf> {
        let mut go = None;
        for (i, (p, files)) in list.iter().enumerate() {
            if ui.horizontal_wrapped(|ui| self.backup_row(ui, i, p, files)).inner { go = Some(p.clone()); }
            ui.separator();
        }
        go
    }

    /// one backup; true = put it back (asked twice)
    fn backup_row(&mut self, ui: &mut egui::Ui, i: usize, p: &Path, files: &[String]) -> bool {
        ui.label(egui::RichText::new(file_age(p)).strong());
        ui.label(dim(files.iter().map(|x| save_name(x)).collect::<Vec<_>>().join(", ")));
        if self.bak_ask != Some(i) {
            if ui.button(t("↶ Вернуть")).clicked() { self.bak_ask = Some(i); }
            return false;
        }
        let yes = ui.button(colored(t("Да, вернуть"), C_BAD)).clicked();
        if ui.button(t("Отмена")).clicked() { self.bak_ask = None; }
        yes
    }
}
