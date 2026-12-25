//! Long work that somebody waits for: how far it is, and whether it has to end.
//!
//! It is here because every crate that works long can reach this one. The host runs a request inside [`watched`]. The
//! work says now and then how much of it is done ([`stop`]) and leaves its loops when the answer is yes; what it has
//! until then is worth nothing. Whoever began it asks [`stopped`] and throws it away, so nothing half done is kept.
//! The engine does both for its commands: only those that say they are long can be stopped, and one that was
//! stopped leaves the drawing as it was.
//!
//! Where nobody watches, [`stop`] only reads a flag of its thread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Hears how much is done, 0 to 1, and says whether to stop. It may be called thousands of times in a second.
pub type Tell = Rc<dyn Fn(f64) -> bool>;

#[derive(Clone, Default)]
struct Watch {
    tell: Option<Tell>,
    stopped: bool,
    /// The most that was told of the work under way.
    told: f64,
    /// The part of it that is being done.
    from: f64,
    size: f64,
}

thread_local! {
    /// Work that may be stopped is under way and somebody watches.
    static ON: Cell<bool> = const { Cell::new(false) };
    static WATCH: RefCell<Watch> = RefCell::new(Watch::default());
}

/// Puts back what was there before, also when the work panics.
struct Back<F: FnMut()>(F);

impl<F: FnMut()> Drop for Back<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Runs `f` with somebody who watches the long work in it.
pub fn watched<R>(tell: Tell, f: impl FnOnce() -> R) -> R {
    let mut was = Some(WATCH.replace(Watch { tell: Some(tell), size: 1.0, ..Watch::default() }));
    let on = ON.replace(false);
    let _back = Back(|| {
        ON.set(on);
        WATCH.replace(was.take().unwrap_or_default());
    });
    f()
}

/// Runs `f`, which can be stopped (`long`) or cannot, whatever it is a part of.
pub fn within<R>(long: bool, f: impl FnOnce() -> R) -> R {
    let was = ON.get();
    let on = long && WATCH.with_borrow(|w| w.tell.is_some());
    if on && !was {
        // It begins at nothing, also after another one.
        WATCH.with_borrow_mut(|w| (w.told, w.from, w.size) = (0.0, 0.0, 1.0));
    }
    ON.set(on);
    let _back = Back(|| ON.set(was));
    f()
}

/// Runs `f`, which is the part of the work from `from` to `to` (0 to 1).
pub fn part<R>(from: f64, to: f64, f: impl FnOnce() -> R) -> R {
    if !ON.get() {
        return f();
    }
    let was = WATCH.with_borrow(|w| (w.from, w.size));
    WATCH.with_borrow_mut(|w| (w.from, w.size) = (was.0 + was.1 * from, was.1 * (to - from)));
    let _back = Back(|| WATCH.with_borrow_mut(|w| (w.from, w.size) = was));
    f()
}

/// Says that `share` (0 to 1) of the work, or of the [`part`] of it, is done. `true`: leave it, nobody wants it any more.
pub fn stop(share: f64) -> bool {
    if !ON.get() {
        return false;
    }
    let (tell, told) = WATCH.with_borrow_mut(|w| {
        let now = w.from + w.size * share;
        // It never goes back, and is a number whatever the work says.
        if now.is_finite() {
            w.told = w.told.max(now.clamp(0.0, 1.0));
        }
        (w.tell.clone().filter(|_| !w.stopped), w.told)
    });
    // Told to stop before.
    let Some(tell) = tell else { return true };
    let stops = tell(told);
    if stops {
        WATCH.with_borrow_mut(|w| w.stopped = true);
    }
    stops
}

/// Whether work was stopped since somebody watches.
pub fn stopped() -> bool {
    WATCH.with_borrow(|w| w.stopped)
}

/// Whether somebody watches and the work may be stopped.
pub fn waited_for() -> bool {
    ON.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A watch that keeps what it hears and stops at a share.
    fn ear(at: f64) -> (Rc<RefCell<Vec<f64>>>, Tell) {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let to = heard.clone();
        let tell = move |v: f64| {
            to.borrow_mut().push(v);
            v >= at
        };
        (heard, Rc::new(tell))
    }

    #[test]
    fn nobody_is_asked_where_nobody_watches() {
        assert!(!stop(0.5));
        assert!(!within(true, || waited_for() || stop(0.5)));
        assert!(!stopped());
        let (heard, tell) = ear(0.0);
        // Watched, but it is nothing that can be stopped.
        assert!(!watched(tell, || stop(0.5) || within(false, || stop(0.7)) || stopped()));
        assert!(heard.borrow().is_empty());
    }

    #[test]
    fn parts_are_shares_of_the_whole_and_it_never_goes_back() {
        let (heard, tell) = ear(2.0);
        watched(tell, || {
            within(true, || {
                stop(0.1);
                part(0.2, 0.6, || {
                    stop(0.0);
                    part(0.5, 1.0, || stop(0.5));
                    stop(0.25);
                });
                stop(0.7);
                stop(f64::NAN);
                stop(f64::INFINITY);
                stop(-3.0);
                stop(9.0);
            });
            // The next one begins at the beginning.
            within(true, || stop(0.3));
        });
        let heard: Vec<f64> = heard.borrow().iter().map(|v| (v * 1000.0).round() / 1000.0).collect();
        assert_eq!(heard, [0.1, 0.2, 0.5, 0.5, 0.7, 0.7, 0.7, 0.7, 1.0, 0.3]);
    }

    #[test]
    fn it_stays_stopped_until_the_watch_ends() {
        let (heard, tell) = ear(0.5);
        watched(tell, || {
            within(true, || {
                assert!(!stop(0.4) && !stopped());
                assert!(stop(0.5) && stopped());
                assert!(stop(0.1), "every loop on the way out leaves");
            });
            assert!(stopped(), "whoever began it still knows");
            assert!(!stop(0.6), "what cannot be stopped goes on");
            assert!(within(true, || stop(0.0)), "nothing else that is long begins");
        });
        assert_eq!(heard.borrow().len(), 2, "nobody is asked again");
        assert!(!stopped());
    }

    #[test]
    fn a_panic_leaves_no_watch_behind() {
        let (_, tell) = ear(0.5);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            watched(tell, || within(true, || part(0.2, 0.4, || if stop(1.0) { 0 } else { std::panic::resume_unwind(Box::new(1)) })))
        }));
        assert!(r.is_err());
        assert!(!waited_for() && !stopped() && !stop(1.0));
    }
}
