//! Glass that comes out of nothing and goes back into it. Its blur, its
//! colour, its edge and its shadow rise together, and what is on it follows.
//! Rune has no live blur, so that takes views on its way. It also shows
//! nothing but a fade of what has left a view, in which glass finds nothing to
//! blur, so a picture of what was closed stays in the view until it has gone.
use std::cell::RefCell;
use std::rc::Rc;

use rune::live::Property;
use rune::{Color, ColorMatrix, El, Live};

use super::{Place, blurs, each};
use crate::ui::motion::{self, Arrival, Glides, Swell, Tick, speed};

/// Where a picture goes that did not lie in the window itself.
const LAYER: &str = "home-popup";
/// What is left of one that no longer shows.
const LAST: f32 = 0.01;
/// Rune's weakest blur still blurs. Below this share there is none, and the
/// surface is its own colour, which that far down looks the same.
const SHARP: f32 = 0.1;
/// Only a blur takes a view, and at most one this often, in seconds. A fast
/// display draws more frames than that, in which all else goes on.
const EVERY: f64 = 0.012;

/// One surface on its way in or out, or open.
pub(super) struct Soft {
    /// What came into the view, which may be a layer with the surface in it.
    key: String,
    surface: String,
    glides: Glides,
    glass: Swell,
    words: Swell,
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
    /// Its colour, its edge and its shadow once it is all there.
    full: [Color; 3],
    fill: Live<Color>,
    edge: Live<Color>,
    shade: Live<Color>,
    /// How far the blur is in the view, and since when.
    drawn: f32,
    since: Option<f64>,
    ink: Live<f32>,
    shape: Live<[f32; 4]>,
    offset: Live<[f32; 2]>,
    /// How far each list in it is scrolled, in the order they are written.
    scrolled: Rc<RefCell<Vec<f32>>>,
}

impl Soft {
    fn new(key: &str, surface: &str, glides: Glides) -> Self {
        Self {
            key: key.to_owned(),
            surface: surface.to_owned(),
            glides,
            glass: Swell::default(),
            words: Swell::default(),
            way: Swell::default(),
            open: false,
            turns: 0,
            last: rune::el(),
            top: None,
            layer: None,
            rect: None,
            full: [Color::TRANSPARENT; 3],
            fill: Live::new(Color::TRANSPARENT),
            edge: Live::new(Color::TRANSPARENT),
            shade: Live::new(Color::TRANSPARENT),
            drawn: 0.,
            since: None,
            ink: Live::new(Arrival::LEAST),
            shape: Live::new([0.; 4]),
            offset: Live::new([0.; 2]),
            scrolled: Rc::default(),
        }
    }

    fn moving(&self) -> bool {
        self.glass.moving() || self.words.moving() || self.way.moving()
    }

    fn gone(&self) -> bool {
        !self.open && self.glass.value() == 0.
    }

    /// Go on. True when the blur has to change, which takes a view.
    fn step(&mut self, tick: Tick) -> bool {
        if self.open && self.at_rest() {
            return false;
        }
        let [glass, words, way] = if self.open {
            [speed::TOUCH, speed::MARK, speed::REVEAL]
        } else {
            [speed::MARK, speed::TOUCH, speed::CLOSE]
        };
        self.glass.step(self.open, glass, tick, true);
        self.words.step(self.open, words, tick, true);
        self.way.step(self.open, way, tick, true);
        let to = f32::from(self.open);
        if (self.glass.value() - to).abs() < LAST {
            self.glass.step(self.open, 0., tick, false);
        }
        self.draw();
        let due = self.since.is_none_or(|at| tick.now - at > EVERY);
        let takes = !self.moving() || due && self.glass.value() != self.drawn;
        if takes {
            self.since = Some(tick.now);
        }
        takes
    }

    fn at_rest(&self) -> bool {
        self.glass.open() && !self.moving()
    }

    /// Whether it lies where it stays.
    fn at_full(&self) -> bool {
        self.way.value() == 1.
    }

    /// A picture starts at the top of its lists, where they were may be lower.
    fn watch(&self, el: &mut El) {
        let mut n = 0;
        lists(el, &mut |list| {
            let (at, own) = (self.scrolled.clone(), n);
            n += 1;
            let held = std::mem::replace(list, rune::el());
            *list = held.chain_scroll_offset(move |pos| {
                let mut at = at.borrow_mut();
                let len = at.len().max(own + 1);
                at.resize(len, 0.);
                at[own] = pos.offset[1];
            });
        });
    }

    fn draw(&self) {
        let k = self.glass.value();
        let [fill, edge, shade] = self.full.map(|c| c.alpha(c.a * k));
        self.fill.set(fill);
        self.edge.set(edge);
        self.shade.set(shade);
        self.ink.set(self.words.value().max(Arrival::LEAST));
        let left = 1. - self.way.value();
        self.offset.set([0., self.glides.from() * left]);
        if let Some([x, y, w, h]) = self.rect {
            let off = (1. - self.glides.size()) * left;
            let (dx, dy) = (w * off, h * off);
            self.shape.set([x + dx * 0.5, y + dy * 0.5, w - dx, h - dy]);
        }
    }

    /// Draw it as far as it is there.
    fn dress(&mut self, unit: &mut El) {
        self.drawn = self.glass.value();
        if self.open && self.at_rest() {
            return;
        }
        let k = self.drawn;
        let slot = if motion::glides(unit).is_some() {
            unit
        } else if let Some(i) = surface(unit) {
            &mut unit.children[i]
        } else {
            return;
        };
        let mut el = std::mem::replace(slot, rune::el());
        let mut fill = el.vis.fill;
        if blurs(&el) {
            let extra = &mut *el.vis.cold_mut().rare.extra;
            if k < SHARP {
                extra.backdrop_blur = 0.;
                fill = fill.alpha(1.);
            }
            extra.backdrop_blur *= k;
            if let Some(matrix) = extra.backdrop_color_matrix.as_deref_mut() {
                *matrix = ColorMatrix::IDENTITY.mix(*matrix, k);
            }
        }
        self.full = [fill, el.vis.border(), Color::TRANSPARENT];
        let mut shaded = false;
        for shadow in &mut el.vis.cold_mut().shadows {
            // Only the first one can be live.
            if !std::mem::replace(&mut shaded, true) {
                self.full[2] = shadow.color;
            }
            shadow.color = shadow.color.alpha(shadow.color.a * k);
        }
        self.draw();
        el.vis.set_border_color(self.edge.get());
        for child in &mut el.children {
            // One that comes and goes by itself does so all the same.
            if !bound(child, Property::Opacity) {
                let held = std::mem::replace(child, rune::el());
                *child = held.live_opacity(&self.ink);
            }
        }
        el = el.fill(self.fill.get()).live_fill(&self.fill);
        el = el.live_border(&self.edge);
        if shaded {
            el = el.live_shadow(&self.shade);
        }
        if self.glides.from() != 0. {
            el = el.live_offset(&self.offset);
        }
        // A rectangle counts from what holds it, which has to be the window.
        let whole = !self.open || self.top.is_some() || self.layer.is_some();
        if self.glides.size() != 1. && self.rect.is_some() && whole {
            el = el.live_rect(&self.shape);
        }
        *slot = el;
    }

    /// What is left in the view once it is closed: nobody can press it, and
    /// nobody is told of it.
    fn picture(&mut self) -> Option<El> {
        let [x, y, w, h] = self.rect?;
        let mut el = self.last.clone();
        plain(&mut el);
        let mut at = self.scrolled.borrow().clone().into_iter();
        lists(&mut el, &mut |list| {
            let up = at.next().unwrap_or(0.);
            if let Some(first) = list.children.first_mut().filter(|_| up > 0.) {
                let held = std::mem::replace(first, rune::el());
                *first = held.mt(-up);
            }
        });
        self.dress(&mut el);
        let el = el.key(format!("{}-leaves", self.key));
        let el = el.inert().a11y_hidden();
        if self.key == self.surface {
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
        let at = all.iter().position(|soft| soft.key == key);
        let at = at.unwrap_or_else(|| {
            all.push(Soft::new(&key, &name, glides));
            all.len() - 1
        });
        let soft = &mut all[at];
        if !std::mem::replace(&mut soft.open, true) {
            soft.turns += 1;
            soft.since = None;
            soft.rect = None;
        }
        if soft.rect.is_none() {
            soft.rect = rune::memo::window_layout(&name);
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
            soft.since = None;
            if soft.at_full() {
                soft.rect = rune::memo::window_layout(&soft.surface).or(soft.rect);
            }
        }
        soft.draw();
    }
    all.retain(|soft| !soft.gone());
    for soft in all.iter_mut().filter(|soft| !soft.open) {
        let Some(picture) = soft.picture() else {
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
pub(super) fn step(all: &mut [Soft], tick: Tick) -> [bool; 2] {
    let mut on = [false; 2];
    for soft in all {
        on[0] |= soft.step(tick);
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

fn bound(el: &El, property: Property) -> bool {
    let rare = el.cold.get().and_then(|c| c.rare.get());
    rare.is_some_and(|r| r.live.iter().any(|b| b.property == property))
}

/// Without anything that would be called.
fn plain(el: &mut El) {
    el.handlers = Default::default();
    for child in &mut el.children {
        plain(child);
    }
}
