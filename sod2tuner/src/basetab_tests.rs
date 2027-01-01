//! Ways for app_screens.rs to set and read the state of the base tab.
use super::*;

static BASES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// remembers the bases of the game; returns the ones to look at: every 4th, and each with a new slot
pub fn init(d: &Data) -> Vec<usize> {
    let bases = basemap::bases(d);
    let news = layout::read_new();
    let info = basemap::new_info(&bases, &basemap::read_cache().expect("base_maps.txt"), &news);
    let with_new: Vec<usize> = info.iter().flatten().map(|x| x.0).collect();
    assert!(with_new.len() > 3, "newslots.txt must hold new slots");
    *BASES.lock().unwrap() = bases.iter().map(|b| b.short.clone()).collect();
    (0..bases.len()).filter(|i| i % 4 == 0 || with_new.contains(i)).collect()
}
pub fn reset() {
    *ST.lock().unwrap() = None;
    *MSG.lock().unwrap() = String::new();
    *ROWS.lock().unwrap() = None;
}
pub fn busy() -> bool { SCANNING.load(Ordering::SeqCst) }

/// shows base `i`. Mode 1: places a small slot, 2: places a large indoor slot, 3: the first new slot is selected
pub fn choose(i: usize, mode: usize) { *WANT.lock().unwrap() = Some((i, mode)); }
static WANT: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// called by the tab after it made its state
pub(super) fn on_new_state(st: &mut St) {
    let Some((i, mode)) = WANT.lock().unwrap().take() else { return };
    st.base = BASES.lock().unwrap()[i].clone();
    st.add = match mode { 1 => Some(false), 2 => Some(true), _ => None };
    st.shelter = (mode == 2).then_some(true);
    st.sel = (mode == 3).then_some(Id::New(0));
}

pub fn state() -> String {
    let st = ST.lock().unwrap();
    let s = st.as_ref().map(|s| format!("{} {:?} {:?} {:?} {:.4} {:?}", s.base, s.add, s.shelter, s.sel, s.zoom, s.pan));
    format!("{s:?} {:?}", MSG.lock().unwrap())
}
