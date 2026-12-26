//! The rail and the full sidebar share one selection and the same list: all of
//! one kind, or only the pins and what is recent. Which one is remembered.
use super::drops::{self, Opens};
use super::*;
pub(super) use crate::shell::HIGH as ROW;
use crate::shell::{Fold, NAME, ROW as WIDE, chosen, ground, line};
use crate::ui::parts::list::{Now, dot};
use crate::ui::parts::slots::{self, Ground, Slots};
use crate::ui::parts::{Glyph, Say, felt, say, target};
use crate::ui::tokens::Type;
use crate::{menus, playlists, ui};
use featherplay_controller::controller::{PlayingFrom, QueueAction};
use featherplay_controller::link::{Link, share_link};
use featherplay_store::SidebarKind;
use featherplay_ytm::convert::{account_playlist, podcast_playlist};
use rune::{GrowthSpec, KeyEvent, ScrollFade, Tx};

/// The most recent entries after the pins.
pub(super) const RECENT: usize = 5;
/// More pins than these are not all built at once.
const MANY: usize = 40;
/// Between the pins and the others.
pub(super) const GAP: f32 = 8.;
/// The button for a new playlist, as a row over all of them.
pub(super) const NEW: &str = "sidebar-create";

/// The menu of a row, or of the link to the liked songs over the list.
pub(super) struct Menu {
    place: Place,
    link: bool,
    at: rune::PointerPress,
}

impl Shortcuts {
    pub(in crate::home) fn dismiss_sidebar_menu(&mut self) {
        self.sidebar_menu = None;
    }
}

impl Home {
    fn listed(&self, id: &str) -> Option<&Entry> {
        self.shortcuts.stored.library[Kind::Playlist as usize]
            .iter()
            .find(|entry| entry.id == id && entry.valid())
    }

    pub(crate) fn playlist_detail(&self, id: &str) -> (Option<&str>, Option<u32>) {
        self.listed(id)
            .map(|entry| (entry.thumbnail.as_deref(), entry.count))
            .unwrap_or_default()
    }

    /// The name and the cover of a playlist of the library, also while its page
    /// does not come.
    pub(crate) fn known(&self, id: &str) -> Option<(&str, Option<&str>)> {
        let entry = self.listed(id)?;
        Some((&entry.title, entry.thumbnail.as_deref()))
    }

    // A pin or a play can still carry an earlier name. Confirm the title as
    // written in the library, including any styled characters.
    pub(crate) fn sidebar_playlist(&self, id: &str) -> Option<(&str, bool)> {
        let owned = *self.shortcuts.playlist_owners.get(id)?;
        let entry = self.listed(id)?;
        Some((&entry.title, owned))
    }
}

/// Apply an acknowledged change even when another page is open.
pub(crate) fn playlist_changed(s: &mut State, id: &PlaylistId, title: Option<&str>) {
    let id = bare_playlist_id(&id.0);
    let sc = &mut s.home.shortcuts;
    if title.is_none() {
        sc.playlist_owners.remove(id);
    }
    let title = title.map(str::to_owned);
    let amend = {
        let id = id.to_owned();
        move |entries: &mut Vec<Entry>| {
            entries.retain_mut(|entry| {
                if entry.kind != Kind::Playlist || bare_playlist_id(&entry.id) != id {
                    return true;
                }
                let Some(title) = &title else { return false };
                title.clone_into(&mut entry.title);
                true
            });
        }
    };
    for entries in [
        &mut sc.stored.library[Kind::Playlist as usize],
        &mut sc.stored.pinned,
        &mut sc.stored.recent,
        &mut sc.visits,
        &mut sc.stored.record.played,
        &mut sc.stored.filled,
        &mut sc.learned.played,
        &mut sc.filled,
        &mut sc.shown,
        &mut sc.recent,
    ] {
        amend(entries);
    }
    refresh(s);
}

/// The first visit asks for the playlists and for what is listed. Others wait
/// for their tab. A complete Library response takes precedence over an
/// outstanding sidebar read.
pub(super) fn ensure(s: &mut State, kind: Kind) {
    // An account reset also resets the Library page to its Playlists tab.
    // That visit will deliver the same list through library().
    if !s.home.sidebar_started && s.page == Page::Library && kind == Kind::Playlist {
        return;
    }
    let source = s.source();
    let shortcuts = &s.home.shortcuts;
    let slot = kind as usize;
    if shortcuts.refreshed[slot]
        || shortcuts.sidebar_fetching[slot]
        || !same_login(s, &source)
        || !menus::current(s, &source)
    {
        return;
    }
    s.home.shortcuts.sidebar_fetching[slot] = true;
    let asked = std::time::Instant::now();
    menus::request(
        s,
        source.clone(),
        move |src| async move {
            use LibraryList as List;
            fn cards<T>(rows: Vec<T>, card: fn(T) -> HomeItem) -> Vec<HomeItem> {
                rows.into_iter().map(card).collect()
            }
            Ok(match kind {
                Kind::Playlist => {
                    let read = src.library_playlists().await?;
                    (List::Playlists, read.map(|v| cards(v, HomeItem::Playlist)))
                }
                Kind::Album => {
                    let read = src.library_albums().await?;
                    (List::Albums, read.map(|v| cards(v, HomeItem::Album)))
                }
                Kind::Artist => {
                    let read = src.library_artists().await?;
                    (List::Artists, read.map(|v| cards(v, HomeItem::Artist)))
                }
            })
        },
        move |s, result| {
            if !same_login(s, &source) {
                return;
            }
            let shortcuts = &mut s.home.shortcuts;
            shortcuts.sidebar_fetching[slot] = false;
            let Ok((list, read)) = result else {
                return;
            };
            received(s, slot, list, read, asked);
        },
    );
}

fn received(
    s: &mut State,
    slot: usize,
    list: LibraryList,
    mut read: featherplay_ytm::api::LibraryRead<Vec<HomeItem>>,
    asked: std::time::Instant,
) {
    if s.home.shortcuts.refreshed[slot] {
        return;
    }
    let saves = &mut s.browse.saves;
    saves.mend_kind(list, &mut read.rows, asked, read.complete);
    update_library(&mut s.home, &read.rows, list, read.complete);
    refresh(s);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn partial_artist_replies_keep_unseen_rows_until_the_list_is_complete() {
    use featherplay_ytm::api::LibraryRead;
    let mut s = crate::probe::start("home-returning", true).unwrap();
    let slot = Kind::Artist as usize;
    let sc = &mut s.home.shortcuts;
    sc.refreshed[slot] = false;
    sc.stored.library[slot] = vec![Entry::new(Kind::Artist, "old", "Old")];
    let mut read = |rows: &[(&str, &str)], complete| {
        let rows = rows
            .iter()
            .map(|&(id, name)| Entry::new(Kind::Artist, id, name).item())
            .collect();
        received(
            &mut s,
            slot,
            LibraryList::Artists,
            LibraryRead { rows, complete },
            std::time::Instant::now(),
        );
        let sc = &s.home.shortcuts;
        assert_eq!(sc.refreshed[slot], complete);
        sc.stored.library[slot]
            .iter()
            .map(|e| e.title.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        read(&[("a", "One"), ("b", "Two")], false),
        ["One", "Two", "Old"]
    );
    assert_eq!(read(&[("b", "New")], false), ["New", "One", "Old"]);
    assert_eq!(read(&[("b", "New")], true), ["New"]);
}

/// How many of its heights the list keeps ready past its end, and how few may
/// be left before it builds more.
const AHEAD: f32 = 0.5;
const EDGE: f32 = 0.25;

/// How high what stands over the rows of a list is.
pub(super) fn above(list: usize) -> f32 {
    if list == Kind::Playlist as usize {
        ROW
    } else {
        0.
    }
}

/// From one list to another. What both have goes to its place there, and each
/// is scrolled as it was left.
fn turn(s: &mut State, change: impl FnOnce(&mut State)) {
    let seen = |s: &State| {
        let (sc, list) = (&s.home.shortcuts, sidebar_list(s));
        let top = sc.tops[list].get();
        let mut places = sc.places(list, top);
        if above(list) > 0. {
            places.insert(NEW.to_owned(), [0., -top]);
        }
        (list, places)
    };
    let (from, was) = seen(s);
    change(s);
    s.home.shortcuts.follow_recent();
    refresh(s);
    let (to, now) = seen(s);
    if to != from {
        s.home.shortcuts.glide.go(&was, &now);
    }
    ensure(s, sidebar_kind(s));
}

/// The list that the person wants from now on: the short one, or all of this
/// kind.
pub(super) fn choose(s: &mut State, short: bool, kind: Kind) {
    turn(s, |s| {
        s.home.shortcuts.peek = None;
        let kind = match kind {
            Kind::Playlist => SidebarKind::Playlists,
            Kind::Album => SidebarKind::Albums,
            Kind::Artist => SidebarKind::Artists,
        };
        if s.settings.sidebar_short != short {
            crate::preferences::save(s, Change::SidebarShort(short));
        }
        if s.settings.sidebar_kind != kind {
            crate::preferences::save(s, Change::SidebarKind(kind));
        }
    });
}

/// All of this kind for a drag, or what was chosen again.
pub(super) fn peek(s: &mut State, kind: Option<Kind>) {
    turn(s, |s| s.home.shortcuts.peek = kind);
}

const TABS: [(Kind, &str, &str); 3] = [
    (Kind::Playlist, "sidebar-playlists", "Playlists"),
    (Kind::Album, "sidebar-albums", "Albums"),
    (Kind::Artist, "sidebar-artists", "Artists"),
];

fn button(s: &State, key: &str, name: &str, picture: El) -> El {
    let look = &s.look;
    let base = target(look, Say::new(key, name), false)
        .size(32., 32.)
        .radius(16.)
        .child(picture);
    felt(base, 0.92).hover_fill(look.hover).help(name)
}

const LISTS: &str = "sidebar-lists";

/// The way to the other list. It stays where it is, and its arrow turns round:
/// down to all there is, up to the few.
fn other(s: &State, short: bool) -> El {
    let look = &s.look;
    let name = s.tr(if short {
        "Show the whole library"
    } else {
        "Show only pins and recent"
    });
    let glyph = |glyph: Glyph| glyph.el(18., look.ink2).group_color(look.ink);
    let arrow = |ink| motion::Arrow::small(18.).el(ink, !short, s.wheel.reduced.get());
    let at = || el().absolute(4.23, 3.24).size(18., 18.);
    let picture = el()
        .size(18., 18.)
        .child(glyph(Glyph::Lines).absolute(0., 0.))
        // In the corner that the lines leave free.
        .child(at().child(arrow(look.ink2)).group_opacity(1., 0.))
        .child(at().child(arrow(look.ink)).group_opacity(0., 1.));
    let button = button(s, LISTS, &name, picture).on_focus_change(|s: &mut State, on, _| {
        s.home.shortcuts.lists_focused = on;
    });
    if short {
        drops::opens(s, button, LISTS, Opens::Everything)
    } else {
        button
    }
}

/// Above the list: what it is, and the way to the other one.
pub(crate) fn sidebar_head(s: &State, fold: &Fold) -> El {
    let base = el().w(fold.row());
    let source = s.source();
    if !same_login(s, &source) {
        return base;
    }
    let look = &s.look;
    let sc = &s.home.shortcuts;
    let (fade, still) = (fold.fade(), s.wheel.reduced.get());
    let short = sidebar_list(s) == SHORT;
    let turns = {
        let source = source.clone();
        move |s: &mut State| {
            if same_login(s, &source) {
                choose(s, !s.settings.sidebar_short, sidebar_kind(s));
            }
        }
    };
    if !fold.labelled() {
        // The whole list normally has a divider here. Keep its button under
        // the keyboard through a fold until focus leaves it.
        let there = if short {
            other(s, true)
                .absolute(8., 14.)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if same_login(s, &source) {
                        choose(s, false, sidebar_kind(s));
                        crate::shell::open_sidebar(s);
                        tx.focus_when_shown(LISTS, tx.focus_visible());
                    }
                })
        } else if sc.lists_focused {
            other(s, false).absolute(8., 14.).on_press(turns)
        } else {
            let line = el().size(20., 1.).fill(look.rail);
            line.absolute(14., 25.).a11y_hidden()
        };
        return base.child(fold.instead().on(there));
    }
    let turns = fade.on(other(s, short).absolute(176., 14.).on_press(turns));
    let names = |key: &str, names: El| motion::answers(names.key(key).absolute(0., 0.), still);
    if !short {
        let tabs = fade.on(tabs(s).absolute(0., 14.));
        let tabs = names("sidebar-kinds", el().size(172., 46.).child(tabs));
        return base.child(tabs).child(turns);
    }
    let what = match (sc.sidebar_pins[SHORT], sc.sidebar_rows[SHORT].len()) {
        (0, 1..) => s.tr("Recent"),
        (n, m) if n == m && n > 0 => s.tr("Pinned"),
        _ => s.tr("Pinned and recent"),
    };
    let title = say(&what, Type::Label, look.ink3)
        .role("heading")
        .key("sidebar-list-name")
        .label(what.as_str())
        .absolute(12., 22.);
    let plus = Glyph::Plus.el(18., look.ink2).group_color(look.ink);
    let new = button(s, NEW, &s.tr("New playlist"), plus)
        .absolute(144., 14.)
        .on_press(create(&source));
    let new = drops::on_new(s, new);
    let title = el().size(176., 46.).child(fade.on(title));
    let title = names("sidebar-short", title.child(fade.on(new)));
    base.child(title).child(turns)
}

fn create(source: &Arc<Source>) -> impl Fn(&mut State, &mut Tx) + 'static {
    let source = source.clone();
    move |s, tx| {
        if same_login(s, &source) {
            playlists::create(s, tx);
        }
    }
}

fn tabs(s: &State) -> El {
    let look = &s.look;
    let still = s.wheel.reduced.get();
    let on = sidebar_kind(s) as usize;
    let names = TABS.map(|(_, _, name)| s.tr(name));
    let style = Type::Label.style();
    let widths = names.each_ref().map(|name| slots::wide(name, style, 9.));
    let chosen = el().radius(16.).fill(look.tone);
    let source = s.source();
    let base = row()
        .role("tablist")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal);
    Slots::line(&widths, 32., 0., 172.).row(
        base,
        "sidebar-kind",
        None,
        Some(Ground {
            at: on,
            el: chosen,
            radius: 16.,
            lit: &|i| {
                let name = say(&names[i], Type::Label, look.ink);
                row().center().child(name.shrink())
            },
        }),
        still,
        TABS.iter().zip(&names).enumerate().map(|(i, (tab, name))| {
            let (kind, key, _) = *tab;
            let word = say(name, Type::Label, look.ink3)
                .shrink()
                .help_when_truncated(name.as_str());
            let word = if i == on {
                word
            } else {
                word.group_color(look.ink)
            };
            let word = motion::covered(word, i == on, still);
            let source = source.clone();
            let tab = felt(target(look, Say::new(key, name), false), 1.);
            drops::opens(s, tab.radius(16.), key, Opens::Kind(kind))
                .role("tab")
                .a11y_selected(i == on)
                .child(word)
                .on_press(move |s: &mut State| {
                    if same_login(s, &source) {
                        choose(s, false, kind);
                    }
                })
        }),
    )
}

/// `room` is what its own list may take, or None where the page links scroll
/// together with it.
pub(crate) fn sidebar(s: &State, fold: &Fold, room: Option<f32>) -> El {
    let look = &s.look;
    let labelled = fold.labelled();
    let mut group = col().items_start();
    if room.is_some() {
        group = group.grow(1.).shrink().min_h(0.);
    }
    let source = s.source();
    if !same_login(s, &source) {
        let guest = matches!(&*source, Source::SignedOut(_))
            || (cfg!(feature = "probe") && matches!(&*source, Source::Fixtures(_)));
        if labelled && !s.signed_in && guest {
            group = group.child(fold.fade().on(sign_in(s)));
        }
        return group;
    }
    let sc = &s.home.shortcuts;
    let slot = sidebar_list(s);
    if slot == SHORT {
        group = drops::on_pins(group);
    }
    // Short windows already scroll the page links and shortcuts together.
    // Nesting another wheel listener here would trap the gesture at its ends.
    let key = format!("sidebar-list-{slot}");
    let top = sc.tops[slot].clone();
    let mut list = if room.is_none() {
        top.set(0.);
        col().key(key)
    } else {
        let (start, at) = (top.get(), key.clone());
        let list = ui::scroll(&key)
            .w_full()
            .scroll_fade(ScrollFade::strength(24.).linear().full_at(1.))
            .scroll_margin(24.)
            .chain_scroll_offset(move |at| top.set(at.offset[1]));
        if start > 0. {
            list.on_mount(move |_: &mut State, tx: &mut Tx| {
                tx.scroll_to_instant(at.clone(), 0., start);
            })
        } else {
            list
        }
    };
    let drawn = Drawn::new(fold);
    let wide = drawn.wide;
    let pins = sc.sidebar_pins[slot];
    let mut count = sc.sidebar_rows[slot].len();
    if slot == SHORT {
        // A shared scroller has no fixed height. The recent visits belong at
        // the end of it, even when reaching them takes a scroll.
        let recent = room.map_or(RECENT, |room| {
            let gap = if pins > 0 { GAP } else { 0. };
            let rows = ((room - gap) / ROW) as usize;
            rows.saturating_sub(pins).min(RECENT)
        });
        count = count.min(pins + recent);
    }
    // Keep the same path to the focused row when the list starts or stops
    // building just the pins in sight.
    let with_line = |rows| {
        col()
            .child(rows)
            .children(drops::line(sc, slot, look, wide))
    };
    let mut none = None;
    if slot != SHORT || pins > MANY {
        if above(slot) > 0. {
            let name = s.tr("New playlist");
            let plus = Glyph::Plus.el(18., look.ink2).group_color(look.ink);
            let new = line(look, fold, Say::new(NEW, &name), plus, false);
            let new = drops::on_new(s, new).on_press(create(&source));
            list = list.child(sc.glide.on(NEW, new));
        }
        if count > 0 {
            // Between the pins and the others is a row without anything in it.
            let gap = (0 < pins && pins < count).then_some(pins);
            let nth = move |row: usize| match gap {
                Some(gap) if row == gap => None,
                Some(gap) if row > gap => Some(row - 1),
                _ => Some(row),
            };
            let order = (slot, sc.sidebar_order, gap, count);
            let rows = col()
                .key("sidebar-rows")
                .role("list")
                .focus_group()
                .w(wide)
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count + usize::from(gap.is_some()),
                    ROW,
                    move |s: &State, row| {
                        nth(row).map_or("sidebar-gap".into(), |i| sidebar_key(s, slot, i).into())
                    },
                    move |s: &State, row| match nth(row) {
                        Some(i) => gliding_item(s, slot, i, &drawn, "sidebar-item"),
                        None => el().h(GAP).a11y_hidden(),
                    },
                )
                .virtual_rows_version(order)
                // What is pinned comes in at the top, and is seen there.
                .scroll_anchor_off_top()
                .virtual_row_heights(
                    move |_: &State, row| if nth(row).is_some() { ROW } else { GAP },
                )
                .virtual_row_heights_version(order)
                .virtual_row_set_pos(move |row| nth(row).map(|i| (i + 1, Some(count))))
                .virtual_row_labels(move |s: &State, row| {
                    nth(row)
                        .and_then(|i| s.home.shortcuts.sidebar_entry(slot, i))
                        .map_or_else(Default::default, |(entry, _)| plain(&entry.title))
                })
                .virtual_overscan(AHEAD, EDGE);
            list = list.child(with_line(rows));
        } else if slot != SHORT && sc.refreshed[slot] {
            none = Some(match sidebar_kind(s) {
                Kind::Playlist => s.tr("Playlists you make or save show up here."),
                Kind::Album => s.tr("Albums you save show up here."),
                Kind::Artist => s.tr("Artists you subscribe to show up here."),
            });
        }
    } else {
        let mut rows = col().key("sidebar-rows").role("list").focus_group();
        for i in 0..count {
            if i == pins && pins > 0 {
                rows = rows.child(el().h(GAP));
            }
            rows = rows.child(gliding_item(s, SHORT, i, &drawn, &sidebar_key(s, slot, i)));
        }
        list = list.child(with_line(rows));
        if sc.sidebar_rows[slot].is_empty() && !sc.loading {
            none = Some(s.tr("Pin a playlist or an album and it shows up here."));
        }
    }
    if let Some(none) = none.filter(|_| labelled) {
        let none = ui::parts::words(&none, Type::SecondLine, look.ink2);
        list = list.child(fold.fade().on(none.w(WIDE).px(12.).pt(6.)));
    }
    if let Some(menu) = context_menu(s) {
        let menu = crate::frosted::Surface::Menu.apply(s, menu);
        group = group.portal("home-popup", ui::motion::pop(menu, s.wheel.reduced.get()));
    }
    group.child(list)
}

/// A row is what stands in it. A press that began on one that has gone is not
/// one on the next.
pub(super) fn row_key(list: usize, entry: &Entry) -> String {
    format!("sidebar-row-{list}-{}", entry.key())
}

pub(crate) fn sidebar_key(s: &State, list: usize, index: usize) -> String {
    let entry = s.home.shortcuts.sidebar_entry(list, index);
    entry.map_or_else(String::new, |(entry, _)| row_key(list, entry))
}

// Liked songs is a fixed navigation link, outside the virtual list.
pub(crate) fn liked_menu(s: &State, link: El) -> El {
    let source = s.source();
    drops::on_liked(s, link).on_secondary_press(move |s: &mut State, at, _| {
        if same_login(s, &source) && !crate::account::pending(s) {
            close_popup(s);
            let place = Place::Playlist(PlaylistId("LM".into()));
            let link = true;
            s.home.shortcuts.sidebar_menu = Some(Menu { place, link, at });
        }
    })
}

/// How rows are drawn on the way between the two widths, also those built later.
struct Drawn {
    wide: f32,
    /// None where there are no names. A list at rest as a rail has them in tips.
    fade: Option<crate::shell::Fade>,
}

impl Drawn {
    fn new(fold: &Fold) -> Self {
        Self {
            wide: fold.row(),
            fade: fold.labelled().then(|| fold.fade()),
        }
    }
}

/// Whether what plays was started from here.
fn now(s: &State, place: &Place) -> Now {
    match s.player.as_deref() {
        Some(p) if p.current.is_some() && p.queue.playing_from.page.as_ref() == Some(place) => {
            if p.playing { Now::Playing } else { Now::Paused }
        }
        _ => Now::No,
    }
}

/// A row on the way to its place in the list.
fn gliding_item(s: &State, list: usize, i: usize, drawn: &Drawn, key: &str) -> El {
    let sc = &s.home.shortcuts;
    let item = sidebar_item(s, list, i, drawn, key);
    let Some((entry, _)) = sc.sidebar_entry(list, i) else {
        return item;
    };
    sc.glide.on(&entry.id, item)
}

fn sidebar_item(s: &State, list: usize, i: usize, drawn: &Drawn, key: &str) -> El {
    let Some((entry, pin)) = s.home.shortcuts.sidebar_entry(list, i) else {
        return el();
    };
    let look = &s.look;
    let source = s.source();
    let place = entry.place();
    let active = browse::showing_place(s, &place);
    let marked = s
        .home
        .shortcuts
        .sidebar_menu
        .as_ref()
        .is_some_and(|menu| menu.place == place && !menu.link);
    let name = plain(&entry.title);
    let label = if pin {
        s.tr("{}, pinned").replace("{}", &name)
    } else {
        name.to_string()
    };
    let round = if entry.kind == Kind::Artist { 14. } else { 3. };
    let four = match &place {
        Place::Playlist(id) if entry.thumbnail.is_none() => browse::of_songs(s, id, 28., 1.),
        _ => None,
    };
    let art = match four {
        Some(four) => four.clip_rounded(round),
        None => s.image_in(entry.thumbnail.as_deref(), 28., round),
    };
    let mut item = felt(target(look, Say::new(key, &label), true), 1.)
        .w(drawn.wide)
        .h(ROW)
        .radius(12.)
        .a11y_selected(active);
    item = item.child(if active || marked {
        let fill = if active { chosen(look).0 } else { look.tone };
        ground(fill).absolute(0., 2.)
    } else {
        ground(look.hover).absolute(0., 2.).group_opacity(0., 1.)
    });
    let mut on_ground = *look;
    if active && look.edge.is_some() {
        on_ground.accent = chosen(look).1;
    }
    let menu = {
        let (source, place) = (source.clone(), place.clone());
        move |s: &mut State, at: rune::PointerPress, _: &mut Tx| {
            if same_login(s, &source)
                && !crate::account::pending(s)
                && sidebar_row(s, &place).is_some()
            {
                close_popup(s);
                let (place, link) = (place.clone(), false);
                s.home.shortcuts.sidebar_menu = Some(Menu { place, link, at });
            }
        }
    };
    item = item
        .child(dot(&on_ground, now(s, &place)).absolute(1., 17.))
        .child(art.absolute(10., 6.))
        .on_secondary_press(menu.clone())
        .on_press({
            let source = source.clone();
            let place = place.clone();
            move |s: &mut State, tx: &mut Tx| {
                // A key that is held was for the one that had the focus then.
                if !tx.key_repeat() && same_login(s, &source) && sidebar_row(s, &place).is_some() {
                    browse::open_place(s, place.clone());
                }
            }
        });
    if same_login(s, &source) {
        item = drops::on_row(s, item, list, entry, menu);
    }
    if pin {
        // The pins take another order with Alt and the arrows.
        item = item.on_key_preview(move |s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            let Some((i, entry, true)) = sidebar_row(s, &place) else {
                return false;
            };
            // Before the one above it, or before the one after the next.
            let to = match event.key {
                Key::Up if event.mods.alt && i > 0 => i - 1,
                Key::Down if event.mods.alt => i + 2,
                _ => return false,
            };
            // Keys that are held go on with the pin that they began on.
            let (entry, key) = (entry.clone(), row_key(list, entry));
            let sc = &mut s.home.shortcuts;
            let can = to <= sc.sidebar_pins[list];
            let mine = !tx.key_repeat() || sc.sidebar_moves.as_ref() == Some(&key);
            sc.sidebar_moves = mine.then(|| key.clone());
            if mine && can && same_login(s, &source) {
                drops::pin_to(s, entry, list, to);
                tx.focus(key, true);
            }
            true
        });
    }
    let Some(fade) = &drawn.fade else {
        let tip = if entry.subtitle.is_empty() {
            name.to_string()
        } else {
            format!("{name}\n{}", plain(&entry.subtitle))
        };
        return item.help(tip);
    };
    let style = if active { Type::RowTitle } else { Type::Text };
    let ink = if active { look.ink } else { look.ink2 };
    let wide = WIDE - NAME - if pin { 28. } else { 8. };
    let words = say(&name, style, ink)
        .group_color(look.ink)
        .w(wide)
        .a11y_hidden()
        .help_when_truncated(name.as_ref())
        .absolute(NAME, (ROW - 20.) / 2.);
    item = item.child(fade.on(words));
    if pin {
        let pin = Icon::Pin.element(14., look.ink3).absolute(WIDE - 22., 13.);
        item = item.child(fade.on(pin));
    }
    item
}

fn menu_entry(s: &State, place: &Place, link: bool) -> Option<(Entry, bool)> {
    if !link {
        let (_, entry, pin) = sidebar_row(s, place)?;
        return Some((entry.clone(), pin));
    }
    Some((Entry::new(Kind::Playlist, "LM", s.tr("Liked songs")), false))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Play,
    Shuffle,
    Open,
    Radio,
    Next,
    Enqueue,
    Add,
    CopyAll,
    Copy,
    Pin,
    Unpin,
    Rename,
    Delete,
    Remove,
}

fn context_menu(s: &State) -> Option<El> {
    use Pick::*;
    let menu = s.home.shortcuts.sidebar_menu.as_ref()?;
    let (place, liked, at) = (&menu.place, menu.link, menu.at);
    let (entry, pin) = menu_entry(s, place, liked)?;
    let t = &s.theme;
    let label = match entry.kind {
        Kind::Album => s.tr("Album menu"),
        Kind::Artist => s.tr("Artist menu"),
        Kind::Playlist => s.tr("Playlist menu"),
    };
    let mut caption = col()
        .min_w(0.)
        .grow(1.)
        .child(title(t, &entry.title, 14.).help_when_truncated(&entry.title));
    if !entry.subtitle.is_empty() {
        caption = caption.child(ui::line(&plain(&entry.subtitle), 12., 400., t.dim));
    }
    let divider = || {
        row()
            .h(9.)
            .center_y()
            .child(el().w_full().h(1.).fill(t.border))
    };
    let mut menu = col()
        .key("sidebar-menu")
        .role("menu")
        .label(label)
        .w(256.)
        .padding(8.)
        .radius(12.)
        .fill(t.raised)
        .border(1., t.border)
        // Rune shifts along the chosen edge. The sidebar always has room
        // to its right, so let the menu flip or slide vertically at the pointer.
        .anchored_rect([at.x, at.y, 0., 0.], Side::Right, Align::Start, 0.)
        .modal(true, |s: &mut State| {
            s.home.shortcuts.dismiss_sidebar_menu()
        })
        .modal_wheel_outside(true)
        .hit()
        .focus_group()
        .focus_group_wrap(true)
        .child(
            row()
                .h(56.)
                .gap(12.)
                .px(8.)
                .center_y()
                .child(if liked {
                    row()
                        .size(40., 40.)
                        .center()
                        .radius(4.)
                        .fill(t.hover)
                        .child(Icon::Like.element(20., t.dim))
                } else {
                    let corner = if entry.kind == Kind::Artist { 20. } else { 4. };
                    s.image_in(entry.thumbnail.as_deref(), 40., corner)
                })
                .child(caption),
        )
        .child(divider());
    let action = |pick, key: &'static str, name: String, icon: Icon| {
        let source = s.source();
        let place = place.clone();
        hit(t, key, &name)
            .role("menuitem")
            .h(36.)
            .px(8.)
            .gap(12.)
            .child(icon.element(20., t.text))
            .child(ui::body(t, &name).shrink().help_when_truncated(&name))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if same_login(s, &source)
                    && !crate::account::pending(s)
                    && s.home
                        .shortcuts
                        .sidebar_menu
                        .as_ref()
                        .is_some_and(|menu| menu.place == place && menu.link == liked)
                    && let Some((entry, pinned)) = menu_entry(s, &place, liked)
                {
                    s.home.shortcuts.dismiss_sidebar_menu();
                    match pick {
                        Play | Shuffle => play(s, place.clone(), pick == Shuffle),
                        Open => browse::open_place(s, place.clone()),
                        Pin if !pinned => change(s, entry, Command::Pin),
                        Unpin if pinned => change(s, entry, Command::Unpin),
                        CopyAll => copy_all(s, tx, source.clone(), &entry),
                        Radio | Next | Enqueue | Copy => playlist_action(s, tx, &entry, pick),
                        Rename | Delete => playlists::sidebar_edit(s, &entry.id, pick == Delete),
                        Remove => playlists::sidebar_remove(s, &entry.id),
                        Add => {
                            let card = s.home.shortcuts.card_of(&entry);
                            menus::many(s, source.clone(), vec![card], menus::Many::Add);
                        }
                        _ => {}
                    }
                }
            })
    };
    let player = !s.following();
    if player {
        menu = menu
            .child(action(Play, "sidebar-play", s.tr("Play"), Icon::Play))
            .child(action(
                Shuffle,
                "sidebar-shuffle",
                s.tr("Shuffle"),
                Icon::Shuffle,
            ));
    }
    let copy_all =
        (player && entry.kind == Kind::Playlist && !podcast_playlist(&entry.id)).then(|| {
            let name = s.tr("Copy to a new playlist…");
            action(CopyAll, "sidebar-copy-all", name, Icon::Copy)
        });
    if entry.kind == Kind::Playlist {
        if player {
            if !liked && !podcast_playlist(&entry.id) {
                menu = menu.child(action(
                    Radio,
                    "sidebar-radio",
                    s.tr("Start radio"),
                    Icon::Radio,
                ));
            }
            menu = menu
                .child(divider())
                .child(action(Next, "sidebar-next", s.tr("Play next"), Icon::Next))
                .child(action(
                    Enqueue,
                    "sidebar-enqueue",
                    s.tr("Add to queue"),
                    Icon::Queue,
                ))
                .child(divider());
        }
        if liked || !account_playlist(&entry.id) {
            menu = menu.child(action(Copy, "sidebar-copy", s.tr("Copy link"), Icon::Open));
        }
        if liked {
            return Some(menu.children(copy_all));
        }
    } else {
        let go = if entry.kind == Kind::Album {
            s.tr("Go to album")
        } else {
            s.tr("Go to artist")
        };
        menu = menu
            .child(action(Open, "sidebar-open", go, Icon::Open))
            .child(divider());
    }
    // Its songs go where they can also be dragged.
    if !podcast_playlist(&entry.id) {
        let name = s.tr("Add to playlist");
        menu = menu.child(action(Add, "sidebar-add", name, Icon::Plus));
    }
    menu = menu.children(copy_all);
    menu = menu.child(if pin {
        action(Unpin, "sidebar-unpin", s.tr("Unpin"), Icon::Pin)
    } else {
        action(Pin, "sidebar-pin", s.tr("Pin"), Icon::Pin)
    });
    if entry.kind == Kind::Playlist
        && let Some(owned) = s.home.shortcuts.playlist_owners.get(&entry.id)
    {
        menu = menu.child(divider());
        menu = if *owned {
            menu.child(action(
                Rename,
                "sidebar-rename",
                s.tr("Rename…"),
                Icon::Rename,
            ))
            .child(action(
                Delete,
                "sidebar-delete",
                s.tr("Delete…"),
                Icon::Delete,
            ))
        } else {
            let name = s.tr("Remove from library");
            let entry = action(Remove, "sidebar-remove", name, Icon::Remove);
            menu.child(if browse::removes(s) {
                let entry = entry.aria_disabled(true).opacity(0.5);
                entry.description(browse::wait(s))
            } else {
                entry
            })
        };
    }
    Some(menu)
}

fn copy_all(s: &mut State, tx: &mut Tx, source: Arc<Source>, entry: &Entry) {
    if let HomeItem::Playlist(list) = s.home.shortcuts.card_of(entry) {
        playlists::copy::ask(s, tx, source, list, (None, false));
    }
}

pub(super) fn playlist_action(s: &mut State, tx: &mut Tx, entry: &Entry, pick: Pick) {
    let Place::Playlist(id) = entry.place() else {
        return;
    };
    let source = s.source();
    let liked = id.0 == "LM";
    if !same_login(s, &source) || crate::account::pending(s) || !(liked || entry.valid()) {
        return;
    }
    if pick == Pick::Copy {
        if !cfg!(feature = "probe") && (liked || !account_playlist(&id.0)) {
            tx.copy_then(
                share_link(&Link::Playlist(id)),
                |s: &mut State, result, _| {
                    s.copied(
                        result.is_ok(),
                        /* tr */ "Link copied",
                        /* tr */ "Couldn't copy the link.",
                    );
                },
            );
        }
        return;
    }
    if s.following() {
        crate::rooms::blocked_pick(s);
        return;
    }
    let catalog = &s.transport.catalog;
    if pick == Pick::Radio {
        if liked || podcast_playlist(&id.0) {
            return;
        }
        let token = catalog.request_play();
        let title = entry.title.clone();
        let from = PlayingFrom::named(s.tr("{} radio").replace("{}", &entry.title));
        menus::request(
            s,
            source.clone(),
            move |src| async move { src.playlist_radio(&id).await },
            move |s, result| {
                if !same_login(s, &source)
                    || !s.transport.catalog.still_wanted(token)
                    || s.following()
                {
                    return;
                }
                match result {
                    Ok(tracks) if !tracks.is_empty() => {
                        s.edit_queue(
                            QueueAction::PlayFrom {
                                tracks,
                                start: 0,
                                radio: true,
                                from,
                            },
                            source,
                        );
                    }
                    Ok(_) => s.tell(s.tr("This playlist has no radio")),
                    Err(e) => s.tell(menus::failed(
                        s,
                        &title,
                        tr!("Couldn't start the radio."),
                        &e,
                    )),
                }
            },
        );
        return;
    }
    if !matches!(pick, Pick::Next | Pick::Enqueue) {
        return;
    }
    let queue = catalog.play_id();
    let title = plain(&entry.title).into_owned();
    menus::request(
        s,
        source.clone(),
        move |src| async move { src.playlist(&id).await },
        move |s, result| {
            let catalog = &s.transport.catalog;
            if !same_login(s, &source) || catalog.play_id() != queue || s.following() {
                return;
            }
            match result {
                Ok(mut p) => {
                    catalog.drop_removed(
                        &p.summary.id,
                        &mut p.tracks,
                        &mut p.entries,
                        &mut p.added,
                    );
                    if p.tracks.is_empty() {
                        let message = Message::of(title, tr!("No songs yet"));
                        s.tell(message.glyph(Glyph::Note));
                        return;
                    }
                    let action = if pick == Pick::Next {
                        QueueAction::PlayNextAll(p.tracks)
                    } else {
                        QueueAction::Enqueue(p.tracks)
                    };
                    messages::queue(s, action, Some(&title), &[], source);
                }
                Err(e) => s.tell(menus::failed(
                    s,
                    &title,
                    tr!("Couldn't load the playlist."),
                    &e,
                )),
            }
        },
    );
}

fn sign_in(s: &State) -> El {
    let look = &s.look;
    let label = s.tr("Sign in");
    let detail = s.tr("Your playlists go here");
    let tile = row()
        .size(28., 28.)
        .radius(4.)
        .center()
        .fill(look.tone)
        .child(Glyph::Artist.el(18., look.ink));
    let name = col()
        .min_w(0.)
        .grow(1.)
        .a11y_hidden()
        .child(say(&label, Type::RowTitle, look.ink).help_when_truncated(&label))
        .child(crate::ui::parts::words(
            &detail,
            Type::SecondLine,
            look.ink2,
        ));
    felt(target(look, Say::new("sidebar-sign-in", &label), true), 1.)
        .description(&detail)
        .w(WIDE)
        .min_h(ROW)
        .py(1.)
        .pl(10.)
        .pr(4.)
        .gap(NAME - 38.)
        .radius(12.)
        .hover_fill(look.hover)
        .child(tile)
        .child(name)
        .on_press(crate::account::open)
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn sidebar_fetches_an_unvisited_tab_and_folds_without_losing_its_rows() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    const RAIL: f32 = 48.;
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("home", true).unwrap();
    let slot = Kind::Album as usize;
    s.home.shortcuts.refreshed[slot] = false;
    s.home.shortcuts.stored.library[slot].clear();
    refresh(&mut s);
    assert!(s.home.shortcuts.sidebar_rows[slot].is_empty());
    let mut rt = Runtime::new(
        s,
        |s, cx| {
            let width = cx.window_size().0;
            let fold = Fold::still(s, width != WIDE);
            col()
                .w_full()
                .h_full()
                .child(sidebar_head(s, &fold).h(50.))
                .child(sidebar(s, &fold, Some(400.)))
        },
        (WIDE, 234.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    assert!(rt.find("sidebar-artists").is_some());
    rt.click("sidebar-albums");
    let deadline = Instant::now() + Duration::from_secs(5);
    while rt.state.home.shortcuts.sidebar_fetching[slot] {
        assert!(Instant::now() < deadline, "waiting for demo albums");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.update(|s, _| {
            s.drain();
        });
    }
    rt.frame(0.);
    let first = sidebar_key(&rt.state, Kind::Album as usize, 0);
    assert_eq!(rt.find(&first), Some((WIDE / 2., 70.)));
    rt.set_viewport((RAIL, 234.), 1.);
    rt.frame(0.);
    assert!(rt.find("sidebar-playlists").is_none());
    assert_eq!(rt.find(&first), Some((RAIL / 2., 70.)));
    rt.click(&first);
    assert_eq!(rt.state.page, Page::List);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn sidebar_menu_is_scoped_to_its_visit_and_login() {
    use rune::{Key, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("home-returning", true).unwrap();
    let mut rt = crate::browse::tests::window(s, (1280., 800.));
    let first = sidebar_key(&rt.state, Kind::Playlist as usize, 0);
    rt.update(|_, tx| tx.focus(&first, true));
    rt.frame(0.);
    rt.key(Key::ContextMenu.into());
    rt.key_up(Key::ContextMenu.into());
    rt.frame(0.);
    assert!(rt.find("sidebar-pin").is_some());
    rt.update(|s, _| s.navigate(Page::Explore));
    rt.frame(0.);
    assert!(rt.state.home.shortcuts.sidebar_menu.is_none());
    assert!(rt.find("sidebar-pin").is_none());
    let (x, y) = rt.find(&first).unwrap();
    rt.pointer_down(x, y);
    rt.state.transport.catalog.set(Source::Unreachable);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert_eq!(rt.state.page, Page::Explore);
}
