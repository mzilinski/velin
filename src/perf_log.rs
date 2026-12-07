//! Diagnostic timing log (`<config>/logs/perf.log`) for finding stalls: steps
//! of slow paths are logged with their duration, and a watchdog thread logs
//! whenever the UI thread stops responding, naming the last step it started.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::App;

/// Steps shorter than this are not logged by [`Span`].
const SPAN_THRESHOLD: Duration = Duration::from_millis(15);
/// The UI thread counts as stalled when its heartbeat is older than this.
const STALL_THRESHOLD: Duration = Duration::from_millis(250);
const HEARTBEAT: Duration = Duration::from_millis(100);
/// Heartbeat while Velin is in the background, where stalls are not
/// reported anyway: an idle app should not wake up ten times a second.
const BACKGROUND_HEARTBEAT: Duration = Duration::from_secs(1);
/// Right after start no window is active yet (macOS activates the app a
/// moment later); stalls then are still Velin's own.
const STARTUP_GRACE: Duration = Duration::from_secs(2);
/// A log larger than this is started afresh at launch.
const MAX_LOG_SIZE: u64 = 2 * 1024 * 1024;

struct Log {
    file: Option<File>,
    last_step: String,
}

fn log() -> &'static Mutex<Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(|| {
        // Tests do not write into the real config folder.
        let file = log_path().filter(|_| !cfg!(test)).and_then(|path| {
            std::fs::create_dir_all(path.parent()?).ok()?;
            let too_large = std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_SIZE);
            OpenOptions::new()
                .create(true)
                .append(!too_large)
                .write(true)
                .truncate(too_large)
                .open(path)
                .ok()
        });
        Mutex::new(Log {
            file,
            last_step: String::new(),
        })
    })
}

pub(crate) fn log_path() -> Option<PathBuf> {
    crate::config::VelinConfigDirs::from_system()
        .ok()
        .map(|dirs| dirs.logs_dir().join("perf.log"))
}

fn write_line(log: &mut Log, text: &str) {
    if let Some(file) = log.file.as_mut() {
        let time = chrono::Local::now().format("%H:%M:%S%.3f");
        let _ = writeln!(file, "{time}  {text}");
    }
}

/// Logs `text` and remembers it as the step the UI thread is in.
pub(crate) fn step(text: impl Into<String>) {
    let text = text.into();
    if let Ok(mut log) = log().lock() {
        write_line(&mut log, &text);
        log.last_step = text;
    }
}

/// Logs `text` without changing the current step.
pub(crate) fn note(text: impl AsRef<str>) {
    if let Ok(mut log) = log().lock() {
        write_line(&mut log, text.as_ref());
    }
}

/// Times a step: remembers it as current and logs its duration when dropped
/// (if it took at least [`SPAN_THRESHOLD`]).
#[must_use]
pub(crate) struct Span {
    label: String,
    start: Instant,
}

impl Span {
    pub(crate) fn new(label: impl Into<String>) -> Self {
        let label = label.into();
        if let Ok(mut log) = log().lock() {
            log.last_step = label.clone();
        }
        Self {
            label,
            start: Instant::now(),
        }
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        if let Ok(mut log) = log().lock() {
            if elapsed >= SPAN_THRESHOLD {
                let text = format!("{} – {} ms", self.label, elapsed.as_millis());
                write_line(&mut log, &text);
            }
            // Work after the step (e.g. layout after a render) shows as "nach".
            log.last_step = format!("nach: {}", self.label);
        }
    }
}

fn millis_since(origin: Instant) -> u64 {
    origin.elapsed().as_millis() as u64
}

/// What the watchdog reports about the UI thread.
#[derive(Debug, PartialEq)]
enum WatchEvent {
    /// No heartbeat for `age` ms.
    Stalled { age: u64 },
    /// Beating again after about `after` ms. `backgrounded` when Velin was
    /// no longer active at that beat: the user switched away during the
    /// stall, and part of it may be App Nap rather than Velin.
    Freed { after: u64, backgrounded: bool },
}

/// The watchdog's view of the heartbeat. A stall that starts while Velin is
/// in the background is not reported: macOS (App Nap) then delays Velin's
/// timers on purpose, so a late heartbeat there is no hang.
#[derive(Debug, Default)]
struct Watch {
    /// Last beat before the current stall, and whether it is reported.
    stalled_since: Option<(u64, bool)>,
}

impl Watch {
    /// `now` and `beat` in ms since start; `active` is whether Velin was the
    /// active app at the last beat.
    fn check(&mut self, now: u64, beat: u64, active: bool) -> Option<WatchEvent> {
        let age = now.saturating_sub(beat);
        match self.stalled_since {
            None if age >= STALL_THRESHOLD.as_millis() as u64 => {
                self.stalled_since = Some((beat, active));
                active.then_some(WatchEvent::Stalled { age })
            }
            Some((since, reported)) if beat > since => {
                self.stalled_since = None;
                reported.then(|| WatchEvent::Freed {
                    after: beat.saturating_sub(since),
                    backgrounded: !active,
                })
            }
            _ => None,
        }
    }
}

/// Starts the heartbeat on the UI thread and the watchdog thread that logs
/// every stall of it.
pub(crate) fn start(cx: &mut App) {
    // The last beat in ms since start, shifted left by one, with whether
    // Velin was active in the low bit: one atomic, so the watchdog never
    // pairs a new beat with an old activity (or the reverse).
    static BEAT: AtomicU64 = AtomicU64::new(1);
    let origin = Instant::now();
    note(format!(
        "--- Velin {} gestartet (Protokoll: {}) ---",
        env!("CARGO_PKG_VERSION"),
        log_path()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    ));

    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        loop {
            // A window of Velin has the focus only while it is the active app.
            let active =
                cx.update(|cx| cx.active_window().is_some()) || origin.elapsed() < STARTUP_GRACE;
            BEAT.store(
                (millis_since(origin) << 1) | u64::from(active),
                Ordering::Release,
            );
            timer
                .timer(if active {
                    HEARTBEAT
                } else {
                    BACKGROUND_HEARTBEAT
                })
                .await;
        }
    })
    .detach();

    let _ = std::thread::Builder::new()
        .name("velin-watchdog".into())
        .spawn(move || {
            let mut watch = Watch::default();
            loop {
                // In the background, where nothing is reported, the
                // watchdog sleeps as long as the heartbeat does.
                let active = BEAT.load(Ordering::Acquire) & 1 == 1;
                std::thread::sleep(if active {
                    HEARTBEAT
                } else {
                    BACKGROUND_HEARTBEAT
                });
                let beat = BEAT.load(Ordering::Acquire);
                let event = watch.check(millis_since(origin), beat >> 1, beat & 1 == 1);
                let Some(event) = event else {
                    continue;
                };
                let step = log()
                    .lock()
                    .map(|log| log.last_step.clone())
                    .unwrap_or_default();
                note(match event {
                    WatchEvent::Stalled { age } => {
                        format!("!! UI-Thread hängt (seit {age} ms), Schritt: {step}")
                    }
                    WatchEvent::Freed {
                        after,
                        backgrounded: false,
                    } => {
                        format!("!! UI-Thread wieder frei nach ~{after} ms (zuletzt: {step})")
                    }
                    WatchEvent::Freed {
                        after,
                        backgrounded: true,
                    } => format!(
                        "!! UI-Thread wieder frei nach ~{after} ms, inzwischen im Hintergrund (teils wohl App Nap; zuletzt: {step})"
                    ),
                });
            }
        });
}

#[cfg(test)]
mod watch_tests {
    use super::{Watch, WatchEvent};

    #[test]
    fn a_stall_in_the_foreground_is_reported_with_its_end() {
        let mut watch = Watch::default();
        assert_eq!(watch.check(100, 60, true), None);
        assert_eq!(
            watch.check(400, 100, true),
            Some(WatchEvent::Stalled { age: 300 })
        );
        assert_eq!(watch.check(450, 100, true), None);
        assert_eq!(
            watch.check(700, 650, true),
            Some(WatchEvent::Freed {
                after: 550,
                backgrounded: false
            })
        );
    }

    #[test]
    fn a_stall_ending_in_the_background_is_marked_as_such() {
        let mut watch = Watch::default();
        assert_eq!(
            watch.check(400, 100, true),
            Some(WatchEvent::Stalled { age: 300 })
        );
        // The user switched away meanwhile (Cmd+Tab): App Nap may be part of it.
        assert_eq!(
            watch.check(1500, 1400, false),
            Some(WatchEvent::Freed {
                after: 1300,
                backgrounded: true
            })
        );
    }

    #[test]
    fn a_late_heartbeat_in_the_background_is_not_a_stall() {
        let mut watch = Watch::default();
        assert_eq!(watch.check(400, 100, false), None);
        // Still quiet when it ends, even if Velin is active again by then.
        assert_eq!(watch.check(700, 650, true), None);
        // The next stall in the foreground is reported again.
        assert_eq!(
            watch.check(1000, 700, true),
            Some(WatchEvent::Stalled { age: 300 })
        );
    }
}
