use std::borrow::Cow;
use std::sync::Arc;

use featherplay_core::i18n;
use featherplay_platform::window;
use featherplay_store::Settings;
use featherplay_ytm::HomeItem;
use rune::{
    AppHandle, Availability, Color, Cx, DisplayTarget, El, Key, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayOptions, OverlaySpec, Pixels, ScreenEdge, el,
};

use super::{
    Command, Input, RESULTS, Rows, Target, WIDTH, apply, begin, current, reset, show_main, view,
};
use crate::{Post, State, account, art, menus, ui::Theme};

#[derive(Default)]
pub(super) struct Overlay {
    app: Option<AppHandle<State>>,
    handle: Option<OverlayHandle<Panel>>,
    previous: Option<window::Handle>,
    images: [art::Overlay; RESULTS],
    shown: Option<Arc<Frame>>,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.close();
        }
    }
}

struct Frame {
    rows: Arc<Rows>,
    playing: String,
    theme: Theme,
    backdrop: rune::WindowBackdrop,
    language: &'static str,
    covers: [Option<Pixels>; RESULTS],
}

struct Panel {
    opening: u64,
    post: Post,
    frame: Arc<Frame>,
    input: Input,
    focused: bool,
    zoom: f32,
}

impl Target for Panel {
    fn input(&mut self) -> &mut Input {
        &mut self.input
    }
    fn issue(&mut self, command: Command) {
        let opening = self.opening;
        self.post.send(move |s| apply(s, opening, command));
    }
}

fn render(panel: &Panel, cx: &mut Cx<Panel>) -> El {
    cx.zoom(panel.zoom);
    let frame = &panel.frame;
    let panel = view::render::<Panel>(
        &panel.input,
        &frame.theme,
        &frame.playing,
        cx.window_size().0,
        |i, item| {
            let artist = matches!(item, HomeItem::Artist(_));
            let tile = el()
                .size(40., 40.)
                .fill(frame.theme.raised)
                .radius(if artist { 20. } else { 5. });
            if let Some(cover) = &frame.covers[i] {
                tile.pixels(cover)
            } else if let HomeItem::Artist(a) = item {
                let initials: String = a
                    .name
                    .split_whitespace()
                    .take(2)
                    .filter_map(|s| s.chars().next())
                    .collect();
                tile.center()
                    .child(crate::ui::title(&frame.theme, &initials, 14.))
            } else {
                tile
            }
        },
    )
    .fill(crate::frosted::popup(cx, &frame.theme, frame.theme.panel));
    crate::ui::motion::still(panel)
}

pub(crate) fn attach(s: &mut State, handle: AppHandle<State>) {
    s.quick.live.app = Some(handle);
}

/// Windows reports the foreground window's center. On other desktops the
/// pointer, or Rune's last known output on Wayland, chooses the display.
fn placement() -> (DisplayTarget, f32, f32) {
    if let Some((x, y)) = window::active_point()
        && let Some(display) = rune::displays().into_iter().find(|d| {
            (x.wrapping_sub(d.position.0) as u32) < d.size.0
                && (y.wrapping_sub(d.position.1) as u32) < d.size.1
        })
    {
        let (_, (width, height)) = display.work_area();
        let scale = display.scale as f32;
        let target = display
            .id
            .map_or(DisplayTarget::UnderPointer, DisplayTarget::Id);
        return (target, height as f32 / scale / 5., width as f32 / scale);
    }
    (DisplayTarget::UnderPointer, 96., f32::INFINITY)
}

pub(crate) fn pressed(s: &mut State, main_focused: bool) {
    if s.quick.session.is_some() {
        super::close(s, true);
        return;
    }
    if account::pending(s) || !menus::current(s, &s.source()) {
        reset(s);
        show_main(s);
        s.focus_search = true;
        return;
    }
    if main_focused {
        s.focus_search = true;
        return;
    }
    let Some(app) = s.quick.live.app.clone() else {
        show_main(s);
        s.focus_search = true;
        return;
    };
    s.quick.live.previous = window::foreground().map(|f| f.window);
    begin(s);
    // A renderer change can finish while Rune is dispatching queued input.
    // Keep this window and its native composition intact until dismissal.
    // Each opening independently chooses the latest requested renderer.
    let opening = s.quick.opening;
    let post = s.post();
    let zoom = f32::from(s.settings.zoom) / f32::from(Settings::ZOOM);
    let Some(frame) = frame(s) else { return };
    s.quick.live.shown = Some(frame.clone());
    let renderer = s.quick_renderer();
    let handle = app.overlay(move || {
        let (display, margin, max_width) = placement();
        let spec = OverlaySpec::new(
            "featherplay quick search",
            ((WIDTH * zoom).min(max_width), 0.),
            render,
        )
        .renderer(renderer)
        .window_backdrop(frame.backdrop)
        .edge(ScreenEdge::Top)
        .margin(margin)
        .fit_content_height()
        .options(OverlayOptions {
            display,
            keys: KeyPolicy::OnDemand,
            input: OverlayInput::All,
            ..Default::default()
        })
        .on_focus(|panel, focused, tx| {
            if focused {
                tx.focus("quick-input", false);
            } else if panel.focused {
                let opening = panel.opening;
                panel.post.send(move |s| {
                    if s.quick.opening == opening {
                        super::close(s, false);
                    }
                });
            }
            panel.focused = focused;
        })
        .on_key(|panel, event, _| {
            if event.key != Key::Escape || panel.input.edit.is_composing() {
                return false;
            }
            panel.issue(Command::Dismiss);
            true
        })
        .on_availability(|panel, status, _| {
            if status == Availability::Unavailable {
                let opening = panel.opening;
                panel.post.send(move |s| {
                    if current(s, opening) {
                        show_main(s);
                        s.focus_search = true;
                    }
                });
            }
        });
        let mut input = Input::default();
        input.replace(frame.rows.clone());
        (
            spec,
            Panel {
                opening,
                post,
                frame,
                input,
                focused: false,
                zoom,
            },
        )
    });
    handle.show();
    handle.request_keys();
    s.quick.live.handle = Some(handle);
}

pub(super) fn close(s: &mut State, restore_focus: bool) {
    let host = &mut s.quick.live;
    if let Some(previous) = host.previous.take()
        && restore_focus
    {
        window::bring_forward(previous);
    }
    if let Some(handle) = host.handle.take() {
        handle.close();
    }
    host.shown = None;
    for mut image in std::mem::take(&mut host.images) {
        image.pixels(s, None, 120);
    }
}

pub(super) fn tag(s: &State, rows: Arc<Rows>, index: usize, tag: &'static str) {
    if let Some(handle) = &s.quick.live.handle {
        handle.update(move |panel, _| {
            if Arc::ptr_eq(&panel.input.rows, &rows) {
                panel.input.tags[index] = Some(tag);
            }
        });
    }
}

fn colors(t: &Theme) -> [Color; 8] {
    [
        t.panel, t.raised, t.text, t.dim, t.accent, t.border, t.active, t.hover,
    ]
}

fn frame(s: &mut State) -> Option<Arc<Frame>> {
    let rows = s.quick.session.as_ref()?.rows.clone();
    let mut images = std::mem::take(&mut s.quick.live.images);
    let covers = std::array::from_fn(|i| {
        let url = rows.music.results.get(i).and_then(|r| match &r.item {
            HomeItem::Track(t) => art::track_url(t),
            HomeItem::Album(a) => a.thumbnail.as_deref().map(Cow::Borrowed),
            HomeItem::Artist(a) => a.thumbnail.as_deref().map(Cow::Borrowed),
            HomeItem::Playlist(p) => p.thumbnail.as_deref().map(Cow::Borrowed),
        });
        images[i].pixels(s, url.as_deref(), 120)
    });
    s.quick.live.images = images;
    let playing = s.current().map_or("", |t| t.title.as_str());
    let language = i18n::selected();
    let backdrop = crate::frosted::overlay(s);
    if let Some(old) = &s.quick.live.shown
        && Arc::ptr_eq(&rows, &old.rows)
        && playing == old.playing
        && language == old.language
        && backdrop == old.backdrop
        && colors(&old.theme) == colors(&s.theme)
        && old
            .covers
            .iter()
            .zip(&covers)
            .all(|(a, b)| a.as_ref().map(Pixels::signature) == b.as_ref().map(Pixels::signature))
    {
        return None;
    }
    Some(Arc::new(Frame {
        rows,
        playing: playing.into(),
        theme: s.theme.for_overlay(),
        backdrop,
        language,
        covers,
    }))
}

pub(crate) fn tick(s: &mut State) {
    s.quick
        .plays
        .retain(|play| play.wanted(&s.transport.catalog));
    if s.quick.session.is_none() {
        return;
    }
    if !current(s, s.quick.opening) {
        reset(s);
        return;
    }
    if let Some(frame) = frame(s)
        && let Some(handle) = &s.quick.live.handle
    {
        if s.quick
            .live
            .shown
            .as_ref()
            .is_none_or(|old| old.backdrop != frame.backdrop)
        {
            handle.set_window_backdrop(frame.backdrop);
        }
        s.quick.live.shown = Some(frame.clone());
        handle.update(move |panel, _| {
            panel.input.replace(frame.rows.clone());
            panel.frame = frame;
        });
    }
}
