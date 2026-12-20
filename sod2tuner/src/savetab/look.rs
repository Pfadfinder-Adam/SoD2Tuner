//! Colors, labels and small drawing helpers of the save tab.
use super::*;

/// width of the list at the left of a page
pub(super) const LIST_W: f32 = 210.0;
pub(super) const C_GOLD: egui::Color32 = egui::Color32::from_rgb(240, 190, 80);
pub(super) const C_DIM: egui::Color32 = egui::Color32::from_rgb(160, 170, 185);
pub(super) const C_GOOD: egui::Color32 = egui::Color32::from_rgb(120, 220, 130);
pub(super) const C_BAD: egui::Color32 = egui::Color32::from_rgb(255, 125, 105);
pub(super) const C_WARN: egui::Color32 = egui::Color32::from_rgb(255, 170, 60);
pub(super) const C_CARD: egui::Color32 = egui::Color32::from_rgb(40, 44, 52);
pub(super) const C_HOVER: egui::Color32 = egui::Color32::from_rgb(55, 60, 70);
pub(super) const C_SEL: egui::Color32 = egui::Color32::from_rgb(70, 60, 35);
pub(super) const C_EDGE: egui::Color32 = egui::Color32::from_rgb(75, 82, 95);
/// ground of the skill pictures of the game
pub(super) const C_SAND: egui::Color32 = egui::Color32::from_rgb(176, 148, 104);
/// side of an item tile
pub(super) const TILE: f32 = 62.0;
pub(super) const C_PANEL: egui::Color32 = egui::Color32::from_rgb(30, 33, 40);

pub(super) fn standing_ru(s: &str) -> String { t(match s { "Recruit" => "Новичок", "Citizen" => "Гражданин", "Hero" => "Герой", "Leader" => "Лидер", x => return x.to_string() }).to_string() }
pub(super) fn leader_ru(s: &str) -> String { t(match s { "Builder" => "Строитель", "Sheriff" => "Шериф", "Trader" => "Торговец", "Warlord" => "Полководец", "None" | "" => "нет", x => return x.to_string() }).to_string() }
pub(super) const CATS: &[(&str, &str)] = &[("", "Все"), ("Ammo", "Патроны"), ("Consumable", "Расходники"), ("Miscellaneous", "Ресурсы и разное"), ("MeleeWeapon", "Ближний бой"), ("CloseCombat", "Метательное"), ("RangedWeapon", "Огнестрел"), ("RangedWeaponMod", "Моды оружия"), ("Backpack", "Рюкзаки"), ("FacilityMod", "Моды построек")];
pub(super) fn cat_ru(c: &str) -> String { CATS.iter().find(|x| x.0 == c).map(|x| t(x.1).to_string()).unwrap_or_else(|| c.to_string()) }
/// trait effects split into good and bad (by sign; some stats are bad when they grow)
pub(super) fn trait_effects(db: &Db, d: &crate::gamedb::Trait) -> (Vec<String>, Vec<String>) {
    let mut g = vec![]; let mut b = vec![];
    // good or bad as the game shows it: sign of the value and the stat formatter polarity (BuffResourceManagerBp)
    let all: Vec<(String, bool)> = db.char_effects_pol(&d.cbuffs).into_iter().chain(db.comm_effects_pol(&d.mbuffs).into_iter().map(|(e, ok)| (format!("{}: {e}", t("База")), ok))).collect();
    for (e, ok) in all { if ok { g.push(e) } else { b.push(e) } }
    (g, b)
}

/// pop-up window sizes that always fit inside the main window
pub(super) fn win_max(ctx: &egui::Context) -> egui::Vec2 { let s = ctx.content_rect().size(); egui::vec2(s.x * 0.92, s.y * 0.88) }
pub(super) fn win_size(ctx: &egui::Context) -> egui::Vec2 { let m = win_max(ctx); egui::vec2(m.x.min(760.0), m.y.min(600.0)) }

pub(super) fn bar_col(x: f32) -> egui::Color32 { if x >= 0.66 { C_GOOD } else if x >= 0.33 { C_WARN } else { C_BAD } }

/// effects in one wrapped line: green good, red bad (as the game colors them), grey when not active
pub(super) fn eff_line(ui: &mut egui::Ui, prefix: &str, e: &[(String, bool)], on: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(egui::RichText::new(format!("{prefix}: ")).color(if on { C_GOOD } else { C_DIM }));
        for (i, (s, ok)) in e.iter().enumerate() {
            let c = if !on { C_DIM } else if *ok { C_GOOD } else { C_BAD };
            ui.label(egui::RichText::new(format!("{s}{}", if i + 1 < e.len() { "; " } else { "" })).color(c));
        }
    });
}

// ---- text and frames used by all tabs
pub(super) fn sized(s: impl Into<String>, size: f32) -> egui::RichText { egui::RichText::new(s).size(size) }
pub(super) fn colored(s: impl Into<String>, c: egui::Color32) -> egui::RichText { egui::RichText::new(s).color(c) }
pub(super) fn dim(s: impl Into<String>) -> egui::RichText { colored(s, C_DIM) }
/// red button; true when clicked
pub(super) fn red_button(ui: &mut egui::Ui, s: impl Into<String>) -> bool { ui.button(colored(s, C_BAD)).clicked() }

/// one clickable row of a list on the left; true when clicked
pub(super) fn list_row(ui: &mut egui::Ui, selected: bool, body: impl FnOnce(&mut egui::Ui)) -> bool {
    let (fill, edge) = if selected { (C_SEL, C_GOLD) } else { (C_PANEL, C_PANEL) };
    let frame = egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, edge)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(6, 3));
    let r = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 18.0;
        body(ui)
    });
    r.response.interact(egui::Sense::click()).clicked()
}

/// a line of a list: text at the left, small values at the right end
pub(super) fn ends(ui: &mut egui::Ui, text: egui::RichText, values: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| crate::page::right(ui, |ui| {
        values(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(text).truncate()));
    }));
}

/// width of the lists of facilities, passives, mods
pub(super) fn pick_w(ui: &egui::Ui) -> f32 { (ui.available_width() * 0.45).min(320.0) }

/// button over the whole cell; true when clicked
pub(super) fn full_button(ui: &mut egui::Ui, s: impl Into<egui::WidgetText>) -> bool { ui.add_sized(ui.available_size(), egui::Button::new(s)).clicked() }

/// pop-up window in the middle of the screen
pub(super) fn popup<'a>(ctx: &egui::Context, title: &'a str, open: &'a mut bool) -> egui::Window<'a> {
    egui::Window::new(title).open(open).collapsible(false).resizable(true).default_size(win_size(ctx)).max_size(win_max(ctx)).constrain(true).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
}

/// search line of a pop-up window
pub(super) fn search_line(ui: &mut egui::Ui, text: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(sized("🔎", 18.0));
        ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(f32::INFINITY).font(egui::TextStyle::Heading)).request_focus();
    });
}

/// "/Game/A/B.B_C" -> "B"
pub(super) fn class_name(c: &str) -> &str { c.rsplit('.').next().unwrap_or("").trim_end_matches("_C") }

/// "SaveGame_X.sav" -> "X"
pub(super) fn save_name(file: &str) -> &str { file.trim_start_matches("SaveGame_").trim_end_matches(".sav") }

/// how long ago a file was written, as text; "0 min" when not known
pub(super) fn file_age(p: &std::path::Path) -> String {
    match fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).map_or(0, |e| e.as_secs() / 60) {
        m if m < 60 => f("{} мин назад", &[&m]),
        m if m < 60 * 48 => f("{} ч назад", &[&(m / 60)]),
        m => f("{} дн назад", &[&(m / 1440)]),
    }
}

/// files of a drop-down list; returns the clicked one
pub(super) fn pick_file(ui: &mut egui::Ui, files: &[PathBuf], empty: String) -> Option<PathBuf> {
    if files.is_empty() { ui.label(empty); }
    let mut hit = None;
    for p in files { if ui.selectable_label(false, p.file_stem().unwrap_or_default().to_string_lossy()).clicked() { hit = Some(p.clone()); } }
    hit
}
