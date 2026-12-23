//! What is on screen, decided in one place: where the song is, what leaves and
//! what arrives, in which order the layers are drawn, which of them takes the
//! input and where the focus goes. Screens hand in their content and read no
//! other progress than what `Frame` gives them.
//!
//! The library is always there and the song lies over it. Bottom to top:
//! library, Up next docked beside it, the sidebar's drawer, the song, its
//! card or sheet, the player bar. Menus and notes come after those. Every
//! picture follows from the positions of a few movements, so turning round goes
//! on from what is drawn.
//!
//! The view is built when a movement starts, turns or rests, laid out for where
//! things are going. In between, `poll` moves what was built through the values
//! handed out by `Frame::follow`, and builds nothing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use rune::live::LiveValue;
use rune::{Cx, El, Live, LiveShape, Shape, Tx, col};

use crate::ui::motion::{Followers, Motion, Tick, speed};
use crate::ui::size::Class;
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
    /// What was searched for in the page itself, which decides its list.
    find: String,
}

struct Return {
    to: Left,
    /// What is to get the focus. Rune scrolls to it when it does.
    focus: Option<String>,
    /// Polls left to get there once the page has its content.
    tries: u8,
}

/// Everything the library is built from. It is as it was while this is.
#[derive(Clone, Copy, PartialEq)]
struct Built {
    changes: u64,
    layout: Layout,
    /// The window, and what is taken from the page's right.
    room: [f32; 4],
    look: [f32; 6],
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
    /// What the last view was built for, and what moves in it.
    marks: Cell<Marks>,
    followers: Rc<Followers<At>>,
    /// Counts what may have changed the library: all but the scene's movement.
    changes: u64,
    /// Rune's number for the frame of the last poll, and how many there were.
    frame: u64,
    polls: u64,
    /// The poll the library was last drawn after.
    drawn: Cell<u64>,
    /// What the library was last built from, none if it must not be shown
    /// again, and the number of that build.
    built: Cell<Option<Built>>,
    kept: Cell<u64>,
    /// It was built in this view, and `keep` has yet to see it.
    loose: Cell<bool>,
    /// The place at the last poll, and what opened each larger one.
    seen: Place,
    openers: [Option<Focus>; 2],
    /// The same for the queue sheet.
    seen_sheet: bool,
    sheet_opener: Option<Focus>,
    /// Whether the focus is in the library's page, the song, its card and the
    /// queue sheet.
    within: [bool; 4],
    /// The same at the last poll, and what had the focus.
    had_within: [bool; 4],
    had: Option<Focus>,
    spot: Spot,
    /// The page that was replaced since then.
    leaving: Option<Spot>,
    returning: Option<Return>,
    /// Set by the window's wheel and buttons. Input of any kind wins over
    /// bringing a page back to its place.
    pub(crate) touched: Rc<Cell<bool>>,
    /// How often the library was built.
    #[cfg(all(test, feature = "probe"))]
    pub(crate) builds: Cell<usize>,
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
            marks: Cell::default(),
            followers: Rc::default(),
            changes: 0,
            frame: 0,
            polls: 0,
            drawn: Cell::default(),
            built: Cell::default(),
            kept: Cell::default(),
            loose: Cell::default(),
            seen: Place::Bar,
            openers: [None, None],
            seen_sheet: false,
            sheet_opener: None,
            within: [false; 4],
            had_within: [false; 4],
            had: None,
            spot: Spot::default(),
            leaving: None,
            returning: None,
            touched: Rc::default(),
            #[cfg(all(test, feature = "probe"))]
            builds: Cell::default(),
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
        self.changes += 1;
    }

    /// One step back: from the whole window to where the song was before.
    pub(crate) fn close(&mut self) {
        self.place = if self.place == Place::Whole {
            std::mem::replace(&mut self.below, Place::Bar)
        } else {
            Place::Bar
        };
        self.changes += 1;
    }

    /// Whether the song leaves the library to be seen and used, wholly or
    /// beside it, or is on its way to do so.
    fn shows_library(&self) -> bool {
        match self.place {
            Place::Bar => true,
            Place::Beside => self.class() > Class::Narrow,
            Place::Whole => false,
        }
    }

    /// Replace the library's page.
    pub(crate) fn enter(&mut self, page: Page) {
        let spot = std::mem::take(&mut self.spot);
        self.leaving.get_or_insert(spot);
        self.returning = None;
        self.library = page;
        self.loaded = true;
    }

    /// The account changed. What the library showed is gone, with the way back
    /// to it. The song stays where it is.
    pub(crate) fn forget(&mut self, page: Page) {
        self.library = page;
        self.loaded = false;
        self.built.set(None);
        self.spot = Spot::default();
        self.leaving = None;
        self.returning = None;
        self.openers = [None, None];
        self.sheet_opener = None;
        self.had = None;
    }

    /// Something other than the scene's movement asks for a new view. A second
    /// poll in one frame follows a handler, which may have changed anything.
    pub(crate) fn polled(&mut self, tx: &Tx, dirty: bool) {
        if std::mem::replace(&mut self.frame, tx.frame_id()) == tx.frame_id() || dirty {
            self.changes += 1;
        }
        self.polls += 1;
    }

    pub(crate) fn spot(&self) -> Spot {
        self.spot.clone()
    }

    /// Bring back where a page was left, once it can be scrolled that far.
    pub(crate) fn restore(&mut self, spot: &Spot) {
        self.touched.set(false);
        self.returning = Some(Return {
            to: spot.0.borrow().clone(),
            focus: None,
            tries: 4,
        });
    }

    /// The page's list gave way to another one, which starts at its top.
    pub(crate) fn at_top(&self) {
        self.spot.0.borrow_mut().offset = 0.;
    }

    /// Keep what was searched for in the page, as it is left.
    pub(crate) fn keep_find(&self, text: &str) {
        self.spot.0.borrow_mut().find = text.to_owned();
    }

    /// Something else takes the focus as the song closes.
    pub(crate) fn forget_opener(&mut self) {
        self.openers = [None, None];
    }

    pub(crate) fn holds_lyrics(&self) -> bool {
        self.slides.get().hold_lyrics()
    }

    /// Whether the song has set out for the whole window, or is still there.
    pub(crate) fn song_there(&self) -> bool {
        self.place != Place::Bar || self.slides.get().rise.value() > 0.
    }

    /// The same for its words, and for Up next beside them.
    pub(crate) fn words(&self) -> Motion {
        self.slides.get().words
    }

    pub(crate) fn card(&self) -> Motion {
        self.slides.get().card
    }

    /// Whether Up next is on its way over the song.
    pub(crate) fn next_moves(&self) -> bool {
        let slides = self.slides.get();
        slides.card.moving() || slides.sheet.moving()
    }

    /// Where everything is that moves.
    pub(crate) fn at(&self) -> At {
        self.slides.get().at()
    }

    pub(crate) fn rise(&self) -> Motion {
        self.slides.get().rise
    }

    pub(crate) fn alone(&self) -> Motion {
        self.slides.get().alone
    }

    /// Whether the cover has left the bar, or is still on its way back.
    pub(crate) fn cover_out(&self) -> bool {
        let alone = self.slides.get().alone;
        self.song_there() && !(alone.open() && !alone.moving())
    }

    pub(crate) fn close_sheet(&self) {
        let mut slides = self.slides.get();
        slides.sheet.jump(false);
        slides.shade.jump(false);
        self.slides.set(slides);
    }

    /// Before the first view it is as wide as the window opens.
    pub(crate) fn class(&self) -> Class {
        self.layout.get().map_or(Class::Wide, |layout| layout.class)
    }

    pub(crate) fn moving(&self) -> bool {
        self.slides.get().moving()
    }

    /// How far Up next is out beside the library.
    pub(crate) fn beside(&self) -> f32 {
        self.slides.get().side.value()
    }
}

impl State {
    /// Whether the library is what the person sees and can use. It stays in the
    /// tree under the song, so whatever acts on its page from outside of it, a
    /// shortcut, a bar over it or a menu, has to ask this first. Replies to
    /// what was asked earlier do not: they go by `State::library`.
    pub(crate) fn library_live(&self) -> bool {
        self.scene.shows_library() && !self.sidebar.open && !self.queue_sheet_open()
    }
}

/// The library's layer, and what is kept in it.
const LAYER: &str = "library-layer";
const LIBRARY: &str = "library-view";

/// Up next docked beside the library, and as a card on the whole window.
pub(crate) const PANEL: f32 = 400.;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub class: Class,
    /// Too narrow for anything to stand beside the page: Up next is a sheet.
    pub compact: bool,
    immersive: bool,
    pub reduced: bool,
    /// The song beside the library.
    beside: f32,
}

impl Layout {
    /// The same arrangement, apart from widths that follow the window.
    fn resembles(self, other: Self) -> bool {
        Self {
            beside: other.beside,
            ..self
        } == other
    }
}

impl Spot {
    pub(crate) fn find(&self) -> String {
        self.0.borrow().find.clone()
    }
}

/// One movement for each thing that moves on its own.
#[derive(Clone, Copy)]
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
    /// The words have the page to themselves, and the cover is in the bar.
    alone: Motion,
    sheet: Motion,
    shade: Motion,
    /// How much of the song is seen. With reduced motion it dissolves where it
    /// stands; otherwise this is always whole.
    veil: Motion,
    /// The song has been beside the library since it rose. The library keeps
    /// clear of it until it is gone.
    clear: bool,
}

/// Where each movement is, for what is drawn from it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct At {
    pub rise: f32,
    pub whole: f32,
    pub words: f32,
    pub list: f32,
    pub side: f32,
    pub card: f32,
    pub alone: f32,
    pub sheet: f32,
    pub shade: f32,
    pub veil: f32,
}

impl At {
    /// How far the cover is out of the bar.
    pub(crate) fn out(&self) -> f32 {
        self.rise * (1. - self.alone)
    }
}

impl Default for Slides {
    fn default() -> Self {
        let plain = Motion::default();
        let glide = Motion::paced(speed::REVEAL, speed::REVEAL);
        Self {
            rise: Motion::paced(speed::EXPAND, speed::REVEAL),
            whole: plain,
            words: glide,
            list: plain,
            side: plain,
            card: plain,
            alone: glide,
            sheet: plain,
            shade: plain,
            veil: Motion::paced(speed::MARK, speed::MARK),
            clear: false,
        }
    }
}

/// What a view depends on besides where things are: which way each movement
/// goes, whether it has arrived, and whether the library keeps clear.
type Marks = ([(bool, bool); 10], bool);

/// From 0 to 1 without a corner at either end.
pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Rune sends no press to what cannot be seen. What has set out to stay takes
/// them from its first frame.
pub(crate) fn seen(k: f32, stays: bool) -> f32 {
    if stays { k.max(0.002) } else { k }
}

impl Slides {
    fn all(self) -> [Motion; 10] {
        [
            self.rise, self.whole, self.words, self.list, self.side, self.card, self.alone,
            self.sheet, self.shade, self.veil,
        ]
    }

    fn marks(self) -> Marks {
        (self.all().map(|m| (m.open(), m.moving())), self.clear)
    }

    fn at(self) -> At {
        At::from(self.all().map(Motion::value))
    }

    /// The same once everything has come to rest.
    fn end(self) -> At {
        At::from(self.all().map(|m| f32::from(m.open())))
    }

    /// Whether the song is still seen with its words, or with the line that is
    /// sung under its cover.
    fn hold_lyrics(&self) -> bool {
        self.words.value() > 0. || self.rise.value() > 0.
    }

    fn update(&mut self, s: &State, layout: Layout, tick: Tick, snap: bool) {
        let place = s.scene.place;
        let up = place != Place::Bar;
        let docks = !layout.compact && !layout.immersive;
        let sheet = layout.compact && !layout.immersive && s.queue_visible();
        // The song's own ways are the same in full screen.
        let own = !snap && !s.hidden && !layout.reduced;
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
            self.words.follow(words, tick, own && !gone);
            self.list
                .follow(s.scene.view == View::UpNext, tick, travel && !gone);
            self.alone.follow(lyrics::karaoke(s), tick, own && !gone);
        } else {
            // On its way down the song stays as it is, apart from what was
            // already moving, so opening it again finds it there.
            for slide in [
                &mut self.whole,
                &mut self.words,
                &mut self.list,
                &mut self.alone,
            ] {
                slide.follow(slide.open(), tick, travel);
            }
        }
        let gone = !up && (self.rise.value() == 0. || self.veil.value() == 0.);
        if !layout.reduced {
            self.veil.jump(true);
        } else if gone {
            self.veil.jump(false);
        } else {
            self.veil.follow(up, tick, !snap);
        }
        // What dissolves keeps its place until nothing of it is left.
        let rises = up || layout.reduced && !gone && self.veil.moving();
        for (slide, open) in [
            (&mut self.rise, rises),
            (
                &mut self.side,
                docks && s.settings.queue_open && place != Place::Beside,
            ),
            (&mut self.card, docks && s.settings.nowplaying_side_open),
            (&mut self.sheet, sheet),
        ] {
            slide.follow(open, tick, travel);
        }
        if self.rise.value() == 0. {
            // Nobody sees the card yet, so it has nowhere to come from.
            self.card.jump(self.card.open());
        }
        if !up && self.rise.value() == 0. {
            self.words.jump(false);
            self.list.jump(false);
            self.alone.jump(false);
        }
        // Reduce Motion keeps the scrim's fade in.
        self.shade
            .follow(sheet, tick, !snap && (sheet || !layout.reduced));
        self.clear = place == Place::Beside || self.clear && self.rise.value() > 0.;
    }

    fn moving(self) -> bool {
        self.all().into_iter().any(Motion::moving)
    }
}

impl From<[f32; 10]> for At {
    fn from(
        [
            rise,
            whole,
            words,
            list,
            side,
            card,
            alone,
            sheet,
            shade,
            veil,
        ]: [f32; 10],
    ) -> Self {
        Self {
            rise,
            whole,
            words,
            list,
            side,
            card,
            alone,
            sheet,
            shade,
            veil,
        }
    }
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
    let was = slides.at();
    let held = slides.hold_lyrics();
    slides.update(s, layout, (&*tx).into(), false);
    s.scene.slides.set(slides);
    if held && !slides.hold_lyrics() {
        lyrics::sync(s);
    }
    if slides.moving() {
        tx.wake_after(Duration::ZERO);
    }
    if slides.at() != was {
        s.scene.followers.at(&slides.at());
    }
    slides.marks() != s.scene.marks.get()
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
fn follow(s: &mut State, tx: &mut Tx, mut had: Option<Focus>, within: [bool; 4]) {
    let sheet = s.queue_sheet_open();
    let docked = !sheet && s.queue_visible();
    let scene = &mut s.scene;
    if sheet && !scene.seen_sheet {
        scene.sheet_opener.clone_from(&had);
    } else if scene.seen_sheet && !sheet {
        let opener = scene.sheet_opener.take();
        // In a window that grew the docked Up next takes over, focus and all.
        if (within[3] && !docked || tx.focused().is_none())
            && let Some((key, ring)) = opener.clone()
        {
            tx.return_focus(key, ring);
        }
        if within[3] {
            had = opener;
        }
    }
    scene.seen_sheet = sheet;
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
        if (within[1..].contains(&true) || tx.focused().is_none())
            && let Some((key, ring)) = opener
        {
            tx.return_focus(key, ring);
        }
    }
}

impl Scene {
    /// A page is on its way back to where it was left.
    pub(crate) fn returns(&self) -> bool {
        self.returning.is_some()
    }
}

/// Scroll a page that came back to where it was left, and focus what had the
/// focus there. The list reports where it is a frame later, so this goes on
/// until it does. A page may first be shorter than it was.
fn go_back(s: &mut State, tx: &mut Tx) {
    if s.scene.touched.take() {
        s.scene.returning = None;
    }
    let Some(back) = &mut s.scene.returning else {
        return;
    };
    // Focusing scrolls to what gets the focus, so the offset comes after it.
    if let Some((key, ring)) = back.to.focus.take() {
        back.focus = Some(key.clone());
        tx.focus_when_shown(key, ring);
    }
    let offset = back.to.offset;
    if s.browse.loading() || s.home.loading() {
        // The content wakes the window when it comes.
        return;
    }
    let there = (s.scene.spot.0.borrow().offset - offset).abs() < 0.5;
    if back.tries == 0 || there && back.focus.is_none() {
        s.scene.returning = None;
        return;
    }
    if back.focus.as_deref() == tx.focused() {
        back.focus = None;
    }
    let list = list(s);
    if let Some(back) = &mut s.scene.returning {
        back.tries -= 1;
    }
    tx.scroll_to_instant(list, 0., offset);
    tx.wake_after(Duration::ZERO);
}

/// The song's own layer: its light, the way back at its top, and what else
/// stands in the light.
pub(crate) struct Song {
    pub light: El,
    pub head: Option<El>,
    pub room: El,
    /// The cover between the bar and its place, over all the rest.
    pub flight: Option<El>,
}

/// The layers of one frame, as the screens hand them in.
pub(crate) struct Layers {
    pub library: El,
    pub dock: Option<El>,
    pub drawer: Option<El>,
    pub song: Option<Song>,
    pub card: Option<El>,
    pub sheet: Option<El>,
    pub bar: Option<El>,
}

/// Everything a frame needs to know about the scene.
pub(crate) struct Frame {
    pub layout: Layout,
    place: Place,
    slides: Slides,
    followers: Rc<Followers<At>>,
    pub size: (f32, f32),
    /// Whether the library is there to be used, but for the queue sheet.
    library: bool,
    /// The queue sheet is open and takes the input from all but the bar.
    sheet: bool,
}

impl Frame {
    /// `covers` is false while something other than the song has the window.
    pub(crate) fn new(
        s: &State,
        cx: &Cx<State>,
        class: Class,
        immersive: bool,
        covers: bool,
    ) -> Self {
        let size = cx.window_size();
        let layout = Layout {
            class,
            compact: class <= Class::Medium,
            immersive,
            reduced: cx.is_reduced_motion(),
            beside: class.song(size.0),
        };
        let mut slides = s.scene.slides.get();
        let before = s.scene.layout.replace(Some(layout));
        if !before.is_some_and(|before| before.resembles(layout)) {
            // First paint, resize across a breakpoint or changed accessibility
            // setting. The new layout has no old edge to glide from.
            let held = slides.hold_lyrics();
            slides.update(s, layout, Tick::NONE, true);
            s.scene.slides.set(slides);
            if held && !slides.hold_lyrics() {
                // The next poll no longer sees them end.
                s.post().send(lyrics::sync);
            }
        }
        s.scene.marks.set(slides.marks());
        s.scene.followers.clear();
        Self {
            layout,
            place: s.scene.place,
            slides,
            followers: s.scene.followers.clone(),
            size,
            library: !covers || s.scene.shows_library(),
            sheet: layout.compact && !immersive && s.queue_sheet_open(),
        }
    }

    /// Whether the song is there at all. Keyboard focus is resolved against
    /// the tree the input handler's own frame builds, so it is from the start.
    pub(crate) fn song_shown(&self) -> bool {
        self.place != Place::Bar || self.slides.rise.value() > 0.
    }

    /// A value that follows the movements until the next view.
    pub(crate) fn follow<T: LiveValue>(&self, value: impl Fn(&At) -> T + 'static) -> Live<T> {
        self.followers.live(&self.slides.at(), value)
    }

    pub(crate) fn follow_shape(&self, draw: impl Fn(&At, Shape) -> Shape + 'static) -> LiveShape {
        self.followers.shape(&self.slides.at(), draw)
    }

    /// Where everything will be, which is what the view is laid out for.
    pub(crate) fn end(&self) -> At {
        self.slides.end()
    }

    /// Where the song is laid out: its left edge, and its width. On its way
    /// between its places it is as wide as the window and shifted.
    #[cfg_attr(not(all(test, feature = "probe")), expect(dead_code))]
    pub(crate) fn song(&self) -> (f32, f32) {
        let (width, whole) = (self.size.0, self.slides.whole);
        if whole.open() || whole.moving() {
            (0., width)
        } else {
            (width - self.layout.beside, self.layout.beside)
        }
    }

    #[cfg_attr(not(all(test, feature = "probe")), expect(dead_code))]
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
        PANEL * self.end().side
    }

    pub(crate) fn clear(&self) -> f32 {
        if self.slides.clear && self.layout.beside < self.size.0 {
            self.push().max(self.layout.beside)
        } else {
            self.push()
        }
    }

    /// Whether the song has set out to stay.
    pub(crate) fn leads(&self) -> bool {
        self.place != Place::Bar
    }

    pub(crate) fn rise(&self) -> Motion {
        self.slides.rise
    }

    /// Whether the song comes or goes where it stands.
    pub(crate) fn dissolves(&self) -> bool {
        self.slides.veil.moving()
    }

    pub(crate) fn lyrics(&self) -> Motion {
        self.slides.words
    }

    pub(crate) fn alone(&self) -> Motion {
        self.slides.alone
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

    /// The song has the whole window and has come to rest, so nothing below
    /// it can be seen.
    pub(crate) fn covered(&self) -> bool {
        !self.library
            && self.slides.rise.value() == 1.
            && self.slides.veil.value() == 1.
            && (self.slides.whole.value() == 1. || self.layout.beside >= self.size.0)
    }

    /// The library. While it is covered it stays mounted, keeps its scroll
    /// and its state, and is neither built nor laid out. On the way there it is
    /// built for what changed in it alone. `look` is what the shell adds to it.
    pub(crate) fn library(&self, s: &State, look: [f32; 6], build: impl FnOnce() -> El) -> El {
        let scene = &s.scene;
        let covered = self.covered();
        let size = self.size;
        let build = || {
            #[cfg(all(test, feature = "probe"))]
            scene.builds.set(scene.builds.get() + 1);
            build().absolute(0., 0.).size(size.0, size.1)
        };
        let now = Built {
            changes: scene.changes,
            layout: self.layout,
            room: [self.size.0, self.size.1, self.push(), self.clear()],
            look,
        };
        // Rune asks again within a frame when something the view measured moved.
        let again = scene.drawn.replace(scene.polls) == scene.polls;
        let keeps = match scene.built.get() {
            None => false,
            Some(_) if covered => true,
            Some(built) => !self.library && !again && built == now,
        };
        let view = if keeps {
            rune::memo::memo_unverified(LIBRARY, scene.kept.get(), || {
                // Rune dropped it, as it does when the theme or the scale changes.
                scene.built.set(None);
                build()
            })
        } else {
            scene.kept.set(scene.kept.get() + 1);
            scene.built.set(Some(now));
            // Built out here, so that what it measures is not tied to what is
            // kept: under the song nothing has a size, and the window's changes.
            scene.loose.set(true);
            build()
        };
        // Keep the library at its built size inside a 0x0 clipped, a11y-hidden
        // layer instead of `.hidden(true)`, which collapses text to width 0 and
        // triggers a one-time ellipsis shaping spike on first cover.
        let layer = col().key(LAYER).absolute(0., 0.);
        if covered {
            layer
                .size(0., 0.)
                .clip_rounded(0.)
                .a11y_hidden()
                .child(view)
        } else {
            layer.size(self.size.0, self.size.1).child(view)
        }
    }

    /// The song's light spreads as a circle that `song` paints. What stands in
    /// it comes once the light is there. The way back takes presses from the
    /// first frame.
    fn open(&self, song: Song) -> El {
        let (w, h) = self.size;
        let mut all = col().absolute(0., 0.).size(w, h).key("now-field");
        let mut head = song.head;
        if self.rise().moving() {
            let stays = self.leads();
            let there = self.follow(move |at| seen(smooth((at.rise - 0.6) / 0.35), stays));
            head = head.map(|el| el.live_opacity(&there));
        }
        if self.slides.veil.moving() {
            let stays = self.leads();
            all = all.live_opacity(&self.follow(move |at| seen(at.veil, stays)));
        }
        if self.slides.whole.moving() {
            let left = w - self.layout.beside;
            all = all.live_offset(&self.follow(move |at| [left * (1. - at.whole), 0.]));
        }
        all.child(song.light).children(head).child(song.room)
    }

    /// The one place that orders the layers, and says which of them take input.
    /// What is on its way out takes none, so a press goes to what is arriving
    /// under it.
    pub(crate) fn draw(&self, root: El, layers: Layers) -> El {
        let library = self.library && !self.sheet;
        let song = self.place != Place::Bar && !self.sheet;
        let gate = |live: bool, el: El| if live { el } else { el.inert() };
        let mut layers = layers;
        let flight = layers.song.as_mut().and_then(|song| song.flight.take());
        root.child(gate(library, layers.library))
            .children(
                layers
                    .dock
                    .map(|el| gate(library && self.side().open(), el)),
            )
            .children(layers.drawer.map(|el| gate(library, el.key("drawer"))))
            .children(layers.song.map(|it| gate(song, watch(self.open(it), 1))))
            .children(
                layers
                    .card
                    .map(|el| gate(song && self.card().open(), watch(el, 2))),
            )
            .children(layers.sheet.map(|el| gate(self.sheet, watch(el, 3))))
            .children(layers.bar)
            .children(flight.map(El::inert))
    }
}

/// Keep the library that this view built. What is kept shows nothing of what is
/// in it, so whatever reads or changes the whole window comes before this.
pub(crate) fn keep(s: &State, mut root: El) -> El {
    fn layer(el: &mut El) -> Option<&mut El> {
        if el.key_ref() == Some(LAYER) {
            return Some(el);
        }
        el.children.iter_mut().find_map(layer)
    }
    if s.scene.loose.take()
        && let Some(view) = layer(&mut root).and_then(|el| el.children.first_mut())
    {
        let built = std::mem::replace(view, rune::el());
        *view = rune::memo::memo_unverified(LIBRARY, s.scene.kept.get(), || built);
    }
    root
}

/// Note whether the focus is in the library's page (0), the song, its card or
/// the queue sheet.
pub(crate) fn watch(el: El, part: usize) -> El {
    el.on_focus_within_change(move |s: &mut State, within, tx| {
        s.scene.within[part] = within;
        tx.live_only();
    })
}

#[cfg(all(test, feature = "probe"))]
mod tests;
