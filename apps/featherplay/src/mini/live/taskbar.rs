//! A click in the hidden-icons flyout can leave Explorer holding focus.
//! Watch only until the panel gets focus, when its normal blur takes over.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use featherplay_platform::window::{self, Edge, Handle, PressWatch};
use rune::{ScreenEdge, Tx};

use super::{Panel, Post, dismiss};

const POLL: Duration = Duration::from_millis(250);

pub(super) fn edge() -> ScreenEdge {
    match window::taskbar().map(|bar| bar.edge) {
        Some(Edge::Left) => ScreenEdge::Left,
        Some(Edge::Top) => ScreenEdge::Top,
        Some(Edge::Right) => ScreenEdge::Right,
        _ => ScreenEdge::Bottom,
    }
}

thread_local! {
    static TARGET: RefCell<Option<(Post, u64)>> = const { RefCell::new(None) };
}

fn pressed(class: &str) {
    if matches!(class, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        TARGET.with(|target| {
            if let Ok(target) = target.try_borrow()
                && let Some((post, opening)) = &*target
            {
                dismiss(post, *opening);
            }
        });
    }
}

pub(super) struct Watch {
    _presses: Option<PressWatch>,
    front: Option<Handle>,
    next: Instant,
}

impl Watch {
    pub(super) fn start(post: &Post, opening: u64, tx: &mut Tx) -> Self {
        TARGET.set(Some((post.clone(), opening)));
        tx.wake_after(POLL);
        Self {
            _presses: window::watch_presses(pressed).ok(),
            front: window::foreground().map(|f| f.window),
            next: Instant::now() + POLL,
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        TARGET.set(None);
    }
}

pub(super) fn poll(panel: &mut Panel, _: f64, tx: &mut Tx) -> bool {
    let (Some(watch), Some(shown)) = (&mut panel.watch, &panel.shown) else {
        return false;
    };
    let now = Instant::now();
    if now < watch.next {
        tx.wake_after(watch.next - now);
        return false;
    }
    if let Some(front) = window::foreground()
        && watch.front.replace(front.window) != Some(front.window)
        && !matches!(
            front.class.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "TopLevelWindowForOverflowXamlIsland"
                | "NotifyIconOverflowWindow"
                | "ForegroundStaging"
                | "tray_icon_app"
                | "#32768"
        )
    {
        dismiss(&panel.post, shown.opening);
        panel.watch = None;
    } else {
        watch.next = now + POLL;
        tx.wake_after(POLL);
    }
    false
}
