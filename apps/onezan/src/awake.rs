//! Keeps the screen on while onezan is played: notes from a MIDI keyboard are no input the
//! desktop sees, so without this the screensaver (or the lock, or idle suspend) comes on in the
//! middle of practice.
//!
//! "Played" is a note in the last [`AFTER_NOTE`], or the metronome or a practice run going.
//! Left open and untouched, the screen sleeps as usual. Two requests, each where it works: through
//! `keepawake` (on Linux the desktop's `org.freedesktop.ScreenSaver` inhibit, which KDE, GNOME and
//! hypridle answer, and logind's idle lock; on Windows the display-required power request), and
//! on Linux a Wayland idle inhibitor ([`crate::wayland_idle`]), the only one Hyprland with the
//! Omarchy shell or sway heeds. Taking and releasing them can block, so a thread of its own does
//! that.

use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

/// How long after the last note the screen stays on.
pub const AFTER_NOTE: Duration = Duration::from_mins(10);

/// Whether the screen should stay on at `now`: a note at `last_note` recently enough, or
/// `going` (the metronome or a run). Else how long until it may sleep, for a repaint then.
#[must_use]
pub fn wanted(last_note: Option<Instant>, now: Instant, going: bool) -> (bool, Option<Duration>) {
    if going {
        return (true, None);
    }
    let left = last_note.and_then(|t| AFTER_NOTE.checked_sub(now.saturating_duration_since(t)));
    match left {
        Some(d) if !d.is_zero() => (true, Some(d)),
        _ => (false, None),
    }
}

/// How often the Wayland inhibitor's connection is answered while held.
const KEEP_UP: Duration = Duration::from_secs(5);

/// The requests held, those the system took.
struct Held {
    /// Held for as long as it is kept: dropping it releases it.
    _keepawake: Option<keepawake::KeepAwake>,
    #[cfg(target_os = "linux")]
    wayland: Option<crate::wayland_idle::Inhibit>,
}

impl Held {
    /// Takes every request the system answers; an error (each one's) when none.
    fn take() -> Result<Self, String> {
        let keepawake = keepawake::Builder::default()
            .display(true)
            .idle(true)
            .reason("Playing music")
            .app_name("onezan")
            .app_reverse_domain("io.github.pnahratow.onezan")
            .create()
            .map_err(|e| e.to_string());
        #[cfg(target_os = "linux")]
        {
            match (keepawake, crate::wayland_idle::Inhibit::hold()) {
                (Err(a), Err(b)) => Err(format!("D-Bus: {a}; Wayland: {b}")),
                (keepawake, wayland) => Ok(Self {
                    _keepawake: keepawake.ok(),
                    wayland: wayland.ok(),
                }),
            }
        }
        #[cfg(not(target_os = "linux"))]
        Ok(Self {
            _keepawake: Some(keepawake?),
        })
    }
}

/// The request to keep the screen on, held or not.
pub struct Awake {
    /// To the thread that takes and releases it; `None` when it could not be started.
    tx: Option<Sender<bool>>,
    on: bool,
}

impl Awake {
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<bool>();
        let started = std::thread::Builder::new().name("onezan-awake".into()).spawn(move || {
            let mut held: Option<Held> = None;
            let mut warned = false;
            loop {
                // While held, the Wayland connection is looked after now and then.
                let on = match rx.recv_timeout(KEEP_UP) {
                    Ok(on) => on,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        #[cfg(target_os = "linux")]
                        if let Some(w) = held.as_mut().and_then(|h| h.wayland.as_mut()) {
                            w.keep_up();
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if !on {
                    held = None;
                } else if held.is_none() {
                    match Held::take() {
                        Ok(h) => held = Some(h),
                        Err(e) if !warned => {
                            log::warn!("cannot keep the screen on: {e}");
                            warned = true;
                        }
                        Err(_) => {}
                    }
                }
            }
        });
        Self {
            tx: started
                .inspect_err(|e| log::warn!("cannot keep the screen on: {e}"))
                .ok()
                .map(|_| tx),
            on: false,
        }
    }

    /// Holds the request while `on`, releases it otherwise (only changes go to the thread).
    pub fn set(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if let Some(tx) = &self.tx {
            let _ = tx.send(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_while_played_off_after_a_while_untouched() {
        let now = Instant::now();
        let ago = |s: u64| now.checked_sub(Duration::from_secs(s));
        assert_eq!(wanted(None, now, false), (false, None));
        assert_eq!(wanted(None, now, true), (true, None));
        assert_eq!(wanted(ago(60), now, false), (true, Some(Duration::from_mins(9))));
        assert_eq!(wanted(ago(11 * 60), now, false), (false, None));
        assert_eq!(wanted(ago(11 * 60), now, true), (true, None));
    }
}
