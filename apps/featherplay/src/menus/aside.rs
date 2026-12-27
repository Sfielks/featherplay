//! The playlists beside a song's menu, so that a song is added with one press. They open once
//! the pointer rests on "Add to playlist", or by a press or a key, and stay while the pointer is
//! on its way to them. Everything else about playlists is in their dialog.

use std::cell::Cell;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_core::model::{PlaylistId, Track};
use featherplay_ytm::PlaylistSummary;
use featherplay_ytm::convert::bare_playlist_id;
use rune::{El, HasPopup, Key, KeyEvent, Live, Mods, PointerEvent, Tx, col, el};

use super::Pick;
use crate::browse::sleeve;
use crate::playlists::marks::{self, Holds};
use crate::ui::parts::pop::{self, Aimed as _, Entry as _, Pop, meant};
use crate::ui::parts::{Glyph, menu};
use crate::ui::{body, hit, meta};
use crate::{State, chrome, playlists};

#[cfg(all(test, feature = "probe"))]
mod tests;

/// The row of the song's menu that they belong to.
pub(super) const ROW: &str = "song-add";
const PANEL: &str = "aside-panel";
const SCROLL: &str = "aside-scroll";
const NEW: &str = "aside-new";
const ALL: &str = "aside-all";
const LIST: &str = "aside-list-";

/// As many as can be read at a glance. One more takes the place of the way to all of them.
const FEW: usize = 5;
/// From this width of the window on, one side of the song's menu always has the room.
const ROOM: f32 = 800.;
const WIDE: f32 = 256.;
/// Between the two menus.
const GAP: f32 = 6.;
const PAD: f32 = 8.;
const HIGH: f32 = 40.;
const ACT: f32 = 36.;
const LINE: f32 = 9.;
const COVER: f32 = 28.;

/// The pointer rests once it has not moved by more than `NEAR` for this long, or has been on
/// the row for `LONGEST`.
const REST: f64 = 0.16;
const LONGEST: f64 = 0.32;
const NEAR: f32 = 4.;
/// On its way it may stand still for this long, and miss the corners by this much.
const PAUSE: f64 = 0.3;
const LOOSE: f32 = 14.;
const WAKE: rune::WakeKey = rune::WakeKey::new(u64::from_be_bytes(*b"asiderow"));

type Rect = [f32; 4];

fn holds([x, y, w, h]: Rect, at: [f32; 2]) -> bool {
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}

/// Whether a pointer that was at `from` is on its way to this menu. The way begins as a point
/// and is as high as the menu where that begins.
fn on_way(from: [f32; 2], [x, y, w, h]: Rect, at: [f32; 2]) -> bool {
    let right = x > from[0];
    let (near, back) = if right { (x, -NEAR) } else { (x + w, NEAR) };
    let start = from[0] + back;
    let share = (at[0] - start) / (near - start);
    let between = |a: f32, b: f32| a + (b - a) * share;
    let top = between(from[1] - LOOSE * 0.5, y - LOOSE);
    let low = between(from[1] + LOOSE * 0.5, y + h + LOOSE);
    (0. ..=1.).contains(&share) && at[1] >= top && at[1] <= low
}

/// What the pointer does on the two menus.
#[derive(Default)]
struct Aim {
    /// On the row: where it moved last, when that was, and when it came.
    rest: Option<([f32; 2], f64, f64)>,
    /// It has to leave the row before it can rest there again.
    spent: bool,
    /// It was on the row or on what is beside it since that opened. Whoever opened it by a key
    /// can have the pointer anywhere.
    with: bool,
    /// Where it was last on the row.
    from: Option<[f32; 2]>,
    /// It is on its way, and may stand still until then.
    until: Option<f64>,
}

impl Aim {
    fn on_row(&mut self, at: [f32; 2], now: f64) {
        (self.with, self.from, self.until) = (true, Some(at), None);
        match &mut self.rest {
            Some((was, moved, _)) => {
                if (at[0] - was[0]).hypot(at[1] - was[1]) > NEAR {
                    (*was, *moved) = (at, now);
                }
            }
            None if !self.spent => self.rest = Some((at, now, now)),
            None => {}
        }
    }

    /// When it has rested.
    fn due(&self) -> Option<f64> {
        let (_, moved, came) = self.rest?;
        Some((moved + REST).min(came + LONGEST))
    }

    /// On another row, or between them. Whether what is beside it stays.
    fn off_row(&mut self, at: [f32; 2], now: f64, beside: Rect) -> bool {
        (self.rest, self.spent) = (None, false);
        let on_way = self.from.is_some_and(|from| on_way(from, beside, at));
        self.until = on_way.then_some(now + PAUSE);
        on_way || !self.with
    }
}

struct Drawn(Live<Rect>);

impl Default for Drawn {
    fn default() -> Self {
        Self(Live::new([0.; 4]))
    }
}

#[derive(Default)]
pub(super) struct Aside {
    open: bool,
    pop: Pop,
    aim: Aim,
    /// What it offers, as it was when it opened, and whether there are more.
    lists: Vec<PlaylistSummary>,
    more: bool,
    /// Asked for the song of this menu already.
    asked: bool,
    /// Whether the menu has it, by the last view.
    offered: Cell<bool>,
    /// Where the row is drawn, and where this menu lies in the end.
    row: Drawn,
    new_row: Drawn,
    rect: Cell<Rect>,
    /// How far the list of the song's menu is scrolled.
    offset: f32,
}

impl Aside {
    /// The pointer crosses rows that it doesn't mean.
    pub(super) fn aimed_at(&self) -> bool {
        self.open && self.aim.until.is_some()
    }

    fn keys(&self) -> Vec<String> {
        let lists = self.lists.iter().map(list_key);
        let more = self.more.then_some(ALL);
        let acts = [NEW].into_iter().chain(more).map(str::to_owned);
        lists.chain(acts).collect()
    }

    fn high(&self) -> f32 {
        let (n, acts) = (self.lists.len() as f32, 1. + f32::from(self.more));
        2. * PAD + n * HIGH + acts * ACT + if n > 0. { LINE } else { 0. }
    }
}

/// Whether a menu of this account has it in this window.
fn offered(s: &State) -> bool {
    let room = rune::memo::window_size().is_some_and(|(w, _)| w >= ROOM);
    let song = &s.menus.shown().song;
    let offered = room && s.signed_in && song.as_ref().is_some_and(|(_, src)| src.signed_in());
    s.menus.aside.offered.set(offered);
    offered
}

/// The row that it belongs to. Without the room it opens the dialog, as `act` does.
pub(super) fn opener(s: &State, button: El, act: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    let button = button.drawn_rect_into(&s.menus.aside.row.0);
    if !offered(s) {
        return button.on_entry(act);
    }
    let open = s.menus.aside.open;
    let arrow = crate::ui::Icon::Forward.element(18., s.theme.dim);
    let button = button.child(arrow);
    let button = if open {
        button.fill(s.theme.hover)
    } else {
        button
    };
    button
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .on_entry(|s, tx| self::open(s, tx, tx.press_point().is_none()))
}

/// Another song's menu opens.
pub(super) fn fresh(s: &mut State) {
    s.menus.aside = Aside::default();
}

fn open(s: &mut State, tx: &mut Tx, by_key: bool) {
    let Some((track, source)) = s.menus.open.song.clone() else {
        return;
    };
    let reduced = s.wheel.reduced.get();
    if !s.menus.aside.open {
        if !s.menus.aside.pop.shown() {
            let suggest = s.settings.shortcut_suggestions;
            let made = |id: &str| playlists::made(s, id);
            let (mut lists, whole) = s.home.own_playlists(FEW + 2, suggest, made);
            let more = !whole || lists.len() > FEW + 1;
            lists.truncate(if more { FEW } else { FEW + 1 });
            let aside = &mut s.menus.aside;
            (aside.lists, aside.more) = (lists, more);
        }
        if !std::mem::replace(&mut s.menus.aside.asked, true) {
            marks::ask(s, &source, &[track]);
        }
        let aside = &mut s.menus.aside;
        aside.open = true;
        aside.pop.open(by_key, reduced);
        aside.aim.rest = None;
        aside.aim.with &= !by_key;
    }
    if by_key {
        tx.focus(&s.menus.aside.keys()[0], true);
    }
}

/// It goes, and the song's menu stays.
fn close(s: &mut State, tx: &mut Tx) {
    if !s.menus.aside.open {
        return;
    }
    gone(s);
    if tx.focused().is_some_and(|key| key.starts_with("aside-")) {
        tx.focus("actions-panel", false);
    }
}

/// The song's menu goes, or only this one.
pub(super) fn gone(s: &mut State) {
    let aside = &mut s.menus.aside;
    aside.open = false;
    aside.aim = Aim {
        // The pointer may rest where it was all the time.
        spent: true,
        ..Aim::default()
    };
}

/// A key took the focus to another row of the song's menu.
pub(super) fn passed(s: &mut State, tx: &mut Tx, to: &str) {
    if to != ROW {
        close(s, tx);
    }
}

/// Another part of the song's menu is on show.
pub(super) fn scrolled(s: &mut State, offset: f32, tx: &mut Tx) {
    let aside = &mut s.menus.aside;
    let moved = (std::mem::replace(&mut aside.offset, offset) - offset).abs() > 0.5;
    if moved && aside.aim.rest.take().is_some() {
        tx.cancel_wake(WAKE);
    }
    if moved && aside.open && aside.aim.with {
        close(s, tx);
    } else {
        tx.live_only();
    }
}

/// The pointer moves over the song's menu.
pub(super) fn moved(s: &mut State, at: PointerEvent, tx: &mut Tx) {
    let aside = &mut s.menus.aside;
    let song = s.menus.open.song.is_some();
    if at.touch() || !song || !aside.offered.get() {
        return tx.live_only();
    }
    let (at, now, crossed) = ([at.window_x, at.window_y], tx.clock(), aside.aimed_at());
    if holds(aside.row.0.get(), at) {
        aside.aim.on_row(at, now);
        if aside.open {
            aside.aim.rest = None;
        } else if let Some(due) = aside.aim.due() {
            tx.wake_at_key(WAKE, due);
        }
    } else if !aside.open {
        // There is no route to a menu that never opened.
        if aside.aim.rest.take().is_some() {
            tx.cancel_wake(WAKE);
        }
        aside.aim = Aim::default();
    } else if !aside.aim.off_row(at, now, aside.rect.get()) {
        return close(s, tx);
    } else if let Some(until) = aside.aim.until {
        tx.wake_at_key(WAKE, until);
    }
    if s.menus.aside.aimed_at() == crossed {
        tx.live_only();
    }
}

/// The pointer left the song's menu, or came back to it.
pub(super) fn left(s: &mut State, inside: bool, tx: &mut Tx) {
    let crossed = s.menus.aside.aimed_at();
    if !inside {
        let aim = &mut s.menus.aside.aim;
        if aim.rest.is_some() || aim.until.is_some() {
            tx.cancel_wake(WAKE);
        }
        (aim.rest, aim.until, aim.spent) = (None, None, false);
    }
    if s.menus.aside.aimed_at() == crossed {
        tx.live_only();
    }
}

/// The pointer is there.
fn arrived(s: &mut State, _: PointerEvent, tx: &mut Tx) {
    let crossed = s.menus.aside.aimed_at();
    if crossed {
        tx.cancel_wake(WAKE);
    }
    let aim = &mut s.menus.aside.aim;
    (aim.with, aim.from, aim.until) = (true, None, None);
    if !crossed {
        tx.live_only();
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let (now, aim) = (tx.clock(), &s.menus.aside.aim);
    let mut dirty = false;
    let song = s.menus.open.song.is_some();
    if song && aim.due().is_some_and(|due| now >= due) {
        open(s, tx, false);
        dirty = true;
    } else if aim.until.is_some_and(|until| now >= until) {
        // It stopped on another row, so that is the one it means.
        close(s, tx);
        dirty = true;
    } else if let Some(at) = aim.due().or(aim.until) {
        tx.wake_at_key(WAKE, at);
    }
    let (open, reduced) = (s.menus.aside.open && song, s.wheel.reduced.get());
    if open
        && let Some(id) = tx.focused().and_then(|k| k.strip_prefix(LIST))
        && !s
            .menus
            .aside
            .lists
            .iter()
            .any(|p| bare_playlist_id(&p.id.0) == id)
    {
        tx.focus(PANEL, true);
    }
    s.menus.aside.pop.poll(open, tx, reduced, s.art.unseen) || dirty
}

/// A key while the focus is on the song's menu.
pub(super) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let aside = &s.menus.aside;
    match (&event.key, event.mods) {
        (Key::Right, Mods::NONE)
            if aside.offered.get() && (aside.open || tx.focused() == Some(ROW)) =>
        {
            open(s, tx, true);
        }
        (Key::Left | Key::Escape, Mods::NONE) if aside.open => {
            close(s, tx);
            s.presses.closed();
        }
        _ => return false,
    }
    true
}

/// A key while the focus is on this one.
fn step(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if crate::appearance::zoom_key(s, event, tx) {
        return true;
    }
    let keys = s.menus.aside.keys();
    let at = keys
        .iter()
        .position(|key| Some(key.as_str()) == tx.focused());
    let to = match (&event.key, event.mods) {
        (Key::Left | Key::Escape, Mods::NONE) => {
            gone(s);
            s.presses.closed();
            tx.focus(ROW, true);
            return true;
        }
        (Key::Text(letters), _) => {
            let Some(to) = named(s, letters, at) else {
                return false;
            };
            to
        }
        _ => {
            let Some(to) = super::menu_step(event, at, keys.len()) else {
                return false;
            };
            to
        }
    };
    tx.focus(&keys[to], true);
    if s.menus.aside.high() > s.menus.aside.rect.get()[3] {
        s.wheel.stop();
        tx.scroll_into_view_in(SCROLL, &keys[to]);
    }
    true
}

/// The next one after `at` whose name begins with this.
fn named(s: &State, letters: &str, at: Option<usize>) -> Option<usize> {
    let letters = letters.to_lowercase();
    let lists = s.menus.aside.lists.iter().map(|list| list.title.clone());
    let acts = [s.tr("New playlist…"), s.tr("All playlists…")];
    let names: Vec<_> = lists.chain(acts).collect();
    let n = s.menus.aside.keys().len();
    let from = at.map_or(0, |at| at + 1);
    let mut all = (0..n).map(|i| (from + i) % n);
    all.find(|&i| !letters.trim().is_empty() && names[i].to_lowercase().starts_with(&letters))
}

/// The song goes into this playlist. One that has it says so, and the menu stays.
fn choose(s: &mut State, tx: &mut Tx, list: (PlaylistId, String)) {
    let Some((track, source)) = song(s) else {
        return;
    };
    if marks::press(s, tx, source, list, vec![track]) {
        super::leave(s);
    }
}

/// The song that this menu was opened for, whatever became of the list it was in.
fn song(s: &State) -> Option<(Track, Arc<Source>)> {
    let song = s.menus.open.song.clone();
    song.filter(|(_, source)| super::current(s, source))
}

fn create(s: &mut State, tx: &mut Tx) {
    let Some((track, source)) = song(s) else {
        return;
    };
    let aside = &s.menus.aside;
    let place = aside.new_row.0.get();
    let button = match &s.menus.open.anchor {
        Some(super::Anchor::Button { back, .. }) => Some(back.clone()),
        _ => None,
    };
    super::leave(s);
    playlists::create_from_row(s, tx, (source, vec![track]), place, button);
}

/// One row: a picture or an icon in the same room, and its name.
fn line(s: &State, key: &str, name: &str, spoken: &str, picture: El) -> El {
    let t = &s.theme;
    let picture = el().size(COVER, COVER).center().child(picture);
    let words = body(t, name).min_w(0.).grow(1.).help_when_truncated(name);
    hit(t, key, spoken)
        .role("menuitem")
        .w_full()
        .px(10.)
        .gap(12.)
        .focus_ring(2., -2., s.look.ink)
        .child(picture)
        .child(words)
}

pub(crate) fn destinations_changed(s: &mut State) {
    let now = std::time::Instant::now();
    let lists = &mut s.menus.aside.lists;
    lists.retain_mut(|p| s.browse.saves.keep(&p.id.0, &mut p.title, now));
}

fn list_key(list: &PlaylistSummary) -> String {
    format!("{LIST}{}", bare_playlist_id(&list.id.0))
}

fn list(s: &State, list: &PlaylistSummary) -> El {
    let has = marks::of(s, &list.id) == Some(Holds::All);
    let told = has && marks::tells(s, &list.id);
    let mut spoken = list.title.clone();
    if has {
        spoken = format!("{spoken}, {}", s.tr("already added"));
    }
    let art = list.thumbnail.as_deref();
    let art = art.or_else(|| s.home.playlist_detail(bare_playlist_id(&list.id.0)).0);
    let (id, to) = (list.id.clone(), (list.id.clone(), list.title.clone()));
    let key = list_key(list);
    // Both the tick and the end of a row are lit by their own.
    let tick = playlists::tick(s, has).key(format!("{key}-tick"));
    line(
        s,
        &key,
        &list.title,
        &spoken,
        sleeve(s, &list.id, art, COVER),
    )
    .h(HIGH)
    .children(told.then(|| meta(&s.theme, &s.tr("Already in it")).shrink_by(0.)))
    .child(el().child(tick))
    // The mark can come while the pointer is down.
    .on_aimed_press(
        move |s| (id.clone(), marks::of(s, &id)),
        move |s, tx| {
            if meant(s, tx) {
                choose(s, tx, to.clone());
            }
        },
    )
}

/// Beside the song's menu, which lies at `menu`, and `low` is as far down as a menu goes.
pub(super) fn view(s: &State, window: (f32, f32), menu: Rect, low: f32) -> Option<El> {
    let aside = &s.menus.aside;
    if !aside.open && !aside.pop.shown() {
        return None;
    }
    let [_, y, _, h] = rune::memo::window_layout(ROW)?;
    let first = if aside.lists.is_empty() { ACT } else { HIGH };
    let high = aside.high().min(low - chrome::BELOW);
    let (rect, edge) = place(menu, [y, h], first, high, low, window.0);
    aside.rect.set(rect);
    aside.pop.fits(rect);

    let t = &s.theme;
    let act = |key, name: &'static str, glyph: Glyph| {
        let name = s.tr(name);
        line(s, key, &name, &name, glyph.el(18., t.dim)).h(ACT)
    };
    let lists = aside.lists.iter();
    let divider = (!aside.lists.is_empty()).then(|| super::popup::divider(s));
    let new = act(NEW, "New playlist…", Glyph::Plus)
        .drawn_rect_into(&aside.new_row.0)
        .on_entry(create);
    let all = aside.more.then(|| {
        act(ALL, /* tr */ "All playlists…", Glyph::Rows)
            .on_entry(|s, tx| super::apply(s, tx, Pick::Add))
    });
    // An answer can take a playlist away and move the entries below it.
    let guard = |row| pop::guard_row(row, SCROLL);
    // Keep every shortcut reachable above the bar in a short or zoomed window.
    let base = if high < aside.high() {
        crate::ui::scroll(SCROLL)
    } else {
        col().key(SCROLL)
    };
    let rows = base
        .w_full()
        .children(lists.map(|one| guard(list(s, one))))
        .children(divider)
        .child(guard(new))
        .children(all.map(guard));
    let inside = col()
        .key(PANEL)
        .focusable(true)
        .tab_index(-1)
        .role("menu")
        .label(s.tr("Add to playlist"))
        .w(rect[2])
        .h(rect[3])
        .padding(PAD)
        .child(menu::guarded(rows))
        .child(menu::reveal_on_resize(SCROLL, high))
        .hit()
        .on_pointer_move_local(arrived)
        .on_key_preview(step);
    // The song's menu keeps the blur, and this one is solid in the same colour.
    let ground = s.look.menu(el().key("aside-ground"));
    // It grows out of the edge of the song's menu, as high as the row.
    let way = (Some([edge, y, 0., h]), [rect[0], rect[1]]);
    let surface = aside
        .pop
        .view(&s.presses, aside.open, window, way, ground, inside);
    Some(surface.key("aside-surface"))
}

/// Where it lies, and which edge of the song's menu it comes out of. Its first row is level with
/// the row it belongs to, as far as it fits above the player.
fn place(
    [x, y, w, h]: Rect,
    [row, row_high]: [f32; 2],
    first: f32,
    high: f32,
    low: f32,
    window: f32,
) -> (Rect, f32) {
    let right = x + w + GAP + WIDE + 8. <= window;
    let (left, edge) = if right {
        (x + w + GAP, x + w)
    } else {
        (x - GAP - WIDE, x)
    };
    // Both end at one height then, unless this one is the higher.
    let end = if y + h - high >= chrome::BELOW {
        y + h
    } else {
        low
    };
    let top = row + (row_high - first) * 0.5 - PAD;
    let top = top.min(end - high).max(chrome::BELOW).floor();
    ([left.max(8.), top, WIDE, high], edge)
}
