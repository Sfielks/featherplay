//! What has to hold in every frame of a journey, and at its end.
use std::collections::{HashMap, HashSet};

use rune::{NodeId, Pick, Runtime};

use crate::scene::Place;
use crate::{State, menus};

/// What went wrong. While a journey shrinks, only the same rule counts.
#[derive(Clone, Debug)]
pub(super) struct Broken {
    pub rule: &'static str,
    pub what: String,
}

pub(super) type Verdict = Result<(), Broken>;

pub(super) fn broken(rule: &'static str, what: String) -> Verdict {
    Err(Broken { rule, what })
}

/// The most a spring of the app covers in one frame, with some room.
const STEP: f32 = 0.13;
/// Moved by `scene` and by the sidebar on their own clocks.
const LAYERS: [&str; 6] = [
    "now-field",
    "queue-panel",
    "queue-card",
    "queue-overlay",
    "drawer",
    "page-body",
];
/// These lie over the window, one above the other, and hide what is below.
const COVERS: [&str; 5] = [
    "now-field",
    "lyrics-window",
    "queue-overlay",
    "drawer",
    "dialog-layer",
];
/// Nothing but a new size moves these.
const FIXED: [&str; 2] = ["player-bar", "library-layer"];

#[derive(Clone)]
pub(super) struct Item {
    pub id: Option<NodeId>,
    pub path: String,
    pub key: Option<String>,
    pub rect: [f32; 4],
    /// What its lists and the window leave of it.
    pub visible: [f32; 4],
    pub opacity: f32,
    pub text: Option<String>,
    pub inert: bool,
    pub exiting: bool,
    pub disabled: bool,
    pub focused: bool,
    pub press: bool,
    /// It has a colour or a text of its own.
    shows: bool,
    asked: bool,
    loose: bool,
    clipped: bool,
}

impl Item {
    pub fn is(&self, key: &str) -> bool {
        self.key.as_deref() == Some(key)
    }

    pub fn within(&self, key: &str) -> bool {
        self.path.split('/').any(|part| part == key)
    }

    pub fn drawn(&self) -> bool {
        self.visible[2] > 0.5 && self.visible[3] > 0.5 && self.opacity > 0.
    }

    pub fn middle(&self) -> (f32, f32) {
        let [x, y, w, h] = self.visible;
        (x + w / 2., y + h / 2.)
    }

    /// The same element, or one inside the other.
    fn family(&self, path: &str) -> bool {
        let inside = |a: &str, b: &str| {
            a.strip_prefix(b)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        inside(path, &self.path) || inside(&self.path, path)
    }

    fn cover(&self) -> Option<usize> {
        cover(&self.path)
    }
}

fn cover(path: &str) -> Option<usize> {
    COVERS
        .iter()
        .rposition(|key| path.split('/').any(|part| part == *key))
}

/// The window as one frame drew it.
pub(super) struct Look {
    pub items: Vec<Item>,
    size: (f32, f32),
    moving: bool,
    place: Place,
}

impl Look {
    pub fn new(rt: &Runtime<State>, size: (f32, f32)) -> Self {
        let core = rt.core();
        let nodes = &core.tree.nodes;
        let at: HashMap<&str, usize> = (0..nodes.len())
            .map(|i| (nodes[i].path.as_str(), i))
            .collect();
        let moving = rt.state.scene.moving();
        let items = rt.elements().into_iter().map(|e| {
            let i = at.get(e.path.as_str()).copied();
            let up = || std::iter::successors(i, |&i| nodes[i].parent());
            let asked = up().any(|i| {
                nodes[i].cold.trace_name.is_some()
                    || moving
                        && nodes[i]
                            .key
                            .as_deref()
                            .is_some_and(|key| LAYERS.contains(&key))
            });
            Item {
                id: i.map(|i| nodes[i].id),
                press: i.is_some_and(|i| nodes[i].handlers.on_press.is_some()),
                loose: !e.exiting
                    && i.is_some_and(|i| {
                        nodes[i].cold.trace_name.is_none() && !nodes[i].instant_changes()
                    }),
                clipped: e.visible != e.rect,
                shows: e.fill.a > 0. || e.text.is_some(),
                asked,
                path: e.path,
                key: e.key,
                rect: e.rect,
                visible: {
                    let [x, y, w, h] = e.visible;
                    let (left, top) = (x.max(0.), y.max(0.));
                    let (right, foot) = ((x + w).min(size.0), (y + h).min(size.1));
                    [left, top, (right - left).max(0.), (foot - top).max(0.)]
                },
                opacity: e.opacity * e.layer_opacity,
                text: e.text,
                inert: e.inert,
                exiting: e.exiting,
                disabled: e.disabled,
                focused: e.focused,
            }
        });
        Self {
            items: items.collect(),
            size,
            moving,
            place: rt.state.scene.place(),
        }
    }

    pub fn find(&self, key: &str) -> Option<&Item> {
        self.items.iter().find(|e| e.is(key) && !e.exiting)
    }

    fn opacity(&self, key: &str) -> f32 {
        self.find(key).map_or(0., |e| e.opacity)
    }
}

/// What a press at this place would reach.
pub(super) fn takes(rt: &Runtime<State>, (x, y): (f32, f32)) -> Option<String> {
    rt.core()
        .element_at_with(x, y, Pick::new().interactive(true))
        .map(|p| p.path.as_str().to_owned())
}

/// Whether a press at its middle reaches this control.
pub(super) fn reachable(rt: &Runtime<State>, e: &Item) -> bool {
    e.drawn()
        && !e.inert
        && !e.disabled
        && takes(rt, e.middle()).is_some_and(|path| e.family(&path))
}

pub(super) fn frame(rt: &Runtime<State>, now: &Look, was: &Look) -> Verdict {
    if let Some(report) = rt.panic_report() {
        return broken("panic", format!("{report:?}"));
    }
    layout(now, false)?;
    one_scene(rt, now)?;
    focus(rt, now)?;
    reach(rt, now)?;
    if now.size == was.size {
        jumps(now, was)?;
    }
    Ok(())
}

/// The page takes its new width as the sidebar sets off, so until that has
/// arrived it hangs over the edge.
pub(super) fn layout(now: &Look, rested: bool) -> Verdict {
    let (w, h) = now.size;
    let sliding = !rested
        && now
            .find("page-content")
            .is_some_and(|e| e.rect[0] + e.rect[2] > w + 1.);
    for e in &now.items {
        if !e.rect.iter().chain([&e.opacity]).all(|v| v.is_finite()) {
            return broken("a number", format!("{} is at {:?}", e.path, e.rect));
        }
        let [x, y, ew, eh] = e.rect;
        let out = x < -1. || y < -1. || x + ew > w + 1. || y + eh > h + 1.;
        // What scrolls is cut by its list, and what slides in is on its way.
        let slides = now.moving
            || e.asked
            || sliding && e.within("page-content")
            || !rested && e.within("drawer");
        if out && e.press && !e.inert && !e.clipped && !slides {
            return broken("outside", format!("{} is at {:?}", e.path, e.rect));
        }
    }
    Ok(())
}

fn one_scene(rt: &Runtime<State>, now: &Look) -> Verdict {
    // A dialog or the drawer takes all input from both.
    let free = rt.core().active_modal().is_none();
    let live = |key: &str| {
        now.find(key)
            .is_some_and(|e| !e.inert && e.rect[2] > 0. && e.rect[3] > 0.)
    };
    let views = ["library-layer", "now-field", "lyrics-window"].map(live);
    let count = views.iter().filter(|&&v| v).count();
    if free && count != 1 && now.place != Place::Beside {
        return broken(
            "one scene",
            format!("library, song and lyrics take input: {views:?}"),
        );
    }
    for e in &now.items {
        if e.exiting && !e.asked && e.drawn() {
            return broken("left behind", format!("{} is still drawn", e.path));
        }
        if e.loose {
            return broken("left behind", format!("{} would fade unasked", e.path));
        }
    }
    Ok(())
}

fn focus(rt: &Runtime<State>, now: &Look) -> Verdict {
    for e in now.items.iter().filter(|e| e.focused) {
        if e.inert || e.exiting || e.rect[2] <= 0. || e.rect[3] <= 0. {
            let state = (e.inert, e.exiting, e.rect);
            return broken("focus", format!("on {}, {state:?}", e.path));
        }
        // It may have been scrolled out of its list.
        if !e.drawn() {
            continue;
        }
        let (x, y) = e.middle();
        if let Some(top) = rt.core().element_at(x, y)
            && !e.family(top.path.as_str())
            && cover(top.path.as_str()) > e.cover()
            // Kept for the way back while the song sinks over it.
            && !now.moving
        {
            let top = top.path.as_str();
            return broken("focus", format!("on {}, under {top}", e.path));
        }
    }
    Ok(())
}

fn reach(rt: &Runtime<State>, now: &Look) -> Verdict {
    for e in &now.items {
        if !e.press || e.inert || e.disabled || e.exiting || !e.drawn() {
            continue;
        }
        let (x, y) = e.middle();
        let hit = takes(rt, (x, y));
        if hit.as_deref().is_some_and(|path| e.family(path)) {
            continue;
        }
        let front = rt.core().element_at(x, y);
        let front = front.as_ref().map(|p| p.path.as_str());
        // Something else is seen there, and that is what a person presses. The
        // scrim of a sheet that sets off is still clear.
        let empty = |path: &str| {
            // The first press on lyrics without controls only brings those back.
            if path.ends_with("/lyrics-reveal") {
                return false;
            }
            let mut inside = now.items.iter().filter(|i| {
                i.path
                    .strip_prefix(path)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            });
            inside.next().is_some_and(|first| !first.shows) && inside.next().is_none()
        };
        if front.is_some_and(|path| !e.family(path))
            && (now.moving || !hit.as_deref().is_some_and(empty))
        {
            continue;
        }
        return broken("reach", format!("{} is seen, {hit:?} is pressed", e.path));
    }
    Ok(())
}

fn jumps(now: &Look, was: &Look) -> Verdict {
    for key in FIXED {
        if let (Some(a), Some(b)) = (was.find(key), now.find(key))
            && a.rect[2] > 0.
            && b.rect[2] > 0.
            && a.rect != b.rect
        {
            return broken("jump", format!("{key}: {:?} to {:?}", a.rect, b.rect));
        }
    }
    let song = (was.opacity("now-field"), now.opacity("now-field"));
    // The lyrics on their own replace the song at once.
    let swapped = |l: &Look| l.find("lyrics-window").is_some();
    if (song.0 - song.1).abs() > STEP && !swapped(now) && !swapped(was) {
        return broken("jump", format!("the song's opacity: {song:?}"));
    }
    let panel = |l: &Look| l.find("queue-panel").map(|e| e.rect[0]);
    if let (Some(a), Some(b)) = (panel(was), panel(now))
        && (a - b).abs() > STEP * crate::scene::PANEL + 24.
    {
        return broken("jump", format!("Up next: {a} to {b}"));
    }
    let page = |l: &Look| l.find("page-content").map(|e| e.rect);
    if let (Some(a), Some(b)) = (page(was), page(now))
        && a[2] > 0.
        && b[2] > 0.
        && (a[1] - b[1]).abs() > 8.5
    {
        return broken("jump", format!("the page: {a:?} to {b:?}"));
    }
    Ok(())
}

/// The lines on screen belong to the song that is shown.
pub(super) fn lines(now: &Look, first: Option<&str>, song: &str) -> Verdict {
    let Some(row) = now.find("lyric-0") else {
        return Ok(());
    };
    let text: String = now
        .items
        .iter()
        .filter(|e| row.family(&e.path) && !e.exiting)
        .filter_map(|e| e.text.as_deref())
        .collect();
    let plain = |s: &str| s.split_whitespace().collect::<String>();
    if text.is_empty() || first.is_some_and(|line| plain(&text).contains(&plain(line))) {
        return Ok(());
    }
    broken("late answer", format!("{song} shows the line {text:?}"))
}

/// Everything that is drawn, for a comparison.
pub(super) fn picture(now: &Look) -> Vec<String> {
    now.items
        .iter()
        .filter(|e| e.drawn())
        // Going somewhere and back leaves a history.
        .filter(|e| !e.within("navigation"))
        .map(|e| {
            let rect = e.visible.map(|v| (v * 2.).round() / 2.);
            let text = e.text.as_deref().unwrap_or_default();
            format!("{} {rect:?} {:.2} {text}", unnumbered(&e.path), e.opacity)
        })
        .collect()
}

/// A path without the numbers that count visits.
fn unnumbered(path: &str) -> String {
    let parts = path.split('/').map(|part| {
        let visit = |rest: &str| rest.parse::<u64>().is_ok();
        match part.split_once('-') {
            Some(("browse", rest)) if visit(rest) => "browse-n".to_owned(),
            Some((first, rest)) if visit(first) => format!("n-{rest}"),
            _ => part.to_owned(),
        }
    });
    parts.collect::<Vec<_>>().join("/")
}

pub(super) fn same(first: &[String], last: &[String]) -> Verdict {
    let [a, b]: [HashSet<_>; 2] = [first, last].map(|p| p.iter().collect());
    let gone: Vec<_> = first.iter().filter(|e| !b.contains(e)).take(3).collect();
    let new: Vec<_> = last.iter().filter(|e| !a.contains(e)).take(3).collect();
    if gone.is_empty() && new.is_empty() {
        return Ok(());
    }
    broken("the way back", format!("gone {gone:#?}, new {new:#?}"))
}

/// Whether a dialog, a menu or a panel of the bar keeps the shortcuts away.
pub(super) fn blocked(s: &State) -> bool {
    menus::visible(s) || crate::controls::busy(s)
}
