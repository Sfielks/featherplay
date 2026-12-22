//! The main window keeps navigation, overlays and keyboard routing in one place.
mod rise;
mod sidebar;
pub(crate) use rise::{Rise, poll as poll_rise};
pub(crate) use sidebar::{Fade, Fold, Shift, Sidebar, poll as poll_sidebar};

use crate::scene::PANEL;
use crate::ui::size::{self, Class, FADE};
use crate::ui::{Icon, body, button, hit, icon_button, title};
use crate::{
    Page, State, account, browse, chrome, controls, desktop, home, lyrics, menus, mini,
    preferences, queue, rooms, search, stats, ui,
};
use featherplay_controller::controller::{AccountAction, Action, Change};
use featherplay_store::CloseAction;
use rune::{App, AppSpec, CloseResponse, Color, Cx, El, Key, KeyEvent, Tx, col, el, row};

pub(crate) fn app(state: State) -> App<State> {
    let spec = AppSpec::<State> {
        min_size: Some(size::least(state.settings.zoom)),
        fonts: ui::FONTS,
        families: ("Inter", "ui-monospace"),
        setup: Some(|s, wake| {
            let _ = s.waker.set(wake);
            (s.wake())();
        }),
        poll: Some(|s, _, tx| s.poll(tx)),
        on_key: Some(key),
        ..AppSpec::without_init("featherplay", (1280., 800.), view)
    };
    #[cfg(target_os = "linux")]
    let integrated = !state.settings.system_title_bar;
    let app = crate::wheel::configure(App::new(spec), state).on_close_request(close);
    #[cfg(target_os = "linux")]
    if integrated {
        return app.titlebar(rune::Titlebar::new(chrome::HEIGHT).own_frame(true));
    }
    app
}

fn close(s: &mut State, tx: &mut Tx) -> CloseResponse {
    if s.ready() && !s.quit && desktop::can_hide(s) {
        let action = s.settings.close_action;
        match action {
            CloseAction::Ask => {
                #[cfg(all(windows, not(feature = "probe")))]
                desktop::show_for_close(s);
                if !s.confirm_close {
                    s.remember_close = true;
                    s.confirm_close = true;
                    tx.focus_when_shown("quit", true);
                }
                return CloseResponse::Defer;
            }
            CloseAction::Tray if desktop::to_tray(s) => return CloseResponse::Defer,
            _ => {}
        }
    }
    CloseResponse::Close
}

// Focused buttons normally consume Space before the window handler. Handle
// it on their ancestor as well, leaving Enter, text edits and modals alone.
fn playback_space(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !matches!(&event.key, Key::Text(k) if k == " ")
        || !event.mods.is_empty()
        || tx.text_focused()
        || s.notice_hold.focus
        || tx.focused().is_some_and(|key| key.starts_with("picked-"))
        || s.confirm_close
        || menus::visible(s)
        || controls::busy(s)
        || account::pending(s)
    {
        return false;
    }
    if !tx.key_repeat() && s.current().is_some() {
        s.send(Action::Toggle);
    }
    true
}

pub(crate) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    s.scene.touched.set(true);
    if !tx.text_focused()
        && matches!(
            event.key,
            Key::Home | Key::End | Key::PageUp | Key::PageDown
        )
    {
        s.wheel.stop();
        if s.page == Page::Settings
            && !s.confirm_close
            && !menus::visible(s)
            && !controls::busy(s)
            && !s.sidebar.open
            && !s.queue_visible()
            && preferences::page_key(s, event, tx)
        {
            return true;
        }
        preferences::interrupt(s);
    }
    let handled = dispatch_key(s, event, tx);
    s.rise.keyboard(tx.key_repeat());
    crate::scene::key(s, tx);
    handled
}

// Rune reports the physical primary key alongside cmd. is_command also
// accepts chords with Alt or the other platform modifier held.
fn extra_modifiers(event: &KeyEvent) -> bool {
    event.mods.alt
        || if cfg!(target_os = "macos") {
            event.mods.ctrl
        } else {
            event.mods.logo
        }
}

pub(crate) fn mini_shortcut(event: &KeyEvent) -> bool {
    event.is_command('m') && !event.mods.shift && !extra_modifiers(event)
}

fn dispatch_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.mods.cmd || event.mods.alt || event.key == Key::Escape {
        tx.instant();
    }
    let shortcuts = event.is_command('/') || (event.mods.shift && event.is_command('?'));
    if shortcuts && s.menus.shortcuts {
        if !tx.key_repeat() {
            menus::close(s);
        }
        return true;
    }
    if event.key == Key::Escape && controls::let_go(s, tx) {
        return true;
    }
    if !s.ready() || s.confirm_close || menus::visible(s) || controls::busy(s) {
        return false;
    }
    if account::pending(s) {
        if event.key == Key::Escape {
            account::use_default(s);
            return true;
        }
        return false;
    }
    if lyrics::immersive_key(s, event, tx) || crate::appearance::zoom_key(s, event) {
        return true;
    }
    if s.sidebar.open {
        if event.key == Key::Escape {
            s.sidebar.open = false;
            return true;
        }
        if event.is_command('k') || event.is_command('f') {
            s.sidebar.open = false;
        }
    }
    if !event.mods.shift && event.is_command('f') {
        // Either field is out from under the sheet.
        s.hide_compact_queue();
        if s.library_live() && browse::can_find(s) {
            search::dismiss(s);
            tx.focus("browse-find", false);
            return true;
        }
    }
    if !event.mods.shift && (event.is_command('k') || event.is_command('f')) {
        lyrics::exit_immersive(s);
        search::focus(s, tx);
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    if shortcuts && !tx.key_repeat() {
        search::dismiss(s);
        s.menus.shortcuts = true;
        return true;
    }
    if event.mods.shift && event.is_command('l') && !extra_modifiers(event) {
        if !tx.key_repeat() && lyrics::desktop_offered(s) {
            lyrics::edit_desktop(s, |d| d.on = !d.on);
        }
        return true;
    }
    if event.mods.shift {
        return false;
    }
    if !tx.key_repeat()
        && (crate::playlists::selection_key(s, event) || crate::playlists::move_key(s, event, tx))
    {
        return true;
    }
    if event.is_command('b') && !extra_modifiers(event) {
        if !tx.key_repeat() && !s.page.is_stage() {
            sidebar::toggle(s);
        }
        return true;
    }
    if mini_shortcut(event) {
        if !tx.key_repeat() {
            mini::toggle(s);
        }
        return true;
    }
    #[cfg(target_os = "linux")]
    if event.is_command('q') && !extra_modifiers(event) {
        if !tx.key_repeat() {
            s.quit();
        }
        return true;
    }
    if event.is_command('l') && s.settings.lyrics {
        if !tx.key_repeat() {
            lyrics::microphone(s);
        }
        return true;
    }
    if let Some(player) = &s.player
        && player.current.is_some()
    {
        let action = match event.key {
            Key::Command('r') => Some(Action::SetRepeat(controls::next_repeat(player.repeat))),
            Key::Command('s') => Some(Action::SetShuffle(!player.shuffle)),
            Key::Left if event.mods.cmd && !event.mods.alt => Some(Action::Previous),
            Key::Right if event.mods.cmd && !event.mods.alt => Some(Action::Next),
            _ => None,
        };
        if let Some(action) = action {
            if !tx.key_repeat() {
                s.send(action);
            }
            return true;
        }
    }
    match &event.key {
        // Transport buttons keep focus after a click. Leave arrows on other
        // controls to their sliders, lists and menus.
        Key::Up | Key::Down
            if event.mods.is_empty()
                && matches!(
                    tx.focused(),
                    None | Some("shuffle" | "previous" | "play" | "next" | "repeat")
                ) =>
        {
            controls::step_volume(s, if event.key == Key::Up { 1 } else { -1 });
        }
        Key::Escape if event.mods.is_empty() && !tx.key_repeat() => {
            if menus::close(s) || search::dismiss(s) || lyrics::exit_immersive(s) {
                return true;
            }
            s.escape();
        }
        Key::Left if event.mods.alt => s.back(),
        Key::Right if event.mods.alt => s.forward(),
        Key::Text(_) => return playback_space(s, event, tx),
        Key::Left | Key::Right
            if tx.focused().is_none() && event.mods.is_empty() && s.current().is_some() =>
        {
            let delta = if event.key == Key::Left { -5000 } else { 5000 };
            s.seek_by(delta);
        }
        _ => return false,
    }
    true
}

fn content(s: &State, cx: &mut Cx<State>, width: f32, gutter: f32) -> El {
    match s.library() {
        Page::Home | Page::Explore | Page::History => home::view(s, cx, width, gutter),
        Page::Library | Page::Search | Page::List => browse::view(s, cx, width, gutter),
        Page::NowPlaying | Page::Lyrics => unreachable!("the song is not a page of the library"),
        Page::Room => rooms::view(s, cx, width),
        Page::Settings => preferences::view(s, cx, width),
        Page::Account => account::view(s, cx, width),
        Page::Stats => stats::view(s, cx, width),
    }
}

// The caption buttons can be on either side. Use the same coordinates for
// the fields, their popovers and the Windows non-client hit test.
struct Header {
    lead: f32,
    field: f32,
    field_width: f32,
    logo: Option<f32>,
    /// All three as the sidebar folds.
    places: Places,
}

#[derive(Clone, Copy)]
struct Places {
    left: f32,
    logo: bool,
    start: f32,
}

impl Places {
    fn logo(self, fold: f32) -> f32 {
        self.left + 14. + 12. * fold
    }

    fn lead(self, fold: f32) -> f32 {
        self.left + if self.logo { 116. - 36. * fold } else { 12. }
    }

    fn field(self, fold: f32) -> f32 {
        self.start + (self.lead(1.) + 164. - self.start) * fold
    }
}

impl Header {
    fn layout(
        width: f32,
        edge: f32,
        side: &sidebar::Layout,
        gutter: f32,
        (left, right): (f32, f32),
    ) -> Self {
        let fold = side.fold();
        let integrated = left + right > 0.;
        let end = (width - right - if integrated { 48. } else { 16. }).min(edge - 16.);
        let mut places = Places {
            left,
            logo: integrated && end - left >= 470.,
            start: 0.,
        };
        // Keep the search affordance clear of the approved room action.
        // Interpolate both endpoints so a reversal never crosses a width threshold.
        places.start = (places.lead(0.) + 164.).max(240. + gutter);
        let field = places.field(fold);
        let limit = if side.forced { 440. } else { 600. };
        Self {
            lead: places.lead(fold),
            field,
            field_width: (end - field).clamp(72., limit),
            logo: places.logo.then(|| places.logo(fold)),
            places,
        }
    }

    fn view(&self, s: &State, fold: &Fold) -> El {
        let t = &s.theme;
        let places = self.places;
        let mut bar = row()
            .key("page-header")
            .w_full()
            .h(chrome::HEIGHT)
            .window_drag();
        if let Some(x) = self.logo {
            let shift = fold.shift(move |fold| [places.logo(fold), 0.]);
            let brand = ui::brand(20.).key("header-brand").absolute(x, 14.);
            bar = bar.child(shift.on(brand));
            if fold.labelled() {
                let name = title(t, "featherplay", 14.)
                    .key("wordmark")
                    .absolute(x + 24., 13.);
                bar = bar.child(shift.on(fold.fade().on(name)));
            }
        }
        let toggle = if s.sidebar.expandable(s) {
            s.tr("Expand sidebar")
        } else {
            s.tr("Collapse sidebar")
        };
        let buttons = row()
            .key("navigation")
            .absolute(self.lead, 6.)
            .gap(4.)
            .center_y()
            .child(
                icon_button(t, "sidebar", &toggle, Icon::Sidebar, false)
                    .size(36., 36.)
                    .radius(18.)
                    .help(t.tooltip(&s.tr("Ctrl+B")))
                    .on_press(sidebar::toggle),
            )
            .child(
                icon_button(t, "back", &s.tr("Back"), Icon::Back, false)
                    .size(36., 36.)
                    .radius(18.)
                    .disabled(!s.can_back())
                    .layer_opacity(if s.can_back() { 1. } else { 0.35 })
                    .on_press(State::back),
            )
            .child(
                icon_button(t, "forward", &s.tr("Forward"), Icon::Forward, false)
                    .size(36., 36.)
                    .radius(18.)
                    .disabled(!s.can_forward())
                    .layer_opacity(if s.can_forward() { 1. } else { 0.35 })
                    .on_press(State::forward),
            )
            .child(rooms::button(s).size(36., 36.).radius(18.));
        let input = if s.library() == Page::Settings {
            preferences::search_bar(s, self.field_width)
        } else {
            search::field(s, self.field_width)
        };
        chrome::hits(s, &[(self.lead, 156.), (self.field, self.field_width)]);
        let lead = fold.shift(move |fold| [places.lead(fold), 0.]);
        let field = fold.shift(move |fold| [places.field(fold), 0.]);
        bar.child(lead.on(buttons))
            .child(field.on(input.absolute(self.field, 6.)))
    }
}

/// Everything on its right keeps clear of the card and the caption buttons, and
/// moves with the card.
fn now_header(s: &State, f: &crate::scene::Frame, (left, right): (f32, f32)) -> (El, Option<El>) {
    let t = &s.theme;
    let active = s.page.is_stage();
    let window = f.size.0;
    let lead = left + 12.;
    let edge = move |card: f32| window - right.max(PANEL * card) - 16.;
    let card = f.end().card;
    let right_edge = edge(card);
    let shift = |el: El| {
        if f.card().moving() {
            el.live_offset(&f.follow(move |at| [edge(at.card) - right_edge, 0.]))
        } else {
            el
        }
    };
    let label = s.settings.lyrics.then(|| s.tr(lyrics::pill_label(s)));
    let span = label.as_ref().map_or(0., |text| {
        let needed = controls::measured(text, 14., 600.) + 52.;
        needed.max(93.).min((right_edge - lead - 88.).max(40.))
    });
    let start = lead + 88.;
    let tools_end = right_edge - span - 12.;
    let tools = lyrics::stage_tools(s, tools_end - start);
    let tools_start = tools
        .as_ref()
        .map_or(right_edge - span, |(_, w)| tools_end - w);
    let end = (tools_start - 8.).max(start);
    let mut bar = row()
        .w_full()
        .h(chrome::HEIGHT)
        .window_drag()
        .child(
            icon_button(t, "song-back", &s.tr("Back"), Icon::Back, false)
                .absolute(lead, 6.)
                .size(36., 36.)
                .on_press(State::back),
        )
        .child(
            rooms::button(s)
                .key("song-room")
                .absolute(lead + 40., 6.)
                .size(36., 36.),
        );
    let from = s.player.as_deref().map(|p| &p.queue.playing_from);
    let source = from.map(|p| &p.label).filter(|text| !text.is_empty());
    let source_width = if let Some(text) = source.filter(|_| end - start >= 84.) {
        (controls::measured(text, 14., 600.) + 26.)
            .max(controls::measured(&s.tr("Playing from"), 12., 400.) + 8.)
            .clamp(84., (end - start).min(320.))
    } else {
        0.
    };
    let source_at = move |card: f32| {
        let end = end + edge(card) - right_edge;
        ((window - PANEL * card - source_width) * 0.5).clamp(start, (end - source_width).max(start))
    };
    let source_x = source_at(card);
    if let Some(label) = source.filter(|_| source_width > 0.) {
        let mut button = hit(
            t,
            "now-source",
            &featherplay_core::tr!("Playing from {}", label),
        )
        .absolute(source_x, 1.)
        .size(source_width, 46.)
        .center()
        .child(
            col()
                .w_full()
                .center()
                .child(ui::line(&s.tr("Playing from"), 12., 400., t.dim))
                .child(
                    row()
                        .gap(2.)
                        .center_y()
                        .child(
                            title(t, label, 14.)
                                .max_w(source_width - 18.)
                                .help_when_truncated(label.as_str()),
                        )
                        .child(Icon::Forward.element(16., t.dim)),
                ),
        )
        .on_press(queue::open_source);
        if f.card().moving() {
            button = button.live_offset(&f.follow(move |at| [source_at(at.card) - source_x, 0.]));
        }
        bar = bar.child(button);
    }
    if let Some((actions, width)) = tools {
        bar = bar.child(shift(actions.absolute(tools_start, 6.).size(width, 36.)));
    }
    if let Some(label) = label {
        let on = lyrics::showing(s);
        let ink = if on { t.on_solid } else { t.text };
        bar = bar.child(shift(
            hit(t, "now-lyrics", &label)
                .absolute(right_edge - span, 6.)
                .size(span, 36.)
                .center()
                .radius(18.)
                .gap(6.)
                .fill(if on { t.solid } else { t.selected() })
                .child(Icon::Lyrics.element(18., ink))
                .child(
                    title(t, &label, 14.)
                        .color(ink)
                        .min_w(0.)
                        .shrink()
                        .help_when_truncated(&label),
                )
                .on_press(lyrics::toggle),
        ));
    }
    if active {
        chrome::hits(
            s,
            &[
                (lead, 76.),
                (source_x, source_width),
                (tools_start, right_edge - tools_start),
            ],
        );
    }
    let note = lyrics::note(s).map(|text| {
        let width = (right_edge - 12.).clamp(120., 320.);
        let note = col()
            .key("lyrics-note")
            .absolute(right_edge - width, chrome::HEIGHT + 2.)
            .w(width)
            .padding(12.)
            .radius(8.)
            .fill(t.raised)
            .border(1., t.border)
            .shadow(4., 8., Color::BLACK.alpha(0.25))
            .child(body(t, &s.tr(text)).wrap());
        shift(ui::motion::header_note(note, s.wheel.reduced.get()))
    });
    (bar, note)
}

fn choose_close(s: &mut State, action: CloseAction) {
    // A tray can disappear while the question is open. Do not remember
    // an unavailable action or close the window instead.
    if action == CloseAction::Tray && !desktop::to_tray(s) {
        return;
    }
    s.confirm_close = false;
    if s.remember_close {
        preferences::save(s, Change::CloseAction(action));
    }
    if action == CloseAction::Quit {
        s.quit();
    }
}

fn close_dialog(s: &State, width: f32) -> El {
    let t = &s.theme;
    let remember = s.tr("Remember my choice");
    let mark = el().size(18., 18.).radius(4.).center();
    let mark = if s.remember_close {
        mark.fill(t.solid)
            .child(Icon::Check.element(15., t.on_solid))
    } else {
        mark.border(1.5, t.dim)
    };
    let explanation = if s.remember_close {
        s.tr("Choose what the close button does. Your choice becomes the default. You can change it later in Settings → Window.")
    } else {
        s.tr("Choose what the close button does this time. featherplay will ask again next time.")
    };
    let mut choices = row().w_full().justify_end().gap(8.);
    if desktop::can_hide(s) {
        choices = choices.child(
            button(t, "hide", &s.tr("Keep playing in the tray"), false)
                .tab_index(2)
                .on_press(|s: &mut State| choose_close(s, CloseAction::Tray)),
        );
    }
    let heading = s.tr("Close featherplay?");
    let panel = col()
        .key("confirm-quit")
        .role("dialog")
        .label(&heading)
        .fill(t.panel)
        .radius(16.)
        .w(460_f32.min(width - 48.))
        .padding(24.)
        .gap(16.)
        .child(title(t, &heading, 23.))
        .child(body(t, &explanation).color(t.dim).wrap())
        .child(
            hit(t, "remember-close", &remember)
                .role("checkbox")
                .checked(s.remember_close)
                .tab_index(3)
                .h(32.)
                .gap(12.)
                .child(mark)
                .child(body(t, &remember))
                .on_press(|s: &mut State| s.remember_close = !s.remember_close),
        )
        .child(
            choices.child(
                button(t, "quit", &s.tr("Close featherplay"), true)
                    .tab_index(1)
                    .on_press(|s: &mut State| choose_close(s, CloseAction::Quit)),
            ),
        );
    crate::frosted::Surface::Dialog.apply(s, panel)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let window = crate::frosted::one(s, window(s, cx));
    ui::motion::still(crate::scene::keep(s, window))
}

/// From the edge of the page to its text. Pages that have the window to
/// themselves keep 40 points in a medium one too, until they are rebuilt.
fn gutter(class: Class, clear: f32) -> f32 {
    if class == Class::Medium && clear == 0. {
        40.
    } else {
        class.inset()
    }
}

/// The library's header, sidebar and page. Without a header the page has the
/// window to itself.
fn library(
    s: &State,
    cx: &mut Cx<State>,
    side: &sidebar::Layout,
    scene: &crate::scene::Frame,
    header: Option<&Header>,
    handle: Option<El>,
) -> El {
    let (width, height) = scene.size;
    let rail = side.rail;
    let available = (width - rail - scene.clear()).max(1.);
    let gutter = gutter(scene.layout.class, scene.clear());
    let main_width = (available - 2. * gutter).max(1.);
    let class = scene.layout.class;
    let main_height = (height - chrome::HEIGHT - class.page_end()).max(1.);
    s.sidebar.inline.clear();
    let fold = side.within(s);
    let mut view = col().w_full().h_full();
    if let Some(header) = header {
        view = view
            .child(
                sidebar::to_edge(&fold, el().key("sidebar-top"))
                    .w(side.edge)
                    .h(chrome::HEIGHT)
                    .absolute(0., 0.)
                    .fill(s.theme.sidebar()),
            )
            .children(
                browse::top_wash(s, side.edge, available).map(|wash| sidebar::beside(&fold, wash)),
            )
            .child(header.view(s, &fold));
    } else {
        view = view.children(handle);
    }
    // A decoded cover inserts the wash before both siblings. Keep queued
    // button presses and the list's scroll state on the same paths.
    let mut body = row().key("page-body").w_full().grow(1.).min_h(0.);
    if rail > 0. {
        body = body.child(side.inline(s, height - chrome::HEIGHT));
    }
    let home = s.library() == Page::Home;
    let mut inside = content(s, cx, main_width, gutter);
    if header.is_some() {
        let picks = if crate::playlists::has_picks(s) {
            64.
        } else {
            0.
        };
        let list = crate::scene::list(s);
        ui::past_bar(s, &mut inside, &[&list, "preferences-index"], picks);
    }
    let mut page = col()
        .key("page-content")
        .live_offset(&s.rise.translation)
        .w(available)
        .h(if header.is_none() {
            height - class.foot()
        } else {
            main_height
        })
        .min_h(0.)
        .px(gutter)
        .pt(if home { 0. } else { 10. })
        .child(inside);
    if header.is_some() {
        // It runs on under the bar and is gone where the bar ends.
        page = page.clip_fade(0., 0., 0., FADE);
    }
    view.child(body.child(crate::scene::watch(page, 0)))
}

/// The lyrics on their own, with nothing beside them.
fn lines_page(s: &State, cx: &mut Cx<State>, class: Class, handle: Option<El>) -> El {
    let (width, height) = cx.window_size();
    let gutter = gutter(class, 0.);
    col()
        .key("lyrics-window")
        .absolute(0., 0.)
        .size(width, height)
        .children(handle)
        .child(
            col()
                .key("lyrics-page")
                .w(width)
                .h(height - class.foot())
                .min_h(0.)
                .px(gutter)
                .py(10.)
                .child(lyrics::view(s, cx, (width - 2. * gutter).max(1.))),
        )
}

fn window(s: &State, cx: &mut Cx<State>) -> El {
    let background = crate::appearance::view(s, cx);
    crate::frosted::begin(s, cx);
    s.wheel.reduced.set(cx.is_reduced_motion());
    let (width, height) = cx.window_size();
    let dark = cx.system_dark();
    let contrast = cx.system_contrast();
    if s.system_dark != dark || s.system_contrast != contrast {
        s.post().send(move |s| {
            s.system_dark = dark;
            s.system_contrast = contrast;
        });
    }
    #[cfg(feature = "probe")]
    if let Some(overlay) = crate::probe::surface(s, cx, width) {
        return overlay;
    }
    if !s.ready() {
        chrome::hits(s, &[]);
        return col()
            .w_full()
            .h_full()
            .center()
            .gap(12.)
            .fill(background)
            .child(ui::brand(48.))
            .child(body(&s.theme, &s.tr("Loading…")))
            .children(chrome::buttons(s, cx));
    }
    let choosing = account::pending(s);
    let lines = !choosing && lyrics::immersive(s);
    let immersive = choosing || lines;
    let class = Class::of(width);
    let compact = class <= Class::Medium;
    s.queue_layout(compact);
    let scene = crate::scene::Frame::new(s, cx, class, immersive, !choosing);
    let margins = chrome::margins(s, cx);
    let side = sidebar::Layout::new(s, class, width, scene.side(), immersive);
    let mut header = Header::layout(
        width,
        width - scene.clear(),
        &side,
        gutter(class, scene.clear()),
        margins,
    );
    if s.library() != Page::Settings {
        header.field_width = header.field_width.min(460.);
    }
    // The caption buttons need something to drag the window by.
    let handle = (margins != (0., 0.) || cx.chrome_insets().height > 0.)
        .then(|| row().key("handle").w_full().h(chrome::HEIGHT).window_drag());
    let root = col()
        .key("featherplay")
        .w_full()
        .h_full()
        .fill(background)
        .on_key(playback_space)
        .children(s.wheel.finish_on_mount());
    let Color { r, g, b, a, .. } = background;
    let look = [margins.0, margins.1, r, g, b, a];
    let library = scene.library(s, look, || {
        let header = (!immersive).then_some(&header);
        library(s, cx, &side, &scene, header, handle.clone())
    });
    if immersive {
        chrome::hits(s, &[]);
    }
    let (dock, card) = if immersive {
        (None, None)
    } else {
        crate::stage::panels(s, cx, &scene, background.a == 0.)
    };
    let song = if lines {
        Some(crate::scene::Song {
            light: el(),
            head: None,
            room: lines_page(s, cx, class, handle),
        })
    } else {
        (!immersive && scene.song_shown()).then(|| {
            let header = now_header(s, &scene, margins);
            crate::stage::song(s, cx, &scene, header)
        })
    };
    let bar = !choosing && lyrics::controls_visible(s);
    let bar_top = controls::outer((width, height))[1];
    s.wheel.bar_top.set(if bar { bar_top } else { height });
    let layers = crate::scene::Layers {
        library,
        dock,
        drawer: (!immersive && !scene.covered())
            .then(|| side.drawer(s, width, height))
            .flatten(),
        song,
        card,
        sheet: compact
            .then(|| crate::stage::sheet(s, cx, &scene))
            .flatten(),
        bar: bar.then(|| controls::bar(s, cx)),
    };
    let mut root = scene.draw(root, layers);
    if lyrics::immersive(s) {
        root = lyrics::immersive_surface(s, root, width, height);
    }
    if let Some(selection) = crate::playlists::selection_bar(s, width, bar_top) {
        root = root.child(selection);
    } else if let Some((message, _)) = &s.toast {
        let w = (width - 64.).min(520.);
        let toast = row()
            .key("notice")
            .on_hover_change(|s: &mut State, over, tx| {
                s.notice_hold.hover = over;
                tx.live_only();
                tx.request_poll();
            })
            .on_focus_within_change(|s: &mut State, within, tx| {
                s.notice_hold.focus = within;
                tx.live_only();
                tx.request_poll();
            })
            .on_unmount(|s: &mut State, tx| {
                s.notice_hold.hover = false;
                s.notice_hold.focus = false;
                tx.live_only();
            })
            .absolute((width - w) * 0.5, bar_top - 12. - 46.)
            .w(w)
            .h(46.)
            .px(12.)
            .gap(8.)
            .center_y()
            .radius(12.)
            .fill(s.theme.raised)
            .border(1., s.theme.border)
            .role("status")
            .label(message)
            .child(
                body(&s.theme, message)
                    .grow(1.)
                    .min_w(0.)
                    .help_when_truncated(message),
            )
            .children(match s.toast_action {
                Some(crate::state::ToastAction::Speaker(action)) => {
                    Some(controls::speaker_notice(s, action))
                }
                Some(crate::state::ToastAction::UndoRemoval(id)) => {
                    Some(crate::playlists::undo_button(s, id))
                }
                Some(crate::state::ToastAction::RoomDetails) => Some(rooms::details_button(s)),
                None => crate::undo::button(s),
            })
            .child(
                icon_button(
                    &s.theme,
                    "dismiss-notice",
                    &s.tr("Close"),
                    Icon::Close,
                    false,
                )
                .on_press(State::dismiss_notice),
            );
        let toast = crate::frosted::Surface::Toast.apply(s, toast);
        root = root.child(ui::motion::note(toast, s.wheel.reduced.get()));
    }
    // Under a short field they start further left, to stay readable.
    let room = header.field_width.max((width - 32.).min(360.));
    if !immersive
        && !s.page.is_stage()
        && let Some(suggestions) = search::overlay(
            s,
            room,
            height - class.foot() - 54.,
            room > header.field_width,
        )
    {
        let x = header.field.min(width - 16. - room).max(0.);
        root = root.child(suggestions.absolute(x, 42.));
    } else {
        let notice = preferences::recovery::overlay(s, width, height, class.foot() + 12.);
        root = root.children(notice.map(|n| ui::motion::note(n, s.wheel.reduced.get())));
    }
    root = root.child(
        el().key("popup-host")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .overlay_target("home-popup"),
    );
    let modal = if s.confirm_close {
        Some(close_dialog(s, width))
    } else {
        menus::panel(s, width - 40.)
    };
    if let Some(dialog) = modal {
        chrome::hits(s, &[(0., width)]);
        let dismiss = |s: &mut State| {
            s.confirm_close = false;
            menus::close(s);
        };
        let popup = !s.confirm_close && menus::popup_open(s);
        let mut layer = col()
            .key("dialog-layer")
            .absolute(0., 0.)
            .size(width, height)
            .center();
        if !popup {
            layer = layer.fill(Color::srgb(0).alpha(0.48));
        }
        let layer = layer.hit().on_press(dismiss).child(
            dialog
                .modal(true, move |s: &mut State| {
                    if popup {
                        // Keep the modal mounted until Rune has finished
                        // routing this wheel turn, including any repost.
                        s.post().send(dismiss);
                    } else {
                        dismiss(s);
                    }
                })
                .modal_wheel_outside(popup)
                .hit(),
        );
        root = root.child(ui::motion::dialog(layer, s.wheel.reduced.get()));
    }
    crate::wheel::anchor::root(root.children(chrome::buttons(s, cx)), s, width)
}
