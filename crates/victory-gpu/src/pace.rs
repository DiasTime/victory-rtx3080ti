//! An even rhythm for the frames we show: `VICTORY_NATIVE_FPS_CAP=<fps>`
//! (off by default) holds each present until its turn, every `1/fps`
//! seconds. With frame generation 2x at 15 the screen gets an even 30: the
//! generated frames go between real ones that come at one pace, not at
//! whatever the frame before cost (24-34 shown on an i5-13400F, real frames
//! of 50-70 ms). A frame that comes late is shown at once and the rhythm
//! starts again from it; only an early one waits.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The interval asked for, if any.
fn every() -> Option<Duration> {
    static EVERY: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        let fps: f64 = std::env::var("VICTORY_NATIVE_FPS_CAP").ok()?.trim().parse().ok()?;
        if !(1.0..=1000.0).contains(&fps) {
            return None;
        }
        let every = Duration::from_secs_f64(1.0 / fps);
        tracing::info!(fps, ms = every.as_secs_f64() * 1e3, "presents held to an even rhythm (VICTORY_NATIVE_FPS_CAP)");
        Some(every)
    })
}

/// When the next present is due.
static DUE: Mutex<Option<Instant>> = Mutex::new(None);

/// Since the last frame-rate line: presents, those that waited, the
/// microseconds waited.
pub(crate) static STATS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Right before a present: waits until it is due ([`every`]).
pub(crate) fn wait_turn() {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(every) = every() else {
        return;
    };
    let mut due = DUE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    STATS[0].fetch_add(1, Relaxed);
    match *due {
        Some(at) if at > now => {
            sleep_until(at);
            STATS[1].fetch_add(1, Relaxed);
            STATS[2].fetch_add((at - now).as_micros() as u64, Relaxed);
            // The rhythm is kept: the next one is due an interval after this
            // one was, not after it was shown.
            *due = Some(at + every);
        }
        // Late, or the first: shown now, and the rhythm starts from here.
        _ => *due = Some(now + every),
    }
}

/// Sleeps until `at` with a high-resolution timer, then spins the last
/// fraction of a millisecond.
fn sleep_until(at: Instant) {
    use windows_sys::Win32::System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS,
        WaitForSingleObject,
    };
    thread_local! {
        static TIMER: windows_sys::Win32::Foundation::HANDLE = {
            // SAFETY: a timer of our own, kept for the thread's life.
            unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) }
        };
    }
    const SPIN: Duration = Duration::from_micros(500);
    let left = at.saturating_duration_since(Instant::now());
    if left > SPIN {
        let sleep = left - SPIN;
        TIMER.with(|&timer| {
            if timer.is_null() {
                std::thread::sleep(sleep);
                return;
            }
            // Relative, in 100 ns units.
            let due = -((sleep.as_nanos() / 100) as i64);
            // SAFETY: our timer; a relative due time; no completion routine.
            unsafe {
                if SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0) != 0 {
                    WaitForSingleObject(timer, INFINITE);
                } else {
                    std::thread::sleep(sleep);
                }
            }
        });
    }
    while Instant::now() < at {
        std::hint::spin_loop();
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    if every().is_none() {
        return;
    }
    let [all, waited, us] = [0, 1, 2].map(|i| STATS[i].swap(0, Relaxed));
    if all > 0 {
        tracing::info!(
            "presents held to an even rhythm (VICTORY_NATIVE_FPS_CAP), per frame: {:.2} waited, {:.1} ms on average",
            waited as f64 / frames,
            us as f64 / 1000.0 / frames
        );
    }
}
