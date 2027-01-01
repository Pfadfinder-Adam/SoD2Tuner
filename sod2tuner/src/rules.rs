//! Which game values each setting multiplies. All paths verified in NOTES.md.
use sod2pak::uasset::{Prop, Val};

pub struct Rule {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// asset path (after "StateOfDecay2/Content/") filter
    pub asset: fn(&str) -> bool,
    /// property filter: (prop, all props of the asset)
    pub prop: fn(&Prop, &[Prop]) -> bool,
    /// whole numbers (slots, stacks)
    pub int: bool,
    /// min 1 after change (counts)
    pub min1: bool,
}

fn tail(p: &Prop) -> &str { p.path.splitn(2, ':').nth(1).unwrap_or(&p.path) }
fn ends(p: &Prop, s: &str) -> bool { tail(p).ends_with(s) }
fn in_dir(a: &str, d: &str) -> bool { a.starts_with(d) }
fn weight(p: &Prop, _: &[Prop]) -> bool { ends(p, ".WeightInfo.Weight") || ends(p, ".Resource.Weight.Value") }
fn curve_value(p: &Prop, _: &[Prop]) -> bool { tail(p).contains("FloatCurve.Keys[") && p.path.ends_with(".value") }

/// a cost in prestige: money of the account, not of the community, so it stays as it is
fn costs_prestige(p: &Prop, all: &[Prop]) -> bool {
    let kind = p.path.replace(".Amount", ".ResourceType");
    all.iter().any(|q| q.path == kind && matches!(&q.val, Val::Text(t) if t.ends_with("::Prestige")))
}

pub fn rules() -> Vec<Rule> {
    vec![
        Rule { id: "stack", group: "Инвентарь", label: "Размер стака предметов",
            hint: "Патроны, расходники, запчасти. Одно значение для рюкзака, багажника и склада базы. Предметы со стаком 1 не меняются. Мод FatStacks ставит 999 в игре и перекрывает этот ползунок.",
            asset: |_| true, prop: |p, _| ends(p, "StackingInfo.MaxStackCount") && p.val != Val::I32(1), int: true, min1: true },
        Rule { id: "bag", group: "Инвентарь", label: "Слоты рюкзаков",
            hint: "Количество ячеек в рюкзаке. Не больше 16.",
            asset: |a| in_dir(a, "Items/BackpackItems/"), prop: |p, _| ends(p, ".Capacity") && matches!(p.val, Val::I32(_)), int: true, min1: true },
        Rule { id: "melee_dur", group: "Оружие", label: "Прочность холодного оружия",
            hint: "Больше = ломается реже.",
            asset: |a| in_dir(a, "Items/MeleeWeapons/"), prop: |p, _| ends(p, ".Resource.Durability.Value"), int: false, min1: false },
        Rule { id: "gun_dur", group: "Оружие", label: "Прочность огнестрела",
            hint: "Больше = клинит реже. У насадок прочности нет.",
            asset: |a| in_dir(a, "Items/RangedWeapons/"), prop: |p, _| ends(p, ".Resource.Durability.Value"), int: false, min1: false },
        Rule { id: "zoom_aim", group: "Оружие", label: "Зум: обычное прицеливание",
            hint: "Зум, когда целишься без прицела (или не нажал Z). 2 = всё вдвое ближе. Меньше 1 = обзор шире.",
            asset: is_zoom_table, prop: |p, all| zoom_value(p, all, "ZoomSettingA"), int: false, min1: false },
        Rule { id: "zoom_scope", group: "Оружие", label: "Зум: прицел на оружии (Z)",
            hint: "Зум по Z, когда на оружии стоит коллиматор или оптика. 2 = вдвое ближе, чем в игре. Без прицела Z ничего не даёт.",
            asset: is_zoom_table, prop: |p, all| zoom_value(p, all, "ZoomSettingB"), int: false, min1: false },
        Rule { id: "engine_hp", group: "Машины", label: "Прочность двигателя",
            hint: "Сколько урона выдерживает двигатель. Пример: фургон 240.",
            asset: |a| in_dir(a, "Art/Driveables/") && a.contains("DamageLayout"),
            prop: |p, _| tail(p).ends_with("EngineHealth"), int: false, min1: false },
        Rule { id: "veh_hp", group: "Машины", label: "Прочность кузова и шин",
            hint: "Рама и шины. Двигатель отдельно.",
            asset: |a| in_dir(a, "Art/Driveables/") && a.contains("DamageLayout"),
            prop: |p, _| { let t = tail(p); t.ends_with("FrameHealth") || (t.contains("Tires") && t.ends_with(".Health")) },
            int: false, min1: false },
        Rule { id: "fuel_use", group: "Машины", label: "Расход топлива",
            hint: "0.5 = машина едет вдвое дольше на том же баке.",
            asset: |a| a.contains("Vehicle_FuelEconomy_"), prop: |p, _| ends(p, "ConsumptionPerMinuteAt7500RPM"), int: false, min1: false },
        Rule { id: "fuel_tank", group: "Машины", label: "Объём бака",
            hint: "Больше = больше топлива в полном баке.",
            asset: |a| a.contains("Vehicle_FuelEconomy_"), prop: |p, _| ends(p, ".Capacity") && matches!(p.val, Val::F32(_)), int: false, min1: false },
        Rule { id: "trunk", group: "Машины", label: "Слоты багажника",
            hint: "Количество ячеек в багажнике.",
            asset: |a| in_dir(a, "Art/Driveables/") && a.to_lowercase().ends_with("_def.uasset"),
            prop: |p, _| ends(p, ".InventorySize"), int: true, min1: true },
        Rule { id: "repair_time", group: "Машины", label: "Время ремонта машины",
            hint: "Ремкомплект и улучшенный ремкомплект. 0.5 = вдвое быстрее. Оригинал 6.6 и 1.25 с.",
            asset: |a| in_dir(a, "Items/MiscellaneousItems/"), prop: |p, _| ends(p, ".RepairTime"), int: false, min1: false },
        Rule { id: "refuel_time", group: "Машины", label: "Время заправки канистрой",
            hint: "0.5 = вдвое быстрее. Оригинал 6.6 с.",
            asset: |a| in_dir(a, "Items/MiscellaneousItems/"), prop: |p, _| ends(p, ".RefuelTime"), int: false, min1: false },
        Rule { id: "search_time", group: "Поиск", label: "Время обыска контейнеров",
            hint: "Обычный обыск, оригинал 10 с. Быстрый обыск в 5 раз быстрее обычного. 0.5 = вдвое быстрее.",
            asset: |a| a.ends_with("Loot/SearchSettings.uasset"), prop: |p, _| ends(p, ".RequiredSearchDuration"), int: false, min1: false },
        Rule { id: "secure_time", group: "Зоны", label: "Время, пока сайт зачищен",
            hint: "Оригинал 3600 секунд. Пока время идёт, зомби в сайте не появляются.",
            asset: |a| in_dir(a, "GameModes/"), prop: |p, _| ends(p, "ScoutingManager.TimeSitesStaySecured"), int: false, min1: false },
        Rule { id: "cleared_r", group: "Зоны", label: "Радиус зачищенного сайта",
            hint: "Безопасная зона вокруг зачищенного здания.",
            asset: |a| a.ends_with("Sites/ClearedSiteSafeZoneRadius.uasset"), prop: curve_value, int: false, min1: false },
        Rule { id: "home_r", group: "Зоны", label: "Безопасная зона базы",
            hint: "Радиус вокруг базы.",
            asset: |a| a.ends_with("Sites/ClaimedSiteSafeZoneRadius.uasset"), prop: curve_value, int: false, min1: false },
        Rule { id: "outpost_r", group: "Зоны", label: "Безопасная зона аванпоста",
            hint: "Радиус вокруг аванпоста.",
            asset: |a| a.ends_with("Sites/OutpostedSiteSafeZoneRadius.uasset"), prop: curve_value, int: false, min1: false },
        Rule { id: "scout_r", group: "Зоны", label: "Зона разведки (пунктир на карте)",
            hint: "Пассивная разведка вокруг аванпостов и радио: пунктирный круг. Обычный аванпост 125 м.",
            asset: |a| a.ends_with("Buff/FacilitySlotBuffs.uasset"), prop: |p, all| stat_row(p, all, |t| t == "PassiveScoutingRange"), int: false, min1: false },
        Rule { id: "infl_max", group: "База", label: "Лимит влияния",
            hint: "Сколько влияния можно накопить. Оригинал 9999. x10 = 99990.",
            asset: |a| a.ends_with("GameSystems/Enclave/CommunityComponentBp.uasset"), prop: |p, _| ends(p, ".DefaultStatValues#30"), int: false, min1: false },
        Rule { id: "outposts", group: "База", label: "Лимит аванпостов (бонусы)",
            hint: "Бонусы от радиорубки и модов радио. В интерфейсе всего 8 слотов аванпостов.",
            asset: |a| a.ends_with("Buff/CommunityStatBuffsData.uasset"),
            prop: |p, all| stat_row(p, all, |t| t == "FacilityOutpostLimit"), int: true, min1: true },
        Rule { id: "fac_mods", group: "База", label: "Слоты модулей у построек",
            hint: "Сколько модулей можно поставить в одну постройку. Оригинал 1. Одно значение для всех построек с модулями.",
            asset: |a| a.ends_with("FacilityModManagementActions/FacilityMods_ManageAction_OneSlot.uasset"), prop: |p, _| ends(p, ".NumModSlots"), int: true, min1: true },
        Rule { id: "act_cost", group: "База", label: "Цена стройки и действий построек",
            hint: "Материалы, влияние и предметы за постройку, улучшение, крафт и другие действия построек. 0.5 = в 2 раза дешевле. Не меньше 1.",
            asset: |a| in_dir(a, "GameSystems/Facility/"),
            prop: |p, all| !costs_prestige(p, all) && (tail(p).contains("ResourceCostLevels[") || tail(p).contains("ItemCostLevels[")) && ends(p, ".Amount") && !matches!(p.val, Val::F32(x) if x < 1.0) && !matches!(p.val, Val::I32(x) if x < 1), int: true, min1: true },
        Rule { id: "act_time", group: "База", label: "Время стройки и действий построек",
            hint: "Время постройки, улучшения, установки модулей, крафта и других действий построек. 0.5 = в 2 раза быстрее.",
            asset: |a| in_dir(a, "GameSystems/Facility/"), prop: |p, _| tail(p).contains("TimeCostLevels[") && ends(p, ".TimeInSeconds"), int: false, min1: false },
        Rule { id: "w_melee", group: "Вес", label: "Вес: холодное оружие", hint: "",
            asset: |a| in_dir(a, "Items/MeleeWeapons/"), prop: weight, int: false, min1: false },
        Rule { id: "w_gun", group: "Вес", label: "Вес: огнестрел", hint: "",
            asset: |a| in_dir(a, "Items/RangedWeapons/"), prop: weight, int: false, min1: false },
        Rule { id: "w_bag", group: "Вес", label: "Вес: рюкзаки", hint: "",
            asset: |a| in_dir(a, "Items/BackpackItems/"), prop: weight, int: false, min1: false },
        Rule { id: "w_res", group: "Вес", label: "Вес: рюкзаки с ресурсами", hint: "Еда, топливо, патроны, медикаменты, материалы.",
            asset: |a| in_dir(a, "Items/ResourceItems/"), prop: weight, int: false, min1: false },
        Rule { id: "w_ammo", group: "Вес", label: "Вес: патроны", hint: "",
            asset: |a| in_dir(a, "Items/Ammo/"), prop: weight, int: false, min1: false },
        Rule { id: "w_cons", group: "Вес", label: "Вес: расходники", hint: "Аптечки, еда, гранаты и т.п.",
            asset: |a| in_dir(a, "Items/Consumables/"), prop: weight, int: false, min1: false },
        Rule { id: "w_other", group: "Вес", label: "Вес: прочее", hint: "Разное, моды оружия, модули построек, ближний бой.",
            asset: |a| ["Items/MiscellaneousItems/", "Items/Mods/", "Items/FacilityModItems/", "Items/CloseCombatItems/", "Items/DLC2_Daybreak/"].iter().any(|d| in_dir(a, d)),
            prop: weight, int: false, min1: false },
    ]
}

fn is_zoom_table(a: &str) -> bool { a == "Items/RangedWeapons/Design/ZoomModes.uasset" }

/// FOVMultiplier of one zoom step of the guns. Step A = plain aim, step B = after Z (the game turns it on only with a sight or scope).
/// The row "Unarmed" is not a gun, it stays as it is.
fn zoom_value(p: &Prop, all: &[Prop], step: &str) -> bool {
    let Some(row) = p.path.strip_suffix(".FOVMultiplier") else { return false };
    let on = format!("{row}.Enabled");
    row.ends_with(step) && !row.contains("[Unarmed]") && all.iter().any(|q| q.path == on && q.val == Val::Bool(true))
}

/// The game stores a part of the view angle: a smaller number = a stronger zoom. So a zoom rule divides.
/// The aim camera has 60 degrees; 1.5 = 90 degrees, a wider angle breaks the picture.
pub fn zoomed(angle_part: f32, zoom: f32) -> f32 {
    const WIDEST: f32 = 1.5;
    (angle_part / zoom).min(WIDEST.max(angle_part))
}
impl Rule { pub fn is_zoom(&self) -> bool { self.id.starts_with("zoom_") } }

/// Folders we read from the game paks.
pub const DIRS: &[&str] = &["Items/", "GameSystems/Consumables/", "Art/Driveables/", "GameModes/", "GameSystems/Sites/", "GameSystems/Buff/CommunityStatBuffsData", "GameSystems/Buff/FacilitySlotBuffs", "Loot/SearchSettings", "GameSystems/Facility/", "GameSystems/Enclave/CommunityComponentBp"];

/// Value of a CommunityStatBuffsData row whose StatType passes `f`.
fn stat_row(p: &Prop, all: &[Prop], f: fn(&str) -> bool) -> bool {
    let Some(row) = p.path.strip_suffix(".Value") else { return false };
    let st = format!("{row}.StatType");
    all.iter().any(|q| q.path == st && matches!(&q.val, Val::Text(t) if f(t.rsplit("::").next().unwrap_or(t))))
}

#[cfg(test)]
mod tests {
    use super::zoomed;
    #[test]
    fn zoom_divides_the_angle_and_has_a_widest_view() {
        assert_eq!(zoomed(0.5, 2.0), 0.25);
        assert_eq!(zoomed(1.0, 1.0), 1.0);
        assert_eq!(zoomed(1.0, 0.1), 1.5);
        assert_eq!(zoomed(0.33, 0.1), 1.5);
    }
}
