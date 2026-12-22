//! The rail and the full sidebar share one selection and the same virtual list.
use super::*;
use crate::shell::{Fade, Fold, Shift};
use crate::{menus, playlists, ui};
use featherplay_controller::controller::{PlayingFrom, QueueAction};
use featherplay_controller::link::{Link, share_link};
use featherplay_ytm::convert::{account_playlist, podcast_playlist};
use rune::{GrowthSpec, ScrollFade, Tx};

const ROW: f32 = 40.;
const WIDE: f32 = 224.;

impl Shortcuts {
    pub(in crate::home) fn dismiss_sidebar_menu(&mut self) {
        self.sidebar_menu = None;
    }
}

impl Home {
    // A pin or a play can still carry an earlier name. Confirm the title as
    // written in the library, including any styled characters.
    pub(crate) fn sidebar_playlist(&self, id: &str) -> Option<(&str, bool)> {
        let owned = *self.shortcuts.playlist_owners.get(id)?;
        let entry = self.shortcuts.stored.library[Kind::Playlist as usize]
            .iter()
            .find(|entry| entry.id == id && entry.valid())?;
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
        &mut sc.stored.record.played,
        &mut sc.learned.played,
        &mut sc.shown,
        &mut sc.stored.recent,
        &mut sc.opened,
        &mut sc.recent,
    ] {
        amend(entries);
    }
    write_recent(s, &s.source(), amend);
    refresh(s);
}

/// The initial visit requests playlists. Other lists wait for a chip press.
/// A complete Library response takes precedence over an outstanding sidebar read.
pub(super) fn ensure(s: &mut State) {
    // An account reset also resets the Library page to its Playlists tab.
    // That visit will deliver the same list through library().
    if !s.home.sidebar_started && s.page == Page::Library {
        return;
    }
    let source = s.source();
    let shortcuts = &s.home.shortcuts;
    let kind = shortcuts.sidebar;
    let slot = kind as usize;
    if shortcuts.refreshed[slot]
        || shortcuts.sidebar_fetching[slot]
        || !same_login(s, &source)
        || !menus::current(s, &source)
    {
        return;
    }
    s.home.shortcuts.sidebar_fetching[slot] = true;
    menus::request(
        s,
        source.clone(),
        move |src| async move {
            use LibraryList as List;
            let (list, read) = match kind {
                Kind::Playlist => (
                    List::Playlists,
                    src.library_playlists()
                        .await?
                        .map(|v| v.into_iter().map(HomeItem::Playlist).collect::<Vec<_>>()),
                ),
                Kind::Album => (
                    List::Albums,
                    src.library_albums()
                        .await?
                        .map(|v| v.into_iter().map(HomeItem::Album).collect()),
                ),
                Kind::Artist => (
                    List::Artists,
                    src.library_artists()
                        .await?
                        .map(|v| v.into_iter().map(HomeItem::Artist).collect()),
                ),
            };
            Ok((list, read))
        },
        move |s, result| {
            if !same_login(s, &source) {
                return;
            }
            let shortcuts = &mut s.home.shortcuts;
            shortcuts.sidebar_fetching[slot] = false;
            let Ok((list, read)) = result else { return };
            if shortcuts.refreshed[slot]
                || (!read.complete && read.rows.len() <= shortcuts.stored.library[slot].len())
            {
                return;
            }
            library(&mut s.home, &read.rows, list);
            // Keep a useful partial result but retry when this chip opens again.
            s.home.shortcuts.refreshed[slot] = read.complete;
            refresh(s);
        },
    );
}

/// How many of its heights the list keeps ready past its end, and how few may
/// be left before it builds more.
const AHEAD: f32 = 0.5;
const EDGE: f32 = 0.25;

/// `room` is what its own list may take, or None where the page links scroll
/// together with it.
pub(crate) fn sidebar(s: &State, fold: &Fold, room: Option<f32>) -> El {
    let shared_scroll = room.is_none();
    let labelled = fold.labelled();
    let fade = fold.fade();
    let mut group = col().w_full().pb(8.);
    if !shared_scroll {
        group = group.grow(1.).shrink().min_h(0.).clip_rounded(0.);
    }
    let source = s.source();
    if !same_login(s, &source) {
        if labelled && !s.signed_in && matches!(&*source, Source::SignedOut(_)) {
            group = group.child(fade.on(sign_in(s)));
        }
        return group;
    }
    let shortcuts = &s.home.shortcuts;
    let kind = shortcuts.sidebar;
    let slot = kind as usize;
    let create = kind == Kind::Playlist;
    // Keep labels at their full width while the shell slides. Only the cover
    // column and the list's top edge move as the controls fade away.
    let top = if create { 92. } else { 52. };
    let height = move |fold: f32| top + (8. - top) * fold;
    let mut header = fold.height(col().w(WIDE), height);
    if labelled {
        header = header.child(fade.on(chips(s).absolute(0., 12.)));
        if create {
            let row = new_playlist(s).absolute(0., height(fold.fold) - ROW);
            let shift = fold.shift(move |fold| [0., height(fold)]);
            header = header.child(shift.on(fade.on(row)));
        }
    }
    group = group.child(header);
    let count = shortcuts.sidebar_rows[slot].len();
    // Short windows already scroll the page links and shortcuts together.
    // Nesting another wheel listener here would trap the gesture at its ends.
    let mut list = if shared_scroll {
        col().w_full()
    } else {
        ui::scroll(&format!("sidebar-list-{slot}"))
            .w_full()
            .scroll_fade(ScrollFade::strength(24.).linear().full_at(1.))
            .scroll_margin(24.)
    };
    if count > 0 {
        // The list gets longer as the controls fold away. The rows it will
        // show then are there from the start, or they would each cost a build
        // on the way.
        let ahead = room.filter(|_| fold.moves()).map_or(AHEAD, |room| {
            let (short, more) = ((room - top - 8.).max(ROW), top - 8.);
            ((more + EDGE * (short + more)) / short + 0.1).max(AHEAD)
        });
        let look = Look {
            fold: fold.fold,
            // Only a list at rest as a rail names its covers in tips.
            tips: fold.railed(),
            labelled,
            shift: fold.shift(|fold| [6. * fold, 0.]),
            fade,
        };
        list = list.child(
            col()
                .key("sidebar-rows")
                .role("list")
                .focus_group()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    ROW,
                    move |_: &State, i| sidebar_key(kind, i).into(),
                    move |s: &State, i| sidebar_item(s, kind, i, &look),
                )
                // The keys describe positions. Activation captures a place, never an index.
                .virtual_rows_version(slot)
                .virtual_row_labels(move |s: &State, i| {
                    s.home
                        .shortcuts
                        .sidebar_entry(kind, i)
                        .map_or_else(Default::default, |(entry, _)| plain(&entry.title))
                })
                .virtual_overscan(ahead, EDGE),
        );
    } else if labelled && shortcuts.refreshed[slot] {
        let empty = match kind {
            Kind::Playlist => s.tr("Playlists you make or save show up here."),
            Kind::Album => s.tr("Albums you save show up here."),
            Kind::Artist => s.tr("Artists you follow show up here."),
        };
        list = list.child(
            fade.on(ui::line(&empty, 12., 400., s.theme.dim)
                .wrap()
                .w(WIDE)
                .px(12.)
                .pt(4.)),
        );
    }
    if let Some(menu) = context_menu(s) {
        let menu = crate::frosted::Surface::Popover.apply(s, menu);
        group = group.portal("home-popup", ui::motion::menu(menu, s.wheel.reduced.get()));
    }
    group.child(list)
}

fn chips(s: &State) -> El {
    let t = &s.theme;
    let mut tabs = row()
        .role("tablist")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .w(WIDE)
        .h(28.)
        .px(10.)
        .gap(6.);
    for (kind, key, label) in [
        (Kind::Playlist, "sidebar-playlists", s.tr("Playlists")),
        (Kind::Album, "sidebar-albums", s.tr("Albums")),
        (Kind::Artist, "sidebar-artists", s.tr("Artists")),
    ] {
        let source = s.source();
        let active = kind == s.home.shortcuts.sidebar;
        let base = ui::target(t, key, &label).role("tab").a11y_selected(active);
        let (base, states, ink) = if active {
            (base.fill(t.solid), t.solid_states(), t.on_solid)
        } else {
            (
                base.border(1., t.overlay(0.102, 0.102)),
                (t.hover, t.overlay(0.2, 0.169)),
                t.dim,
            )
        };
        tabs = tabs.child(
            ui::face(t, base, 14., 0.96, states)
                .h(28.)
                .px(12.)
                .shrink()
                .min_w(0.)
                .child(
                    ui::line(&label, 12., 600., ink)
                        .shrink()
                        .min_w(0.)
                        .help_when_truncated(&label),
                )
                .on_press(move |s: &mut State| {
                    if same_login(s, &source) {
                        s.home.shortcuts.sidebar = kind;
                        s.home.shortcuts.follow_recent();
                        refresh(s);
                        ensure(s);
                    }
                }),
        );
    }
    tabs
}

fn new_playlist(s: &State) -> El {
    let t = &s.theme;
    let source = s.source();
    let label = s.tr("New playlist");
    hit(t, "sidebar-create", &label)
        .w(WIDE)
        .h(ROW)
        .radius(10.)
        .gap(10.)
        .px(10.)
        .child(
            row()
                .size(24., 24.)
                .center()
                .radius(4.)
                .fill(t.overlay(0.145, 0.075))
                .child(Icon::Plus.element(16., t.dim)),
        )
        .child(
            ui::body(t, &label)
                .color(t.dim)
                .shrink()
                .help_when_truncated(&label),
        )
        .on_press(move |s: &mut State| {
            if same_login(s, &source) {
                playlists::create(s);
            }
        })
}

pub(super) fn sidebar_key(kind: Kind, index: usize) -> String {
    format!("sidebar-row-{}-{index}", kind as usize)
}

// Liked songs is a fixed navigation link, outside the virtual list.
pub(crate) fn liked_menu(s: &State, link: El) -> El {
    let source = s.source();
    link.on_secondary_press(move |s: &mut State, at, _| {
        if same_login(s, &source) && !crate::account::pending(s) {
            close_popup(s);
            let place = Place::Playlist(PlaylistId("LM".into()));
            s.home.shortcuts.sidebar_menu = Some((place, None, at));
        }
    })
}

/// How a row is drawn on the way between the two widths.
struct Look {
    fold: f32,
    tips: bool,
    labelled: bool,
    shift: Shift,
    fade: Fade,
}

fn sidebar_item(s: &State, kind: Kind, i: usize, look: &Look) -> El {
    let Some((entry, pin)) = s.home.shortcuts.sidebar_entry(kind, i) else {
        return el();
    };
    let t = &s.theme;
    let source = s.source();
    let place = entry.place();
    let active = browse::showing_place(s, &place);
    let marked = s
        .home
        .shortcuts
        .sidebar_menu
        .as_ref()
        .is_some_and(|(p, _, _)| p == &place);
    let name = plain(&entry.title);
    let label = if pin {
        s.tr("{}, pinned").replace("{}", &name)
    } else {
        name.to_string()
    };
    let art = s
        .image(entry.thumbnail.as_deref(), 24.)
        .radius(if kind == Kind::Artist { 12. } else { 4. });
    let mut item = hit(t, "sidebar-item", &label)
        .h(ROW)
        .w_full()
        .radius(10.)
        .a11y_selected(active)
        .child(look.shift.on(art.absolute(10. + 6. * look.fold, 8.)))
        .on_secondary_press({
            let source = source.clone();
            let place = place.clone();
            move |s: &mut State, at, _| {
                if same_login(s, &source)
                    && !crate::account::pending(s)
                    && current_row(s, &place, i).is_some()
                {
                    close_popup(s);
                    s.home.shortcuts.sidebar_menu = Some((place.clone(), Some(i), at));
                }
            }
        })
        .on_press(move |s: &mut State| {
            if same_login(s, &source) && current_row(s, &place, i).is_some() {
                browse::open_place(s, place.clone());
            }
        });
    if active || marked {
        item = item
            .fill(t.selected())
            .hover(Color::TRANSPARENT)
            .press(t.overlay(0.082, 0.075));
    }
    if look.tips && !t.hover_held {
        let tip = if entry.subtitle.is_empty() {
            name.to_string()
        } else {
            format!("{name}\n{}", plain(&entry.subtitle))
        };
        item = item.help(t.tooltip(&tip));
    }
    if look.labelled {
        item = item.child(
            look.fade.on(ui::body(t, &name)
                .color(if active { t.text } else { t.dim })
                .w(if pin { 152. } else { 172. })
                .help_when_truncated(name.as_ref())
                .absolute(44., (ROW - 21.) / 2.)),
        );
        if pin {
            let pin = Icon::Pin.element(14., t.dim).absolute(WIDE - 24., 13.);
            item = item.child(look.fade.on(pin));
        }
    }
    item
}

fn current_row<'a>(s: &'a State, place: &Place, i: usize) -> Option<(&'a Entry, bool)> {
    let sc = &s.home.shortcuts;
    sc.sidebar_entry(sc.sidebar, i)
        .filter(|(entry, _)| &entry.place() == place)
}

fn menu_entry(s: &State, place: &Place, index: Option<usize>) -> Option<(Entry, bool)> {
    if let Some(i) = index {
        let (entry, pin) = current_row(s, place, i)?;
        return Some((entry.clone(), pin));
    }
    let Place::Playlist(id) = place else {
        return None;
    };
    (id.0 == "LM").then(|| {
        (
            Entry {
                kind: Kind::Playlist,
                id: id.0.clone(),
                title: s.tr("Liked songs"),
                subtitle: String::new(),
                count: None,
                single: false,
                thumbnail: None,
            },
            false,
        )
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Play,
    Shuffle,
    Open,
    Radio,
    Next,
    Enqueue,
    Copy,
    Pin,
    Unpin,
    Rename,
    Delete,
    Remove,
}

fn context_menu(s: &State) -> Option<El> {
    use Pick::*;
    let (place, i, at) = s.home.shortcuts.sidebar_menu.as_ref()?;
    let (entry, pin) = menu_entry(s, place, *i)?;
    let liked = i.is_none();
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
                    s.image(entry.thumbnail.as_deref(), 40.)
                        .radius(if entry.kind == Kind::Artist { 20. } else { 4. })
                })
                .child(caption),
        )
        .child(divider());
    let action = |pick, key: &'static str, name: String, icon: Icon| {
        let source = s.source();
        let place = place.clone();
        let i = *i;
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
                        .is_some_and(|(p, j, _)| p == &place && *j == i)
                    && let Some((entry, pinned)) = menu_entry(s, &place, i)
                {
                    s.home.shortcuts.dismiss_sidebar_menu();
                    match pick {
                        Play | Shuffle => play(s, place.clone(), pick == Shuffle),
                        Open => browse::open_place(s, place.clone()),
                        Pin if !pinned => change(s, entry, Command::Pin),
                        Unpin if pinned => change(s, entry, Command::Unpin),
                        Radio | Next | Enqueue | Copy => playlist_action(s, tx, &entry, pick),
                        Rename | Delete => playlists::sidebar_edit(s, &entry.id, pick == Delete),
                        Remove => playlists::sidebar_remove(s, &entry.id),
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
            return Some(menu);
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
            menu.child(action(
                Remove,
                "sidebar-remove",
                s.tr("Remove from library"),
                Icon::Remove,
            ))
        };
    }
    Some(menu)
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
                    s.notice(s.tr(if result.is_ok() {
                        "Link copied"
                    } else {
                        "Couldn't copy the link."
                    }));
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
                    Ok(_) => s.notice(s.tr("This playlist has no radio")),
                    Err(e) => menus::failure(s, "Couldn't start the radio.", &e),
                }
            },
        );
        return;
    }
    if !matches!(pick, Pick::Next | Pick::Enqueue) {
        return;
    }
    let queue = catalog.play_id();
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
                        s.notice(s.tr("This playlist is empty"));
                        return;
                    }
                    let action = if pick == Pick::Next {
                        QueueAction::PlayNextAll(p.tracks)
                    } else {
                        QueueAction::Enqueue(p.tracks)
                    };
                    s.edit_queue(action, source);
                }
                Err(e) => menus::failure(s, "Couldn't load the playlist.", &e),
            }
        },
    );
}

fn sign_in(s: &State) -> El {
    let t = &s.theme;
    let label = s.tr("Sign in");
    let card = col()
        .w(WIDE - 8.)
        .padding(14.)
        .gap(4.)
        .radius(16.)
        .fill(t.raised)
        .border(1., t.overlay(0.051, 0.078))
        .child(title(t, &s.tr("Your playlists go here"), 14.).wrap())
        .child(
            ui::line(
                &s.tr("Sign in and your playlists, albums and artists show up in this list."),
                12.,
                400.,
                t.dim,
            )
            .wrap(),
        )
        .child(el().h(8.))
        .child(
            row().child(
                ui::button(t, "sidebar-sign-in", &label, true)
                    .on_press(|s: &mut State| s.navigate(Page::Account)),
            ),
        );
    ui::scroll("sidebar-signed-out").pt(12.).px(4.).child(card)
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn sidebar_fetches_an_unvisited_tab_and_folds_without_losing_its_rows() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    const RAIL: f32 = 56.;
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
            col().w_full().h_full().child(sidebar(s, &fold, Some(400.)))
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
    let first = sidebar_key(Kind::Album, 0);
    assert_eq!(rt.find(&first), Some((WIDE / 2., 72.)));
    rt.set_viewport((RAIL, 234.), 1.);
    rt.frame(0.);
    assert!(rt.find("sidebar-playlists").is_none());
    assert_eq!(rt.find(&first), Some((RAIL / 2., 28.)));
    rt.click(&first);
    assert_eq!(rt.state.page, Page::List);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn sidebar_menu_is_scoped_to_its_visit_and_login() {
    use rune::{Env, Key, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("home-returning", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let first = sidebar_key(Kind::Playlist, 0);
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
