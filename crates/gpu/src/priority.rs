//! How the threads share the processor: the frames first, work in the background after them.
//!
//! A thread made on Linux (so on Android too) starts with the priority of the thread that made it.
//! Android puts the interface's thread of the app in front well above the usual one (nice -10), so
//! what it starts (a brush's pictures drawn ahead, an autosave) and what those start in turn ran as
//! high as the frames did, and took the fast cores from them: a tablet's Dimensity 6400 has two,
//! beside six slow ones. So each thread that works in the background says so as it begins.
//!
//! Only ever a matter of who goes first: refused by the system, a thread works on as it was.

/// The priority of the thread that draws the frames, as nice values go (Android's own for what
/// draws to the screen, `THREAD_PRIORITY_URGENT_DISPLAY`).
#[cfg(target_os = "android")]
const FRAMES: i32 = -8;

/// The usual priority: for work in the background that takes the canvas for a moment now and then,
/// or makes what a stroke may come to wait for (a brush's pictures). Any lower, on a busy processor
/// the frame or the stroke waiting for it would wait longer.
#[cfg(any(target_os = "android", target_os = "linux"))]
const USUAL: i32 = 0;

/// For work whose end nothing waits for (files written or taken away).
#[cfg(any(target_os = "android", target_os = "linux"))]
const ASIDE: i32 = 5;

/// This thread draws the frames: it goes before the rest of the app from here on (Android).
pub fn frames() {
    #[cfg(target_os = "android")]
    if let Err(e) = rustix::process::setpriority_process(None, FRAMES) {
        log::info!("the frames' thread keeps the priority it has: {e}");
    }
}

/// This thread works in the background, though a frame or a stroke may come to wait for it: the
/// usual priority, if it began with a higher one.
pub fn background() {
    #[cfg(any(target_os = "android", target_os = "linux"))]
    no_higher_than(USUAL);
}

/// This thread (with those it makes from here on) does work nothing waits for: below the usual
/// priority.
pub fn aside() {
    #[cfg(any(target_os = "android", target_os = "linux"))]
    no_higher_than(ASIDE);
}

/// This thread's nice value at `nice` at the least: one lower in priority already stays there.
/// (Linux has a priority for each thread; elsewhere the same call means the whole app.)
#[cfg(any(target_os = "android", target_os = "linux"))]
fn no_higher_than(nice: i32) {
    use rustix::process::{getpriority_process, setpriority_process};
    let set =
        getpriority_process(None).and_then(|now| if now < nice { setpriority_process(None, nice) } else { Ok(()) });
    if let Err(e) = set {
        log::debug!("a thread in the background keeps the priority it has: {e}");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use rustix::process::{getpriority_process, setpriority_process};

    /// A thread put aside lowers itself and those it makes, not the one that made it; and one
    /// lower already isn't raised.
    #[test]
    fn a_thread_put_aside_lowers_itself_and_those_it_makes() {
        let nice = || getpriority_process(None).expect("a thread's priority");
        std::thread::spawn(move || {
            let before = nice();
            let (own, made) = std::thread::spawn(move || {
                super::aside();
                (nice(), std::thread::spawn(nice).join().expect("a thread"))
            })
            .join()
            .expect("a thread");
            assert_eq!(own, before.max(super::ASIDE));
            assert_eq!(made, own, "a thread starts as the one that made it");
            assert_eq!(nice(), before, "the thread that made it goes on as it was");
            setpriority_process(None, 12).expect("a priority lowered");
            super::background();
            super::aside();
            assert_eq!(nice(), 12);
        })
        .join()
        .expect("a thread");
    }
}
