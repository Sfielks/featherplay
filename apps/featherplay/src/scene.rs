//! What is on screen, decided in one place: where the song is, what leaves and
//! what arrives, in which order the layers are drawn, which of them takes the
//! input and where the focus goes. Screens hand in their content and read no
//! other progress than what `Frame` gives them.
//!
//! The library is always there and the song lies over it. Bottom to top:
//! library, Up next docked beside it, the sidebar's drawer, the song, its
//! card or sheet, the player bar. Menus and notes come after those. Every
//! picture follows from the positions of a few movements and never from their
//! direction, so turning round goes on from what is drawn.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use rune::{Cx, El, Tx, col};

use crate::ui::motion::{Motion, Tick};
use crate::{Page, State, home, lyrics, preferences};

/// Where the song is, from the smallest to the largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub(crate) enum Place {
    Bar,
    /// Beside the library. In a narrow window that is all of it. No screen
    /// asks for it yet.
    Beside,
    Whole,
}

/// What the song shows, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    Cover,
    Lyrics,
    UpNext,
}

/// A focused element, and whether it showed its ring.
type Focus = (String, bool);

/// Where a page is, or was left. The history entry shares it with the scene,
/// which keeps it up to date while the page is there.
#[derive(Clone, Default)]
pub(crate) struct Spot(Rc<RefCell<Left>>);

#[derive(Clone, Default)]
struct Left {
    offset: f32,
    focus: Option<Focus>,
}

struct Return {
    to: Left,
    /// Polls left to get there once the page has its content.
    tries: u8,
}

pub(crate) struct Scene {
    place: Place,
    view: View,
    /// Where the song was before it took the whole window.
    below: Place,
    library: Page,
    /// Whether the library's page has been entered, and so has its content.
    loaded: bool,
    layout: Cell<Option<Layout>>,
    slides: Cell<Slides>,
    covered: Cell<bool>,
    /// The library as it was built when it was last covered.
    kept: Cell<u64>,
    /// The place at the last poll, and what opened each larger one.
    seen: Place,
    openers: [Option<Focus>; 2],
    /// Whether the focus is in the library's page, the song and its card.
    within: [bool; 3],
    /// The same at the last poll, and what had the focus.
    had_within: [bool; 3],
    had: Option<Focus>,
    spot: Spot,
    /// The page that was replaced since then.
    leaving: Option<Spot>,
    returning: Option<Return>,
    /// Set by the window's wheel and buttons. Input of any kind wins over
    /// bringing a page back to its place.
    pub(crate) touched: Rc<Cell<bool>>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            place: Place::Bar,
            view: View::Cover,
            below: Place::Bar,
            library: Page::Home,
            loaded: false,
            layout: Cell::default(),
            slides: Cell::default(),
            covered: Cell::default(),
            kept: Cell::default(),
            seen: Place::Bar,
            openers: [None, None],
            within: [false; 3],
            had_within: [false; 3],
            had: None,
            spot: Spot::default(),
            leaving: None,
            returning: None,
            touched: Rc::default(),
        }
    }
}

impl Scene {
    /// The page of the library, also while the song covers it.
    pub(crate) fn library(&self) -> Page {
        self.library
    }

    pub(crate) fn place(&self) -> Place {
        self.place
    }

    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    pub(crate) fn open(&mut self, place: Place, view: View) {
        if place == Place::Whole && self.place != place {
            self.below = self.place;
        }
        self.place = place;
        self.view = view;
    }

    /// One step back: from the whole window to where the song was before.
    pub(crate) fn close(&mut self) {
        self.place = if self.place == Place::Whole {
            std::mem::replace(&mut self.below, Place::Bar)
        } else {
            Place::Bar
        };
    }

    /// Replace the library's page.
    pub(crate) fn enter(&mut self, page: Page) {
        let spot = std::mem::take(&mut self.spot);
        self.leaving.get_or_insert(spot);
        self.returning = None;
        self.library = page;
        self.loaded = true;
    }

    /// The account changed. What the library showed is gone.
    pub(crate) fn forget(&mut self, page: Page) {
        self.library = page;
        self.loaded = false;
        self.returning = None;
    }

    pub(crate) fn spot(&self) -> Spot {
        self.spot.clone()
    }

    /// Bring back where a page was left, once it can be scrolled that far.
    pub(crate) fn restore(&mut self, spot: &Spot) {
        self.touched.set(false);
        self.returning = Some(Return {
            to: spot.0.borrow().clone(),
            tries: 4,
        });
    }

    /// Something else takes the focus as the song closes.
    pub(crate) fn forget_opener(&mut self) {
        self.openers = [None, None];
    }

    pub(crate) fn holds_lyrics(&self) -> bool {
        self.slides.get().words.value() > 0.
    }

    pub(crate) fn close_sheet(&self) {
        let mut slides = self.slides.get();
        slides.sheet.jump(false);
        slides.shade.jump(false);
        self.slides.set(slides);
    }

    pub(crate) fn moving(&self) -> bool {
        self.slides.get().moving()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub compact: bool,
    immersive: bool,
    pub reduced: bool,
    /// Up next docked beside the library, and as a card on the whole window.
    pub panel: f32,
    pub card: f32,
    /// The song beside the library.
    beside: f32,
}

/// One movement for each thing that moves on its own.
#[derive(Default, Clone, Copy)]
struct Slides {
    /// The song, up out of the bar.
    rise: Motion,
    /// From beside the library to the whole window.
    whole: Motion,
    /// From the cover to the lyrics, and to Up next.
    words: Motion,
    list: Motion,
    side: Motion,
    card: Motion,
    sheet: Motion,
    shade: Motion,
    /// The song has been beside the library since it rose. The library keeps
    /// clear of it until it is gone.
    clear: bool,
}

impl Slides {
    fn update(&mut self, s: &State, layout: Layout, tick: Tick, snap: bool) {
        let place = s.scene.place;
        let up = place != Place::Bar;
        let docks = !layout.compact && !layout.immersive;
        let sheet = layout.compact && !layout.immersive && s.queue_visible();
        let snap = snap || layout.immersive || s.hidden;
        let travel = !snap && !layout.reduced;
        if up {
            // Out of the bar the song goes straight to its place, and shows
            // its view from the start.
            let gone = self.rise.value() == 0.;
            let words = if place == Place::Whole {
                lyrics::showing(s)
            } else {
                s.scene.view == View::Lyrics
            };
            self.whole
                .follow(place == Place::Whole, tick, travel && !gone);
            self.words.follow(words, tick, travel && !gone);
            self.list
                .follow(s.scene.view == View::UpNext, tick, travel && !gone);
        } else {
            // On its way down the song stays as it is, apart from what was
            // already moving, so opening it again finds it there.
            for slide in [&mut self.whole, &mut self.words, &mut self.list] {
                slide.follow(slide.open(), tick, travel);
            }
        }
        for (slide, open) in [
            (&mut self.rise, up),
            (
                &mut self.side,
                docks && s.settings.queue_open && place != Place::Beside,
            ),
            (&mut self.card, docks && s.settings.nowplaying_side_open),
            (&mut self.sheet, sheet),
        ] {
            slide.follow(open, tick, travel);
        }
        if !up && self.rise.value() == 0. {
            self.words.jump(false);
            self.list.jump(false);
        }
        // Reduce Motion keeps the scrim's fade in.
        self.shade
            .follow(sheet, tick, !snap && (sheet || !layout.reduced));
        self.clear = place == Place::Beside || self.clear && self.rise.value() > 0.;
    }

    fn moving(self) -> bool {
        [
            self.rise, self.whole, self.words, self.list, self.side, self.card, self.sheet,
            self.shade,
        ]
        .into_iter()
        .any(Motion::moving)
    }
}

/// The song beside the library, by the width of the window.
fn beside(width: f32) -> f32 {
    match width {
        w if w < 800. => w,
        w if w < 1040. => 360.,
        w if w < 1400. => 400.,
        _ => 480.,
    }
}

pub(crate) fn layout_width(s: &State, width: f32) -> (f32, f32) {
    let panel = s.scene.layout.get().map_or(0., |layout| layout.card);
    let settled = if s.scene.slides.get().card.open() {
        width - panel
    } else {
        width
    };
    (settled, panel)
}

/// Keep the artwork request at one of the two settled sizes while the card
/// slides. The song can scale that image from frame to frame.
pub(crate) fn cover(s: &State, width: f32, available: f32) -> (f32, f32) {
    let card = s.scene.slides.get().card;
    let panel = s.scene.layout.get().map_or(0., |layout| layout.card);
    let closed = available
        .min((width * 0.32).clamp(440., 560.))
        .min(width - 48.);
    let open = available.min(440.).min(width - panel - 48.);
    (
        if card.open() { open } else { closed },
        closed + (open - closed) * card.value(),
    )
}

/// What scrolls in the library's page.
pub(crate) fn list(s: &State) -> String {
    match s.library() {
        Page::Home | Page::Explore | Page::History => home::list_key(&s.home).to_owned(),
        Page::Library | Page::Search | Page::List => format!("browse-{}", s.browse.visit),
        Page::Settings => preferences::list_key(s).to_owned(),
        Page::Room => "room-page".to_owned(),
        Page::Stats => "stats".to_owned(),
        _ => "account-page".to_owned(),
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let had = s.scene.had.take();
    let within = s.scene.had_within;
    follow(s, tx, had, within);
    go_back(s, tx);
    s.scene.had = focus(tx);
    s.scene.had_within = s.scene.within;
    let Some(layout) = s.scene.layout.get() else {
        return false;
    };
    let mut slides = s.scene.slides.get();
    let was_moving = slides.moving();
    let held = slides.words.value() > 0.;
    slides.update(s, layout, (&*tx).into(), false);
    s.scene.slides.set(slides);
    if held && slides.words.value() == 0. {
        lyrics::sync(s);
    }
    if slides.moving() {
        tx.wake_after(Duration::ZERO);
        true
    } else {
        was_moving
    }
}

fn focus(tx: &Tx) -> Option<Focus> {
    tx.focused().map(|key| (key.to_owned(), tx.focus_visible()))
}

/// A list was scrolled. Only the library's page is of interest.
pub(crate) fn scrolled(s: &State, id: &str, offset: f32) {
    if id == list(s) {
        s.scene.spot.0.borrow_mut().offset = offset;
    }
}

/// A shortcut draws its change at once, and Enter on a button does too. So the
/// first is followed from the key handler, and the second goes by what the
/// last poll saw.
pub(crate) fn key(s: &mut State, tx: &mut Tx) {
    let (had, within) = (focus(tx), s.scene.within);
    follow(s, tx, had, within);
}

/// Note what had the focus before a change, and hand it back after one.
fn follow(s: &mut State, tx: &mut Tx, had: Option<Focus>, within: [bool; 3]) {
    let scene = &mut s.scene;
    if let Some(spot) = scene.leaving.take()
        && within[0]
    {
        spot.0.borrow_mut().focus = had.clone();
    }
    let (from, to) = (scene.seen, scene.place);
    scene.seen = to;
    if to > from {
        scene.openers[to as usize - 1] = had;
    } else if to < from {
        // Whatever opened the lowest of the places being left.
        let opener = scene.openers[to as usize..from as usize]
            .iter_mut()
            .fold(None, |first, o| first.or(o.take()));
        // The focus stays on anything that stays, such as the player bar.
        if (within[1] || within[2] || tx.focused().is_none())
            && let Some((key, ring)) = opener
        {
            tx.return_focus(key, ring);
        }
    }
}

/// Scroll a page that came back to where it was left, and focus what had the
/// focus there.
fn go_back(s: &mut State, tx: &mut Tx) {
    if s.scene.touched.take() {
        s.scene.returning = None;
    }
    let Some(back) = &mut s.scene.returning else {
        return;
    };
    // Focusing scrolls to what gets the focus, so the offset comes after it.
    if let Some((key, ring)) = back.to.focus.take() {
        tx.focus_when_shown(key, ring);
    }
    if back.tries == 0 {
        s.scene.returning = None;
        return;
    }
    let offset = back.to.offset;
    if s.browse.loading() || s.home.loading() {
        // The content wakes the window when it comes.
        return;
    }
    let list = list(s);
    if let Some(back) = &mut s.scene.returning {
        back.tries -= 1;
    }
    tx.scroll_to_instant(list, 0., offset);
    tx.wake_after(Duration::ZERO);
}

/// The layers of one frame, as the screens hand them in.
pub(crate) struct Layers {
    pub library: El,
    pub dock: Option<El>,
    pub drawer: Option<El>,
    pub song: Option<El>,
    pub card: Option<El>,
    pub sheet: Option<El>,
    pub bar: Option<El>,
}

/// Everything a frame needs to know about the scene.
pub(crate) struct Frame {
    pub layout: Layout,
    place: Place,
    slides: Slides,
    size: (f32, f32),
    covers: bool,
}

impl Frame {
    /// `covers` is false while something other than the song has the window.
    pub(crate) fn new(
        s: &State,
        cx: &Cx<State>,
        immersive: bool,
        compact: bool,
        covers: bool,
    ) -> Self {
        let size = cx.window_size();
        let width = size.0;
        let layout = Layout {
            compact,
            immersive,
            reduced: cx.is_reduced_motion(),
            panel: if width >= 1280. { 400. } else { 340. },
            card: if width >= 1100. { 400. } else { 340. },
            beside: beside(width),
        };
        let mut slides = s.scene.slides.get();
        if s.scene.layout.replace(Some(layout)) != Some(layout) {
            // First paint, resize across a breakpoint or changed accessibility
            // setting. The new layout has no old edge to glide from.
            slides.update(s, layout, Tick::NONE, true);
            s.scene.slides.set(slides);
        }
        Self {
            layout,
            place: s.scene.place,
            slides,
            size,
            covers,
        }
    }

    /// Whether the song is there at all. Keyboard focus is resolved against
    /// the tree the input handler's own frame builds, so it is from the start.
    pub(crate) fn song_shown(&self) -> bool {
        self.place != Place::Bar || self.slides.rise.value() > 0.
    }

    /// How far the song is up, from 0 in the bar to 1 in its place.
    pub(crate) fn rise(&self) -> f32 {
        self.slides.rise.value()
    }

    /// The song's left edge, and its width.
    pub(crate) fn song(&self) -> (f32, f32) {
        let width = self.size.0;
        let x = (width - self.layout.beside) * (1. - self.slides.whole.value());
        (x, width - x)
    }

    pub(crate) fn words(&self) -> f32 {
        self.slides.words.value()
    }

    #[cfg_attr(not(all(test, feature = "probe")), expect(dead_code))]
    pub(crate) fn next(&self) -> f32 {
        self.slides.list.value()
    }

    /// How much of the window's width the docked Up next takes from the page,
    /// and how much the library must leave free on its right in all.
    pub(crate) fn push(&self) -> f32 {
        self.layout.panel * self.slides.side.value()
    }

    pub(crate) fn clear(&self) -> f32 {
        if self.slides.clear && self.layout.beside < self.size.0 {
            self.push().max(self.layout.beside)
        } else {
            self.push()
        }
    }

    pub(crate) fn side(&self) -> Motion {
        self.slides.side
    }

    pub(crate) fn card(&self) -> Motion {
        self.slides.card
    }

    pub(crate) fn sheet(&self) -> Motion {
        self.slides.sheet
    }

    pub(crate) fn shade(&self) -> f32 {
        self.slides.shade.value()
    }

    /// The song has the whole window and has come to rest, so nothing below
    /// it can be seen.
    pub(crate) fn covered(&self) -> bool {
        self.covers && !self.library_live() && self.slides.rise.value() == 1. && self.song().0 == 0.
    }

    /// Whether the library takes input: always, unless the song is on its way
    /// to all of the window.
    fn library_live(&self) -> bool {
        !self.covers
            || match self.place {
                Place::Bar => true,
                Place::Beside => self.layout.beside < self.size.0,
                Place::Whole => false,
            }
    }

    /// The library. While it is covered it stays mounted, keeps its scroll
    /// and its state, and is neither built nor laid out.
    pub(crate) fn library(&self, s: &State, build: impl FnOnce() -> El) -> El {
        const KEY: &str = "library-view";
        let scene = &s.scene;
        let covered = self.covered();
        if covered && !scene.covered.get() {
            scene.kept.set(scene.kept.get() + 1);
        }
        scene.covered.set(covered);
        let view = if covered {
            rune::memo::memo_unverified(KEY, scene.kept.get(), build)
        } else {
            build().key(KEY)
        };
        col()
            .key("library-layer")
            .absolute(0., 0.)
            .size(self.size.0, self.size.1)
            .hidden(covered)
            .child(view)
    }

    /// The one place that orders the layers, fades the song and says which of
    /// them take input. What is on its way out takes none, so a press goes to
    /// what is arriving under it.
    pub(crate) fn draw(&self, root: El, layers: Layers) -> El {
        let library = self.library_live();
        let song = self.place != Place::Bar;
        let gate = |live: bool, el: El| if live { el } else { el.inert() };
        root.child(gate(library, layers.library))
            .children(
                layers
                    .dock
                    .map(|el| gate(library && self.side().open(), el)),
            )
            .children(layers.drawer.map(|el| gate(library, el.key("drawer"))))
            .children(layers.song.map(|el| {
                let el = el.layer_opacity(self.rise());
                gate(song, watch(el, 1))
            }))
            .children(
                layers
                    .card
                    .map(|el| gate(song && self.card().open(), watch(el, 2))),
            )
            .children(layers.sheet.map(|el| gate(self.sheet().open(), el)))
            .children(layers.bar)
    }
}

/// Note whether the focus is in the library's page (0), the song or its card.
pub(crate) fn watch(el: El, part: usize) -> El {
    el.on_focus_within_change(move |s: &mut State, within, tx| {
        s.scene.within[part] = within;
        tx.live_only();
    })
}

#[cfg(all(test, feature = "probe"))]
mod tests;
