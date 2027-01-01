//! Is the game running now? While it runs, its DLL owns layout.txt and newslots.txt: a change from here would not show in
//! the game and would switch live slots off until the next start. So the page does not write then and says how to do it in the game.
//! Interface: `now` (never waits, for each frame), `sure` (waits for a fresh answer, before a write), `Slots::may_write`.
//! Relies on: basetab::game_running (tasklist). Proved by: tests below. Not inside: the mod pak (write_mod checks by itself).
use super::*;
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(3);
static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
static ASKING: AtomicBool = AtomicBool::new(false);

fn fresh() -> Option<bool> { LAST.lock().unwrap().filter(|l| l.0.elapsed() < FRESH).map(|l| l.1) }
fn ask() -> bool { let r = game_running(); *LAST.lock().unwrap() = Some((Instant::now(), r)); r }

/// last known answer; an old one is asked again on another thread
pub(super) fn now(ctx: &egui::Context) -> bool {
    if fresh().is_none() && !ASKING.swap(true, Ordering::SeqCst) {
        let ctx = ctx.clone();
        std::thread::spawn(move || { ask(); ASKING.store(false, Ordering::SeqCst); ctx.request_repaint(); });
    }
    ctx.request_repaint_after(FRESH);
    LAST.lock().unwrap().is_some_and(|l| l.1)
}
pub(super) fn sure() -> bool { fresh().unwrap_or_else(ask) }

pub(super) const HOW: &str = "Игра запущена: здесь ничего не меняется. Добавь место прямо в игре: на своей базе нажми F8, потом Insert, наведи и нажми левую кнопку. F5 меняет вид места. Перезапуск не нужен.";
pub(super) const TWO_WAYS: &str = "Без перезапуска место добавляется только в самой игре: на своей базе F8, потом Insert, левая кнопка ставит. Здесь, на плане, места меняются при закрытой игре.";

impl Slots {
    /// false = the game runs: the changes of this frame are dropped and the page says what to do instead
    pub(super) fn may_write(&mut self, running: bool) -> bool {
        if running {
            (self.lines_changed, self.news_changed) = (false, false);
            msg(t(HOW).to_string());
        }
        !running
    }
}
