//! One playlist of an import: what is known of it at the left, or on top of a narrow page,
//! and its songs. A song that was asked about opens in its place.
use std::collections::HashSet;

use featherplay_controller::playlist_import::{Item, Job, Offer, State as Answer, Wish};
use featherplay_core::model::TrackId;
use rune::{Align, FocusGroupAxis, GrowthSpec, Key, Side, TextEdit, WakeKey, col, el, row};

use super::*;
use crate::browse::Layout;
use crate::ui::motion::{self, Followers, Motion, speed};
use crate::ui::parts::choice::{Chips, chip_of, chips};
use crate::ui::parts::pop::Aimed as _;
use crate::ui::parts::{Glyph, Inks, Say, button, menu, say, setting, words as text};
use crate::ui::size::Class;
use crate::ui::tokens::{Type, height, radius};

pub(super) const PAGE: &str = "import-page";
pub(super) const ROW: f32 = height::SONG;
const BEATS: WakeKey = WakeKey::new(u64::from_be_bytes(*b"impBeats"));
/// Above the list, before the first song.
const TABS: f32 = height::LIST_HEAD;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    #[default]
    All,
    Check,
    Missing,
}

const NAMES: [Tab; 3] = [Tab::All, Tab::Check, Tab::Missing];

/// What a person sees of the open import, and has open there. Nothing of it is kept.
#[derive(Default)]
pub(super) struct Look {
    /// Of all that its rows show.
    pub version: u64,
    pub tab: Tab,
    /// The places of its songs that the tab shows.
    pub rows: Vec<usize>,
    /// Those that are open, or on their way to be closed.
    pub cards: Vec<Card>,
    /// Answered under "To check" or "Not found". They stay there until the tab changes.
    seen: HashSet<usize>,
    /// The song that was found last. It comes up in its place.
    pub came: Option<usize>,
    /// The answer that was just given.
    beat: Option<Beat>,
    /// How far the page is scrolled, and how high it shows.
    scroll: std::cell::Cell<f32>,
    pub(super) high: std::cell::Cell<f32>,
    /// All the playlists of the file are listed.
    lists: bool,
    pub(super) focus: Option<String>,
    built: bool,
    /// For an edit whose field is gone.
    pub(super) spare: TextEdit,
}

pub(super) struct Card {
    pub at: usize,
    pub open: bool,
    pub motion: Motion,
    pub followers: Followers<f32>,
    pub hand: Hand,
    /// What it asks stays the same while the answer shows.
    pub said: Option<String>,
}

/// The search with a person's own words.
#[derive(Default)]
pub(super) struct Hand {
    pub open: bool,
    pub edit: TextEdit,
    pub number: Option<u64>,
    pub found: Option<Vec<Offer>>,
    pub failed: bool,
}

#[derive(Clone, Copy)]
struct Beat {
    at: usize,
    since: Option<f64>,
    /// The next song that is to be checked opens then.
    next: bool,
}

impl Look {
    pub(super) fn card(&self, at: usize) -> Option<&Card> {
        self.cards.iter().find(|card| card.at == at)
    }

    pub(super) fn card_mut(&mut self, at: usize) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.at == at)
    }

    pub(super) fn open(&self) -> Option<usize> {
        let card = self.cards.iter().find(|card| card.open);
        card.map(|card| card.at)
    }

    pub(super) fn close_all(&mut self) {
        self.cards.clear();
        self.beat = None;
        self.version += 1;
    }
}

/// The songs that the tab shows now.
pub(super) fn settle(s: &mut State) {
    let Some(wish) = s.imports.wish() else { return };
    let look = &s.imports.page;
    let shows = |(at, item): (usize, &Item)| {
        let here = match look.tab {
            Tab::All => true,
            Tab::Check => matches!(item.state, Answer::Check(_)),
            Tab::Missing => item.state == Answer::Missing,
        };
        (here || look.seen.contains(&at)).then_some(at)
    };
    let rows = wish.songs.iter().enumerate().filter_map(shows).collect();
    s.imports.page.rows = rows;
}

pub(super) fn turn_to(s: &mut State, tab: Tab, tx: &mut Tx) {
    if s.imports.page.tab == tab {
        return;
    }
    listen::ends(s);
    let look = &mut s.imports.page;
    look.close_all();
    look.seen.clear();
    look.tab = tab;
    look.came = None;
    settle(s);
    if tab == Tab::Check
        && let Some(first) = s.imports.page.rows.first().copied()
    {
        show(s, first, tx);
        if let Some(card) = s.imports.page.card_mut(first) {
            card.motion.jump(true);
        }
    }
    if s.class() != Class::Narrow {
        tx.scroll_to_instant(PAGE, 0., 0.);
    }
}

pub(super) fn key_of(at: usize) -> String {
    format!("import-song-{at}")
}

pub(super) fn item(s: &State, at: usize) -> Option<&Item> {
    s.imports.wish()?.songs.get(at)
}

/// The answers that a card shows: those of its own search, or of a person's.
pub(super) fn offers(s: &State, at: usize) -> Vec<Offer> {
    let hand = s
        .imports
        .page
        .card(at)
        .and_then(|card| card.hand.found.clone());
    hand.unwrap_or_else(|| item(s, at).map_or_else(Vec::new, |item| item.offers().to_vec()))
}

/// What a press on an answer is for.
pub(super) fn aim(s: &State, at: usize, one: usize) -> (u64, Option<TrackId>) {
    let shown = s.imports.shown().map_or(0, |(job, _)| job.id);
    (
        shown,
        offers(s, at).get(one).map(|offer| offer.track.id.clone()),
    )
}

/// Opens the song at `at`, and closes the one that is open.
pub(super) fn show(s: &mut State, at: usize, tx: &mut Tx) {
    let Some(item) = item(s, at).filter(|item| item.state != Answer::Waits) else {
        return;
    };
    let missing = item.state == Answer::Missing;
    let wanted = item.song.words();
    listen::ends(s);
    let look = &mut s.imports.page;
    look.beat = None;
    look.came = None;
    for card in &mut look.cards {
        card.open = false;
    }
    if look.card(at).is_none() {
        look.cards.push(Card {
            at,
            open: false,
            motion: Motion::paced(speed::MOVE, speed::MOVE),
            followers: Followers::default(),
            hand: Hand::default(),
            said: None,
        });
    }
    if let Some(card) = look.card_mut(at) {
        card.open = true;
        card.said = None;
        if missing && !card.hand.open {
            card.hand.open = true;
            card.hand.edit = TextEdit::new(wanted);
        }
    }
    look.version += 1;
    tx.animated();
}

pub(super) fn shut(s: &mut State, at: usize, tx: &mut Tx) {
    listen::ends(s);
    let look = &mut s.imports.page;
    if let Some(card) = look.card_mut(at) {
        card.open = false;
    }
    if look.beat.is_some_and(|beat| beat.at == at) {
        look.beat = None;
    }
    look.version += 1;
    tx.animated();
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    One(usize),
    Out,
}

/// The answer shows at once. For a beat another one can take its place, or Escape keeps the
/// card open.
pub(super) fn choose(s: &mut State, at: usize, pick: Pick, tx: &mut Tx) {
    let shown = offers(s, at);
    let Some(song) = item(s, at) else { return };
    let checks = matches!(song.state, Answer::Check(_));
    let said = row::question(s, at);
    let named = match pick {
        Pick::One(one) => shown
            .get(one)
            .map(|offer| tr!("{} chosen", offer.track.title)),
        Pick::Out => Some(tr!("{} left out", song.song.title)),
    };
    let Some(named) = named else { return };
    listen::ends(s);
    let Some(wish) = s.imports.wish_mut() else {
        return;
    };
    match pick {
        Pick::One(one) => wish.choose(at, shown, one),
        Pick::Out => wish.leave_out(at),
    }
    let look = &mut s.imports.page;
    look.seen.insert(at);
    let before = look.beat.filter(|beat| beat.at == at);
    look.beat = Some(Beat {
        at,
        since: None,
        next: before.map_or(checks && look.tab == Tab::Check, |beat| beat.next),
    });
    if let Some(card) = look.card_mut(at) {
        card.said.get_or_insert(said);
    }
    kept(s);
    tx.announce(named, rune::LiveRegion::Polite);
    tx.wake_after(Duration::ZERO);
}

fn kept(s: &mut State) {
    if let Some(id) = s.imports.shown().map(|(job, _)| job.id) {
        save(s, id);
    }
    changed(s);
}

pub(super) fn put_back(s: &mut State, at: usize) {
    if let Some(wish) = s.imports.wish_mut() {
        wish.put_back(at);
        kept(s);
    }
}

pub(super) fn by_hand(s: &mut State, at: usize, on: bool, tx: &mut Tx) {
    let Some(wanted) = item(s, at).map(|item| item.song.words()) else {
        return;
    };
    let Some(card) = s.imports.page.card_mut(at) else {
        return;
    };
    card.hand = Hand {
        open: on,
        edit: TextEdit::new(wanted),
        ..Hand::default()
    };
    s.imports.page.version += 1;
    tx.animated();
    let to = if on { "import-hand" } else { "import-by-hand" };
    tx.focus_when_shown(to, false);
}

/// Looks for a person's own words, beside the search of the import.
pub(super) fn look(s: &mut State, at: usize) {
    let number = s.imports.next_number();
    let Some(card) = s.imports.page.card_mut(at) else {
        return;
    };
    let words = card.hand.edit.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    card.hand.number = Some(number);
    card.hand.failed = false;
    s.imports.page.version += 1;
    let (catalogue, post) = (s.transport.catalog.visitor(), s.post());
    task::boxed_on(&s.transport.runtime, async move {
        let found = featherplay_controller::playlist_import::by_hand(&catalogue, &words).await;
        post.send(move |s: &mut State| {
            let mine = |card: &&mut Card| card.hand.number == Some(number);
            let Some(card) = s.imports.page.cards.iter_mut().find(mine) else {
                return;
            };
            card.hand.number = None;
            match found {
                Ok(found) => card.hand.found = Some(found),
                Err(e) => {
                    log::warn!("a song wasn't looked for: {e}");
                    card.hand.failed = true;
                }
            }
            s.answered = true;
            s.imports.page.focus = Some(format!("import-pick-{at}-0"));
            s.imports.page.version += 1;
        });
    });
}

/// The next song that has to be checked, further down first.
fn after(s: &State, at: usize) -> Option<usize> {
    let rows = &s.imports.page.rows;
    let checks =
        |row: &&usize| item(s, **row).is_some_and(|item| matches!(item.state, Answer::Check(_)));
    let here = rows.iter().position(|row| *row == at)?;
    let (before, after) = rows.split_at(here);
    let next = after.iter().skip(1).find(checks);
    next.or_else(|| before.iter().find(checks)).copied()
}

fn beat_over(s: &mut State, beat: Beat, tx: &mut Tx) {
    s.imports.page.beat = None;
    let Some(next) = beat.next.then(|| after(s, beat.at)).flatten() else {
        shut(s, beat.at, tx);
        tx.focus(key_of(beat.at), tx.focus_visible());
        let open = s.imports.wish().map(|wish| wish.counts());
        if beat.next && open.is_some_and(|counts| counts.check == 0) {
            tx.announce(s.tr("Everything is checked."), rune::LiveRegion::Polite);
        }
        return;
    };
    // It opens where the last one was, so that a row of answers needs no way.
    let place = |at| s.imports.page.rows.iter().position(|row| *row == at);
    let rows = place(next).zip(place(beat.at));
    show(s, next, tx);
    if let Some((next, last)) = rows {
        let to = s.imports.page.scroll.get() + (next as f32 - last as f32) * ROW;
        let spring = rune::Spring::from_omega_zeta(speed::MOVE, 1.);
        if s.wheel.reduced.get() {
            tx.scroll_to_instant(PAGE, 0., to.max(0.));
        } else {
            tx.scroll_to_with(PAGE, 0., to.max(0.), spring);
        }
    }
    let first = format!("import-pick-{next}-0");
    tx.focus_when_shown(first, tx.focus_visible());
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let still = s.hidden || s.wheel.reduced.get();
    let mut dirty = false;
    if let Some(beat) = s.imports.page.beat {
        let now = tx.clock();
        let since = beat.since.unwrap_or(now);
        if still || now - since >= BEAT {
            beat_over(s, beat, tx);
            dirty = true;
        } else {
            s.imports.page.beat = Some(Beat {
                since: Some(since),
                ..beat
            });
            tx.wake_after_key(BEATS, Duration::from_secs_f64(BEAT - (now - since)));
        }
    }
    let look = &mut s.imports.page;
    for card in &mut look.cards {
        card.motion.follow(card.open, (&*tx).into(), !still);
        card.followers.at(&card.motion.value());
        if card.motion.moving() {
            tx.wake_after(Duration::ZERO);
        }
    }
    let there = look.cards.len();
    look.cards.retain(|card| card.open || card.motion.moving());
    if look.cards.len() != there {
        look.version += 1;
        dirty = true;
    }
    // A row at rest is drawn without what only moves.
    let rests = look.cards.iter().all(|card| !card.motion.moving());
    if rests != std::mem::replace(&mut look.built, rests) {
        look.version += 1;
        dirty = true;
    }
    if let Some(key) = look.focus.take() {
        tx.focus_when_shown(key, tx.focus_visible());
    }
    dirty
}

pub(super) fn key(s: &mut State, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if !event.mods.is_empty() {
        return false;
    }
    let open = s.imports.page.open();
    if event.key == Key::Escape {
        if close_menu(s) {
            return true;
        }
        let Some(at) = open else { return false };
        let missing = item(s, at).is_some_and(|item| item.state == Answer::Missing);
        let hand = s.imports.page.card(at).is_some_and(|card| card.hand.open);
        if s.imports.page.beat.take().is_some() {
            // The answer stays, and so does the card.
        } else if hand && !missing {
            by_hand(s, at, false, tx);
        } else {
            shut(s, at, tx);
            tx.focus(key_of(at), true);
        }
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    if let Key::Text(digit) = &event.key
        && let Some(one) = digit.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
        && let Some(at) = open
        && one < offers(s, at).len()
    {
        choose(s, at, Pick::One(one), tx);
        return true;
    }
    let way = match event.key {
        Key::Down => 1,
        Key::Up => -1,
        _ => return false,
    };
    let Some(focused) = tx.focused().map(str::to_owned) else {
        return false;
    };
    if let Some(at) = focused.strip_prefix("import-song-") {
        let rows = &s.imports.page.rows;
        let here = at
            .parse::<usize>()
            .ok()
            .and_then(|at| rows.iter().position(|row| *row == at));
        let next = here.and_then(|here| rows.get(here.checked_add_signed(way)?));
        if let Some(next) = next {
            tx.scroll_into_view(key_of(*next));
            tx.focus_when_shown(key_of(*next), true);
        }
        return true;
    }
    for part in ["import-pick-", "import-listen-"] {
        if let Some((at, one)) = focused.strip_prefix(part).and_then(|k| k.split_once('-'))
            && let (Ok(at), Ok(one)) = (at.parse::<usize>(), one.parse::<usize>())
        {
            let next = one.checked_add_signed(way);
            if let Some(next) = next.filter(|next| *next < offers(s, at).len()) {
                tx.focus(format!("{part}{at}-{next}"), true);
            }
            return true;
        }
    }
    false
}

pub(super) fn view(s: &State, cx: &mut Cx<State>, width: f32, gutter: f32) -> El {
    let Some((job, at)) = s.imports.shown() else {
        return start::view(s, width);
    };
    let window = cx.window_size();
    s.imports.page.high.set(window.1);
    for card in &s.imports.page.cards {
        card.followers.clear();
    }
    let layout = Layout::new(width, window.1);
    let head = head(s, job, at, layout);
    let page = if layout.stacked {
        songs(s, job, at, width, gutter, Some(head))
    } else {
        let side = crate::ui::plain_scroll("import-head")
            .w(layout.side)
            .min_w(layout.side)
            .max_w(layout.side)
            .pt(14.)
            .pb(s.class().foot() + 8.)
            .child(head);
        let list = layout.list.min(1160.);
        row()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .items_start()
            .justify_center()
            .gap(layout.gap)
            .child(side.h_full())
            .child(
                songs(s, job, at, list, gutter, None)
                    .max_w(list + 2. * gutter)
                    .h_full(),
            )
    };
    let page = col().w_full().grow(1.).min_h(0.).child(page);
    if s.imports.menu == Some(Menu::More) {
        return page.portal("home-popup", more(s, job.id, &job.lists[at]));
    }
    page
}

/// The first four covers that were found.
pub(super) fn covers(wish: &Wish) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for track in wish.songs.iter().filter_map(Item::track) {
        if urls.len() == 4 {
            break;
        }
        if let Some(url) = crate::art::track_url(track)
            && !urls.iter().any(|had| *had == url)
        {
            urls.push(url.into_owned());
        }
    }
    urls
}

/// They stand on the place of the playlist's own.
pub(super) fn cover(s: &State, wish: &Wish, side: f32, corner: f32) -> El {
    mosaic(s, &covers(wish), side, corner)
}

pub(crate) fn mosaic(s: &State, urls: &[String], side: f32, corner: f32) -> El {
    let half = side * 0.5;
    let base = el()
        .size(side, side)
        .clip_rounded(corner)
        .fill(s.look.raised)
        .a11y_hidden();
    if urls.is_empty() {
        let glyph = Glyph::Note.el((side * 0.22).clamp(20., 48.), s.look.ink3);
        return base.center().child(glyph);
    }
    base.children(urls.iter().enumerate().map(|(i, url)| {
        let (x, y) = ((i % 2) as f32 * half, (i / 2) as f32 * half);
        s.image(Some(url), half).radius(0.).absolute(x, y)
    }))
}

fn head(s: &State, job: &Job, at: usize, layout: Layout) -> El {
    let look = &s.look;
    let wish = &job.lists[at];
    let corner = if layout.side > 300. { 16. } else { 8. };
    let cover = cover(s, wish, layout.side, corner);
    let size = match () {
        () if layout.stacked => Type::Empty,
        () if layout.side >= 320. => Type::PageTitle,
        () => Type::SmallTitle,
    };
    let info = col()
        .min_w(0.)
        .gap(4.)
        .child(say(&s.tr("Import"), Type::SecondLine, look.ink2))
        .child(
            text(&wish.name, size, look.ink)
                .role("heading")
                .label(wish.name.as_str())
                .wrap_anywhere()
                .max_lines(3)
                .help_when_truncated(&wish.name),
        )
        .child(say(&job.file, Type::SecondLine, look.ink2).help_when_truncated(&job.file));
    let now = col()
        .key("import-now")
        .w_full()
        .child(now(s, job, at))
        .children(others(s, job, at));
    if layout.stacked {
        let top = row()
            .w_full()
            .gap(20.)
            .center_y()
            .child(cover)
            .child(info.grow(1.));
        return col().w_full().gap(4.).child(top).child(now);
    }
    col()
        .w(layout.side)
        .child(cover)
        .child(info.pt(16.))
        .child(now)
}

fn act(
    s: &State,
    key: &str,
    name: &str,
    solid: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let Some(shown) = s.imports.shown().map(|(job, at)| (job.id, at)) else {
        return el();
    };
    let stands = move |s: &State| {
        let (job, at) = s.imports.shown()?;
        let stand = std::mem::discriminant(&stand(s, job, at));
        ((job.id, at) == shown).then_some((shown, stand))
    };
    button::pill(&s.look, Say::new(key, name), solid, None)
        .h(36.)
        .radius(18.)
        .px(16.)
        .on_aimed_press(stands, press)
}

/// What stands under the name: one line of progress or one sentence, and what can be done.
fn now(s: &State, job: &Job, at: usize) -> El {
    let look = &s.look;
    let wish = &job.lists[at];
    let (id, counts) = (job.id, wish.counts());
    let seen = counts.all - counts.waits;
    let stand = stand(s, job, at);
    let progress = |done: usize, of: usize, left: String, right: String| {
        let part = done as f32 / of.max(1) as f32;
        col()
            .key("import-progress")
            .w_full()
            .pt(20.)
            .gap(8.)
            .child(setting::progress(look, &s.tr("Progress"), part))
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(say(&left, Type::SecondLine, look.ink).grow(1.).min_w(0.))
                    .child(say(&right, Type::SecondLine, look.ink2)),
            )
    };
    let said = |title: &str, line: &str| {
        let line = (!line.is_empty()).then(|| text(line, Type::SecondLine, look.ink2).pt(2.));
        col()
            .key("import-said")
            .w_full()
            .pt(18.)
            .role("status")
            .child(text(title, Type::RowTitle, look.ink))
            .children(line)
    };
    let hint = |line: &str| {
        text(line, Type::SecondLine, look.ink2)
            .key("import-hint")
            .pt(14.)
    };
    let acts = |all: Vec<El>| {
        row()
            .key("import-acts")
            .w_full()
            .flex_wrap()
            .gap(8.)
            .pt(18.)
            .children(all)
    };
    let base = col().w_full();
    let part = || words::part(seen, counts.all);
    let halt = || act(s, "import-stop", &s.tr("Stop"), false, |s, _| stop(s));
    let goes_on = |name: &str| act(s, "import-go-on", name, true, move |s, _| run(s, id));
    let make = |name: &str, solid| act(s, "import-create", name, solid, write::ask);
    let rest = counts.check + counts.missing + counts.waits;
    match stand {
        Stand::Runs => {
            let left = words::minutes_left(counts.waits);
            let base = base
                .child(progress(seen, counts.all, part(), left))
                .child(acts(vec![halt()]));
            if job.lists.len() > 1 {
                return base;
            }
            base.child(hint(&s.tr("You can go on listening, or leave this page. If you close featherplay, you can continue here.")))
        }
        Stand::Rests(until) => base
            .child(progress(seen, counts.all, part(), String::new()))
            .child(said(
                &s.tr("A pause of 15 minutes"),
                &tr!(
                    "The music service asked for fewer searches. It goes on by itself at {}.",
                    until
                ),
            ))
            .child(acts(vec![halt()])),
        Stand::Offline => base
            .child(progress(seen, counts.all, part(), String::new()))
            .child(said(
                &s.tr("Can't reach the music service"),
                &s.tr("Everything found so far is kept."),
            ))
            .child(acts(vec![goes_on(&s.tr("Try again"))])),
        Stand::Stopped => {
            let stopped = tr!("Stopped at {}", part());
            let some = (counts.ready > 0).then(|| {
                make(&tr!("Create with {}", count(counts.ready as u64)), false)
            });
            let mut all = vec![goes_on(&s.tr("Continue"))];
            all.extend(some);
            all.push(more_button(s));
            base.child(progress(seen, counts.all, stopped, String::new()))
                .child(acts(all))
        }
        Stand::Done => {
            let (title, line) = if wish.exact() {
                let all = counts.all;
                (
                    trn!("{n} song found" | "All {} songs found" % all, count(all as u64)),
                    s.tr("The file has the exact songs, so nothing needs checking."),
                )
            } else {
                let title = tr!("{} songs found", words::part(counts.ready, counts.all));
                let line = if counts.check == 0 {
                    s.tr("Everything is checked.")
                } else {
                    String::new()
                };
                (title, line)
            };
            let create = make(&s.tr("Create playlist"), true);
            let create = if counts.ready + counts.check > 0 {
                create
            } else {
                create.disabled(true)
            };
            base.child(said(&title, &line))
                .child(acts(vec![create, more_button(s)]))
        }
        // The last twentieth is the look at what came.
        Stand::Writes(done, of) => base
            .child(progress(19 * done, 20 * of, s.tr("Adding songs"), words::part(done, of)))
            .child(hint(&s.tr("Please keep featherplay open for a moment."))),
        Stand::Checks(_) => base
            .child(progress(19, 20, s.tr("Checking the playlist…"), String::new()))
            .child(hint(&s.tr("Please keep featherplay open for a moment."))),
        Stand::Half(done, of) => base
            .child(progress(done, of, tr!("{} added", words::part(done, of)), String::new()))
            .child(said(
                &s.tr("Not all songs are in yet"),
                &s.tr("The connection was lost. The playlist is in your library with the first part."),
            ))
            .child(acts(vec![act(
                s,
                "import-rest",
                &s.tr("Add the rest"),
                true,
                |s, _| write::go_on(s),
            )])),
        Stand::Lost => base
            .child(said(
                &s.tr("No answer from the music service"),
                &s.tr("The playlist may be in your library already. Look first, so it isn't made twice."),
            ))
            .child(acts(vec![
                act(s, "import-look", &s.tr("Look in the library"), true, |s, _| {
                    s.navigate(Page::Library);
                }),
                act(s, "import-not-there", &s.tr("It isn't there"), false, |s, _| {
                    write::not_there(s);
                }),
            ])),
        Stand::Written => {
            let writing = wish.writing.as_ref();
            let all = writing.map_or(0, |w| w.new.songs.len());
            let there = writing.and_then(|w| w.counted).filter(|n| *n < all);
            let mut line = match there {
                Some(n) => tr!("{} songs are in it.", words::part(n, all)),
                None => trn!("{} song." | "{} songs." % all, count(all as u64)),
            };
            if rest > 0 {
                line.push(' ');
                line.push_str(&trn!(
                    "{} is still open here." | "{} are still open here." % rest,
                    count(rest as u64)
                ));
            }
            let first = if counts.new > 0 {
                let name = trn!("Add {} song" | "Add {} songs" % counts.new, count(counts.new as u64));
                act(s, "import-add", &name, true, |s, _| write::add_new(s))
            } else {
                act(s, "import-open", &s.tr("Open playlist"), true, |s, _| write::open_made(s))
            };
            base.child(said(&s.tr("In your library"), &line))
                .child(acts(vec![first, more_button(s)]))
        }
    }
}

/// The other playlists of the file. More than three stand behind a press.
fn others(s: &State, job: &Job, shown: usize) -> Option<El> {
    const FEW: usize = 3;
    let n = job.lists.len();
    if n < 2 {
        return None;
    }
    let look = &s.look;
    let id = job.id;
    let line = |at: usize| {
        let wish = &job.lists[at];
        let counts = wish.counts();
        let on = at == shown;
        let now = match stand(s, job, at) {
            Stand::Written | Stand::Half(..) | Stand::Lost => s.tr("In your library"),
            Stand::Writes(..) | Stand::Checks(_) => s.tr("Adding songs"),
            Stand::Done => s.tr("Found"),
            _ if counts.waits == counts.all => s.tr("Waits"),
            _ => {
                let part = (counts.all - counts.waits) * 100 / counts.all;
                tr!("{} %", part)
            }
        };
        let key = format!("import-list-{at}");
        let (ink, style) = if on {
            (look.ink, Type::Button)
        } else {
            (look.ink2, Type::SecondLine)
        };
        crate::ui::parts::target(look, Say::new(&key, &wish.name), true)
            .a11y_value(&now)
            .checked(on)
            .w_full()
            .h(34.)
            .gap(12.)
            .radius(radius::FIELD)
            .hover_fill(look.hover)
            .child(
                say(&wish.name, style, ink)
                    .grow(1.)
                    .min_w(0.)
                    .help_when_truncated(&wish.name),
            )
            .child(say(&now, Type::SecondLine, look.ink2))
            .on_aimed_press(
                move |s: &State| s.imports.shown().map(|(job, _)| job.id),
                move |s: &mut State, tx: &mut Tx| {
                    s.imports.at.insert(id, at);
                    listen::ends(s);
                    s.imports.page = Look::default();
                    settle(s);
                    tx.scroll_to_instant(PAGE, 0., 0.);
                },
            )
    };
    // The one on the page is always among the few.
    let start = shown.saturating_sub(FEW - 1);
    let few = start..(start + FEW).min(n);
    let all = s.imports.page.lists || n <= FEW;
    let mut base = col()
        .w_full()
        .pt(22.)
        .child(say(&s.tr("In this file"), Type::SecondLine, look.ink2).pb(4.));
    for at in 0..n {
        if few.contains(&at) || all {
            base = base.child(line(at));
        }
    }
    if n > FEW {
        let name = if all {
            s.tr("Show fewer")
        } else {
            trn!("{n} more" | "{n} more" % (n - FEW))
        };
        let more = button::words(
            Inks::plain(look),
            look,
            Say::new("import-lists", &name),
            false,
        )
        .expanded(all)
        .on_press(|s: &mut State| s.imports.page.lists = !s.imports.page.lists);
        base = base.child(more.self_start().pt(6.));
    }
    Some(base)
}

fn more_button(s: &State) -> El {
    let look = &s.look;
    let name = s.tr("More");
    crate::ui::parts::list::tool(
        look,
        Say::new("import-more", &name),
        Glyph::More,
        None,
        s.imports.menu == Some(Menu::More),
    )
    .fill(look.tone)
    .on_press(|s: &mut State| {
        s.imports.menu = match s.imports.menu {
            Some(Menu::More) => None,
            _ => Some(Menu::More),
        };
    })
}

/// A menu beside the button with this key.
pub(super) fn beside(
    s: &State,
    (button, align): (&'static str, Align),
    key: &str,
    name: &str,
    entries: Vec<El>,
) -> El {
    let panel = crate::ui::transient_popup(|s| {
        close_menu(s);
    })
    .key(key)
    .w(264.)
    .padding(6.)
    .radius(radius::SURFACE)
    .fill(s.look.float)
    .border(1., s.look.edge.unwrap_or(s.look.hair))
    .anchored_fit(button, Side::Bottom, align, 6.)
    .focus_return(button)
    .hit()
    .role("menu")
    .label(name)
    .focus_group()
    .focus_group_axis(FocusGroupAxis::Vertical)
    .focus_group_wrap(true)
    .children(entries);
    let panel = crate::frosted::Surface::Menu.apply(s, panel);
    motion::menu(panel, s.wheel.reduced.get())
}

fn more(s: &State, id: u64, wish: &Wish) -> El {
    use crate::ui::parts::pop::Entry as _;
    let entry = |key: &str, name: &str, glyph| {
        let of = menu::Row {
            glyph: Some(glyph),
            ..menu::Row::default()
        };
        menu::item(&s.look, Say::new(key, name), of)
    };
    let mut all = Vec::new();
    if wish.counts().missing > 0 && !wish.exact() {
        let again = s.tr("Search the missing ones again");
        all.push(
            entry("import-again", &again, Glyph::Search).on_entry(move |s, _| {
                close_menu(s);
                if let Some(wish) = s.imports.wish_mut() {
                    wish.search_missing_again();
                    run(s, id);
                }
            }),
        );
    }
    let away = s.tr("Remove this import");
    all.push(entry("import-remove", &away, Glyph::Bin).on_entry(move |s, _| remove(s, id)));
    let of = ("import-more", Align::Start);
    beside(s, of, "import-more-menu", &s.tr("More"), all)
}

fn tabs(s: &State, wish: &Wish, width: f32) -> El {
    let look = &s.look;
    let counts = wish.counts();
    let base = row().w_full().h(TABS).center_y();
    if wish.exact() {
        let all = trn!(
            "{} song" | "{} songs" % counts.all,
            count(counts.all as u64)
        );
        return base.child(say(&all, Type::RowTitle, look.ink));
    }
    let number = |n: usize| count(n as u64);
    let names = [
        tr!("All {}", number(counts.all)),
        tr!("To check {}", number(counts.check)),
        tr!("Not found {}", number(counts.missing)),
    ];
    let names = names.each_ref().map(String::as_str);
    let still = s.wheel.reduced.get();
    let chosen = NAMES.iter().position(|tab| *tab == s.imports.page.tab);
    let of = Chips {
        key: "import-tabs",
        names: &names,
        chosen,
        tab: true,
        room: width,
        still,
    };
    let list = row()
        .role("tablist")
        .label(s.tr("Which songs"))
        .focus_group();
    // The first name stands over the covers.
    base.ml(-12.).child(chips(look, list, &of, |i| {
        let key = format!("import-tab-{i}");
        chip_of(look, Say::new(&key, names[i]), chosen == Some(i), still)
            .on_press(move |s: &mut State, tx: &mut Tx| turn_to(s, NAMES[i], tx))
    }))
}

fn nothing(s: &State, runs: bool) -> El {
    let (title, line) = match (s.imports.page.tab, runs) {
        (Tab::Missing, true) => (
            s.tr("Nothing missing so far"),
            s.tr("Songs without an answer appear here."),
        ),
        (Tab::Missing, false) => (
            s.tr("Nothing is missing"),
            s.tr("Every song in your file has an answer."),
        ),
        (_, true) => (
            s.tr("Nothing to check so far"),
            s.tr("Songs that need a look appear here while the search goes on."),
        ),
        (_, false) => (
            s.tr("Nothing to check"),
            s.tr("Every song that was found is certain or answered."),
        ),
    };
    col()
        .key("import-nothing")
        .role("status")
        .py(24.)
        .gap(6.)
        .child(text(&title, Type::Empty, s.look.ink))
        .child(text(&line, Type::Text, s.look.ink2))
}

fn songs(s: &State, job: &Job, at: usize, width: f32, gutter: f32, head: Option<El>) -> El {
    let look = &s.imports.page;
    let wish = &job.lists[at];
    let page = crate::ui::scroll(PAGE)
        .w(width + 2. * gutter)
        .mx(-gutter)
        .px(gutter)
        .pt(if head.is_some() { 14. } else { 4. })
        .pb(24.)
        .scroll_fade(rune::ScrollFade::strength(24.).below_sticky())
        .on_scroll_offset_state(|s: &mut State, pos, tx| {
            s.imports.page.scroll.set(pos.offset[1]);
            tx.live_only();
        })
        .children(head.map(|head| head.mb(12.)));
    let section = col().w_full().child(tabs(s, wish, width).sticky_top(0.));
    if look.rows.is_empty() {
        let runs = wish.counts().waits > 0;
        return page.child(section.child(nothing(s, runs)));
    }
    let shown = (job.id, at, look.tab);
    let list = col()
        .key(format!("import-rows-{}-{at}-{:?}", job.id, look.tab))
        .role("list")
        .label(s.tr("Songs"))
        .mx(-10.)
        .w(width + 20.)
        .growth(GrowthSpec::default())
        .virtual_rows(
            look.rows.len(),
            ROW,
            |s: &State, i| key_row(s.imports.page.rows.get(i).copied().unwrap_or(i)).into(),
            move |s: &State, i| {
                let at = s.imports.page.rows.get(i).copied();
                at.map_or_else(el, |at| row::view(s, at, width + 20.))
            },
        )
        .virtual_rows_version((shown, look.version));
    page.child(section.child(list))
}

fn key_row(at: usize) -> String {
    format!("import-row-{at}")
}
