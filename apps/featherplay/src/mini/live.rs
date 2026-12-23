use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_core::i18n;
use rune::{
    Align, AppHandle, Availability, Cx, DisplayTarget, El, KeyPolicy, LayoutHandler, OverlayHandle,
    OverlayInput, OverlayOptions, OverlaySpec, ScreenEdge, Tx, WakeKey, el,
};

use super::cover::{self, Picture};
use super::moves::Moves;
#[cfg(windows)]
use super::place::nearest;
use super::place::{Hang, under};
use super::{COMPACT, Command, EXPANDED, Frame, Target, fits};
use super::{close, expanded, is_open, panel_key, take_tone};
use crate::appearance::zoom;
use crate::ui::small::Clock;
use crate::{Post, State, art};

#[cfg(windows)]
mod taskbar;

#[derive(Default)]
pub(super) struct Host {
    handle: Option<OverlayHandle<Panel>>,
    shown: Option<Arc<Displayed>>,
    backdrop: rune::WindowBackdrop,
    opening: u64,
    /// The screen that it is on, and its room, in points.
    screen: Option<(DisplayTarget, (f32, f32))>,
    /// Where it hangs there, from its opening until it closes.
    hang: Option<Hang>,
    /// It has room for the words, and keeps it until they are gone.
    tall: bool,
    /// What the window was last given: what this screen leaves of the listener's
    /// zoom, and its size before that.
    zoom: f32,
    size: (f32, f32),
    /// It has come to rest somewhere, and the screens have changed.
    dropped: bool,
    changed: bool,
    /// It was open when it had to let go of the graphics device.
    returns: bool,
}

impl Host {
    fn refused(&self) -> bool {
        let handle = self.handle.as_ref().filter(|_| self.shown.is_some());
        handle.is_some_and(|handle| handle.availability() == Availability::Unavailable)
    }

    /// Have room for the words, or for the player alone. Whether they go under
    /// the player: away from the edge of the screen that is nearest, so that Play
    /// stays where it is.
    fn place(&mut self, words: bool, zoom: f32, opening: bool) -> bool {
        self.tall = words || self.tall && !opening;
        let size = if self.tall { EXPANDED } else { COMPACT };
        let other = (fits(self.room(), zoom, size), size) != (self.zoom, self.size);
        let dropped = std::mem::take(&mut self.dropped) || other;
        let changed = std::mem::take(&mut self.changed);
        if self.hang.is_none() {
            self.screen = opens_on();
        } else if !opening && (dropped || changed && !self.measure()) {
            // On a screen that only changed it stays as near to its edge.
            self.find();
        }
        let room = self.room();
        let hang = self.hang.get_or_insert_with(|| Hang::new(edge()));
        if (dropped || changed || opening)
            && let Some(handle) = &self.handle
        {
            let display = (self.screen.as_ref())
                .map_or(DisplayTarget::UnderPointer, |(display, _)| display.clone());
            let (zoom, place) = hang.fit(room, zoom, size);
            (self.zoom, self.size) = (zoom, size);
            #[cfg(windows)]
            {
                handle.set_display(display);
                handle.set_placement(Some(place));
            }
            #[cfg(not(windows))]
            let _ = (display, place);
            handle.resize((size.0 * zoom, size.1 * zoom));
        }
        hang.top
    }

    /// The room of its screen, without an end where that isn't known.
    fn room(&self) -> (f32, f32) {
        let known = self.screen.as_ref().map(|(_, room)| *room);
        known.unwrap_or((f32::INFINITY, f32::INFINITY))
    }

    /// Take in where the window is now, at the size that it still has.
    #[cfg(windows)]
    fn find(&mut self) {
        let (Some(handle), Some(hang)) = (&self.handle, &mut self.hang) else {
            return;
        };
        let mut screens = crate::appearance::screens(handle);
        let areas: Vec<_> = screens.iter().map(|(_, area)| *area).collect();
        let size = (self.size.0 * self.zoom, self.size.1 * self.zoom);
        if let Some((i, gaps)) = nearest(&areas, size) {
            hang.find(gaps, self.size != EXPANDED);
            let (display, [start, end]) = screens.swap_remove(i);
            self.screen = Some((display, (end.0 - start.0, end.1 - start.1)));
        }
    }

    /// Elsewhere a window can't tell where it is.
    #[cfg(not(windows))]
    fn find(&mut self) {
        self.measure();
    }

    /// Take the room of its screen again. Whether that is still there.
    fn measure(&mut self) -> bool {
        let Some((DisplayTarget::Id(id), room)) = &mut self.screen else {
            return false;
        };
        let displays = rune::displays();
        let now = displays.iter().find(|d| d.id.as_ref() == Some(&*id));
        now.is_some_and(|now| {
            *room = super::place::room(now);
            true
        })
    }
}

/// The screen that the pointer is on. Where that can't be known Rune chooses it,
/// and only a single one is sure.
fn opens_on() -> Option<(DisplayTarget, (f32, f32))> {
    let displays = rune::displays();
    let pointer = featherplay_platform::window::pointer();
    let on = pointer.and_then(|at| under(at, &displays));
    let on = on.or(match &displays[..] {
        [only] => Some(only),
        _ => None,
    })?;
    let id = on.id.clone();
    let target = id.map_or(DisplayTarget::UnderPointer, DisplayTarget::Id);
    Some((target, super::place::room(on)))
}

fn edge() -> ScreenEdge {
    #[cfg(windows)]
    let edge = taskbar::edge();
    #[cfg(not(windows))]
    let edge = ScreenEdge::Bottom;
    edge
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.close();
        }
    }
}

struct Displayed {
    frame: Frame,
    picture: Picture,
    language: &'static str,
    opening: u64,
    zoom: f32,
    /// The window has room for the words.
    tall: bool,
    /// When the frame's position was read.
    at: Instant,
}

impl Displayed {
    fn clock(&self) -> Clock {
        Clock {
            ms: self.frame.position as f64,
            since: 0.,
            speed: self.frame.speed,
        }
    }

    /// Where the window's own clock is now.
    fn position(&self) -> f64 {
        self.clock().at(self.at.elapsed().as_secs_f64())
    }

    /// Whether the window shows all of this already, and at the right time.
    fn shows(&self, s: &State, frame: &Frame, picture: &Picture, language: &str) -> bool {
        let old = &self.frame;
        let host = &s.mini.host;
        Arc::ptr_eq(&frame.source, &old.source)
            && (self.position() - s.position_ms as f64).abs() < DRIFT
            && (&frame.track, &frame.lands) == (&old.track, &old.lands)
            && (frame.playing, frame.speed, frame.reduced) == (old.playing, old.speed, old.reduced)
            && (frame.pinned, frame.offered, frame.below) == (old.pinned, old.offered, old.below)
            && (&frame.why, frame.volume) == (&old.why, old.volume)
            && frame.stage == old.stage
            && frame.tone == old.tone
            && frame.look.ink == old.look.ink
            && frame.look.solid == old.look.solid
            && frame.theme.high_contrast == old.theme.high_contrast
            && language == self.language
            && (self.zoom, self.tall) == (host.zoom, host.tall)
            && picture.same(&self.picture)
    }
}

/// The window's clock may be this far off, in milliseconds.
const DRIFT: f64 = 40.;
/// It has been dropped when it has not moved for so long, in seconds.
const STANDS: f64 = 0.4;
const DROPPED: WakeKey = WakeKey::new(u64::from_be_bytes(*b"minidrop"));
/// The window fades out in this time, as at `speed::CLOSE`.
const LEAVES: Duration = Duration::from_millis(157);

struct Panel {
    app: AppHandle<State>,
    post: Post,
    shown: Option<Arc<Displayed>>,
    moves: Moves,
    /// It goes away, and may be asked back on the way.
    leaves: bool,
    /// It has told that the words are gone.
    folded: bool,
    /// Where it was when it last moved, and when it has come to rest.
    at: [f32; 2],
    rests: Option<f64>,
    #[cfg(windows)]
    watch: Option<taskbar::Watch>,
}

fn dismiss(post: &Post, opening: u64) {
    post.send(move |s: &mut State| {
        if is_open(s) && !s.mini.pinned && s.mini.host.opening == opening {
            s.mini.dismissed = Some(Instant::now());
            close(s);
        }
    });
}

impl Target for Panel {
    fn issue(&mut self, command: Command) {
        let Some(shown) = self.shown.clone() else {
            return;
        };
        self.post.send(move |s: &mut State| {
            if !is_open(s) || s.mini.host.opening != shown.opening {
                return;
            }
            shown.frame.apply_posted(s, command);
        });
    }

    fn moves(&mut self) -> &mut Moves {
        &mut self.moves
    }
}

/// The window moves in a loop of the system's own, which takes the end of the
/// drag. So it is dropped when it has stood still for a moment.
fn moved(panel: &mut Panel, [x, y, ..]: [f32; 4], tx: &mut Tx) {
    tx.live_only();
    if std::mem::replace(&mut panel.at, [x, y]) != [x, y] {
        let due = tx.clock() + STANDS;
        panel.rests = Some(due);
        tx.wake_at_key(DROPPED, due);
    }
}

/// Ask again what fits where the window is.
fn asks(post: &Post, why: fn(&mut Host) -> &mut bool) {
    post.send(move |s: &mut State| {
        if is_open(s) {
            *why(&mut s.mini.host) = true;
            tick(s);
        }
    });
}

impl Panel {
    fn new(app: AppHandle<State>, post: Post) -> Self {
        Self {
            app,
            post,
            shown: None,
            moves: Moves::default(),
            leaves: false,
            folded: false,
            at: [0.; 2],
            rests: None,
            #[cfg(windows)]
            watch: None,
        }
    }

    fn step(&mut self, tx: &mut Tx) -> bool {
        if self.rests.is_some_and(|due| tx.clock() >= due) {
            self.rests = None;
            asks(&self.post, |host| &mut host.dropped);
        }
        let Some(shown) = self.shown.clone() else {
            return false;
        };
        let dirty = (self.moves).poll(&shown.frame, &shown.picture, !self.leaves, tx);
        if shown.tall && !self.moves.roomy() && !std::mem::replace(&mut self.folded, true) {
            let opening = shown.opening;
            self.post.send(move |s: &mut State| {
                if is_open(s) && s.mini.host.opening == opening && !expanded(s) {
                    s.mini.host.tall = false;
                    tick(s);
                }
            });
        }
        dirty
    }
}

fn overlay(panel: &Panel, cx: &mut Cx<Panel>) -> El {
    let Some(shown) = &panel.shown else {
        return el();
    };
    let frame = &shown.frame;
    cx.zoom(shown.zoom);
    cx.reduced_motion(frame.reduced);
    let draw = |picture: &Picture| match picture {
        Picture::Pixels(_, pixels) => el().size(cover::SIDE, cover::SIDE).pixels(pixels),
        Picture::None | Picture::Waits => el(),
    };
    let glass = crate::frosted::active(cx, &frame.theme);
    let now = shown.position() as u64;
    let high = cx.window_size().1;
    let view = frame
        .render::<Panel>(&panel.moves, &draw, now, glass, high)
        .on_screen_layout_handler(LayoutHandler::new(moved));
    crate::ui::motion::still(view)
}

pub(crate) fn attach(s: &mut State, handle: AppHandle<State>) {
    let host = &mut s.mini.host;
    // A renderer change leaves a pinned one where it is, a lost device any.
    if !s.mini.pinned && !host.returns {
        host.hang = None;
    }
    host.find();
    if let Some(old) = host.handle.take() {
        old.close();
        host.shown = None;
    }
    host.backdrop = rune::WindowBackdrop::None;
    let post = s.post();
    let app = handle.clone();
    let renderer = s.overlay_renderer();
    s.mini.host.handle = Some(handle.overlay(move || {
        let spec = OverlaySpec::new("featherplay mini player", COMPACT, overlay)
            .renderer(renderer)
            .edge(ScreenEdge::Bottom)
            .align(Align::End)
            .margin(8.)
            .inset(8.)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                keys: KeyPolicy::OnDemand,
                input: OverlayInput::All,
                ..Default::default()
            })
            .release_gpu_when_hidden()
            .on_focus(|panel, focused, _| {
                if focused {
                    #[cfg(windows)]
                    {
                        panel.watch = None;
                    }
                } else if let Some(shown) = &panel.shown {
                    dismiss(&panel.post, shown.opening);
                }
            })
            .on_key(panel_key::<Panel>)
            .on_displays(|panel, _, _, _| asks(&panel.post, |host| &mut host.changed))
            .poll(|panel, _clock, tx| {
                #[cfg(windows)]
                taskbar::poll(panel, _clock, tx);
                panel.step(tx)
            })
            .on_availability(|panel, status, _| {
                if status == Availability::Unavailable {
                    // Rune reports transitions only. Recreate the failed host
                    // so another click can retry after a compositor change.
                    let app = panel.app.clone();
                    panel.post.send(move |s: &mut State| {
                        if s.mini.host.refused() {
                            crate::renderer::refused(s, &app);
                        }
                    });
                }
            });
        (spec, Panel::new(app, post))
    }));
    tick(s);
}

/// Close it at once if it couldn't be shown, or in any case with `all`. It is
/// still open for the listener.
pub(crate) fn release(s: &mut State, all: bool) {
    let host = &mut s.mini.host;
    if !all && !host.refused() {
        return;
    }
    host.find();
    if let Some(handle) = host.handle.take() {
        handle.close();
        host.returns = host.shown.take().is_some();
        // The window that goes loses the focus, which must not dismiss the next.
        host.opening = host.opening.wrapping_add(1);
    }
}

pub(crate) fn restore(s: &mut State, handle: &AppHandle<State>, show: bool) {
    if s.mini.host.handle.is_some() {
        return;
    }
    if !show && s.mini.host.returns {
        let pinned = s.mini.pinned;
        close(s);
        s.notice(s.tr("The mini player is unavailable on this desktop."));
        if !pinned {
            // It was asked for just now, so there is something to see.
            let show = featherplay_integrations::UiCommand::Show;
            let _ = s.transport.commands.send(show);
        }
    }
    attach(s, handle.clone());
}

pub(super) fn hide(s: &mut State) {
    let host = &mut s.mini.host;
    host.shown = None;
    host.hang = None;
    host.returns = false;
    if let Some(handle) = &host.handle {
        // What is in it fades and sinks with it, and turns round if the window
        // is asked back before it is gone.
        handle.update_if(|panel, tx| {
            #[cfg(windows)]
            {
                panel.watch = None;
            }
            panel.leaves = true;
            tx.request_poll();
            false
        });
        handle.fade_out(LEAVES);
        let opening = host.opening;
        handle.after_hidden(move |panel, tx| {
            if panel
                .shown
                .as_ref()
                .is_some_and(|shown| shown.opening == opening)
            {
                panel.shown = None;
                panel.moves.page.sleep(tx);
                panel.moves = Moves::default();
            }
        });
    }
    let _ = art::mini_pixels(s, false);
}

pub(crate) fn tick(s: &mut State) {
    if !is_open(s) || s.mini.host.handle.is_none() {
        return;
    }
    let backdrop = crate::frosted::overlay(s);
    if backdrop != s.mini.host.backdrop
        && let Some(handle) = &s.mini.host.handle
    {
        handle.set_window_backdrop(backdrop);
        s.mini.host.backdrop = backdrop;
    }
    let pixels = art::mini_pixels(s, true);
    take_tone(s);
    let previous = s.mini.host.shown.as_deref();
    let mut frame = Frame::new(s, previous.map(|d| &d.frame));
    let picture = match (s.current().and_then(art::track_url), pixels) {
        (Some(url), Some(pixels)) => Picture::Pixels(url.as_ref().into(), pixels),
        // Only a request on its way holds the last one for a moment.
        _ if art::mini_pending(s) => Picture::Waits,
        _ => Picture::None,
    };
    let language = i18n::selected();
    let opening = previous.is_none();
    let zoom = zoom(s);
    frame.below = s.mini.host.place(frame.stage.is_some(), zoom, opening);
    let previous = s.mini.host.shown.as_deref();
    if previous.is_some_and(|old| old.shows(s, &frame, &picture, language)) {
        return;
    }
    let host = &mut s.mini.host;
    let Some(handle) = &host.handle else { return };
    // Rebuilding a pinned panel after a renderer change must leave focus
    // with the settings window and skip the taskbar dismissal watcher.
    // So must one that comes back after the graphics device was lost.
    let returns = std::mem::take(&mut host.returns);
    let watch = opening && !frame.pinned;
    let take_keys = watch && !returns;
    if opening {
        host.opening = host.opening.wrapping_add(1);
    }
    let shown = Arc::new(Displayed {
        frame,
        picture,
        language,
        opening: host.opening,
        zoom: host.zoom,
        tall: host.tall,
        at: Instant::now(),
    });
    host.shown = Some(shown.clone());
    handle.update(move |panel, tx| {
        #[cfg(windows)]
        if watch {
            panel.watch = None;
            panel.watch = Some(taskbar::Watch::start(&panel.post, shown.opening, tx));
        } else if shown.frame.pinned {
            panel.watch = None;
        }
        panel.leaves = false;
        panel.folded = false;
        if returns {
            panel.moves.stand(tx);
        } else if opening {
            panel.moves.begin();
        }
        if shown.frame.why.is_some() {
            panel.moves.seek.let_go();
        }
        panel.moves.clock = Clock {
            since: tx.clock() - shown.at.elapsed().as_secs_f64(),
            ..shown.clock()
        };
        panel.shown = Some(shown);
        tx.request_poll();
    });
    if opening {
        handle.show();
        if take_keys {
            handle.request_keys();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{state, transport::Transport};

    /// All that the main window asks of this one is recorded, and it moves as it
    /// does on a screen.
    #[test]
    fn it_is_as_high_as_the_player_again_once_the_words_are_gone() {
        for (percent, room, heights, zooms) in [
            (100, (1920., 1032.), [202., 402., 202.], [1.; 3]),
            (
                150,
                (1920., 516.),
                [303., 500., 303.],
                [1.5, 500. / EXPANDED.1, 1.5],
            ),
        ] {
            let mut s = State::new(Transport::stalled(), state::bridge().1);
            s.settings.zoom = percent;
            (s.settings.lyrics, s.settings.mini_lyrics) = (true, false);
            (s.mini.open, s.mini.pinned) = (true, true);
            let (window, handle) = OverlayHandle::pending();
            let host = &mut s.mini.host;
            host.handle = Some(handle);
            host.hang = Some(Hang::new(ScreenEdge::Bottom));
            host.screen = Some((DisplayTarget::UnderPointer, room));
            let app = rune::AppSpec::without_init("test", COMPACT, |_: &State, _: &mut _| el());
            let panel = Panel::new(rune::App::new(app).handle(), s.post());
            let mut spec = rune::AppSpec::without_init("mini", COMPACT, overlay);
            spec.poll = Some(|panel, _, tx| panel.step(tx));
            let mut rt = rune::App::new(spec)
                .with_state(panel)
                .headless_runtime(COMPACT, rune::Env::new(true, 1.));
            for (step, words) in [false, true, false].into_iter().enumerate() {
                s.settings.mini_lyrics = words;
                tick(&mut s);
                for _ in 0..120 {
                    let updates = window.updates.lock().unwrap().take();
                    rt.update(|panel, tx| {
                        for update in updates {
                            update(panel, tx);
                        }
                    });
                    rt.frame(1. / 60.);
                    s.take_posts();
                }
                let (_, high) = window.core.requests.lock().unwrap().size.unwrap();
                assert!((high - heights[step]).abs() < 0.01, "{high} at {step}");
                let shown = rt.state.shown.as_ref().unwrap();
                assert_eq!((shown.zoom, shown.tall), (zooms[step], words));
                let hang = s.mini.host.hang.unwrap();
                assert_eq!(hang, Hang::new(ScreenEdge::Bottom), "at {step}");
            }
        }
    }
}
