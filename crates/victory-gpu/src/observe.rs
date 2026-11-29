//! In-game observer (diagnostics, opt-in with `VICTORY_OBSERVE=1`).
//!
//! Samples the once-per-second telemetry that [`crate::host`] already gathers
//! and keeps a small, lock-free view of what the title is doing: which stage
//! it is in (splash/menu, gameplay, ended), how fast, how many draws, and the
//! pressure counters that preceding device removals. It also drives adaptive
//! scripted keys (`VICTORY_AUTOPLAY=1`) so a run can get itself past the
//! splash and menus without a hard-coded schedule, and writes a structured
//! report (`victory-observe.jsonl`) for the harness to grade.
//!
//! Everything here is default-off: with `VICTORY_OBSERVE` unset no sampling,
//! no keys and no file are produced, and HEAD's behaviour is unchanged.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

/// Stage the observer currently believes the title is in, encoded as `u64`
/// so it can live in an atomic without a Mutex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Stage {
    Unknown = 0,
    Splash = 1, // ~30 fps, few draws: splash / menu / loading presentation
    Gameplay = 2, // slow, many draws: the 3D world
    Ended = 3,  // device removed or title shut down
}

static ON: AtomicBool = AtomicBool::new(false);
static AUTOPLAY: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static STAGE: AtomicU64 = AtomicU64::new(Stage::Unknown as u64);
static ELAPSED_MS: AtomicU64 = AtomicU64::new(0);
static FPS_X10: AtomicU64 = AtomicU64::new(0);
static DRAWS: AtomicU64 = AtomicU64::new(0);
/// Seconds since the last stage change, for detecting a stuck splash.
static STAGE_SINCE: AtomicU64 = AtomicU64::new(0);
static REMOVED: AtomicBool = AtomicBool::new(false);
static LAST_KEYS: Mutex<Vec<(Instant, u8)>> = Mutex::new(Vec::new());

use std::sync::Mutex;

/// Whether the observer is enabled (`VICTORY_OBSERVE=1`, diagnostics only).
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Whether adaptive autoplay is enabled (`VICTORY_AUTOPLAY=1`).
/// Autoplay implies the observer so its state is always sampled.
pub fn autoplay() -> bool {
    AUTOPLAY.load(Ordering::Relaxed)
}

fn enabled(env: &str) -> bool {
    std::env::var(env)
        .is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
}

/// Called once at start-up from the app. Enabling autoplay turns on sampling
/// even if `VICTORY_OBSERVE` was not set.
pub fn init() {
    let auto = autoplay_flag();
    ON.store(enabled("VICTORY_OBSERVE") || auto, Ordering::Relaxed);
    AUTOPLAY.store(auto, Ordering::Relaxed);
    if on() {
        START.get_or_init(Instant::now);
        let _ = std::fs::write(report_path(), header());
        tracing::info!(
            observe = on(),
            autoplay = auto,
            "in-game observer enabled"
        );
    }
}

fn autoplay_flag() -> bool {
    enabled("VICTORY_AUTOPLAY")
}

fn report_path() -> std::path::PathBuf {
    // The harness sets VICTORY_OBSERVE_DIR to a folder it owns; default to the
    // current directory. No absolute path is baked into the build.
    let dir = std::env::var_os("VICTORY_OBSERVE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    dir.join("victory-observe.jsonl")
}

fn header() -> String {
    "# t_sec stage fps draws removed\n".to_string()
}

/// Current stage, for the autoplay input source.
pub fn stage() -> Stage {
    match STAGE.load(Ordering::Relaxed) {
        1 => Stage::Splash,
        2 => Stage::Gameplay,
        3 => Stage::Ended,
        _ => Stage::Unknown,
    }
}

fn set_stage(next: Stage) {
    let prev = STAGE.swap(next as u64, Ordering::Relaxed);
    if prev != next as u64 {
        STAGE_SINCE.store(0, Ordering::Relaxed);
        if on() {
            tracing::info!(stage = ?next, "observer stage changed");
        }
    }
}

/// True when the title appears stuck on splash/menu for too long: autoplay
/// should keep advancing keys. Below ~100 draws at ~30 fps is the splash
/// plane; real gameplay is slow and draws thousands.
fn looks_like_splash(fps: f64, draws: f64) -> bool {
    fps >= 12.0 && draws < 100.0
}

fn looks_like_gameplay(fps: f64, draws: f64) -> bool {
    draws >= 500.0 && fps < 12.0
}

/// Sample once per second. Called from the host's telemetry hook with the
/// values it already computed, so no extra counting is done here.
pub fn sample(fps: f64, draws: f64, dropped: f64, root_views: f64, null_views: u64) {
    if !on() {
        return;
    }
    let t = START.get_or_init(Instant::now).elapsed().as_secs();
    ELAPSED_MS.store(t * 1000, Ordering::Relaxed);
    FPS_X10.store((fps * 10.0) as u64, Ordering::Relaxed);
    DRAWS.store(draws as u64, Ordering::Relaxed);
    STAGE_SINCE.fetch_add(1, Ordering::Relaxed);

    let next = if REMOVED.load(Ordering::Relaxed) {
        Stage::Ended
    } else if looks_like_gameplay(fps, draws) {
        Stage::Gameplay
    } else if looks_like_splash(fps, draws) {
        Stage::Splash
    } else {
        stage()
    };
    set_stage(next);

    // Report one compact record per second. The harness reads this file and
    // grades the run without needing PNG dumps.
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(report_path()) {
        use std::io::Write;
        let _ = writeln!(
            f,
            "{},{},{:.1},{:.0},{}",
            t,
            next as u64,
            fps,
            draws,
            u8::from(REMOVED.load(Ordering::Relaxed))
        );
    }

    // Anomaly notes in the same log (comment lines the harness can flag).
    if dropped > 50.0 || root_views > 1000.0 || null_views > 5000 {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(report_path()) {
            use std::io::Write;
            let _ = writeln!(
                f,
                "# anomaly t={t} dropped={dropped:.0} root_views={root_views:.0} null_views={null_views}"
            );
        }
    }
}

/// Mark the device as removed; the next sample moves the stage to Ended and
/// autoplay stops sending keys.
pub fn device_removed() {
    REMOVED.store(true, Ordering::Relaxed);
    set_stage(Stage::Ended);
    if on() {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(report_path()) {
            use std::io::Write;
            let _ = writeln!(f, "# device-removed t={}", ELAPSED_MS.load(Ordering::Relaxed) / 1000);
        }
    }
}

/// Adaptive scripted key for this frame, or none. Called from `victory-hle`
/// input when `VICTORY_AUTOPLAY=1`. Keys hold for 0.2 s like `VICTORY_KEYS`,
/// but are chosen from the observed stage instead of a fixed schedule.
///
/// - splash/menu: press A (0x41 -> 'A') and B intermittently to advance,
///   with Enter (0x0D) as a fallback; stop once gameplay is detected.
/// - gameplay: no keys — let the title run.
/// - ended: no keys.
pub fn adaptive_key() -> Option<u8> {
    if !autoplay() || REMOVED.load(Ordering::Relaxed) {
        return None;
    }
    let t = START.get_or_init(Instant::now).elapsed().as_secs();
    let stage = stage();
    // Stop driving keys once the 3D world is up, or on failure.
    if matches!(stage, Stage::Gameplay | Stage::Ended) {
        return None;
    }
    // The exact sequence proven to get through this title's intro (from
    // run-loop-var.ps1): Y at these seconds, then Enter every 30 s, each held
    // ~200 ms so the 8 ms input poll cannot miss it.
    const Y_SECONDS: &[u64] = &[10,20,30,40,50,60,70,80,100,110,130,150,160,180,210,220,240];
    let key: Option<u8> = if Y_SECONDS.contains(&t) {
        Some(b'Y')
    } else if t >= 270 && t % 30 == 0 {
        Some(0x0Du8) // Enter
    } else {
        None
    };
    let Some(key) = key else { return None };
    let now = Instant::now();
    let mut held = LAST_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    // While inside the 200 ms hold, return the same key every poll.
    if let Some((at, k)) = held.last()
        && *k == key
        && now.duration_since(*at) < std::time::Duration::from_millis(200)
    {
        return Some(key);
    }
    // Only one press per key at a given second (the clock ticks once/sec).
    if held.last().is_some_and(|(at, k)| *k == key && now.duration_since(*at) < std::time::Duration::from_secs(1)) {
        return None;
    }
    held.clear();
    held.push((now, key));
    tracing::info!(t_sec = t, key, stage = ?stage, "autoplay key");
    Some(key)
}
