//! The running game, seen from outside.

/// Is State of Decay 2 running now? (tasklist, no console window)
#[cfg(windows)]
pub(crate) fn game_running() -> bool {
    use std::os::windows::process::CommandExt;
    // the tuner has no console: without this flag Windows opens a black window for a moment
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("tasklist").creation_flags(CREATE_NO_WINDOW).args(["/FI", "IMAGENAME eq StateOfDecay2*", "/NH"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("StateOfDecay2")).unwrap_or(false)
}

/// The game exists for Windows only; other systems only run the tests.
#[cfg(not(windows))]
pub(crate) fn game_running() -> bool { false }
