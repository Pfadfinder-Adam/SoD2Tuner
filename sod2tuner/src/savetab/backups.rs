//! Window with the backups of the saves: any of them can come back.
use super::store::{backup_list, put_back};
use super::*;

/// number of this window in `SaveTab::picker`
const WINDOW: u8 = 9;
const INTRO: &str = "Тюнер делает бэкап всей папки сейвов перед каждой записью. Вернуть: файлы бэкапа заменят текущие. Текущие файлы сначала тоже уйдут в бэкап.";

fn backup_dir() -> PathBuf {
    crate::backups().join("saves")
}

impl SaveTab {
    pub(super) fn backups_window(&mut self, ctx: &egui::Context) {
        if self.picker != WINDOW {
            return;
        }
        let all = backup_list(&backup_dir());
        let mut open = true;
        let mut chosen = None;
        popup(ctx, t("Бэкапы сейвов"), &mut open).show(ctx, |ui| {
            ui.add(egui::Label::new(dim(t(INTRO))).wrap());
            ui.separator();
            if all.is_empty() {
                ui.label(t("Бэкапов пока нет."));
            }
            egui::ScrollArea::vertical().id_salt("bak").show(ui, |ui| {
                for (i, (dir, names)) in all.iter().enumerate() {
                    if self.backup_row(ui, i, (dir, names)) {
                        chosen = Some(dir.clone());
                    }
                }
            });
        });
        if !open {
            (self.picker, self.bak_ask) = (0, None);
        }
        if let Some(dir) = chosen {
            self.bak_ask = None;
            self.status = self.restore(&dir).unwrap_or_else(|e| f("Ошибка: {}", &[&e]));
        }
    }

    /// One backup: its age, the button, its saves. True when the user wants it back and said so twice.
    fn backup_row(&mut self, ui: &mut egui::Ui, i: usize, (dir, names): (&Path, &[String])) -> bool {
        let mut yes = false;
        ui.horizontal(|ui| {
            ui.label(sized(file_age(dir), 14.0).strong()).on_hover_text(dir.display().to_string());
            if self.bak_ask != Some(i) {
                if ui.button(t("↶ Вернуть")).clicked() {
                    self.bak_ask = Some(i);
                }
                return;
            }
            yes = red_button(ui, t("Да, вернуть"));
            if ui.button(t("Отмена")).clicked() {
                self.bak_ask = None;
            }
        });
        let saves: Vec<&str> = names.iter().map(|n| save_name(n)).collect();
        ui.add(egui::Label::new(dim(saves.join(", ")).small()).wrap());
        ui.separator();
        yes
    }

    /// The backup goes into the folder of the open save, else of the newest one; then everything is read again.
    fn restore(&mut self, from: &Path) -> Result<String, String> {
        if crate::game::game_running() {
            return Err(t("Игра запущена. Закрой её и повтори.").into());
        }
        let current = self.files.get(self.sel).filter(|_| self.save.is_some()).cloned();
        let target = current.clone().or_else(|| save_dir_files().into_iter().next());
        let to = target.as_deref().and_then(Path::parent).ok_or("no save folder")?;
        let (count, backup) = put_back(from, to, &backup_dir(), crate::now())?;
        self.files = save_dir_files();
        self.sel = self.files.iter().position(|p| Some(p) == current.as_ref()).unwrap_or(0);
        self.open();
        Ok(f("Возвращено файлов: {}. Текущие файлы сохранены в бэкап: {}", &[&count, &backup.display()]))
    }
}
