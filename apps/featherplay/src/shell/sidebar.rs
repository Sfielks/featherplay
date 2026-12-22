//! The permanent rail follows the saved preference. When space forces a
//! rail, the same control temporarily opens the full list over the page.
//!
//! As in `scene`, the view is built where a movement starts, turns or rests,
//! and where the labels come and go. In between, `poll` moves what was built.
use std::cell::Cell;
use std::time::Duration;

use rune::live::LiveValue;
use rune::{Color, El, Live, Tx, col, el, row};

use crate::ui::motion::{self, Followers};
use crate::ui::size::{BAR_STANDS, Class};
use crate::ui::{self, Icon, hit, line};
use crate::{Page, State, browse, chrome, home, search};

const RAIL: f32 = 72.;
const FULL: f32 = 240.;
const TRAVEL: f32 = FULL - RAIL;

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
    edge: motion::Motion,
    drawer: motion::Motion,
    shade: motion::Motion,
}

/// What a view depends on besides where things are, as in `scene`: which way
/// each movement goes, whether it has arrived, and whether there are labels.
type Marks = ([(bool, bool); 3], bool);

impl Motion {
    fn moving(self) -> bool {
        self.edge.moving() || self.drawer.moving() || self.shade.moving()
    }

    fn update(&mut self, fold: bool, drawer: bool, tick: motion::Tick, reduced: bool, snap: bool) {
        // Reduce Motion keeps the scrim's fade in.
        self.shade
            .follow(drawer, tick, !snap && (drawer || !reduced));
        self.edge.follow(fold, tick, !snap && !reduced);
        self.drawer.follow(drawer, tick, !snap && !reduced);
    }
}

fn edge(fold: f32) -> f32 {
    FULL - TRAVEL * fold
}

/// The text is gone before the edge reaches it, and comes back once there is
/// room to read it.
fn labels(fold: f32) -> f32 {
    (1. - 2.5 * fold).max(0.)
}

#[derive(Default)]
pub(crate) struct Sidebar {
    pub open: bool,
    forced: Cell<bool>,
    small: Cell<bool>,
    motion: Cell<Option<Motion>>,
    /// The window fits Up next only alongside the rail, so its slide folds the
    /// sidebar.
    coupled: Cell<bool>,
    marks: Cell<Marks>,
    /// What moves in the library, which is not built with every view, and in
    /// the drawer over it.
    pub(super) inline: Followers<At>,
    overlay: Followers<At>,
}

impl Sidebar {
    pub(super) fn expandable(&self, s: &State) -> bool {
        if self.forced.get() {
            !self.open
        } else {
            s.settings.sidebar_collapsed
        }
    }

    fn target(&self, s: &State) -> (bool, bool) {
        let drawer = self.open && self.forced.get();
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
            [motion.edge, motion.drawer, motion.shade].map(|m| (m.open(), m.moving())),
            labels(self.at(s).fold) > 0.,
        )
    }
}

pub(super) fn toggle(s: &mut State) {
    if s.sidebar.forced.get() {
        search::dismiss(s);
        s.hide_compact_queue();
        s.sidebar.open = !s.sidebar.open;
        s.wheel.stop();
    } else {
        let target = !s.settings.sidebar_collapsed;
        if s.send(super::Action::Account(super::AccountAction::Set(
            super::Change::SidebarCollapsed(target),
        ))) {
            s.settings.sidebar_collapsed = target;
        }
    }
}

/// Comes after the scene's own poll, which may move it along.
pub(crate) fn poll(s: &State, tx: &mut Tx) -> bool {
    let side = &s.sidebar;
    let Some(mut motion) = side.motion.get() else {
        return false;
    };
    let (fold, drawer) = side.target(s);
    let moves = motion.moving() || motion.edge.open() != fold || motion.shade.open() != drawer;
    if !moves && !side.coupled.get() {
        return false;
    }
    motion.update(fold, drawer, (&*tx).into(), s.wheel.reduced.get(), s.hidden);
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
    pub forced: bool,
    /// Whether there is one at all.
    shown: bool,
    fold: f32,
    now: At,
    moves: bool,
    overlay: bool,
    small: bool,
    /// What the player bar takes from its foot.
    foot: f32,
}

impl Layout {
    /// `next` is Up next beside the library.
    pub(super) fn new(
        s: &State,
        class: Class,
        width: f32,
        next: motion::Motion,
        hidden: bool,
    ) -> Self {
        let side = &s.sidebar;
        let small = class == Class::Narrow;
        // The page keeps its share of the width beside Up next.
        let tight = class == Class::Wide && width - FULL - crate::scene::PANEL < class.library();
        let forced = !hidden && (class <= Class::Medium || tight && next.open() && !next.moving());
        let resized = side.forced.replace(forced) != forced;
        let resized = side.small.replace(small) != small || resized;
        if side.open && !forced {
            s.post().send(|s| s.sidebar.open = false);
        }
        let (fold, drawer) = side.target(s);
        let mut motion = side.motion.get().unwrap_or_default();
        if resized || hidden || side.motion.get().is_none() {
            motion.update(fold, drawer, motion::Tick::NONE, false, true);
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
        let rail = if hidden || small {
            0.
        } else if forced || fold || coupled && folds {
            RAIL
        } else {
            FULL
        };
        let shown = rail > 0. || overlay;
        let fold = f32::from(folds);
        Self {
            rail,
            edge: if shown { edge(fold) } else { 0. },
            forced,
            shown,
            fold,
            now: side.at(s),
            moves: motion.moving() || coupled && next.moving(),
            overlay,
            small,
            foot: if width < BAR_STANDS { class.foot() } else { 0. },
        }
    }

    /// Without a sidebar the header is where the rail would have it.
    pub(super) fn fold(&self) -> f32 {
        if self.shown { self.fold } else { 1. }
    }

    /// The part of the header and the page that moves with it.
    pub(super) fn within<'a>(&self, s: &'a State) -> Fold<'a> {
        Fold {
            fold: self.fold,
            now: self.now,
            moves: self.moves && self.shown,
            followers: &s.sidebar.inline,
        }
    }

    pub(super) fn inline(&self, s: &State, height: f32) -> El {
        if self.overlay {
            el().w(self.rail).h(height).fill(s.theme.sidebar())
        } else {
            navigation(s, &self.within(s), height, self.foot)
        }
    }

    pub(super) fn drawer(&self, s: &State, width: f32, height: f32) -> Option<El> {
        s.sidebar.overlay.clear();
        if !self.overlay {
            return None;
        }
        let y = if self.small { 0. } else { chrome::HEIGHT };
        let h = height - y;
        let dismiss = |s: &mut State| s.sidebar.open = false;
        let fold = Fold {
            followers: &s.sidebar.overlay,
            ..self.within(s)
        };
        let shade = if s.theme.dark { 0.702 } else { 0.4 };
        let scrim = fold.follow(move |at| Color::srgb(0).alpha(at.shade * shade));
        let mut panel = navigation(s, &fold, h, self.foot).absolute(0., 0.).hit();
        if self.small {
            let slide = fold.follow(|at| [FULL * (at.drawer - 1.), 0.]);
            panel = panel.live_offset(&slide);
        }
        if s.sidebar.open {
            // Not on its way out, or it would hold on to the focus and all input.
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
            .child(crate::frosted::Surface::Sheet.apply(s, panel));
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

    /// Whether any text can be seen. If not it is not there, and tips name
    /// what is left.
    pub fn labelled(&self) -> bool {
        labels(self.now.fold) > 0.
    }

    pub fn moves(&self) -> bool {
        self.moves
    }

    /// Whether it has come to rest as a rail.
    pub fn railed(&self) -> bool {
        self.now.fold == 1. && self.fold == 1.
    }

    /// For what shifts by its place at each moment, less that at the end.
    pub fn shift(&self, place: impl Fn(f32) -> [f32; 2] + 'static) -> Shift {
        let [x, y] = place(self.fold);
        Shift(self.moves.then(|| {
            self.follow(move |at| {
                let now = place(at.fold);
                [now[0] - x, now[1] - y]
            })
        }))
    }

    /// For the text.
    pub fn fade(&self) -> Fade {
        Fade(self.moves.then(|| self.follow(|at| labels(at.fold))))
    }

    pub fn width(&self, el: El, width: impl Fn(f32) -> f32 + 'static) -> El {
        let el = el.w(width(self.fold));
        if self.moves {
            el.live_width(&self.follow(move |at| width(at.fold)))
        } else {
            el
        }
    }

    pub fn height(&self, el: El, height: impl Fn(f32) -> f32 + 'static) -> El {
        let el = el.h(height(self.fold));
        if self.moves {
            el.live_height(&self.follow(move |at| height(at.fold)))
        } else {
            el
        }
    }
}

/// One shift for all that go the same way, also in rows built later.
#[derive(Clone)]
pub(crate) struct Shift(Option<Live<[f32; 2]>>);

impl Shift {
    pub fn on(&self, el: El) -> El {
        match &self.0 {
            Some(live) => el.live_offset(live),
            None => el,
        }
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

/// Up to the sidebar's edge.
pub(super) fn to_edge(fold: &Fold, el: El) -> El {
    fold.width(el, edge)
}

/// Beside it, laid out for where its edge comes to rest.
pub(super) fn beside(fold: &Fold, el: El) -> El {
    fold.shift(|fold| [edge(fold), 0.]).on(el)
}

fn account(s: &State, fold: &Fold, shift: &Shift, fade: &Fade) -> El {
    let t = &s.theme;
    #[cfg(not(feature = "probe"))]
    let identity =
        crate::account::active_identity(s).map(|id| (id.name.as_str(), id.photo.as_deref()));
    #[cfg(feature = "probe")]
    let identity = s.signed_in.then_some(("Listener", None::<&str>));
    let label = s.tr(if s.signed_in { "Account" } else { "Sign in" });
    let (name, photo) = identity.unwrap_or((&label, None));
    let avatar = if let Some(photo) = photo {
        s.image(Some(photo), 32.).clip_rounded(16.)
    } else {
        let initial = name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        row()
            .size(32., 32.)
            .radius(16.)
            .center()
            .fill(if t.dark {
                Color::srgb(0x3a3a3a)
            } else {
                t.selected()
            })
            .child(line(&initial, 14., 600., t.text))
    };
    let mut button = hit(t, "account", &label)
        .w_full()
        .h(56.)
        .gap(6.)
        .px(6. + 6. * fold.fold)
        .a11y_selected(s.library() == Page::Account)
        .child(shift.on(avatar))
        .on_press(|s: &mut State| s.navigate(Page::Account));
    if fold.labelled() {
        let name = line(name, 14., 600., t.text).grow(1.).min_w(0.);
        button = button.child(shift.on(fade.on(name)));
    } else {
        button = button.help(t.tooltip(name));
    }
    button
}

/// Its ground reaches the window's foot, and what stands on it ends above the
/// player bar, which takes `foot` there.
fn navigation(s: &State, fold: &Fold, height: f32, foot: f32) -> El {
    let t = &s.theme;
    let labelled = fold.labelled();
    let (shift, fade) = (fold.shift(|fold| [6. * fold, 0.]), fold.fade());
    let nav = |id: &str, name: &'static str, icon: Icon, page: Page| {
        let liked = id == "liked-songs";
        let selected = if liked {
            browse::showing_liked(s)
        } else {
            s.library() == page
        };
        let label = s.tr(name);
        let ink = if selected { t.text } else { t.dim };
        let mut item = hit(t, id, &label)
            .h(40.)
            .w_full()
            .gap(12.)
            .px(12. + 6. * fold.fold)
            .a11y_selected(selected)
            .child(shift.on(icon.element(20., ink)))
            .on_press(move |s: &mut State| {
                if liked {
                    browse::liked(s)
                } else if page == Page::Library {
                    browse::library(s)
                } else {
                    s.navigate(page)
                }
            });
        if selected {
            item = item
                .fill(t.selected())
                .child(el().absolute(3., 12.).size(3., 16.).radius(2.).fill(t.text));
        }
        if labelled {
            let text = line(&label, 14., if selected { 600. } else { 400. }, ink);
            item.child(shift.on(fade.on(text.min_w(0.).grow(1.))))
        } else {
            item.help(t.tooltip(&label))
        }
    };
    let mut items = to_edge(fold, col())
        .h(height)
        .px(8.)
        .pt(4.)
        .pb(8. + foot)
        .clip_rounded(0.)
        .fill(t.sidebar());
    let rule = || {
        row()
            .w_full()
            .h(16.)
            .px(12.)
            .center_y()
            .child(el().grow(1.).h(1.).fill(t.border))
    };
    let primary = if s.settings.keep_listening_stats {
        256.
    } else {
        216.
    };
    // Keep Settings and the account reachable at large text scales. Put
    // the links in their own scroller only if the fixed stack cannot fit.
    let room = height - foot - primary - 124.;
    let tight = room < if labelled { 140. } else { 56. };
    let mut links = if tight {
        ui::scroll("sidebar-pages").w_full()
    } else {
        col().w_full()
    };
    links = links
        .child(nav("home", "Home", Icon::Home, Page::Home))
        .child(nav("library", "Library", Icon::Library, Page::Library))
        .child(nav("explore", "Explore", Icon::Explore, Page::Explore))
        .child(nav("history", "History", Icon::History, Page::History));
    if s.settings.keep_listening_stats {
        links = links.child(nav("stats", "Stats", Icon::Stats, Page::Stats));
    }
    links = links.child(rule()).child(home::liked_menu(
        s,
        nav("liked-songs", "Liked songs", Icon::Like, Page::List),
    ));
    let shortcuts = home::sidebar(s, fold, (!tight).then_some(room));
    items = if tight {
        items.child(links.child(shortcuts))
    } else {
        items.child(links).child(shortcuts)
    };
    items
        .child(nav("settings", "Settings", Icon::Settings, Page::Settings))
        .child(rule())
        .child(account(s, fold, &shift, &fade))
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_fold_keeps_its_labels_rows_and_place() {
    use featherplay_store::ReduceMotion;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    fn window(width: f32) -> Runtime<State> {
        let mut s = crate::probe::start("still-home", true).unwrap();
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
        let named = all.iter().any(|e| {
            let [left, top, ..] = e.rect;
            e.text.as_deref() == Some("Library") && left < x + w && (y..y + h).contains(&top)
        });
        let now = edge(rt);
        assert_eq!(named, readable(rt), "label at {now}");
        assert_eq!(row.help.is_none(), readable(rt), "tip at {now}");
        assert!((x + w + 8. - now).abs() < 0.6, "the row ends at {}", x + w);
    };
    let _scope = HeadlessScopeGuard::enter();
    // By its own button, and with Up next, which leaves no room for the labels.
    for (key, width) in [("sidebar", 1280.), ("queue", 1100.)] {
        for frames in [3, 8] {
            let mut rt = window(width);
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
    let mut rt = window(1280.);
    let [x, y, _, h] = rt.presented("library").unwrap().0;
    let (x, y) = (x + 20., y + h / 2.);
    let fill = |rt: &Runtime<State>| {
        let all = rt.elements();
        let row = all.iter().find(|e| e.key.as_deref() == Some("library"));
        row.unwrap().effective_fill
    };
    let plain = fill(&rt);
    rt.click("sidebar");
    play(&mut rt, 2);
    rt.pointer_move(x, y);
    rt.frame(1. / 60.);
    assert!(readable(&rt) && fill(&rt) != plain, "no hover on the way");
    rt.pointer_down(x, y);
    while readable(&rt) {
        rt.frame(1. / 60.);
    }
    assert!(rt.state.sidebar.moving());
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
    assert_eq!(rt.state.page, Page::Library);
}
