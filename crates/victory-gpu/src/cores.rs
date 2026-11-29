//! Which processors our own threads run on, where a processor has two kinds
//! of cores. `cpu_sets` and `keep_on_fast_cores` are fxceless/victory-fork's
//! (`framelog.rs`, commit 0b0074e0, GPL-3.0-or-later, as this).

/// The system's processor sets of group 0: each one's id and its efficiency
/// class (higher is faster).
fn cpu_sets() -> Vec<(u32, u8)> {
    cpu_sets_with_cores().into_iter().map(|(id, class, ..)| (id, class)).collect()
}

/// [`cpu_sets`], each with its physical core's index (two sets of one core
/// are its two hardware threads) and its logical processor's.
fn cpu_sets_with_cores() -> Vec<(u32, u8, u8, u8)> {
    use windows_sys::Win32::System::SystemInformation::{GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut bytes = 0u32;
    // SAFETY: a size query, then the call into a buffer of that size.
    unsafe { GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut bytes, GetCurrentProcess(), 0) };
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
    // SAFETY: as above; the buffer holds `bytes` bytes, aligned for the records.
    let ok = unsafe { GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), bytes, &mut bytes, GetCurrentProcess(), 0) };
    let mut sets = Vec::new();
    let mut at = 0usize;
    while ok != 0 && at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
        // SAFETY: a record inside the buffer; each says its own size.
        let info = unsafe { &*(buffer.as_ptr().cast::<u8>().add(at).cast::<SYSTEM_CPU_SET_INFORMATION>()) };
        if info.Size == 0 {
            break;
        }
        // SAFETY: the record's type is CpuSet (the only one there is).
        let set = unsafe { &info.Anonymous.CpuSet };
        if set.Group == 0 {
            sets.push((set.Id, set.EfficiencyClass, set.CoreIndex, set.LogicalProcessorIndex));
        }
        at += info.Size as usize;
    }
    sets
}

/// The sets of the fastest class, if there are slower ones too.
fn fast_of(sets: &[(u32, u8)]) -> Vec<u32> {
    let best = sets.iter().map(|c| c.1).max().unwrap_or(0);
    let fast: Vec<u32> = sets.iter().filter(|c| c.1 == best).map(|c| c.0).collect();
    if fast.len() == sets.len() { Vec::new() } else { fast }
}

/// `VICTORY_SUBMIT_CORE=1`: the submitting thread gets a fast core of its own,
/// both of its hardware threads: it runs on one of them, nothing else of the
/// process on either (the process's default sets leave the core out, and so do
/// the fast cores our helpers ask for), at `VICTORY_SUBMIT_PRIORITY` (2,
/// highest; it was above normal). Off by default.
///
/// Why: it is the frame's wall, always busy with a submission, and yet a
/// profile of a walk (i5-13400F, 6 fast cores with two threads each and 4
/// slow ones, all of them busy) had it on a processor 65 % of the time; with
/// the title's threads, eight translating lists and our helpers all about,
/// it shared its core with one of them or waited for one.
///
/// By default (`VICTORY_SUBMIT_CORE` unset or `prio`) the thread keeps the
/// fast cores it shares with the others and only runs at
/// `VICTORY_SUBMIT_PRIORITY` (2, highest); `0`: above normal, as before.
/// Walks on that PC, one build, runs interleaved: priority 57.2 / 54.9 ms,
/// a core of its own 57.4 / 54.5 / 56.9 / 56.7 (helpers slower without the
/// core, refreshes 21 ms a frame instead of 17), neither 56.9 / 60.2 / 62.0 /
/// 59.4.
fn submit_core_asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SUBMIT_CORE").is_some_and(|v| v == "1"))
}

/// With [`submit_core_asked`], where the processor has two kinds of cores and
/// at least three fast ones: the set the submitting thread runs on, both sets
/// of its core, and every set of the others. The last fast core is taken (the
/// first takes most of the system's interrupts). Also the mask of its two
/// logical processors.
fn carved() -> Option<&'static (u32, Vec<u32>, Vec<u32>, usize)> {
    static CARVED: std::sync::OnceLock<Option<(u32, Vec<u32>, Vec<u32>, usize)>> = std::sync::OnceLock::new();
    CARVED
        .get_or_init(|| {
            if !submit_core_asked() {
                return None;
            }
            let sets = cpu_sets_with_cores();
            let fast = fast_of(&sets.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>());
            let mut cores: Vec<u8> = sets.iter().filter(|s| fast.contains(&s.0)).map(|s| s.2).collect();
            cores.sort_unstable();
            cores.dedup();
            if cores.len() < 3 {
                tracing::info!(fast_cores = cores.len(), "VICTORY_SUBMIT_CORE=1: too few fast cores to keep one for the submitting thread");
                return None;
            }
            let core = *cores.last()?;
            let siblings: Vec<u32> = sets.iter().filter(|s| s.2 == core).map(|s| s.0).collect();
            let rest: Vec<u32> = sets.iter().filter(|s| s.2 != core).map(|s| s.0).collect();
            let mask = sets.iter().filter(|s| s.2 == core && u32::from(s.3) < usize::BITS).fold(0usize, |m, s| m | 1 << s.3);
            Some((siblings[0], siblings, rest, mask))
        })
        .as_ref()
}

/// The logical processors of group 0 kept for the submitting thread
/// ([`submit_core_asked`]; 0: none): the title's own affinity masks leave them
/// out (`victory_hle`'s `SetThreadGroupAffinity`), as the process's default sets do.
pub fn kept_for_submitting() -> usize {
    carved().map_or(0, |c| c.3)
}

/// The calling thread, the submitting one, on its own core ([`submit_core_asked`]),
/// and the rest of the process off it. Else as [`keep_on_fast_cores`].
pub(crate) fn keep_submit_on_its_own_core() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, SetProcessDefaultCpuSets, SetThreadPriority, SetThreadSelectedCpuSets,
    };
    let Some((mine, siblings, rest, _)) = carved() else {
        keep_on_fast_cores("victory-submit");
        // By default (or `VICTORY_SUBMIT_CORE=prio`): no core of its own, only
        // the priority; `VICTORY_SUBMIT_CORE=0`: above normal, as before.
        if std::env::var_os("VICTORY_SUBMIT_CORE").is_none_or(|v| v != "0") {
            let priority = std::env::var("VICTORY_SUBMIT_PRIORITY").ok().and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(2).clamp(-2, 2);
            // SAFETY: this thread's own priority.
            let raised = unsafe { SetThreadPriority(GetCurrentThread(), priority) } != 0;
            tracing::info!(priority, raised, "the submitting thread's priority (VICTORY_SUBMIT_CORE=prio)");
        }
        return;
    };
    // SAFETY: our own process and thread, and lists of the system's own set ids.
    let (process, thread) = unsafe {
        (
            SetProcessDefaultCpuSets(GetCurrentProcess(), rest.as_ptr(), rest.len() as u32),
            SetThreadSelectedCpuSets(GetCurrentThread(), mine, 1),
        )
    };
    let priority = std::env::var("VICTORY_SUBMIT_PRIORITY").ok().and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(2).clamp(-2, 2);
    // SAFETY: this thread's own priority.
    let raised = unsafe { SetThreadPriority(GetCurrentThread(), priority) } != 0;
    tracing::info!(
        set = *mine,
        core = ?siblings,
        others = rest.len(),
        process = process != 0,
        thread = thread != 0,
        priority,
        raised,
        "the submitting thread has a fast core of its own, the rest of the process the other processors (VICTORY_SUBMIT_CORE=1)"
    );
}

/// `VICTORY_FAST_CORES`: 0: no thread asks; 1: the threads a frame waits for
/// one by one; 2 (the default): the threads they share their work with too;
/// 3: those that work beside the rest as well (lists translated, descriptors
/// made): more threads by then than the fast cores run at a time, while the
/// slow ones stood idle.
fn stage() -> u32 {
    static STAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *STAGE.get_or_init(|| std::env::var("VICTORY_FAST_CORES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(2))
}

/// Asks the system to run the calling thread, which a frame waits for, on
/// the fast cores only, where the processor has two kinds. That fork's submit
/// thread was found on a slow one in 1,529 looks of 24,021. (A selection of
/// processors is a preference the scheduler keeps unless nothing of it is
/// free.) The title's threads are not asked for.
pub(crate) fn keep_on_fast_cores(what: &str) {
    ask(what, 1);
}

/// [`keep_on_fast_cores`] for one of the threads a submission's preparing or
/// a landing shares its work with.
pub(crate) fn keep_helper_on_fast_cores(what: &str) {
    ask(what, 2);
}

/// [`keep_on_fast_cores`] for one of many threads whose work is ahead of what
/// a frame waits for.
pub(crate) fn keep_many_on_fast_cores(what: &str) {
    ask(what, 3);
}

/// The priority our own threads that a frame waits for, and those they share
/// their work with, run at (`VICTORY_HELPER_PRIORITY=<n>`, a thread priority
/// from -2 to 2; not given: as made, normal, the submitting thread above
/// normal). A frame's timeline in the first gameplay area (run timeline,
/// 2026-11-26) had such threads woken and not running yet for 4-11 ms of its
/// chain: the listing threads up to 5.4 ms at a time, while the title's own
/// workers held every processor.
fn helper_priority() -> Option<i32> {
    static PRIORITY: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    *PRIORITY.get_or_init(|| {
        std::env::var("VICTORY_HELPER_PRIORITY").ok().and_then(|v| v.trim().parse::<i32>().ok()).map(|p| p.clamp(-2, 2))
    })
}

fn ask(what: &str, from: u32) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, SetThreadSelectedCpuSets};
    if let Some(priority) = helper_priority() {
        // SAFETY: this thread's own priority.
        let set = unsafe { SetThreadPriority(GetCurrentThread(), priority) } != 0;
        tracing::debug!(what, priority, set, "the thread's priority (VICTORY_HELPER_PRIORITY)");
    }
    if stage() < from {
        return;
    }
    static FAST: std::sync::OnceLock<(Vec<u32>, usize)> = std::sync::OnceLock::new();
    let (fast, of) = FAST.get_or_init(|| {
        let sets = cpu_sets();
        let mut fast = fast_of(&sets);
        // The submitting thread's own core is nobody else's.
        if let Some((_, siblings, ..)) = carved() {
            fast.retain(|id| !siblings.contains(id));
        }
        (fast, sets.len())
    });
    // All alike (or nothing known): nothing to ask for.
    if fast.is_empty() {
        return;
    }
    // SAFETY: our own thread and a list of the system's own set ids.
    let ok = unsafe { SetThreadSelectedCpuSets(GetCurrentThread(), fast.as_ptr(), fast.len() as u32) };
    if ok == 0 {
        tracing::warn!(what, error = %std::io::Error::last_os_error(), "the thread could not be kept on the fast cores");
    } else {
        tracing::info!(what, fast = fast.len(), of, "the thread is kept on the fast cores (VICTORY_FAST_CORES=0: not)");
    }
}

/// Whether the threads the submitting thread waits for run at its priority
/// (`VICTORY_HELPER_PRIORITY`, on unless `0`; `VICTORY_AB` can flip it while
/// the title runs): above normal, ahead of the title's threads and of the
/// threads that translate lists. They are the threads that spread its work
/// (`shadow::wide`, the pools of `land`), the one that makes the heaps'
/// records and the one that passes over the heap's views beside the lists.
///
/// On a processor with six cores (i5-12400F, 12 threads) the title's threads
/// and eight translating lists kept every core busy, and the submitting
/// thread (above normal since `queue::behind`) stood waiting for helpers at
/// normal priority that were not running. Measured with `VICTORY_AB` in one
/// run (run10, Series S at 540p, medians of 5-second windows in the world,
/// off / on): 8.6 / 9.6 fps, refreshes 23.1 / 17.6 ms a frame, waiting for
/// the heaps' records 6.2 / 2.5 ms, the card idle behind the submitting
/// thread 24.7 / 13.2 ms. Lowering the translating threads below normal as
/// well made each list call about 5 % slower, with no clear gain of its own.
fn helpers_raised() -> bool {
    crate::toggled!("VICTORY_HELPER_PRIORITY")
}

/// A helper's priority ([`helpers_raised`]). [`Self::keep`] is called before
/// each piece of work; it asks the system only when the switch has changed.
pub(crate) struct Priority {
    applied: Option<bool>,
}

impl Priority {
    pub(crate) fn new() -> Self {
        let mut priority = Self { applied: None };
        priority.keep();
        priority
    }

    pub(crate) fn keep(&mut self) {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL,
        };
        let on = helpers_raised();
        if self.applied == Some(on) {
            return;
        }
        let priority = if on { THREAD_PRIORITY_ABOVE_NORMAL } else { THREAD_PRIORITY_NORMAL };
        // SAFETY: our own thread.
        unsafe { SetThreadPriority(GetCurrentThread(), priority) };
        self.applied = Some(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_cores_are_those_of_the_best_class_if_there_is_a_worse_one() {
        assert_eq!(fast_of(&[(256, 1), (257, 1), (258, 0)]), [256, 257]);
        assert!(fast_of(&[(256, 0), (257, 0)]).is_empty());
        assert!(fast_of(&[]).is_empty());
        assert!(!cpu_sets().is_empty());
        std::thread::spawn(|| keep_on_fast_cores("test")).join().unwrap();
    }
}
