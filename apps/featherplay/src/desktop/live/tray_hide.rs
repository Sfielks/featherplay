//! Windows reports the window as minimised at the start of the taskbar
//! animation. Keep its button until the animation has had time to finish.
use rune::{Tx, WakeKey};

const HIDE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"trayhide"));
const WAIT: f64 = 0.350;

#[derive(Default)]
pub(super) enum Pending {
    #[default]
    Idle,
    Requested,
    Waiting(f64),
    Cancelled,
}

impl Pending {
    // A show request can precede both its native restore and the next Tx.
    pub(super) fn cancel(&mut self) {
        if !matches!(self, Self::Idle) {
            *self = Self::Cancelled;
        }
    }

    fn poll(
        &mut self,
        tx: &mut Tx,
        minimised: bool,
        reduced: bool,
        minimise: impl FnOnce() -> bool,
    ) -> bool {
        let hide = match *self {
            Self::Idle => return false,
            Self::Cancelled => false,
            Self::Requested => {
                if !minimised && minimise() && !reduced {
                    let end = tx.clock() + WAIT;
                    *self = Self::Waiting(end);
                    tx.wake_at_key(HIDE, end);
                    return false;
                }
                true
            }
            Self::Waiting(end) => {
                if minimised && tx.clock() < end {
                    return false;
                }
                minimised
            }
        };
        *self = Self::Idle;
        tx.cancel_wake(HIDE);
        hide
    }
}

#[cfg(windows)]
pub(super) fn stop(s: &mut crate::State, tx: &mut Tx) {
    s.desktop.tray_hide = Pending::Idle;
    tx.cancel_wake(HIDE);
}

#[cfg(windows)]
pub(super) fn poll(s: &mut crate::State, tx: &mut Tx) -> bool {
    use featherplay_platform::window;

    if matches!(s.desktop.tray_hide, Pending::Idle) {
        return false;
    }
    if s.quit || s.desktop.hidden || !super::can_hide(s) {
        stop(s, tx);
        return false;
    }
    if matches!(s.desktop.tray_hide, Pending::Requested) && crate::lyrics::exit_immersive(s) {
        // poll_immersive asks for the end of full screen later in this turn.
        tx.wake_at_key(HIDE, tx.clock());
        return true;
    }
    let Some(w) = &s.desktop.window else {
        return false;
    };
    // Minimised before it has left full screen, the window would come back as
    // large as the screen, or not hide at all if it was maximised.
    #[cfg(not(feature = "probe"))]
    if matches!(s.desktop.tray_hide, Pending::Requested) && crate::lyrics::full_screen_changes() {
        tx.wake_at_key(HIDE, tx.clock());
        return false;
    }
    let hide = s.desktop.tray_hide.poll(
        tx,
        w.is_minimized() == Some(true),
        s.wheel.reduced.get(),
        || {
            w.with_raw_handle(|raw| {
                let Some(h) = window::Handle::from_raw(raw.as_raw()) else {
                    return false;
                };
                window::minimise(h);
                window::is_minimised(h) && window::animations_enabled()
            })
            .unwrap_or(false)
        },
    );
    hide && super::to_the_tray(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{App, AppSpec, Env, Runtime};

    #[derive(Default)]
    struct Window {
        pending: Pending,
        minimised: bool,
        reduced: bool,
        failed: bool,
        hides: usize,
    }

    fn close(mut window: Window) -> Runtime<Window> {
        let size = (100., 100.);
        let mut spec = AppSpec::without_init("test", size, |_: &Window, _| rune::el());
        spec.poll = Some(|w, _, tx| {
            if w.pending.poll(tx, w.minimised, w.reduced, || {
                w.minimised = !w.failed;
                w.minimised
            }) {
                w.hides += 1;
            }
            false
        });
        window.pending = Pending::Requested;
        let mut rt = App::new(spec)
            .with_state(window)
            .headless_runtime(size, Env::new(true, 1.));
        rt.frame(0.);
        rt
    }

    #[test]
    fn close_minimises_then_hides_once_unless_restored() {
        let mut rt = close(Window::default());
        assert!(rt.state.minimised);
        assert_eq!(rt.wake_deadline(), Some(0.350));
        rt.frame(0.349);
        assert_eq!(rt.state.hides, 0);
        rt.frame(0.002);
        assert_eq!(rt.state.hides, 1);
        assert!(rt.state.minimised);
        assert_eq!(rt.wake_deadline(), None);
        rt.frame(1.);
        assert_eq!(rt.state.hides, 1);

        for forwarded in [true, false] {
            let mut rt = close(Window::default());
            if forwarded {
                // The native restore may still be queued at the deadline.
                rt.state.pending.cancel();
            } else {
                rt.state.minimised = false;
            }
            rt.frame(0.1);
            assert_eq!(rt.wake_deadline(), None);
            rt.frame(1.);
            assert_eq!(rt.state.hides, 0);
        }
    }

    #[test]
    fn reduced_motion_or_no_new_minimise_hides_immediately() {
        for (minimised, reduced, failed) in [
            (false, true, false),
            (true, false, false),
            (false, false, true),
        ] {
            let rt = close(Window {
                minimised,
                reduced,
                failed,
                ..Default::default()
            });
            assert_eq!(rt.state.hides, 1);
            assert_eq!(rt.state.minimised, !failed);
            assert_eq!(rt.wake_deadline(), None);
        }
    }
}
