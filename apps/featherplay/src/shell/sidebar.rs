//! The permanent rail follows the saved preference. When space forces a
//! rail, the same control temporarily opens the full list over the page.
use std::cell::Cell;
use std::time::Duration;

use rune::{Color, El, Tx, col, el, row};

use crate::scene::PANEL;
use crate::ui::size::Class;
use crate::ui::{self, Icon, hit, line, motion};
use crate::{Page, State, browse, chrome, home, search};

const RAIL: f32 = 72.;
const FULL: f32 = 240.;
const TRAVEL: f32 = FULL - RAIL;
const BAR: f32 = 98.;

#[derive(Clone, Copy, Default)]
struct Motion {
    edge: motion::Motion,
    drawer: motion::Motion,
    shade: motion::Motion,
}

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

pub(crate) fn poll(s: &State, tx: &mut Tx) -> bool {
    let Some(mut motion) = s.sidebar.motion.get() else {
        return false;
    };
    let (fold, drawer) = s.sidebar.target(s);
    if !motion.moving() && motion.edge.open() == fold && motion.shade.open() == drawer {
        return false;
    }
    motion.update(fold, drawer, (&*tx).into(), s.wheel.reduced.get(), s.hidden);
    s.sidebar.motion.set(Some(motion));
    if motion.moving() {
        tx.wake_after(Duration::ZERO);
    }
    true
}

pub(super) struct Layout {
    pub rail: f32,
    pub edge: f32,
    pub labels: f32,
    pub forced: bool,
    drawer: f32,
    overlay: bool,
    shade: f32,
    small: bool,
}

impl Layout {
    pub(super) fn new(s: &State, class: Class, width: f32, push: f32, hidden: bool) -> Self {
        let side = &s.sidebar;
        let small = class == Class::Narrow;
        // The page keeps its share of the width beside Up next.
        let tight = class == Class::Wide && width - FULL - PANEL < class.library();
        let forced = !hidden && (class <= Class::Medium || tight && push >= PANEL);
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
        let mut rail = if hidden || small {
            0.
        } else if forced || fold {
            RAIL
        } else {
            FULL
        };
        let mut edge = FULL - TRAVEL * motion.edge.value();
        let mut shown = labels(motion.edge.value());
        // These widths fit Up next only alongside the rail. Couple both edges
        // to its slide, including mid-flight reversals.
        if tight && !hidden && !fold && !overlay && !motion.edge.moving() {
            let k = (push / PANEL).clamp(0., 1.);
            rail = FULL - TRAVEL * k;
            edge = rail;
            shown = labels(k);
        }
        if rail == 0. && !overlay {
            edge = 0.;
        }
        Self {
            rail,
            edge,
            labels: shown,
            forced,
            drawer: motion.drawer.value(),
            overlay,
            shade: motion.shade.value(),
            small,
        }
    }

    pub(super) fn fold(&self) -> f32 {
        ((FULL - self.edge) / TRAVEL).clamp(0., 1.)
    }

    pub(super) fn inline(&self, s: &State, height: f32) -> El {
        if self.overlay {
            el().w(self.rail).h_full().fill(s.theme.sidebar())
        } else {
            navigation(s, self.edge, height, self.labels)
        }
    }

    pub(super) fn drawer(&self, s: &State, width: f32, height: f32) -> Option<El> {
        if !self.overlay {
            return None;
        }
        let y = if self.small { 0. } else { chrome::HEIGHT };
        let h = height - y - BAR;
        let x = if self.small {
            FULL * (self.drawer - 1.)
        } else {
            0.
        };
        let dismiss = |s: &mut State| s.sidebar.open = false;
        let scrim = Color::srgb(0).alpha(self.shade * if s.theme.dark { 0.702 } else { 0.4 });
        let mut panel = navigation(s, self.edge, h, self.labels)
            .absolute(x, 0.)
            .hit();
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
                    .fill(scrim)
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

fn account(s: &State, fold: f32, labels: f32) -> El {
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
        .px(6. + 6. * fold)
        .a11y_selected(s.library() == Page::Account)
        .child(avatar)
        .on_press(|s: &mut State| s.navigate(Page::Account));
    if labels > 0. {
        button = button.child(
            line(name, 14., 600., t.text)
                .grow(1.)
                .min_w(0.)
                .layer_opacity(labels),
        );
    } else {
        button = button.help(t.tooltip(name));
    }
    button
}

fn navigation(s: &State, width: f32, height: f32, labels: f32) -> El {
    let t = &s.theme;
    let fold = ((FULL - width) / TRAVEL).clamp(0., 1.);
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
            .px(12. + 6. * fold)
            .a11y_selected(selected)
            .child(icon.element(20., ink))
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
        if labels > 0. {
            item.child(
                line(&label, 14., if selected { 600. } else { 400. }, ink)
                    .min_w(0.)
                    .grow(1.)
                    .layer_opacity(labels),
            )
        } else {
            item.help(t.tooltip(&label))
        }
    };
    let mut items = col()
        .w(width)
        .h(height)
        .px(8.)
        .pt(4.)
        .pb(8.)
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
    let tight = height < primary + 124. + if labels > 0. { 140. } else { 56. };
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
    let shortcuts = home::sidebar(s, width - 16., labels, tight);
    items = if tight {
        items.child(links.child(shortcuts))
    } else {
        items.child(links).child(shortcuts)
    };
    items
        .child(nav("settings", "Settings", Icon::Settings, Page::Settings))
        .child(rule())
        .child(account(s, fold, labels))
}
