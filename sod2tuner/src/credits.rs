//! Authors whose mods gave us ideas, with links to their pages.
use crate::i18n::t;
use eframe::egui;

pub const DIYBASE_URL: &str = "https://www.nexusmods.com/stateofdecay2/mods/1894";
pub const CE_URL: &str = "https://www.nexusmods.com/stateofdecay2/mods/45";

/// one line: what we took the idea for, then the link
pub fn line(ui: &mut egui::Ui, what: &str, name: &str, url: &str) {
    ui.horizontal(|ui| {
        ui.label(t(what));
        ui.hyperlink_to(name, url).on_hover_text(url);
    });
}
pub fn all(ui: &mut egui::Ui) {
    line(ui, "Идеи редактора сохранений:", "Community Editor (KaiHeilos)", CE_URL);
    diybase(ui);
}
pub fn diybase(ui: &mut egui::Ui) { line(ui, "Идеи редактора базы:", "DIYBase (DYoyor)", DIYBASE_URL); }
