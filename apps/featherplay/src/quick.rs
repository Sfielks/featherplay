//! The detached search has its own draft and suggestion cache. Each opening
//! owns its timers and requests. Only committed queue picks can outlive it.

#[cfg(not(feature = "probe"))]
mod live;
mod picks;
pub(crate) use picks::{play as play_item, play_place, shuffle};
mod view;

use std::sync::Arc;
use std::time::Duration;

use featherplay_controller::catalog::Source;
use featherplay_controller::suggest::{INTERVAL, Next, PAUSE, Suggester};
use featherplay_controller::task;
use featherplay_store::LibraryList;
use featherplay_ytm::{HomeItem, QuerySuggestion, SearchSuggestions, SuggestedResult};
use rune::TextEdit;
use tokio::task::JoinHandle;

use crate::search::query::{Query, classify};
use crate::ui::small::Tone;
use crate::{State, account, browse, menus, mini, search};
#[cfg(not(feature = "probe"))]
pub(crate) use live::{attach, pressed, tick};

const RESULTS: usize = 5;
const WIDTH: f32 = 640.;

#[derive(Default)]
pub(crate) struct Host {
    opening: u64,
    session: Option<Session>,
    // A committed play outlives the overlay, including while its next pages arrive.
    plays: Vec<picks::Play>,
    /// What was picked last, newest first. It is kept with the account's own
    /// lists, so another account never sees it, and is read when the box opens.
    recent: Vec<SuggestedResult>,
    read: bool,
    #[cfg(not(feature = "probe"))]
    live: live::Overlay,
    #[cfg(feature = "probe")]
    input: Input,
    /// A film shows it on its way out.
    #[cfg(feature = "probe")]
    pub(crate) leaves: bool,
}

struct Session {
    source: Arc<Source>,
    query: String,
    suggester: Suggester,
    generation: u64,
    timer: Option<JoinHandle<()>>,
    request: Option<JoinHandle<()>>,
    rows: Arc<Rows>,
    picks: picks::Batch,
}

impl Session {
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        for task in [self.timer.take(), self.request.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Default)]
struct Rows {
    status: Status,
    music: SearchSuggestions,
}

#[derive(Default, PartialEq)]
enum Status {
    #[default]
    Recent,
    Waiting,
    Results,
    Empty,
    Offline,
    Submit,
}

impl Rows {
    fn recent(recent: &[SuggestedResult]) -> Self {
        Self {
            music: SearchSuggestions {
                results: recent.to_vec(),
                queries: Vec::new(),
            },
            status: Status::Recent,
        }
    }

    fn answer(mut music: SearchSuggestions, query: &str) -> Self {
        music.results.truncate(RESULTS);
        music.queries.truncate(3);
        if music.results.is_empty() && music.queries.is_empty() {
            return Self::submit(query, Status::Empty);
        }
        Self {
            status: Status::Results,
            music,
        }
    }

    fn submit(query: &str, status: Status) -> Self {
        let query = QuerySuggestion {
            text: query.into(),
            typed: 0,
            history: false,
        };
        Self {
            status,
            music: SearchSuggestions {
                queries: vec![query],
                results: Vec::new(),
            },
        }
    }

    fn count(&self) -> usize {
        self.music.results.len() + self.music.queries.len()
    }
}

/// Rune edits the field in its own window. Row presses carry the exact
/// displayed answer, so a late click cannot act on a different result.
#[derive(Default)]
struct Input {
    edit: TextEdit,
    rows: Arc<Rows>,
    revision: u64,
    selected: Option<usize>,
    tags: [Option<&'static str>; RESULTS],
    /// The words that were last asked for.
    words: String,
    /// When that was and what was shown then, until the answer is told.
    asked: Option<(f64, u64)>,
    moves: view::Moves,
}

impl Input {
    fn replace(&mut self, rows: Arc<Rows>) {
        // A renderer change attaches the same answer to a fresh window.
        // Keep its keyboard position and queue confirmations intact.
        if Arc::ptr_eq(&self.rows, &rows) {
            return;
        }
        self.revision = self.revision.wrapping_add(1);
        self.selected = (rows.status != Status::Recent && rows.count() > 0).then_some(0);
        self.tags.fill(None);
        self.rows = rows;
    }

    /// Other words have come, so their answer will be new.
    fn ask(&mut self, now: f64) {
        let words = self.edit.text.trim();
        if words != self.words {
            self.words = words.to_owned();
            self.asked = Some((now, self.revision));
        }
    }

    fn step(&mut self, down: bool) {
        let count = self.rows.count();
        if count == 0 {
            return;
        }
        // The row that is chosen now is told instead.
        self.asked = None;
        self.selected = if down {
            Some(self.selected.map_or(0, |i| (i + 1).min(count - 1)))
        } else if self.rows.status == Status::Recent {
            self.selected.and_then(|i| i.checked_sub(1))
        } else {
            Some(self.selected.unwrap_or_default().saturating_sub(1))
        };
    }
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Play,
    Next,
    Open,
}

enum Command {
    Edit(String),
    Dismiss,
    Pick(Arc<Rows>, usize, How),
}

trait Target: 'static {
    fn input(&mut self) -> &mut Input;
    fn issue(&mut self, command: Command);
    /// What a press on a row of this list asks for.
    fn pick(&mut self, revision: u64, i: usize, how: How) {
        let input = self.input();
        if input.revision == revision {
            let rows = input.rows.clone();
            self.issue(Command::Pick(rows, i, how));
        }
    }
}

/// What the box says of itself besides the answers.
fn playing(s: &State) -> Option<view::Playing> {
    let track = s.current()?;
    Some(view::Playing {
        title: track.display_title().into_owned(),
        artist: track
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        on: s.player.as_ref().is_some_and(|p| p.playing),
    })
}

/// The colours of the box, and of its foot.
fn colours(s: &mut State) -> (Tone, rune::Color) {
    let tone = Tone::flat(&s.theme.for_overlay());
    let song = s.current().is_some().then(|| mini::song_ground(s));
    (tone, view::foot_colour(song))
}

/// Read what this account picked last. Later picks are kept in memory too, so
/// this happens once.
fn read(s: &mut State) {
    if std::mem::replace(&mut s.quick.read, true) {
        return;
    }
    if let Some((cache, key)) = crate::home::storage(s, &s.source()) {
        let kept: Vec<(HomeItem, String)> =
            cache.load(&key, LibraryList::Picked).unwrap_or_default();
        s.quick.recent = kept
            .into_iter()
            .take(RESULTS)
            .map(|(item, subtitle)| SuggestedResult { item, subtitle })
            .collect();
    }
}

fn keep(s: &State) {
    let Some((cache, key)) = crate::home::storage(s, &s.source()) else {
        return;
    };
    let recent: Vec<_> = s
        .quick
        .recent
        .iter()
        .map(|r| (r.item.clone(), r.subtitle.clone()))
        .collect();
    task::write_in_order(move || {
        if let Err(e) = cache.save(&key, LibraryList::Picked, &recent) {
            log::warn!("saving Quick search picks: {}", e.kind());
        }
    });
}

fn begin(s: &mut State) {
    read(s);
    s.quick.opening = s.quick.opening.wrapping_add(1);
    s.quick.session = Some(Session {
        source: s.source(),
        query: String::new(),
        suggester: Suggester::default(),
        generation: 0,
        timer: None,
        request: None,
        rows: Arc::new(Rows::recent(&s.quick.recent)),
        picks: picks::Batch::default(),
    });
}

fn current(s: &State, opening: u64) -> bool {
    s.quick.opening == opening
        && !account::pending(s)
        && s.quick.session.as_ref().is_some_and(|session| {
            Arc::ptr_eq(&session.source, &s.source()) && menus::current(s, &session.source)
        })
}

fn close(s: &mut State, restore_focus: bool) {
    if s.quick.session.take().is_none() {
        return;
    }
    #[cfg(not(feature = "probe"))]
    live::close(s, restore_focus);
    #[cfg(feature = "probe")]
    {
        let _ = restore_focus;
        s.quick.input = Input::default();
        if matches!(s.preview, Some(crate::probe::Preview::QuickSearch)) {
            s.preview = None;
        }
    }
}

pub(crate) fn reset(s: &mut State) {
    close(s, false);
    s.quick.plays.clear();
    s.quick.recent.clear();
    s.quick.read = false;
}

fn show_main(s: &mut State) {
    close(s, false);
    #[cfg(not(feature = "probe"))]
    crate::desktop::show(s);
}

fn apply(s: &mut State, opening: u64, command: Command) {
    if !current(s, opening) {
        return;
    }
    match command {
        Command::Dismiss => close(s, true),
        Command::Edit(text) => edited(s, text),
        Command::Pick(rows, i, how) => {
            if s.quick
                .session
                .as_ref()
                .is_some_and(|session| Arc::ptr_eq(&rows, &session.rows))
            {
                pick(s, rows, i, how);
            }
        }
    }
}

fn publish(s: &mut State, rows: Rows) {
    let Some(session) = &mut s.quick.session else {
        return;
    };
    session.rows = Arc::new(rows);
    #[cfg(feature = "probe")]
    s.quick.input.replace(session.rows.clone());
}

fn edited(s: &mut State, text: String) {
    let Some(session) = &mut s.quick.session else {
        return;
    };
    let query = text.trim();
    if query == session.query {
        return;
    }
    let retain = session.rows.status == Status::Results && query.starts_with(&session.query);
    query.clone_into(&mut session.query);
    if query.is_empty() || classify(query) != Query::Music {
        session.cancel();
        session.suggester.close();
        let rows = if query.is_empty() {
            Rows::recent(&s.quick.recent)
        } else {
            Rows::submit(query, Status::Submit)
        };
        publish(s, rows);
        return;
    }
    let next = session.suggester.edited(query);
    if !retain {
        publish(
            s,
            Rows {
                status: Status::Waiting,
                ..Default::default()
            },
        );
    }
    act(s, next);
}

fn schedule(s: &mut State, delay: Duration) {
    let post = s.post();
    let opening = s.quick.opening;
    let Some(session) = &mut s.quick.session else {
        return;
    };
    session.cancel();
    let generation = session.generation;
    session.timer = Some(s.transport.runtime.spawn(async move {
        tokio::time::sleep(delay).await;
        post.send(move |s| {
            if current(s, opening)
                && let Some(session) = &mut s.quick.session
                && session.generation == generation
            {
                let next = session.suggester.due();
                act(s, next);
            }
        });
    }));
}

fn act(s: &mut State, next: Next) {
    let Some(session) = &s.quick.session else {
        return;
    };
    match next {
        Next::Wait => {}
        Next::Hide => {
            let rows = Rows::submit(&session.query, Status::Submit);
            publish(s, rows);
        }
        Next::Show(rows) => {
            let rows = Rows::answer(rows, &session.query);
            publish(s, rows);
        }
        Next::Pause => schedule(s, PAUSE),
        Next::Fetch { ask, query } => {
            schedule(s, INTERVAL);
            let opening = s.quick.opening;
            let source = s.source();
            let post = s.post();
            let Some(session) = &mut s.quick.session else {
                return;
            };
            let generation = session.generation;
            session.request = Some(s.transport.runtime.spawn(async move {
                let result = source.search_suggestions(&query).await;
                post.send(move |s| {
                    if !current(s, opening) {
                        return;
                    }
                    let Some(session) = &mut s.quick.session else {
                        return;
                    };
                    if session.generation != generation {
                        return;
                    }
                    match result {
                        Ok(rows) => {
                            if let Some(rows) = session.suggester.answered(ask, &query, rows) {
                                act(s, Next::Show(rows));
                            }
                        }
                        Err(_) if session.query == query => {
                            publish(
                                s,
                                Rows {
                                    status: Status::Offline,
                                    ..Default::default()
                                },
                            );
                        }
                        Err(_) => {}
                    }
                });
            }));
        }
    }
}

fn pick(s: &mut State, rows: Arc<Rows>, index: usize, how: How) {
    let music = &rows.music;
    let Some(result) = music.results.get(index) else {
        if let Some(query) = music.queries.get(index - music.results.len()) {
            show_main(s);
            search::search(s, query.text.clone());
        }
        return;
    };
    if how != How::Open && s.following() {
        show_main(s);
        crate::rooms::blocked_pick(s);
        return;
    }
    let recent = &mut s.quick.recent;
    recent.retain(|r| id(&r.item) != id(&result.item));
    recent.insert(0, result.clone());
    recent.truncate(RESULTS);
    keep(s);
    match how {
        How::Open => {
            show_main(s);
            if let Some(page) = picks::page(&result.item) {
                browse::open_place(s, page);
            } else if let HomeItem::Track(track) = &result.item {
                // Standalone videos have no album. The normal link handler
                // opens a single-track result and rejects malformed IDs.
                search::search(s, featherplay_controller::link::track_link(&track.id));
            }
        }
        How::Play => {
            close(s, true);
            play_item(s, &result.item);
        }
        How::Next => {
            let follows = picks::next(s, &result.item);
            let tag = if follows {
                /* tr */
                "Plays after it"
            } else {
                /* tr */
                "Plays next"
            };
            #[cfg(feature = "probe")]
            {
                s.quick.input.tags[index] = Some(tag);
            }
            #[cfg(not(feature = "probe"))]
            live::tag(s, rows, index, tag);
        }
    }
}

fn id(item: &HomeItem) -> (u8, &str) {
    match item {
        HomeItem::Track(t) => (0, &t.id.0),
        HomeItem::Album(a) => (1, &a.id.0),
        HomeItem::Artist(a) => (2, &a.id.0),
        HomeItem::Playlist(p) => (3, &p.id.0),
    }
}

#[cfg(feature = "probe")]
impl Target for State {
    fn input(&mut self) -> &mut Input {
        &mut self.quick.input
    }
    fn issue(&mut self, command: Command) {
        apply(self, self.quick.opening, command);
    }
}

#[cfg(feature = "probe")]
pub(crate) fn start_preview(s: &mut State) {
    begin(s);
    if let Some(session) = &s.quick.session {
        s.quick.input.replace(session.rows.clone());
    }
}

/// The probe moves the box on its own frames.
#[cfg(feature = "probe")]
pub(crate) fn poll(s: &mut State, tx: &mut rune::Tx) -> bool {
    if s.quick.session.is_none() {
        return false;
    }
    let (_, foot) = colours(s);
    s.quick.input.tell(tx);
    let still = !s.settings.reduce_motion.motion(!s.wheel.reduced.get());
    let open = !s.quick.leaves;
    let input = &mut s.quick.input;
    let at = input.pick_at();
    input.moves.poll(&at, foot, open, still, tx)
}

#[cfg(feature = "probe")]
pub(crate) fn preview(s: &State, width: f32) -> rune::El {
    let theme = s.theme.for_overlay();
    let tone = Tone::flat(&theme);
    let song = s.current().map(|_| mini::ground(s));
    let playing = playing(s);
    let shown = view::Shown {
        theme: &theme,
        tone: &tone,
        foot: view::foot_colour(song),
        playing: playing.as_ref(),
        guest: s.following(),
        width: width.min(WIDTH),
        glass: s.desk,
        still: !s.settings.reduce_motion.motion(!s.wheel.reduced.get()),
    };
    view::render::<State>(
        &s.quick.input,
        &shown,
        |look, _, item, side| match item {
            HomeItem::Track(t) => s.cover(t, side),
            HomeItem::Album(a) => s.image(a.thumbnail.as_deref(), side),
            HomeItem::Playlist(p) => s.image(p.thumbnail.as_deref(), side),
            HomeItem::Artist(a) if a.thumbnail.is_none() => view::initials(look, &a.name, side),
            HomeItem::Artist(a) => s.image(a.thumbnail.as_deref(), side).radius(side * 0.5),
        },
        s.current().map(|t| s.cover(t, 34.)),
    )
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use crate::Page;
    use rune::{Env, Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};
    use std::time::Instant;

    fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
        let event = KeyEvent { key, mods };
        rt.key(event.clone());
        rt.key_up(event);
        rt.frame(1. / 60.);
    }

    #[test]
    fn quick_keys_play_next_then_open_the_selected_artists_page() {
        let _scope = HeadlessScopeGuard::enter();
        let state = crate::probe::start("quick-search", true).unwrap();
        let mut rt = crate::shell::app(state).headless_runtime((1100., 700.), Env::new(true, 1.));
        rt.frame(0.);
        rt.frame(1. / 60.);
        assert_eq!(rt.presented_focus_key(), Some("quick-input"));
        let counted = |rt: &mut Runtime<State>| {
            let lines = rt.take_announcements().into_iter().map(|(line, _)| line);
            let lines = lines.filter(|line| line.contains("result"));
            lines.collect::<Vec<_>>()
        };
        for letter in ["j", "o", "s", "h"] {
            press(&mut rt, Key::Text(letter.into()), Mods::NONE);
        }
        let mut lines = counted(&mut rt);
        assert!(lines.is_empty());
        let deadline = Instant::now() + Duration::from_secs(10);
        // The first letters may have an answer already.
        while rt.state.quick.input.asked.is_some() {
            assert!(
                Instant::now() < deadline,
                "No suggestions for the demo artist"
            );
            std::thread::park_timeout(Duration::from_millis(5));
            rt.frame(1. / 60.);
        }
        assert!(rt.state.quick.input.rows.status == Status::Results);
        let input = &rt.state.quick.input;
        assert_eq!(input.selected, Some(0));
        assert!(matches!(
            input.rows.music.results[0].item,
            HomeItem::Artist(_)
        ));
        assert!(!input.rows.music.queries.is_empty());
        let count = input.rows.count();
        // Once the typing rests, and only once.
        for _ in 0..4 {
            lines.extend(counted(&mut rt));
            rt.frame(1.);
        }
        assert_eq!(lines, [format!("{count} results")]);
        press(&mut rt, Key::Down, Mods::NONE);
        // The field keeps the focus and says which row is chosen.
        let tree = rt.accessibility_tree();
        let field = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some("quick-input"));
        let chosen = field.unwrap().1.active_descendant().unwrap();
        let row = tree.nodes.iter().find(|(id, _)| *id == chosen).unwrap();
        let revision = rt.state.quick.input.revision;
        assert_eq!(
            row.1.author_id(),
            Some(format!("quick-{revision}-1").as_str())
        );
        press(&mut rt, Key::Enter, Mods::SHIFT);
        assert_eq!(rt.state.quick.input.tags[1], Some("Plays next"));
        let input = &mut rt.state.quick.input;
        input.replace(input.rows.clone());
        assert_eq!(input.edit.text, "josh");
        assert_eq!(input.selected, Some(1));
        assert_eq!(input.tags[1], Some("Plays next"));
        press(&mut rt, Key::Enter, Mods::SHIFT);
        assert_eq!(rt.state.quick.input.tags[1], Some("Plays after it"));
        press(&mut rt, Key::Up, Mods::NONE);
        press(&mut rt, Key::Enter, Mods::CTRL);
        assert!(rt.state.quick.session.is_none());
        assert_eq!(rt.state.page, Page::List);
        assert_eq!(rt.state.quick.recent.len(), 2);
    }

    #[test]
    fn blocked_guest_picks_close_quick_search_without_leaving_the_page() {
        use featherplay_controller::controller::{TogetherPhase, UiEvent};
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-quick-search", true).unwrap();
        let Source::Fixtures(f) = s.source().as_ref().clone() else {
            panic!()
        };
        let page = s.page;
        let actions = s.transport.capture_actions();
        s.event(UiEvent::Together(Some(crate::rooms::tests::room(
            false,
            TogetherPhase::Open,
        ))));
        let mut rt = crate::shell::app(s).headless_runtime((1100., 700.), Env::new(true, 1.));
        for mods in [Mods::NONE, Mods::SHIFT] {
            rt.update(|s, _| {
                if s.quick.session.is_none() {
                    s.preview = Some(crate::probe::Preview::QuickSearch);
                    start_preview(s);
                }
                publish(
                    s,
                    Rows::answer(f.search_suggestions("josh").unwrap(), "josh"),
                );
            });
            rt.frame(0.);
            rt.frame(1. / 60.);
            press(&mut rt, Key::Down, Mods::NONE);
            press(&mut rt, Key::Enter, mods);
            assert!(rt.state.quick.session.is_none());
            assert_eq!(
                rt.state.page, page,
                "blocked Quick Search pick navigated away"
            );
            assert!(rt.find("room-details").is_some());
            assert!(rt.state.quick.recent.is_empty() && actions.is_empty());
            rt.click("dismiss-notice");
        }
    }

    #[test]
    fn ctrl_enter_without_an_album_shows_the_track_without_playing_it() {
        let mut s = crate::probe::start("quick-search", true).unwrap();
        let Source::Fixtures(f) = s.source().as_ref().clone() else {
            panic!()
        };
        let mut music = f.search_suggestions("josh").unwrap();
        let HomeItem::Track(t) = &mut music.results[1].item else {
            panic!()
        };
        t.album = None;
        t.id.0 = "UjiL0RxrDAI".into();
        let link = featherplay_controller::link::track_link(&t.id);
        publish(&mut s, Rows::answer(music, "josh"));
        let rows = s.quick.input.rows.clone();
        s.issue(Command::Pick(rows, 1, How::Open));
        assert_eq!(s.page, Page::Search);
        assert_eq!(browse::query(&s), Some(link.as_str()));
        assert!(s.current().is_none());
    }

    #[test]
    fn reopening_discards_old_presses_and_account_reset_forgets_recent_picks() {
        let mut s = crate::probe::start("quick-search", true).unwrap();
        let Source::Fixtures(f) = s.source().as_ref().clone() else {
            panic!()
        };
        let opening = s.quick.opening;
        publish(
            &mut s,
            Rows::answer(f.search_suggestions("josh").unwrap(), "josh"),
        );
        let rows = s.quick.input.rows.clone();
        apply(&mut s, opening, Command::Pick(rows.clone(), 1, How::Play));
        assert!(s.quick.session.is_none());
        start_preview(&mut s);
        assert_eq!(s.quick.input.selected, None);
        assert_eq!(s.quick.input.rows.count(), 1);
        apply(&mut s, opening, Command::Dismiss);
        let reopened = s.quick.opening;
        apply(&mut s, reopened, Command::Pick(rows, 0, How::Open));
        assert!(s.quick.session.is_some());
        edited(&mut s, "token=private".into());
        let session = s.quick.session.as_ref().unwrap();
        assert!(session.timer.is_none() && session.request.is_none());
        assert!(session.rows.status == Status::Submit);
        reset(&mut s);
        assert!(s.quick.session.is_none() && s.quick.recent.is_empty());
        assert!(!current(&s, reopened));
    }
}
