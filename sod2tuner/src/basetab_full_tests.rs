//! The game holds 24 slots per base: the plan must not give a 25th without our DLL.
use super::*;

/// a base with `game` own slots and the new slots `news` (true = removed)
fn base_with(game: usize, news: &[bool]) -> (Slots, St) {
    let slots = (0..game).map(|i| basemap::Slot { id: format!("S{i}"), ..Default::default() }).collect();
    let b = Base { short: "base".into(), title: String::new(), slots, boxes: vec![] };
    let rows = vec![("base".to_string(), "/Game/m".to_string(), "SmallFacilitySlotBp_C_0".to_string(), "S0".to_string())];
    let news: Vec<_> = news.iter().map(|&dead| layout::New { actor: "SmallFacilitySlotBp_C_0".into(), pkg: "/Game/m".into(), n: [0.0; 6], shelter: None, dead }).collect();
    let bases = vec![b];
    let info = basemap::new_info(&bases, &rows, &news);
    let s = Slots { rows, lines: vec![], news, info, lines_changed: false, news_changed: false, max: layout::BASE_SLOTS_MAX, key: None };
    (s, St { key: 0, bases, base: "base".into(), add: Some(false), shelter: None, sel: None, zoom: 1.0, pan: Vec2::ZERO, snap: Snap::Near, yaw: None, drag: None })
}

/// slots in the game's array after one click on the plan, and whether the click added something
fn after_click(game: usize, news: &[bool]) -> (usize, bool) {
    let (mut s, mut st) = base_with(game, news);
    let b = st.bases[0].clone();
    s.place(&mut st, (0, &b), Square { x: 1.0, y: 2.0, z: 0.0, yaw: 0.0, large: false });
    (game + s.news.len(), s.news_changed)
}

/// New slots put on the plan while the game ran never came into the game, and nothing said why
#[test]
fn while_the_game_runs_the_plan_writes_nothing_and_names_the_live_way() {
    let (mut s, mut st) = base_with(9, &[]);
    let b = st.bases[0].clone();
    let at = Square { x: 1.0, y: 2.0, z: 0.0, yaw: 0.0, large: false };
    s.place(&mut st, (0, &b), at);
    assert!(s.news_changed && !s.may_write(true));
    assert!(!s.news_changed && !s.lines_changed, "nothing of it may reach newslots.txt later");
    let (mut s, mut st) = base_with(9, &[]);
    s.place(&mut st, (0, &b), at);
    assert!(s.may_write(false) && s.news_changed);
    for text in [running::HOW, running::TWO_WAYS] {
        assert!(text.contains("F8") && text.contains("Insert"));
        assert_ne!(crate::i18n::english(text), text, "English text is missing");
    }
}

#[test]
fn a_base_never_gets_slot_25() {
    assert_eq!(after_click(18, &[false; 5]), (24, true));
    assert_eq!(after_click(18, &[false; 6]), (24, false));
    assert_eq!(after_click(24, &[]), (24, false));
    // full, but a removed slot gives its number back
    assert_eq!(after_click(18, &[false, true, false, false, false, false]), (24, true));
    // a file that is over the limit already
    assert_eq!(after_click(18, &[false; 8]), (26, false));
}
