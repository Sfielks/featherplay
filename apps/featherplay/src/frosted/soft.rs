//! What comes over the page for a moment, and goes again. A menu or a list
//! comes out of what it hangs on, as Up next does: a box uncovers it, whole
//! from the start, and covers it again. A dialog fades. Either way one value
//! moves the blur, the colour, the edge, the shadow and what is on it, so none
//! of them can stay behind. In what has left a view glass finds nothing to
//! blur, so a picture of what was closed stays in the view until it has gone.
//! A picture also shows a menu on its way in. The menu itself lies there
//! unseen at its full size from the start, so that whoever is faster than the
//! movement finds every entry in its place.
use std::cell::RefCell;
use std::rc::Rc;

use rune::{El, Live, Transition};

use super::{Place, each};
use crate::ui::motion::{self, Arrival, Glides, Swell, Tick, speed};
use crate::ui::parts::opening::{between, there};

/// Where a picture goes that did not lie in the window itself.
const LAYER: &str = "home-popup";
/// What is left of one that no longer shows.
const LAST: f32 = 0.01;
/// There and back, of what comes out of its button. Smaller than Up next, it
/// has less far to go.
const OPENS: [f32; 2] = [speed::MARK, speed::TOUCH];

/// What a moving edge cuts comes out of nothing over this much, so that no
/// letter stands there by half. Less than the room around the words.
const EDGE: f32 = 6.;

/// What is uncovered of it. It is wide before it is high: then the first row
/// has its words almost at once.
fn uncovered(from: [f32; 4], full: [f32; 4], k: f32) -> [f32; 4] {
    let [_, y, _, h] = between(from, full, k);
    let [x, _, w, _] = between(from, full, 1. - (1. - k) * (1. - k));
    [x, y, w, h]
}

/// The edge of a surface that lies at what it hangs on, as wide as that is:
/// a point for the pointer.
fn out_of(el: &El, [x, y, w, h]: [f32; 4]) -> Option<[f32; 4]> {
    let above = el.cold.get()?.above.as_ref()?;
    let at = above.rect.or_else(|| rune::memo::window_layout(&above.key));
    let [ax, ay, aw, ah] = at?;
    let [left, right] = [ax, ax + aw].map(|at| at.clamp(x, x + w));
    let under = ay + ah * 0.5 < y + h * 0.5;
    Some([left, if under { y } else { y + h }, right - left, 0.])
}

/// One surface on its way in or out, or open.
pub(super) struct Soft {
    /// What came into the view, which may be a layer with the surface in it.
    key: String,
    surface: String,
    glides: Glides,
    /// How far it is there, and how far on its way to its place.
    there: Swell,
    way: Swell,
    open: bool,
    /// How often it set off.
    turns: u32,
    /// As it was built last, and where: at this place in the window, or in
    /// this layer.
    last: El,
    top: Option<usize>,
    layer: Option<String>,
    /// The surface in the window, at its full size.
    rect: Option<[f32; 4]>,
    /// What it comes out of.
    from: Option<[f32; 4]>,
    ink: Live<f32>,
    /// As much of it as is uncovered, and what keeps the rest in its place.
    shape: Live<[f32; 4]>,
    offset: Live<[f32; 2]>,
    /// How far what is in each list lies from its top, in the order they are
    /// written.
    scrolled: Rc<RefCell<Vec<Live<[f32; 2]>>>>,
}

impl Soft {
    fn new(key: &str, surface: &str, glides: Glides) -> Self {
        Self {
            key: key.to_owned(),
            surface: surface.to_owned(),
            glides,
            there: Swell::default(),
            way: Swell::default(),
            open: false,
            turns: 0,
            last: rune::el(),
            top: None,
            layer: None,
            rect: None,
            from: None,
            ink: Live::new(Arrival::LEAST),
            shape: Live::new([0.; 4]),
            offset: Live::new([0.; 2]),
            scrolled: Rc::default(),
        }
    }

    fn moving(&self) -> bool {
        self.there.moving() || self.way.moving()
    }

    pub(super) fn leaves(&self) -> bool {
        !self.open
    }

    fn gone(&self) -> bool {
        !self.open && self.there.value() == 0.
    }

    /// Go on, or arrive at once in a window that nobody sees. A menu that a key
    /// opens is there at once too. True when it has come to rest, which takes a view.
    fn step(&mut self, tick: Tick, seen: bool, by_keys: bool) -> bool {
        if self.open && self.at_rest() {
            return false;
        }
        let new = self.open && self.there.value() == 0.;
        let seen = seen && !(new && by_keys && self.glides == Glides::Opens);
        let end = usize::from(!self.open);
        let [there, way] = if self.from.is_some() {
            [OPENS[end]; 2]
        } else {
            [speed::TOUCH, [speed::REVEAL, speed::CLOSE][end]]
        };
        self.there.step(self.open, there, tick, seen);
        self.way.step(self.open, way, tick, seen);
        let to = f32::from(self.open);
        if (self.there.value() - to).abs() < LAST && (self.from.is_none() || !self.open) {
            self.there.step(self.open, 0., tick, false);
        }
        self.draw();
        self.gone() || self.at_rest()
    }

    fn at_rest(&self) -> bool {
        self.there.open() && !self.moving()
    }

    /// A picture of it has no lists that scroll. It follows these, also while
    /// somebody scrolls one that is still on its way in.
    fn watch(&self, el: &mut El) {
        let mut n = 0;
        lists(el, &mut |list| {
            let mut all = self.scrolled.borrow_mut();
            if all.len() == n {
                all.push(Live::new([0.; 2]));
            }
            let at = all[n].clone();
            n += 1;
            let held = std::mem::replace(list, rune::el());
            *list = held.chain_scroll_offset(move |pos| {
                _ = at.set([0., -pos.offset[1]]);
            });
        });
    }

    fn draw(&self) {
        let k = self.there.value();
        if let (Some(from), Some(full)) = (self.from, self.rect) {
            let at = uncovered(from, full, k);
            self.ink.set(there(k));
            self.shape.set(at);
            self.offset.set([full[0] - at[0], full[1] - at[1]]);
            return;
        }
        self.ink.set(k.max(Arrival::LEAST));
        let left = 1. - self.way.value();
        self.offset.set([0., self.glides.from() * left]);
    }

    /// Draw it as far as it is there.
    fn dress(&self, unit: &mut El) {
        if self.open && self.at_rest() {
            return;
        }
        let slot = if motion::glides(unit).is_some() {
            unit
        } else if let Some(i) = surface(unit) {
            &mut unit.children[i]
        } else {
            return;
        };
        let el = std::mem::replace(slot, rune::el());
        *slot = match (self.from, self.rect) {
            // Its picture has the glass.
            (Some(_), Some(_)) if self.open => el
                .backdrop_blur(0.)
                .live_opacity(&Live::new(Arrival::LEAST)),
            (Some(_), Some(rect)) => self.cut(el, rect),
            _ if self.glides.from() != 0. => el.live_opacity(&self.ink).live_offset(&self.offset),
            _ => el.live_opacity(&self.ink),
        };
    }

    /// The box that uncovers it, over a picture that is as large as it is.
    fn cut(&self, mut el: El, [x, y, w, h]: [f32; 4]) -> El {
        el.cold_mut().above = None;
        for child in &mut el.children {
            let held = std::mem::replace(child, rune::el());
            *child = held.live_offset(&self.offset);
        }
        // Rounded it would cut the shadow too.
        el.absolute(x, y)
            .size(w, h)
            .clip_fade(EDGE, EDGE, EDGE, EDGE)
            .live_rect(&self.shape)
            .live_opacity(&self.ink)
    }

    /// As it was built last, with its lists where they were.
    fn still(&self, mut el: El, name: &str) -> El {
        plain(&mut el, name);
        let all = self.scrolled.borrow();
        let mut all = all.iter();
        lists(&mut el, &mut |list| {
            let Some(at) = all.next() else { return };
            for child in &mut list.children {
                let held = std::mem::replace(child, rune::el());
                *child = held.live_offset(at);
            }
        });
        el
    }

    /// What shows of a menu until it is there.
    fn comes(&self) -> Option<El> {
        let rect = self.rect.filter(|_| self.from.is_some())?;
        let el = match surface(&self.last) {
            Some(i) if motion::glides(&self.last).is_none() => &self.last.children[i],
            _ => &self.last,
        };
        let el = self.still(el.clone(), "comes");
        Some(self.cut(el, rect).inert().a11y_hidden())
    }

    /// What is left in the view once it is closed: nobody can press it, and
    /// nobody is told of it.
    fn picture(&self) -> Option<El> {
        let [x, y, w, h] = self.rect?;
        let mut el = self.still(self.last.clone(), "leaves");
        self.dress(&mut el);
        let alone = self.key == self.surface;
        let el = el.key(if alone {
            format!("{}-leaves", self.key)
        } else {
            format!("{}-{}-leaves", self.key, self.surface)
        });
        let el = el.inert().a11y_hidden();
        if alone {
            // What it hung on may have gone with it.
            let mut el = el;
            el.cold_mut().above = None;
            return Some(el.absolute(x, y).size(w, h));
        }
        Some(el)
    }
}

/// Which child of a layer is the surface that it holds.
fn surface(holder: &El) -> Option<usize> {
    let mut held = holder.children.iter();
    held.position(|el| motion::glides(el).is_some())
}

/// Take note of what this view opened, draw each as far as it is there, and
/// put back a picture of what it closed.
pub(super) fn keep(all: &mut Vec<Soft>, root: &mut El) {
    let tops: Vec<_> = root
        .children
        .iter()
        .map(|el| el.key_ref().unwrap_or_default().to_owned())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    each(root, Place::default(), &mut |el, place| {
        let key = el.key_ref().unwrap_or_default().to_owned();
        let (name, glides) = match (motion::glides(el), surface(el)) {
            (Some(glides), _) => (key.clone(), glides),
            (None, Some(i)) => {
                let held = &el.children[i];
                let name = held.key_ref().unwrap_or_default().to_owned();
                (name, motion::glides(held).unwrap_or_default())
            }
            (None, None) => return,
        };
        // Its layer was here first.
        if seen.contains(&name) {
            return;
        }
        // Two dialogs share a layer. Each goes and comes by itself there.
        let at = all
            .iter()
            .position(|soft| soft.key == key && soft.surface == name);
        let at = at.unwrap_or_else(|| {
            all.push(Soft::new(&key, &name, glides));
            all.len() - 1
        });
        let soft = &mut all[at];
        if !std::mem::replace(&mut soft.open, true) {
            soft.turns += 1;
            soft.rect = None;
        }
        // Also while it is open: the window can get another size, and what is
        // on it can change.
        soft.rect = rune::memo::window_layout(&name).or(soft.rect);
        // A rectangle counts from what holds it, which is the window for a layer.
        if let Some(rect) = soft.rect
            && glides == Glides::Opens
            && place.layer.is_some()
        {
            soft.from = out_of(el, rect);
        }
        soft.top = tops.iter().position(|top| *top == key);
        soft.layer = place.layer.map(str::to_owned);
        soft.last = el.clone();
        soft.watch(el);
        soft.draw();
        soft.dress(el);
        seen.push(name);
    });
    for soft in all.iter_mut().filter(|s| !seen.contains(&s.surface)) {
        if std::mem::replace(&mut soft.open, false) {
            soft.turns += 1;
        }
        soft.draw();
    }
    all.retain(|soft| !soft.gone());
    for soft in all.iter().filter(|soft| !(soft.open && soft.at_rest())) {
        let picture = if soft.open {
            soft.comes()
        } else {
            soft.picture()
        };
        let Some(picture) = picture else {
            continue;
        };
        if let Some(top) = soft.top {
            let at = top.min(root.children.len());
            root.children.insert(at, picture);
        } else {
            let layer = soft.layer.clone().unwrap_or_else(|| LAYER.to_owned());
            let held = std::mem::replace(root, rune::el());
            *root = held.portal(layer, picture);
        }
    }
    if all.iter().any(|soft| !soft.at_rest()) {
        // A view can not ask for a frame, and the first of these is one that
        // nothing else may need.
        let turns = all.iter().map(|soft| soft.turns).sum::<u32>();
        let held = std::mem::replace(root, rune::el());
        *root = held.child(
            rune::el()
                .key(format!("glass-moves-{turns}"))
                .absolute(0., 0.)
                .size(0., 0.)
                .on_mount_any(|tx| {
                    tx.wake_after(std::time::Duration::ZERO);
                    tx.live_only();
                }),
        );
    }
}

/// Go on with all of them: whether that takes a view, and another frame.
pub(super) fn step(all: &mut [Soft], tick: Tick, seen: bool, by_keys: bool) -> [bool; 2] {
    let mut on = [false; 2];
    for soft in all {
        on[0] |= soft.step(tick, seen, by_keys);
        on[1] |= soft.moving();
    }
    on
}

/// Everything in it that scrolls.
fn lists(el: &mut El, visit: &mut impl FnMut(&mut El)) {
    if el.cold.get().is_some_and(|c| c.scroll.is_some()) {
        visit(el);
    }
    for child in &mut el.children {
        lists(child, visit);
    }
}

/// Makes a picture of it, without anything that would be called, and without a
/// way of its own to come. Nobody who looks for a button finds the one in it.
fn plain(el: &mut El, name: &str) {
    el.handlers = Default::default();
    if let Some(key) = el.key_ref().map(|key| format!("{key}-{name}")) {
        el.set_key(key);
    }
    let held = std::mem::replace(el, rune::el());
    *el = held.instant_changes().transition(Transition::none());
    for child in &mut el.children {
        plain(child, name);
    }
}
