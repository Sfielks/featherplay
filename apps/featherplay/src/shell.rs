//! The main window keeps navigation, overlays and keyboard routing in one place.
mod rise;
mod sidebar;
pub(crate) use rise::{Rise, poll as poll_rise};
pub(crate) use sidebar::{Sidebar, poll as poll_sidebar};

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
        min_size: Some((860., 600.)),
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

fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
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
    if !event.mods.shift && event.is_command('f') && browse::can_find(s) {
        s.hide_compact_queue();
        search::dismiss(s);
        tx.focus("browse-find", false);
        return true;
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
    if !s.sidebar.open
        && !s.queue_sheet_open()
        && !tx.key_repeat()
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
            lyrics::toggle(s);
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
            s.back();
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
    match s.page {
        Page::Home | Page::Explore | Page::History => home::view(s, cx, width, gutter),
        Page::Library | Page::Search | Page::List => browse::view(s, cx, width, gutter),
        Page::NowPlaying => unreachable!("Now playing is drawn by the full window stage"),
        Page::Lyrics => lyrics::view(s, cx, width),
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
        let logo = (integrated && end - left >= 470.).then_some(left + 14. + 12. * fold);
        // Keep the search affordance clear of the approved room action.
        // Interpolate both endpoints so a reversal never crosses a width threshold.
        let open = left + if logo.is_some() { 116. } else { 12. };
        let closed = left + if logo.is_some() { 80. } else { 12. };
        let lead = open + (closed - open) * fold;
        let start = (open + 164.).max(240. + gutter);
        let field = start + (closed + 164. - start) * fold;
        let limit = if side.forced { 440. } else { 600. };
        Self {
            lead,
            field,
            field_width: (end - field).clamp(72., limit),
            logo,
        }
    }

    fn view(&self, s: &State, labels: f32) -> El {
        let t = &s.theme;
        let mut bar = row()
            .key("page-header")
            .w_full()
            .h(chrome::HEIGHT)
            .window_drag();
        if let Some(x) = self.logo {
            bar = bar.child(ui::brand(20.).key("header-brand").absolute(x, 14.));
            if labels > 0. {
                bar = bar.child(
                    title(t, "featherplay", 14.)
                        .key("wordmark")
                        .absolute(x + 24., 13.)
                        .layer_opacity(labels),
                );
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
        let input = if s.page == Page::Settings {
            preferences::search_bar(s, self.field_width)
        } else {
            search::field(s, self.field_width)
        };
        chrome::hits(s, &[(self.lead, 156.), (self.field, self.field_width)]);
        bar.child(buttons).child(input.absolute(self.field, 6.))
    }
}

fn now_header(s: &State, width: f32, (left, right): (f32, f32)) -> (El, Option<El>) {
    let t = &s.theme;
    let active = s.page.is_stage();
    let back = if active { "back" } else { "leaving-back" };
    let lead = left + 12.;
    let right_edge = width - right - 16.;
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
            icon_button(t, back, &s.tr("Back"), Icon::Back, false)
                .absolute(lead, 6.)
                .size(36., 36.)
                .on_press(State::back),
        )
        .child(rooms::button(s).absolute(lead + 40., 6.).size(36., 36.));
    let from = s.player.as_deref().map(|p| &p.queue.playing_from);
    let source = from.map(|p| &p.label).filter(|text| !text.is_empty());
    let source_width = if let Some(text) = source.filter(|_| end - start >= 84.) {
        (controls::measured(text, 14., 600.) + 26.)
            .max(controls::measured(&s.tr("Playing from"), 12., 400.) + 8.)
            .clamp(84., (end - start).min(320.))
    } else {
        0.
    };
    let source_x = ((width - source_width) * 0.5).clamp(start, (end - source_width).max(start));
    if let Some(label) = source.filter(|_| source_width > 0.) {
        bar = bar.child(
            hit(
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
            .on_press(queue::open_source),
        );
    }
    if let Some((actions, width)) = tools {
        bar = bar.child(actions.absolute(tools_start, 6.).size(width, 36.));
    }
    if let Some(label) = label {
        let on = lyrics::showing(s);
        let ink = if on { t.on_solid } else { t.text };
        bar = bar.child(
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
        );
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
        let mut note = col()
            .key("lyrics-note")
            .absolute(right_edge - width, chrome::HEIGHT + 2.)
            .w(width)
            .padding(12.)
            .radius(8.)
            .fill(t.raised)
            .border(1., t.border)
            .shadow(4., 8., Color::BLACK.alpha(0.25))
            .child(body(t, &s.tr(text)).wrap());
        if !s.wheel.reduced.get() {
            note = note
                .transition(rune::Transition::offset(0., -4.).combined(rune::Transition::opacity()))
                .transition_motion(ui::motion::FAST, ui::motion::FAST)
                .enter_in_instant();
        }
        note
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
    let background = crate::appearance::view(s, cx);
    crate::frosted::begin(s, cx, background);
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
    if let Some(overlay) = crate::probe::surface(s, width) {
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
    let immersive = choosing || lyrics::immersive(s);
    let compact = width < 72. + 340. + 540.;
    s.queue_layout(compact);
    let stage = crate::stage::Frame::new(s, cx, immersive, compact, background);
    let side = sidebar::Layout::new(
        s,
        width,
        stage.push,
        immersive || (stage.open && stage.k == 1.),
    );
    let rail = side.rail;
    let available = (width - rail - stage.push).max(1.);
    let gutter = if !compact || available >= 720. {
        40.
    } else if available >= 520. {
        24.
    } else {
        20.
    };
    let main_width = (available - 2. * gutter).max(1.);
    let margins = chrome::margins(s, cx);
    let header = Header::layout(width, width - stage.push, &side, gutter, margins);
    let main_height = (height - chrome::HEIGHT - 98.).max(1.);
    let fading = !immersive && ((stage.open && stage.k < 1.) || (!stage.open && stage.k > 0.));
    let mut fading_shell = None;
    let mut root = col()
        .key("featherplay")
        .w_full()
        .h_full()
        .fill(background)
        .on_key(playback_space)
        .children(s.wheel.finish_on_mount());
    if immersive {
        chrome::hits(s, &[]);
        if margins != (0., 0.) || cx.chrome_insets().height > 0. {
            root = root.child(row().w_full().h(chrome::HEIGHT).window_drag());
        }
    } else if !stage.open {
        root = root.child(
            el().absolute(0., 0.)
                .size(side.edge, chrome::HEIGHT)
                .fill(s.theme.sidebar())
                .layer_opacity(1. - stage.k),
        );
        if let Some(wash) = browse::top_wash(s, side.edge, available) {
            root = root.child(wash.layer_opacity(1. - stage.k));
        }
        if fading {
            root = root.child(el().h(chrome::HEIGHT));
        } else {
            root = root.child(header.view(s, side.labels));
        }
    }
    if !stage.open {
        // A decoded cover inserts the wash before both siblings. Keep queued
        // button presses and the list's scroll state on the same paths.
        let mut body = row().key("page-body").w_full().grow(1.).min_h(0.);
        if rail > 0. {
            body = body.child(if fading {
                el().w(rail)
            } else {
                side.inline(s, main_height)
            });
        }
        let home = s.page == Page::Home;
        let underlap = crate::frosted::underlap(s);
        let page = col()
            .key("page-content")
            .live_offset(&s.rise.translation)
            .w(available)
            .h(if immersive {
                height - 98.
            } else {
                main_height + underlap
            })
            .min_h(0.)
            .px(gutter)
            .pt(if home { 0. } else { 10. })
            .pb(if home || browse::collection_open(s) {
                0.
            } else {
                10.
            })
            .child(content(s, cx, main_width, gutter));
        root = root.child(body.child(page));
        if underlap > 0. {
            root = root
                .child(
                    el().absolute(rail, height - 28.)
                        .size(available, 18.)
                        .gradient(background.alpha(0.), background),
                )
                .child(
                    el().absolute(width - 10., height - 98.)
                        .size(10., underlap)
                        .fill(background),
                );
        } else if (home || browse::collection_open(s)) && !immersive && background.a > 0. {
            root = root.child(
                el().absolute(side.edge, main_height + chrome::HEIGHT - 24.)
                    .size(available, 24.)
                    .gradient(background.alpha(0.), background),
            );
        }
    } else {
        root = root.child(el().grow(1.));
    }
    if fading {
        // Keep one copy of the sidebar above the field. Its old controls
        // cannot receive focus or a press through Now Playing.
        let mut layer = col()
            .key("fading-shell")
            .absolute(0., 0.)
            .size(width, height - 98.)
            .layer_opacity(1. - stage.k);
        if !stage.open {
            layer = layer.child(header.view(s, side.labels));
        }
        if rail > 0. {
            layer = layer.child(side.inline(s, main_height).absolute(0., chrome::HEIGHT));
        }
        if stage.open {
            layer = layer.inert();
        }
        fading_shell = Some(layer);
    }
    root = stage.layers(s, cx, root, fading_shell, |end| {
        now_header(s, end, (margins.0, (margins.1 - (width - end)).max(0.)))
    });
    if fading && stage.open && side.edge > 0. {
        // The departing sidebar covers live controls on the new page.
        root = root.child(
            el().key("leaving-sidebar")
                .absolute(0., chrome::HEIGHT)
                .size(side.edge, main_height)
                .role("group")
                .on_press(|_: &mut State, tx: &mut Tx| tx.live_only())
                .on_wheel(|_: &mut State, _, tx| {
                    tx.live_only();
                    true
                }),
        );
    }
    let bar = !choosing && lyrics::controls_visible(s);
    s.wheel.bar_top.set(if bar { height - 98. } else { height });
    if !immersive && !stage.open {
        root = root.children(side.drawer(s, width, height));
    }
    if bar {
        root = root.child(controls::bar(s, cx, width).absolute(0., height - 98.));
    }
    if lyrics::immersive(s) {
        root = lyrics::immersive_surface(s, root, width, height);
    }
    if let Some(selection) = crate::playlists::selection_bar(s, width, height - 98.) {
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
            .absolute((width - w) * 0.5, height - 158.)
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
        root = root.child(crate::frosted::Surface::Toast.apply(s, toast));
    }
    if !immersive
        && !stage.open
        && let Some(suggestions) =
            search::overlay(s, header.field_width, height - chrome::HEIGHT - 18.)
    {
        root = root.child(suggestions.absolute(header.field, chrome::HEIGHT + 2.));
    } else {
        root = root.children(preferences::recovery::overlay(s, width, height));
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
        root = root.child(
            layer.hit().on_press(dismiss).child(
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
            ),
        );
    }
    crate::wheel::anchor::root(root.children(chrome::buttons(s, cx)), s, width)
}
