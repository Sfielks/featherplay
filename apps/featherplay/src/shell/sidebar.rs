//! The permanent rail follows the saved preference. When space forces a
//! rail, the same control temporarily opens the full list over the page.
//!
//! As in `scene`, the view is built where a movement starts, turns or rests,
//! and where the labels come and go. In between, `poll` moves what was built.
use std::cell::Cell;
use std::time::Duration;

use rune::live::LiveValue;
use rune::{Color, El, Live, Tx, WakeKey, col, el, row};

use crate::ui::look::Look;
use crate::ui::motion::{self, Followers, Swell, Tick, speed};
use crate::ui::parts::{Glyph, Inks, Say, button, felt, say, target};
use crate::ui::size::Class;
use crate::ui::tokens::Type;
use crate::ui::{self, Icon};
use crate::{Page, State, browse, chrome, home, preferences, search};

pub(super) const RAIL: f32 = 72.;
pub(crate) const FULL: f32 = 232.;
pub(crate) const TRAVEL: f32 = FULL - RAIL;
/// A row and the part of it that a rail shows.
pub(crate) const ROW: f32 = 208.;
pub(crate) const PICTURE: f32 = 48.;
pub(crate) const HIGH: f32 = 40.;
/// Its name, from its left.
pub(crate) const NAME: f32 = 60.;
const HEAD: f32 = 50.;
const TOP: f32 = 8.;
/// From choosing a page in the drawer until that goes.
const LINGER: f64 = 0.09;
const LEAVE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"drawer  "));
const FOOT: f32 = 6. + 2. * HIGH + 8.;

/// Where each movement is: from the full width to the rail, the drawer from
/// outside the window, and its scrim.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct At {
    fold: f32,
    drawer: f32,
    shade: f32,
}

#[derive(Clone, Copy, Default)]
struct Motion {
    edge: Swell,
    drawer: Swell,
    shade: Swell,
}

/// What a view depends on besides where things are, as in `scene`: which way
/// each movement goes, whether the edge and the drawer have both arrived and
/// the scrim too, and whether there are labels. One of them alone arriving
/// changes nothing.
type Marks = ([bool; 3], [bool; 2], bool);

impl Motion {
    fn moving(self) -> bool {
        self.edge.moving() || self.drawer.moving() || self.shade.moving()
    }

    /// A drawer that opens out of the rail takes the fold along.
    fn update(&mut self, (fold, drawer, over): (bool, bool, bool), tick: Tick, reduced: bool) {
        let way = if drawer { speed::REVEAL } else { speed::CLOSE };
        let ink = if drawer { speed::MARK } else { speed::TOUCH };
        // Reduce Motion keeps the scrim's fade in.
        self.shade.step(drawer, ink, tick, drawer || !reduced);
        let folds = if over { way } else { speed::MOVE };
        self.edge.step(fold, folds, tick, !reduced);
        self.drawer.step(drawer, way, tick, !reduced);
    }

    fn jump(&mut self, fold: bool, drawer: bool) {
        self.shade.step(drawer, 0., Tick::NONE, false);
        self.edge.step(fold, 0., Tick::NONE, false);
        self.drawer.step(drawer, 0., Tick::NONE, false);
    }
}

fn edge(fold: f32) -> f32 {
    FULL - TRAVEL * fold
}

/// The text is gone before the edge reaches it, and comes back once there is
/// room to read it.
const LABEL_END: f32 = 0.4;

fn labels(fold: f32) -> f32 {
    (1. - fold / LABEL_END).max(0.)
}

#[derive(Default)]
pub(crate) struct Sidebar {
    pub open: bool,
    forced: Cell<bool>,
    /// The same without a rail that the person chose.
    short: Cell<bool>,
    small: Cell<bool>,
    motion: Cell<Option<Motion>>,
    /// The drawer stays this long after a page was chosen in it. The first
    /// poll sets the end.
    lingers: Cell<Option<f64>>,
    /// The window fits Up next only alongside the rail, so its slide folds the
    /// sidebar.
    coupled: Cell<bool>,
    marks: Cell<Marks>,
    /// Whether the window's material is behind the page, which has no ground then.
    pub(super) bare: Cell<bool>,
    /// What moves in the library, which is not built with every view, and in
    /// the drawer over it.
    pub(super) inline: Followers<At>,
    overlay: Followers<At>,
}

impl Sidebar {
    pub(crate) fn expandable(&self, s: &State) -> bool {
        if self.forced.get() {
            !self.open
        } else {
            s.settings.sidebar_collapsed
        }
    }

    fn target(&self, s: &State) -> (bool, bool) {
        let drawer = (self.open || self.lingers.get().is_some()) && self.forced.get();
        let fold =
            !self.small.get() && !drawer && (self.forced.get() || s.settings.sidebar_collapsed);
        (fold, drawer)
    }

    #[cfg(all(test, feature = "probe"))]
    pub(crate) fn moving(&self) -> bool {
        self.motion.get().is_some_and(Motion::moving)
    }

    fn at(&self, s: &State) -> At {
        let motion = self.motion.get().unwrap_or_default();
        At {
            fold: if self.coupled.get() {
                s.scene.beside()
            } else {
                motion.edge.value()
            },
            drawer: motion.drawer.value(),
            shade: motion.shade.value(),
        }
    }

    fn marks(&self, s: &State) -> Marks {
        let motion = self.motion.get().unwrap_or_default();
        (
            [motion.edge, motion.drawer, motion.shade].map(Swell::open),
            [
                motion.edge.moving() || motion.drawer.moving(),
                motion.moving(),
            ],
            labels(self.at(s).fold) > 0.,
        )
    }
}

pub(super) fn toggle(s: &mut State) {
    if s.sidebar.forced.get() {
        if s.library() == Page::Settings {
            // The title opens its sections there.
            return;
        }
        search::dismiss(s);
        s.hide_compact_queue();
        if s.sidebar.open {
            close(s);
        } else {
            s.sidebar.open = true;
        }
        s.wheel.stop();
    } else {
        let target = !s.settings.sidebar_collapsed;
        if s.send(super::Action::Account(super::AccountAction::Set(
            super::Change::SidebarCollapsed(target),
        ))) {
            s.settings.sidebar_collapsed = target;
            if s.library() == Page::Settings {
                // Its sections go to the title, or come back from there.
                s.rise.appear();
            }
        }
    }
}

/// Puts the drawer away.
pub(crate) fn close(s: &mut State) {
    s.sidebar.open = false;
}

/// The same once a page was chosen: it shows the choice before it goes.
pub(crate) fn leave(s: &mut State) {
    if s.sidebar.open {
        s.sidebar.lingers.set(Some(f64::INFINITY));
    }
    close(s);
}

/// Over the page, from a rail that has no room for names.
pub(crate) fn open(s: &mut State) {
    s.hide_compact_queue();
    s.sidebar.open = true;
}

/// Comes after the scene's own poll, which may move it along.
pub(crate) fn poll(s: &State, tx: &mut Tx) -> bool {
    let side = &s.sidebar;
    let Some(mut motion) = side.motion.get() else {
        return false;
    };
    let now = tx.clock();
    if let Some(mut until) = side.lingers.get() {
        until = until.min(now + LINGER);
        if side.open || now >= until || s.hidden || s.wheel.reduced.get() {
            side.lingers.set(None);
        } else {
            side.lingers.set(Some(until));
            tx.wake_at_key(LEAVE, until);
        }
    }
    let (fold, drawer) = side.target(s);
    let moves = motion.moving() || motion.edge.open() != fold || motion.shade.open() != drawer;
    if !moves && !side.coupled.get() {
        return false;
    }
    if s.hidden || !tx.window_visible() {
        motion.jump(fold, drawer);
    } else {
        let over = side.forced.get() && (drawer || motion.shade.value() > 0.);
        motion.update((fold, drawer, over), (&*tx).into(), s.wheel.reduced.get());
    }
    side.motion.set(Some(motion));
    if motion.moving() {
        tx.wake_after(Duration::ZERO);
    }
    let at = side.at(s);
    side.inline.at(&at);
    side.overlay.at(&at);
    side.marks(s) != side.marks.get()
}

/// It is laid out for where it comes to rest.
pub(super) struct Layout {
    /// What the page leaves free for it.
    pub rail: f32,
    pub edge: f32,
    pub short: bool,
    /// Whether there is one at all.
    shown: bool,
    fold: f32,
    now: At,
    moves: bool,
    overlay: bool,
    small: bool,
    /// The sections of Settings are in its place.
    ways: bool,
    /// What the player bar takes from its foot.
    foot: f32,
    /// What the window's own buttons take from its top.
    head: f32,
}

impl Layout {
    /// `buttons` is what the window's own take from its top, left and right.
    pub(super) fn new(
        s: &State,
        class: Class,
        scene: &crate::scene::Frame,
        hidden: bool,
        buttons: (f32, f32),
    ) -> Self {
        let side = &s.sidebar;
        // Up next beside the library.
        let next = scene.side();
        let (width, height) = scene.size;
        let ways = (!hidden && s.library() == Page::Settings).then(|| {
            let free = width - scene.clear();
            let over = (buttons.1 - scene.clear()).max(0.);
            let room = preferences::Room::new(s, free, height, over);
            s.preferences.room.set(room);
            (room.list(), free < preferences::LISTED)
        });
        // In a small window, and wherever Settings has no list, there is
        // nothing at the left that a drawer would grow from.
        let small = class == Class::Narrow || ways.is_some_and(|(_, narrow)| narrow);
        // The page keeps its share of the width beside Up next.
        let tight = class == Class::Wide
            && ways.is_none()
            && !crate::home::runs_on(s)
            && width - FULL - crate::scene::PANEL < class.library();
        let short = match ways {
            Some((_, narrow)) => narrow,
            None => !hidden && (class <= Class::Medium || tight && next.open() && !next.moving()),
        };
        let resized = side.short.replace(short) != short;
        let resized = side.small.replace(small) != small || resized;
        // A rail by choice opens over the page too, for the whole list.
        let forced = short || !hidden && side.open && s.settings.sidebar_collapsed;
        side.forced.set(forced);
        if side.open && !forced {
            s.post().send(|s| s.sidebar.open = false);
        }
        let (fold, drawer) = side.target(s);
        let mut motion = side.motion.get().unwrap_or_default();
        if resized || hidden || side.motion.get().is_none() {
            motion.jump(fold, drawer);
            side.motion.set(Some(motion));
        }
        let overlay =
            drawer || motion.drawer.value() > 0. || (forced && !small && motion.edge.moving());
        // These widths fit Up next only alongside the rail. Couple both edges
        // to its slide, including mid-flight reversals.
        let coupled = tight && !hidden && !fold && !overlay && !motion.edge.moving();
        side.coupled.set(coupled);
        side.marks.set(side.marks(s));
        let folds = if coupled {
            next.open()
        } else {
            motion.edge.open()
        };
        let rail = if let Some((list, _)) = ways {
            list
        } else if hidden || small {
            0.
        } else if forced || fold || coupled && folds {
            RAIL
        } else {
            FULL
        };
        let shown = ways.is_none() && (rail > 0. || overlay);
        let fold = f32::from(folds);
        Self {
            rail,
            short,
            edge: if shown && !small { edge(fold) } else { 0. },
            shown,
            fold,
            now: side.at(s),
            moves: motion.moving() || coupled && next.moving(),
            overlay,
            small,
            ways: ways.is_some_and(|(list, _)| list > 0.),
            foot: class.foot(),
            head: if buttons.0 > 0. { chrome::HEIGHT } else { 0. },
        }
    }

    /// Whether a drawer is over the page, or on its way.
    pub(super) fn over(&self) -> bool {
        self.overlay
    }

    /// Its edge in the row at the top, which a drawer opens under.
    pub(super) fn top(&self) -> f32 {
        if self.overlay && !self.small {
            self.rail
        } else {
            self.edge
        }
    }

    /// The part of the page that moves with it.
    pub(super) fn within<'a>(&self, s: &'a State) -> Fold<'a> {
        Fold {
            fold: self.fold,
            now: self.now,
            // A narrow window has no rail to go to or come from.
            moves: self.moves && self.shown && !self.small,
            followers: &s.sidebar.inline,
        }
    }

    pub(super) fn inline(&self, s: &State, height: f32) -> El {
        if self.overlay {
            el().w(self.rail).h(height)
        } else {
            let fold = self.within(s);
            // It stands on the frame and has no ground of its own.
            let panel = navigation(s, &fold, height, self.foot, false, None);
            el().key("sidebar-slot")
                .w(self.rail)
                .h(height)
                .child(panel.absolute(0., 0.))
        }
    }

    /// Keep `el` aligned with the inline sidebar edge without laying out
    /// `page-body` on every frame of the fold. A drawer goes over it.
    pub(super) fn rides(&self, s: &State, el: El) -> El {
        if self.overlay || self.rail <= 0. {
            el
        } else {
            self.within(s).beside(el)
        }
    }

    pub(super) fn beside_inline(&self, s: &State, page: El) -> El {
        self.rides(s, el().key("page-slot").shrink_by(0.).child(page))
    }

    /// The sections of Settings, where they have the room.
    pub(super) fn ways(&self, s: &State, height: f32) -> Option<El> {
        self.ways
            .then(|| preferences::sections(s, height, self.head, self.foot))
    }

    pub(super) fn drawer(&self, s: &State, width: f32, height: f32) -> Option<El> {
        s.sidebar.overlay.clear();
        if !self.overlay {
            return None;
        }
        let y = if self.small { 0. } else { chrome::HEIGHT };
        let h = height - y;
        let dismiss = |s: &mut State| close(s);
        let fold = Fold {
            followers: &s.sidebar.overlay,
            ..self.within(s)
        };
        let shade = if s.theme.dark { 0.702 } else { 0.4 };
        let scrim = fold.follow(move |at| Color::srgb(0).alpha(at.shade * shade));
        // The glass comes in as it opens out of the rail, not at once. Out of the
        // window's material it is the solid ground that comes in.
        let (bare, frosted) = (s.sidebar.bare.get(), s.frosted.get());
        let ground = (!self.small && bare != frosted).then(|| {
            let there = move |at: &At| if bare { solid(at) } else { 1. - at.drawer };
            el().key("sidebar-ground")
                .fill(s.theme.sidebar())
                .live_opacity(&fold.follow(there))
                .inert()
        });
        let mut panel = navigation(s, &fold, h, self.foot, self.small, ground)
            .absolute(0., 0.)
            .hit();
        if self.small || !bare || frosted {
            panel = panel.fill(s.theme.sidebar());
        }
        if self.small {
            let slide = fold.follow(|at| [FULL * (at.drawer - 1.), 0.]);
            panel = panel.live_offset(&slide);
        }
        if s.frosted.get() {
            // Its edge comes with the way it goes, not before it.
            let edge = s.theme.overlay(0.141, 0.122);
            panel = panel
                .border(1., edge)
                .live_border(&fold.follow(move |at| edge.alpha(edge.a * at.drawer)));
        }
        if s.sidebar.open && !home::opened_by_drag(s) {
            // Not on its way out, or it would hold on to the focus and all input.
            // A drag that opened it would end with that.
            panel = panel.modal(true, dismiss);
        }
        let overlay = col()
            .absolute(0., y)
            .size(width, h)
            .child(
                el().absolute(0., 0.)
                    .size(width, h)
                    .live_fill(&scrim)
                    .hit()
                    .on_press(dismiss)
                    .on_wheel(|_: &mut State, _, _| true),
            )
            .child(crate::frosted::Surface::Drawer.apply(s, panel));
        Some(if s.sidebar.open {
            overlay
        } else {
            overlay.inert()
        })
    }
}

/// How the sidebar's parts go from its full width to the rail. An element is
/// given its place at the end of the way and what it does on it.
#[derive(Clone, Copy)]
pub(crate) struct Fold<'a> {
    /// Where it comes to rest: 0 at its full width, 1 as a rail.
    pub fold: f32,
    now: At,
    moves: bool,
    followers: &'a Followers<At>,
}

impl<'a> Fold<'a> {
    #[cfg(all(test, feature = "probe"))]
    pub fn still(s: &'a State, rail: bool) -> Self {
        let fold = f32::from(rail);
        let now = At {
            fold,
            ..At::default()
        };
        Self {
            fold,
            now,
            moves: false,
            followers: &s.sidebar.inline,
        }
    }

    fn follow<T: LiveValue>(&self, value: impl Fn(&At) -> T + 'static) -> Live<T> {
        self.followers.live(&self.now, value)
    }

    /// What stands beside its edge goes with that, laid out for where it rests.
    pub fn beside(&self, el: El) -> El {
        if !self.moves {
            return el;
        }
        let rest = edge(self.fold);
        el.live_offset(&self.follow(move |at| [edge(at.fold) - rest, 0.]))
    }

    /// Whether any text can be seen. If not it is not there, and tips name
    /// what is left.
    pub fn labelled(&self) -> bool {
        labels(self.now.fold) > 0.
    }

    /// Whether it has come to rest as a rail.
    pub fn railed(&self) -> bool {
        self.now.fold == 1. && self.fold == 1.
    }

    /// How wide a row is: a rail shows only its picture.
    pub fn row(&self) -> f32 {
        if self.railed() { PICTURE } else { ROW }
    }

    /// For the text.
    pub fn fade(&self) -> Fade {
        Fade(self.moves.then(|| self.follow(|at| labels(at.fold))))
    }

    /// For what a rail has in the place of text.
    pub fn instead(&self) -> Fade {
        // These are mounted only once the labels have disappeared.
        Fade(
            self.moves.then(|| {
                self.follow(|at| ((at.fold - LABEL_END) / (1. - LABEL_END)).clamp(0., 1.))
            }),
        )
    }
}

#[derive(Clone)]
pub(crate) struct Fade(Option<Live<f32>>);

impl Fade {
    pub fn on(&self, el: El) -> El {
        match &self.0 {
            Some(live) => el.live_opacity(live),
            None => el,
        }
    }
}

/// Up to the sidebar's edge, without laying out on every frame.
pub(super) fn to_edge(fold: &Fold, el: El) -> El {
    if fold.moves {
        el.w(FULL)
            .origin(0., 0.)
            .live_w_frac(&fold.follow(|at| edge(at.fold) / FULL))
    } else {
        el.w(edge(fold.fold))
    }
}

/// How much of its own ground the drawer has on its way out of the rail.
fn solid(at: &At) -> f32 {
    (2. * at.drawer).clamp(0., 1.)
}

/// The sidebar's part of the title row.
pub(super) fn head(s: &State, fold: &Fold, drawer: bool) -> El {
    let top = row().key("sidebar-top").h(chrome::HEIGHT).absolute(0., 0.);
    let closes = drawer && s.sidebar.bare.get() && !s.frosted.get();
    top.children(closes.then(|| {
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .fill(s.theme.sidebar())
            .live_opacity(&fold.follow(solid))
    }))
}

/// What stands behind the picture of a row.
pub(crate) fn ground(fill: Color) -> El {
    el().size(PICTURE, 36.).radius(18.).fill(fill)
}

/// The frame: what the sidebar and the top row stand on, round the page. The
/// window's material goes on behind it, a step darker than behind the page. The
/// drawer lies over the page and keeps its own ground.
pub(crate) fn under(s: &State) -> Color {
    match (s.sidebar.bare.get(), s.theme.dark) {
        (false, _) => s.theme.sidebar(),
        (true, true) => Color::BLACK.alpha(0.43),
        (true, false) => Color::BLACK.alpha(0.035),
    }
}

/// The ground behind the picture of the chosen row, and the picture on it. In high
/// contrast it is the one bright place, as in Settings.
pub(crate) fn chosen(look: &Look) -> (Color, Color) {
    match look.edge {
        Some(_) => (look.ink, look.ground),
        None => (look.tone, look.ink),
    }
}

fn inks(look: &Look, this: bool) -> Color {
    if this { chosen(look).1 } else { look.ink2 }
}

/// A row: its picture in the middle of the rail and its name beside it. Both
/// stay where they are while the sidebar's edge goes over the name.
pub(crate) fn line(look: &Look, fold: &Fold, of: Say<'_>, picture: El, chosen: bool) -> El {
    with_name(look, fold, of, picture, chosen, |name| name)
}

fn with_name(
    look: &Look,
    fold: &Fold,
    of: Say<'_>,
    picture: El,
    chosen: bool,
    comes: impl Fn(El) -> El,
) -> El {
    let ink = if chosen { look.ink } else { look.ink2 };
    let mut base = felt(target(look, of, true), 1.)
        .w(fold.row())
        .h(HIGH)
        .radius(12.)
        .justify_start();
    // Also under the chosen row, where it goes in its own shape.
    let under = if chosen { 0. } else { look.hover.a };
    let under = ground(look.hover.alpha(under)).absolute(0., 2.);
    base = base.child(under.group_opacity(0., 1.));
    base = base.child(row().size(PICTURE, HIGH).center().child(picture));
    if fold.labelled() {
        let style = if chosen { Type::RowTitle } else { Type::Text };
        let name = say(of.name, style, ink)
            .group_color(look.ink)
            .grow(1.)
            .min_w(0.)
            .help_when_truncated(of.name)
            .a11y_hidden();
        base.gap(NAME - PICTURE).child(fold.fade().on(comes(name)))
    } else {
        base.help(of.name)
    }
}

fn account(s: &State, fold: &Fold, chosen: bool) -> El {
    let look = &s.look;
    let identity = crate::account::named(s);
    let label = s.tr(if s.signed_in { "Account" } else { "Sign in" });
    let (name, photo) = identity.unwrap_or((&label, None));
    let face = if identity.is_none() {
        Glyph::Artist.el(20., inks(look, chosen))
    } else {
        crate::account::face(s, name, photo, 26.)
    };
    // Who it is comes a while after the account.
    let still = s.wheel.reduced.get();
    let comes = |key: &str, el: El| {
        let el = motion::answers(el.key(format!("{key}-{name}")), still);
        row().mount_whole().child(el)
    };
    let menu = crate::account::popover(s);
    let face = comes("account-face", face);
    let mut base = with_name(
        look,
        fold,
        Say::new("account", name),
        face,
        chosen,
        |name| comes("account-name", name).grow(1.).min_w(0.),
    )
    .label(label.as_str())
    .a11y_selected(chosen)
    .on_press(crate::account::open);
    if s.signed_in {
        base = base.expanded(menu.is_some());
    }
    match menu {
        Some(menu) => base.portal("home-popup", menu),
        None => base,
    }
}

/// The name of the app over a drawer that covers the top row, and the way out.
fn heading(s: &State) -> El {
    let close_name = s.tr("Close");
    el().absolute(0., 0.)
        .size(FULL, chrome::HEIGHT)
        .child(ui::brand(20.).absolute(26., 14.))
        .child(ui::title(&s.theme, "featherplay", 14.).absolute(72., 13.))
        .child(
            button::round(
                &s.look,
                Inks::plain(&s.look),
                button::Spot::Head,
                Say::new("sidebar-close", &close_name),
                Glyph::Close,
                button::On::Never,
            )
            .on_press(close)
            .absolute(FULL - 46., 8.),
        )
}

/// Its ground reaches the window's foot, and what stands on it ends above the
/// player bar, which takes `foot` there. `under` lies over the whole ground.
fn navigation(
    s: &State,
    fold: &Fold,
    height: f32,
    foot: f32,
    headed: bool,
    under: Option<El>,
) -> El {
    let look = &s.look;
    let library = match s.library() {
        // It is a part of it.
        Page::Import => Page::Library,
        page => page,
    };
    let liked = browse::showing_liked(s);
    let pages = [
        ("home", "Home", Icon::Home, Page::Home),
        ("explore", "Explore", Icon::Explore, Page::Explore),
        ("library", "Library", Icon::Library, Page::Library),
        ("history", "History", Icon::History, Page::History),
        ("stats", "Stats", Icon::Stats, Page::Stats),
    ];
    let pages = &pages[..if s.settings.keep_listening_stats {
        5
    } else {
        4
    }];
    let links = pages.len() as f32 * HIGH;
    // Keep Settings and the account reachable at large text scales. Put the
    // links in their own scroller only if the fixed stack cannot fit.
    let top = TOP + if headed { chrome::HEIGHT } else { 0. };
    let room = height - foot - top - links - HEAD - HIGH - FOOT;
    let tight = room < 2. * HIGH;

    // One ground goes from page to page. In a scroller each has its own.
    let last = height - foot - 8. - 2. * HIGH;
    let at = if liked {
        Some(top + links + HEAD)
    } else if library == Page::Settings {
        Some(last)
    } else if library == Page::Account {
        Some(last + HIGH)
    } else {
        let nth = pages.iter().position(|p| p.3 == library);
        nth.map(|i| top + i as f32 * HIGH)
    };
    let mark = at.filter(|_| !tight).map(|y| {
        let mark = ground(chosen(look).0).key("sidebar-chosen").a11y_hidden();
        // Where the picture turns with it, it is there at once.
        let still = s.wheel.reduced.get() || look.edge.is_some();
        motion::mark(mark.absolute(12., y + 2.), still)
    });
    let own = |this: bool, row: El| {
        if this && tight {
            el().child(ground(chosen(look).0).absolute(0., 2.))
                .child(row)
        } else {
            row
        }
    };
    let link = |&(key, name, icon, page): &(&str, &'static str, Icon, Page)| {
        let chosen = library == page;
        let name = s.tr(name);
        let ink = inks(look, chosen);
        let picture = icon.element(20., ink);
        let row = line(look, fold, Say::new(key, &name), picture, chosen)
            .a11y_selected(chosen)
            .on_press(move |s: &mut State| {
                if page == Page::Library {
                    browse::library(s)
                } else {
                    s.navigate(page)
                }
            });
        own(chosen, row)
    };
    let mut base = to_edge(fold, col())
        .key("sidebar-panel")
        .h(height)
        .px(12.)
        .pt(top)
        .pb(8. + foot)
        .items_start()
        .clip_rounded(0.)
        .children(under.map(|under| under.absolute(0., 0.).size(FULL, height)))
        .children(headed.then(|| heading(s)))
        .children(mark);
    let mut top = if tight {
        // Its end can fall between two links, where nothing would show that it goes on.
        ui::scroll("sidebar-pages")
            .w_full()
            .scroll_fade(rune::ScrollFade::strength(24.).linear().full_at(1.))
    } else {
        col()
    };
    let name = s.tr("Liked songs");
    let heart = home::liked_art(s, 28.).radius(3.);
    let heart = line(look, fold, Say::new("liked-songs", &name), heart, liked)
        .a11y_selected(liked)
        .on_press(browse::liked);
    top = top
        .children(pages.iter().map(link))
        .child(home::sidebar_head(s, fold).h(HEAD))
        .child(own(liked, home::liked_menu(s, heart)));
    let lists = home::sidebar(s, fold, (!tight).then_some(room));
    base = if tight {
        base.child(top.child(lists))
    } else {
        base.child(top).child(lists)
    };
    let settings = ("settings", "Settings", Icon::Settings, Page::Settings);
    let account = account(s, fold, library == Page::Account);
    let mut settings = link(&settings);
    if crate::preferences::announcement::later(s) {
        let name = s.tr("Update");
        let mut open = felt(target(look, Say::new("sidebar-update", &name), true), 1.)
            .h(32.)
            .radius(16.)
            .fill(look.tone)
            .hover_fill(look.tone_hover)
            .on_press(crate::preferences::announcement::again);
        if fold.labelled() {
            open = open.px(10.).child(say(&name, Type::Button, look.ink));
        } else {
            open = open
                .w(PICTURE)
                .child(Glyph::Up.el(18., look.ink))
                .help(&name);
        }
        settings = if fold.labelled() {
            row()
                .w(fold.row())
                .h(HIGH)
                .center_y()
                .gap(4.)
                .child(settings.shrink().min_w(0.))
                .child(open)
        } else {
            col().w(fold.row()).child(open).child(settings)
        };
    }
    base.child(el().h(6.).shrink_by(0.))
        .child(settings)
        .child(own(library == Page::Account, account))
}

/// The logo and the name are over the sidebar, and the buttons and the search over the
/// page, however the window is and also on the way.
#[cfg(all(test, feature = "probe"))]
#[test]
fn the_edge_runs_between_the_buttons_of_the_top_row() {
    use featherplay_store::ReduceMotion;
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    for system in [false, true] {
        for width in [820., 1060., 1280., 1920., 2560.] {
            let mut s = crate::probe::start("still-home", true).unwrap();
            s.settings.reduce_motion = ReduceMotion::Off;
            s.settings.system_title_bar = system;
            let mut rt = super::app(s).headless_runtime((width, 800.), Env::new(true, 1.));
            let mut was: Option<f32> = None;
            // Folded, or as a drawer, and back.
            for press in 0..3 {
                if press > 0 {
                    rt.key(rune::KeyEvent {
                        key: rune::Key::Command('b'),
                        mods: rune::Mods::CTRL,
                    });
                }
                for frame in 0..40 {
                    rt.frame(1. / 60.);
                    let at = |key: &str| rt.presented(key).map(|(rect, _)| rect);
                    let what = format!("{width}, system {system}, press {press}, frame {frame}");
                    let edge = at("sidebar-top").unwrap()[2];
                    let mut last = 0.;
                    for key in [
                        "header-brand",
                        "wordmark",
                        "sidebar",
                        "back",
                        "forward",
                        "search",
                    ] {
                        let Some([x, _, w, _]) = at(key) else {
                            continue;
                        };
                        let faded = key == "wordmark";
                        assert!(x + w <= edge || x >= edge || faded, "{key} is cut: {what}");
                        assert!(x >= last - 0.5 || faded, "{key} lies on another: {what}");
                        last = if faded { last } else { x + w };
                    }
                    let back = at("back").unwrap()[0];
                    let jump = was.replace(back).map_or(0., |was| (back - was).abs());
                    assert!(jump < 60., "it jumps by {jump}: {what}");
                }
                let back = rt.presented("back").unwrap().0[0];
                let edge = rt.presented("sidebar-top").unwrap().0[2];
                assert!(back - edge <= 60., "a gap: {width}, {system}, {press}");
            }
        }
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_fold_keeps_its_labels_rows_and_place() {
    use featherplay_store::ReduceMotion;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    fn window(page: &str, width: f32) -> Runtime<State> {
        let mut s = crate::probe::start(page, true).unwrap();
        s.settings.reduce_motion = ReduceMotion::Off;
        s.player.as_mut().unwrap().playing = false;
        let mut rt = super::app(s).headless_runtime((width, 800.), Env::new(true, 1.));
        play(&mut rt, 12);
        rt
    }
    fn play(rt: &mut Runtime<State>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1. / 60.);
        }
    }
    let edge = |rt: &Runtime<State>| rt.presented("sidebar-top").unwrap().0[2];
    let readable = |rt: &Runtime<State>| labels((FULL - edge(rt)) / TRAVEL) > 0.;
    let check = |rt: &Runtime<State>| {
        let all = rt.elements();
        let row = all
            .iter()
            .find(|e| e.key.as_deref() == Some("library"))
            .unwrap();
        let [x, y, w, h] = row.rect;
        assert_eq!([x, y], [12., crate::chrome::HEIGHT + TOP + 2. * HIGH]);
        let named = all.iter().any(|e| {
            let [left, top, ..] = e.rect;
            e.text.as_deref() == Some("Library") && left < x + w && (y..y + h).contains(&top)
        });
        let now = edge(rt);
        assert_eq!(named, readable(rt), "label at {now}");
        assert_eq!(row.help.is_none(), readable(rt), "tip at {now}");
        let page = rt.presented("page-sheet").unwrap().0[0];
        assert!(
            (page - now).abs() < 0.01,
            "the page is at {page}, not {now}"
        );
    };
    let _scope = HeadlessScopeGuard::enter();
    // By its own button, and with Up next, which leaves a list no room for the
    // labels.
    for (key, page, width) in [
        ("sidebar", "still-home", 1280.),
        ("queue", "still-library", 1100.),
    ] {
        for frames in [3, 8] {
            let mut rt = window(page, width);
            let mut last = edge(&rt);
            for (n, folds) in [(frames, true), (32, false)] {
                rt.click(key);
                for _ in 0..n {
                    rt.frame(1. / 60.);
                    check(&rt);
                    let now = edge(&rt);
                    assert!((now - last).abs() < 60., "{key} jumps from {last} to {now}");
                    last = now;
                }
                assert!(!folds || last < FULL && last > RAIL, "{key} is at {last}");
            }
            assert_eq!(last, FULL, "{key}");
        }
    }
    // A row answers on the way, also to a press during which its label goes.
    let mut rt = window("still-home", 1280.);
    let [x, y, _, h] = rt.presented("library").unwrap().0;
    let (x, y) = (x + 20., y + h / 2.);
    let lit = |rt: &Runtime<State>| {
        let all = rt.elements();
        let ground = all
            .iter()
            .find(|e| e.path.contains("(library)") || e.path.contains("/library/"));
        ground.expect("the ground under the pointer").opacity
    };
    assert_eq!(lit(&rt), 0.);
    rt.click("sidebar");
    let brief = |rt: &mut Runtime<State>, frames: usize| {
        for _ in 0..frames {
            rt.frame(1. / 240.);
        }
    };
    brief(&mut rt, 2);
    rt.pointer_move(x, y);
    brief(&mut rt, 3);
    assert!(readable(&rt), "the names went at once");
    assert!(lit(&rt) > 0., "no hover on the way");
    rt.pointer_down(x, y);
    while readable(&rt) {
        brief(&mut rt, 1);
    }
    assert!(rt.state.sidebar.moving());
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
    assert_eq!(rt.state.page, Page::Library);
}
