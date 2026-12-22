//! Settings are read from the window's live copy. Resolve edits on dispatch so
//! repeated key presses between frames always see the previous accepted value.
mod dropdown;
mod editor;
mod filter;
mod index;
mod playback;
pub(crate) mod recovery;
mod services;
#[cfg(not(feature = "probe"))]
mod startup_apps;
#[cfg(not(feature = "probe"))]
mod update;
mod window;

pub(crate) use dropdown::close as close_dropdown;
pub(crate) use index::{interrupt, page_key, poll, wheel};
#[cfg(all(feature = "perf-harness", not(feature = "probe")))]
pub(crate) use update::{perf_about, perf_check, perf_restart};
#[cfg(not(feature = "probe"))]
pub(crate) use update::{shown, startup};
pub(crate) use window::match_contrast;

use featherplay_controller::controller::{AccountAction, Action, Change, UiEvent};
use featherplay_store::Settings;
use rune::{Cx, El, TextEdit, TextStyle, Tx, col, el, row, text_input};

use crate::ui::{Icon, body, button, hit, muted, scroll, title};
use crate::{Page, State};
use filter::Query;

#[derive(Default)]
pub(crate) struct Preferences {
    tab: Tab,
    seen: [bool; TABS.len()],
    position: rune::ScrollPos,
    glide: Option<index::Glide>,
    index_locked: bool,
    search: TextEdit,
    editor: Option<editor::Editor>,
    discord_id: Option<TextEdit>,
    dropdown: Option<&'static str>,
    devices: Vec<featherplay_audio::OutputDevice>,
    scanning: bool,
    #[cfg(not(feature = "probe"))]
    refreshing_themes: bool,
    services: services::Services,
    #[cfg(not(feature = "probe"))]
    startup_apps: startup_apps::Entries,
    #[cfg(not(feature = "probe"))]
    update: update::Update,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Playback,
    Sound,
    Scrobbling,
    Lyrics,
    Window,
    Account,
    About,
    Discord,
    LocalApi,
    Home,
}

const TABS: [(Tab, &str); 10] = [
    (Tab::Playback, "Playback"),
    (Tab::Sound, "Sound"),
    (Tab::Lyrics, "Lyrics"),
    (Tab::Scrobbling, "Scrobbling"),
    (Tab::Discord, "Discord"),
    (Tab::LocalApi, "Local API"),
    (Tab::Window, "Window"),
    (Tab::Home, "Home"),
    (Tab::Account, "Account"),
    (Tab::About, "About"),
];

pub(crate) fn event(s: &mut State, event: &UiEvent) {
    services::event(s, event);
    #[cfg(not(feature = "probe"))]
    update::event(s, event);
}

pub(crate) fn scan_devices(s: &mut State) {
    playback::scan(s);
}

pub(crate) fn devices(s: &State) -> &[featherplay_audio::OutputDevice] {
    &s.preferences.devices
}

impl Preferences {
    fn reset_edits(&mut self) {
        self.editor = None;
        self.discord_id = None;
        self.dropdown = None;
    }
}

/// What scrolls, which is another list while searching.
pub(crate) fn list_key(s: &State) -> &'static str {
    if Query::new(&s.preferences.search.text, 2).is_empty() {
        index::LIST
    } else {
        index::FILTERED
    }
}

pub(crate) fn leave(s: &mut State) {
    s.scene.keep_find(&s.preferences.search.text);
    s.preferences.search = TextEdit::default();
    s.preferences.reset_edits();
    s.preferences.seen.fill(false);
    interrupt(s);
    services::leave(s);
}

/// Back in the page, with the search it was left with.
pub(crate) fn find_again(s: &mut State, text: String) {
    s.preferences.search = TextEdit::new(text);
}

// Keep the dependent controls visible when opening a setting from search.
fn related(name: &str) -> &'static str {
    match name {
        "Crossfade" | "Fade on skip" => "crossfade gapless transition",
        "Proxy" => "socks socks4 socks5 http https vpn network",
        "Look up YouTube directly" => "dns network unavailable region dns over https",
        "Keep playing when the output device changes" => {
            "unplug disconnect bluetooth headphones speakers default device pause"
        }
        "Output device" => "speakers headphones sound card",
        "Find speakers on the network" => "dlna tv cast play on",
        "Match song volumes" => "volume normalization normalisation loudness replaygain",
        "Even out loudness" => "compressor dynamic range",
        "Skip non-music in radio"
        | "Skip songs I've disliked"
        | "Skip explicit songs"
        | "Blocked artists" => "filters",
        "SponsorBlock" => "skip non-music parts intros outros",
        "Equalizer" | "60 Hz" | "250 Hz" | "1 kHz" | "4 kHz" | "12 kHz" => {
            "equalizer eq bass treble"
        }
        "Reduce motion" | "Mono" | "Balance" | "Zoom" => "accessibility",
        "High contrast" => "accessibility dark light",
        "Frosted glass" => "blur transparency acrylic",
        "Background" => "mica mica alt wallpaper solid",
        "Draw with" => "renderer processor cpu graphics card gpu",
        "Appearance" => "theme dark mode light mode night",
        "When I close the window" => "tray minimise minimize background quit",
        "Start minimised" | "Start in the tray" => {
            "startup autostart boot login sign in tray minimized"
        }
        "Turn off the mini player" => "tray",
        "Custom colour" | "Use the theme’s accent" => "accent",
        "Custom themes" => "palette colour theme",
        "Fade out" => "sleep timer",
        "Play or pause" | "Previous" | "Next" => "global hotkeys",
        "Quick search" | "Quick search from anywhere" => {
            "quick search from anywhere launcher hotkey shortcut"
        }
        "Minutes"
        | "Time"
        | "Reconnect automatically"
        | "Status text"
        | "Clear after a pause"
        | "Links"
        | "Play song button"
        | "Custom app ID"
        | "Clear activity" => "discord status",
        "API server" | "Port" => "local api server",
        "ListenBrainz token" => "scrobble to listenbrainz",
        "Scrobble to ListenBrainz" => "listenbrainz token",
        "About featherplay" => "version licence license",
        _ => "",
    }
}

pub(crate) fn suggestions(s: &State, query: &str) -> Vec<String> {
    let query = Query::new(query, 3);
    if query.is_empty() || !s.settings.settings_in_suggestions {
        return Vec::new();
    }
    [
        "Playback speed",
        "Crossfade",
        "Skip silence",
        "Autoplay similar songs when a list ends",
        "Prefer song versions",
        "Sleep timer",
        "Skip non-music in radio",
        "Skip songs I've disliked",
        "Skip explicit songs",
        "Blocked artists",
        "Streaming quality",
        "Match song volumes",
        "Even out loudness",
        "Equalizer",
        "Mono",
        "Balance",
        "Volume step",
        "Appearance",
        "Theme",
        "High contrast",
        "Card size",
        "Player bar visualizer",
        "Zoom",
        "Reduce motion",
        "Language",
        "Show lyrics",
        "Track notifications",
        "Show tooltips",
        "Show settings in search suggestions",
        "Shortcuts",
        "Collapse sidebar",
        "Show library as a list",
        "Now playing side panel",
        "Frosted glass",
        "Draw with",
        "Music account",
        "Listening stats",
        "About featherplay",
    ]
    .into_iter()
    .chain(
        (!cfg!(feature = "probe"))
            .then_some([
                "SponsorBlock",
                "Output device",
                "Keep playing when the output device changes",
                "Look up YouTube directly",
                "Find speakers on the network",
                "Scrobble",
                "Discord status",
                "API server",
                "Amuse",
                "Proxy",
                "Check for updates",
                "Add what I play to my history",
            ])
            .into_iter()
            .flatten(),
    )
    .chain(crate::desktop::can_hide(s).then_some("When I close the window"))
    .chain(
        featherplay_platform::supports(featherplay_platform::Feature::OwnTitleBar)
            .then_some("Title bar"),
    )
    .chain(
        supports_hotkeys()
            .then_some(["Global hotkeys", "Quick search from anywhere"])
            .into_iter()
            .flatten(),
    )
    .filter_map(|name| {
        let label = s.tr(name);
        query.matches(&[&label, related(name)]).then_some(label)
    })
    .take(3)
    .collect()
}

fn supports_hotkeys() -> bool {
    featherplay_platform::supports(featherplay_platform::Feature::GlobalHotkeys)
}

pub(crate) fn search(s: &mut State, title: String) {
    s.preferences.reset_edits();
    interrupt(s);
    s.preferences.search = TextEdit::new(title);
    s.scene.at_top();
}

pub(crate) fn select_query(s: &mut State) {
    let edit = &mut s.preferences.search;
    if !edit.is_composing() {
        edit.set_selection(0, edit.text.len());
    }
}

pub(crate) fn save(s: &mut State, change: Change) -> bool {
    if matches!(
        change,
        Change::CloseAction(_) | Change::TrayClickOpensWindow(_)
    ) && !crate::desktop::can_hide(s)
    {
        return false;
    }
    if let Change::DesktopLyrics(prefs) = change {
        return crate::lyrics::set_desktop(s, prefs);
    }
    if matches!(change, Change::Theme(_) | Change::ColourTheme(_)) {
        return window::save_theme(s, change);
    }
    let p = &s.settings;
    let valid = match &change {
        Change::Hotkeys(Some(keys)) => editor::valid_keys(
            Some(keys),
            p.quick_search.then_some(p.quick_search_key.as_str()),
        ),
        Change::QuickSearch(true) => {
            editor::valid_keys(p.hotkeys.as_ref(), Some(&p.quick_search_key))
        }
        Change::QuickSearchKey(key) => editor::valid_keys(p.hotkeys.as_ref(), Some(key)),
        _ => true,
    };
    if !valid {
        s.notice(s.tr("Choose a different shortcut with a modifier key."));
        return false;
    }
    if !crate::desktop::apply_shortcut(s, &change) {
        return false;
    }
    if !s.send(Action::Account(AccountAction::Set(change.clone()))) {
        // Desktop registers a changed key before the send. Restore the last
        // accepted binding if the controller closed the channel meanwhile.
        let previous = match change {
            Change::Hotkeys(_) => Change::Hotkeys(s.settings.hotkeys.clone()),
            Change::QuickSearch(_) => Change::QuickSearch(s.settings.quick_search),
            Change::QuickSearchKey(_) => {
                Change::QuickSearchKey(s.settings.quick_search_key.clone())
            }
            _ => return false,
        };
        crate::desktop::apply_shortcut(s, &previous);
        return false;
    }
    change.apply(&mut s.settings);
    #[cfg(not(feature = "probe"))]
    if matches!(
        change,
        Change::CheckForUpdates(true) | Change::InstallUpdates(true)
    ) {
        update::resume(s);
    }
    match change {
        #[cfg(not(feature = "probe"))]
        Change::FrostedGlass(_) | Change::Backdrop(_) => {
            // These settings are local. A paused player need not publish
            // another snapshot to update its open overlay windows.
            crate::mini::tick(s);
            crate::quick::tick(s);
        }
        Change::Language(_) => {
            crate::i18n::Language::new(&s.settings);
            if !std::mem::take(&mut s.preferences.search).text.is_empty() {
                s.scene.at_top();
            }
            crate::lyrics::sync(s);
        }
        Change::Accent(_)
        | Change::ThemeAccent(_)
        | Change::CustomAccent(_)
        | Change::Tooltips(_)
        | Change::CustomTheme(_) => s.update_theme(),
        Change::Lyrics(_)
        | Change::LyricsTranslation(_)
        | Change::LyricsTranslationTarget(_)
        | Change::LyricsRomanization(_)
        | Change::LyricsLrclib(_)
        | Change::LyricsWordTimed(_)
        | Change::MiniLyrics(_) => crate::lyrics::sync(s),
        _ => {}
    }
    true
}

pub(crate) fn search_bar(s: &State, width: f32) -> El {
    let clear = |s: &mut State, tx: &mut Tx| {
        s.preferences.search = TextEdit::default();
        s.scene.at_top();
        s.preferences.reset_edits();
        s.preferences.index_locked = false;
        tx.focus("preferences-search", false);
        tx.scroll_key_to("preferences-title", 20.);
    };
    crate::search::search_box(s, width, &s.preferences.search, clear, |input| {
        input
            .on_edit(|s: &mut State| &mut s.preferences.search)
            .on_input_change(|s: &mut State, tx| {
                s.scene.at_top();
                s.preferences.reset_edits();
                s.preferences.index_locked = false;
                tx.scroll_key_to("preferences-title", 20.);
            })
            .on_input_key(move |s: &mut State, event: &rune::KeyEvent, tx: &mut Tx| {
                if event.key != rune::Key::Escape || s.preferences.search.is_composing() {
                    return false;
                }
                if s.preferences.search.text.is_empty() {
                    tx.blur();
                } else {
                    clear(s, tx);
                }
                true
            })
    })
}

fn input(s: &State, id: &str, label: &str, edit: &TextEdit) -> El {
    let t = &s.theme;
    text_input(edit, TextStyle::new(14., 400.).lh(21.))
        .key(id)
        .single_line()
        .label(label)
        .grow(1.)
        .min_w(0.)
        .h(36.)
        .px(10.)
        .py(7.)
        .radius(8.)
        .fill(t.raised)
        .border(1., t.border)
        .color(t.text)
        .focus_ring(2., 2., t.accent)
}

fn section_icon(tab: Tab, size: f32, ink: rune::Color) -> El {
    macro_rules! outline {
        ($name:literal, $path:literal) => {{
            static ICON: rune::Icon = rune::Icon {
                name: concat!("preferences-", $name),
                view: 24.,
                body: concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" d=""#, $path, r#""/>"#),
            };
            rune::icon(&ICON, size).color(ink)
        }};
    }
    match tab {
        Tab::Playback => outline!("play", "M8 5.5 L18.5 12 L8 18.5 Z"),
        Tab::Sound => Icon::Volume.element(size, ink),
        Tab::Lyrics => Icon::Lyrics.element(size, ink),
        Tab::Scrobbling => outline!(
            "radio",
            "M10.5 12 a1.5 1.5 0 1 0 3 0 a1.5 1.5 0 1 0 -3 0 Z M8.5 8.5 A5 5 0 0 0 8.5 15.5 M15.5 8.5 A5 5 0 0 1 15.5 15.5 M5.6 5.6 A9 9 0 0 0 5.6 18.4 M18.4 5.6 A9 9 0 0 1 18.4 18.4"
        ),
        Tab::Discord => outline!(
            "discord",
            "M5.5 6.5 H18.5 A1.5 1.5 0 0 1 20 8 V15.2 A1.5 1.5 0 0 1 18.5 16.7 H10.5 L6.5 19.8 V16.7 H5.5 A1.5 1.5 0 0 1 4 15.2 V8 A1.5 1.5 0 0 1 5.5 6.5 Z"
        ),
        Tab::LocalApi => outline!(
            "api",
            "M8.5 7.5 L4 12 L8.5 16.5 M15.5 7.5 L20 12 L15.5 16.5 M13.5 6 L10.5 18"
        ),
        Tab::Window => outline!(
            "window",
            "M5.5 5.5 H18.5 A1.5 1.5 0 0 1 20 7 V17 A1.5 1.5 0 0 1 18.5 18.5 H5.5 A1.5 1.5 0 0 1 4 17 V7 A1.5 1.5 0 0 1 5.5 5.5 Z M11.5 11.5 H16.5 V15 H11.5 Z"
        ),
        Tab::Home => Icon::Home.element(size, ink),
        Tab::Account => outline!(
            "account",
            "M12 4.5 a3.5 3.5 0 1 0 0.01 0 Z M5.5 19.5 C6.3 16.2 8.9 14.2 12 14.2 C15.1 14.2 17.7 16.2 18.5 19.5"
        ),
        Tab::About => outline!(
            "about",
            "M12 3 a9 9 0 1 1 0 18 a9 9 0 1 1 0 -18 M12 11 V16 M12 7.8 V8"
        ),
    }
}

// Read device and integration status once per visit, as those controls come into view.
fn visible(s: &mut State, tab: Tab, shown: bool, tx: &mut Tx) {
    if !shown
        || s.page != Page::Settings
        || std::mem::replace(&mut s.preferences.seen[tab as usize], true)
    {
        tx.live_only();
        return;
    }
    match tab {
        Tab::Sound => scan_devices(s),
        Tab::Scrobbling | Tab::LocalApi | Tab::Discord => {
            for section in [Tab::Scrobbling, Tab::LocalApi, Tab::Discord] {
                s.preferences.seen[section as usize] = true;
            }
            services::refresh(s);
        }
        #[cfg(not(feature = "probe"))]
        Tab::Window => startup_apps::refresh(s),
        _ => tx.live_only(),
    }
}

#[cfg(feature = "probe")]
pub(crate) fn preview_discord(s: &mut State) {
    s.settings.discord = true;
    s.preferences.services.discord = Some(featherplay_controller::presence::Status::Connected);
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32) -> El {
    let t = &s.theme;
    let prefs = &s.preferences;
    let needle = Query::new(&prefs.search.text, 2);
    let all = Query::default();
    let searching = !needle.is_empty();
    // The shell already provides the page gutter, aligned with Search.
    let available = width.max(0.);
    let indexed = available >= 184. + 40. + 820.;
    let room = if indexed { available - 224. } else { available };
    let width = room.min(920.);
    // The full Discord card can use the space beyond the settings column.
    // Keep every other chapter and its switches aligned at the usual width.
    let panel = if !searching
        && room >= width + 432.
        && services::shows_discord(s)
        && (!cfg!(feature = "probe") || prefs.services.discord.is_some())
    {
        width + 432.
    } else {
        width
    };
    let inset = if width < 500. { 14. } else { 24. };
    let shift = |offset: f32| [0., (84. - offset).clamp(0., 84.)];
    let index_shift = rune::Live::new(shift(prefs.position.offset[1]));
    let mut nav = scroll("preferences-index")
        .live_offset(&index_shift)
        .on_key_preview(index::page_key)
        .w(184.)
        .pt(22.)
        .gap(2.)
        .pb(16.);
    let list = list_key(s);
    let top = cx.layout_with(list, |r| r[1]);
    let mut sections = Vec::new();
    let mut content = scroll(list).w(panel).min_w(0.).pt(20.).pb(36.).child(
        title(t, &s.tr("Settings"), if width < 500. { 32. } else { 40. })
            .key("preferences-title")
            .w_full()
            .max_lines(0)
            .wrap_anywhere(),
    );
    let mut found = false;
    for (tab, name) in TABS {
        let heading = s.tr(name);
        let width = if tab == Tab::Discord { panel } else { width };
        let mut form = Form {
            s,
            inset,
            width: (width - 2. * inset).max(0.),
            entries: Vec::new(),
            groups: Vec::new(),
            topic: None,
            count: 0,
            filter: if needle.matches(&[&heading]) {
                &all
            } else {
                &needle
            },
        };
        match tab {
            Tab::Playback => playback::playback(&mut form),
            Tab::Sound => playback::sound(&mut form),
            Tab::Lyrics => window::lyrics(&mut form),
            Tab::Window => window::window(&mut form),
            Tab::Home => window::home(&mut form),
            Tab::Scrobbling => services::scrobbling(&mut form),
            Tab::Discord if !cfg!(feature = "probe") || prefs.services.discord.is_some() => {
                services::discord(&mut form, cx, searching)
            }
            Tab::LocalApi if !cfg!(feature = "probe") => services::local_api(&mut form),
            Tab::Account => services::account(&mut form),
            Tab::About => services::about(&mut form, cx),
            _ => continue,
        }
        form.finish_group();
        if form.groups.is_empty() {
            continue;
        }
        let key = format!("preferences-section-{}", tab as usize);
        let mut chapter = col().key(key.as_str()).w(width).min_w(0.);
        if found {
            chapter = chapter.child(el().w_full().h(1.).fill(t.border).mb(7.));
        }
        let chapter = chapter
            .gap(14.)
            .child(
                row()
                    .gap(10.)
                    .center_y()
                    .child(section_icon(tab, 24., t.dim))
                    .child(
                        title(t, &heading, 22.)
                            .grow(1.)
                            .min_w(0.)
                            .max_lines(0)
                            .wrap_anywhere(),
                    ),
            )
            .children(form.groups)
            .on_visible(move |s: &mut State, shown, tx| visible(s, tab, shown, tx));
        if indexed {
            // These are content coordinates. Scrolling never invalidates the reads.
            let y = cx
                .layout_with(&key, |r| r[1])
                .zip(top)
                .map(|(y, top)| y - top);
            if let Some(y) = y {
                sections.push((tab, y));
            }
            let active = tab == prefs.tab;
            let label = if active {
                title(t, &heading, 14.)
            } else {
                body(t, &heading).color(t.dim)
            };
            let mut item = hit(t, &format!("preferences-tab-{}", tab as usize), &heading)
                .px(12.)
                .h(36.)
                .gap(8.)
                .a11y_selected(active)
                .child(section_icon(tab, 16., if active { t.text } else { t.dim }))
                .child(label.grow(1.).min_w(0.).help_when_truncated(&heading));
            if active {
                item = item.fill(t.selected());
            }
            if searching {
                item = item.child(muted(t, &form.count.to_string()));
            }
            nav = nav.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
                if let Some(y) = y {
                    index::go(s, tx, list, tab, y);
                }
            }));
        }
        content = content.child(col().pt(40.).child(chapter));
        found = true;
    }
    if !found {
        content = content.child(muted(t, &s.tr("No matching settings")).pt(24.));
    }
    if searching {
        // A startup-only query may hide the Window chapter until we know
        // whether this desktop has a login entry.
        #[cfg(not(feature = "probe"))]
        {
            content = content.on_mount(|s: &mut State, tx| visible(s, Tab::Window, true, tx));
        }
        let label = featherplay_core::tr!("Search music for “{}”", prefs.search.text.trim());
        content = content.child(options().pt(20.).child(
            button(t, "preferences-search-music", &label, false).on_press(|s: &mut State| {
                // This ends the search here, also for the way back.
                let search = std::mem::take(&mut s.preferences.search);
                s.scene.at_top();
                crate::search::search(s, search.text.trim().to_owned());
            }),
        ));
    }
    content = content
        .on_focus_within_change(move |s: &mut State, within, tx| {
            if within && tx.focus_visible() {
                let moving = s.preferences.glide.is_some();
                interrupt(s);
                s.wheel.stop();
                // A chapter offset queued before Tab wins over normal focus
                // reveals. Replace that destination in the same frame.
                if moving && let Some(key) = tx.focused().map(str::to_owned) {
                    tx.scroll_key_center_at(key, s.preferences.position.viewport[1] / 2.);
                }
            }
            tx.live_only();
        })
        .on_scroll_offset_state(move |s: &mut State, position, tx| {
            if indexed {
                index_shift.set(shift(position.offset[1]));
            }
            crate::scene::scrolled(s, list, position.offset[1]);
            index::scrolled(s, tx, position, &sections);
        });
    let mut page = row().grow(1.).min_h(0.).min_w(0.);
    if indexed {
        page = page.child(col().w(184.).min_h(0.).child(nav)).gap(40.);
    }
    page.child(col().w(panel).min_h(0.).child(content))
}

fn options() -> El {
    row().flex_wrap().gap(6.).center_y()
}

fn switch_control(s: &State, id: &str, name: &'static str, on: bool) -> El {
    let t = &s.theme;
    let track = row()
        .size(42., 24.)
        .radius(12.)
        .px(5.)
        .center_y()
        .fill(if on { t.solid } else { t.raised })
        .border(1., t.border);
    let track = if on { track.justify_end() } else { track };
    hit(t, id, &s.tr(name))
        .role("switch")
        .checked(on)
        .size(44., 36.)
        .center()
        .child(
            track.child(crate::ui::motion::travels(
                "switch",
                el().size(14., 14.)
                    .radius(7.)
                    .fill(if on { t.on_solid } else { t.dim }),
            )),
        )
}

struct Form<'a> {
    s: &'a State,
    width: f32,
    inset: f32,
    filter: &'a Query,
    entries: Vec<El>,
    topic: Option<&'static str>,
    groups: Vec<El>,
    count: usize,
}

impl Form<'_> {
    fn matches(&self, name: &'static str) -> bool {
        self.matches_options(name, std::iter::empty())
    }

    fn matches_options(
        &self,
        name: &'static str,
        options: impl Iterator<Item = &'static str>,
    ) -> bool {
        if self.filter.is_empty() {
            return true;
        }
        let mut choices = String::new();
        for label in options {
            choices.push(' ');
            choices.push_str(&self.s.tr(label));
        }
        self.filter.matches(&[
            name,
            related(name),
            &self.s.tr(name),
            &detail(self.s, name).unwrap_or_default(),
            &choices,
        ])
    }

    fn heading(&mut self, name: &'static str) {
        self.finish_group();
        self.topic = Some(name);
    }

    fn finish_group(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let t = &self.s.theme;
        let mut group = col().gap(8.);
        if let Some(name) = self.topic.take().filter(|_| self.filter.is_empty()) {
            group = group.child(
                title(t, &self.s.tr(name), 13.)
                    .color(t.dim)
                    .w_full()
                    .max_lines(0)
                    .wrap_anywhere(),
            );
        }
        let mut panel = col()
            .fill(t.panel)
            .radius(16.)
            .px(self.inset)
            .border(1., t.border);
        self.count += self.entries.len();
        for (i, entry) in self.entries.drain(..).enumerate() {
            if i != 0 {
                panel = panel.child(el().h(1.).w_full().fill(t.border));
            }
            panel = panel.child(col().py(16.).child(entry));
        }
        self.groups.push(group.child(panel));
    }

    fn field(&mut self, name: &'static str, control: El, wide: bool) {
        if self.matches(name) {
            self.push_field(name, control, wide);
        }
    }

    fn push_field(&mut self, name: &'static str, control: El, wide: bool) {
        self.described_field(name, control, wide, detail(self.s, name));
    }

    fn described_field(
        &mut self,
        name: &'static str,
        control: El,
        wide: bool,
        detail: Option<String>,
    ) {
        let t = &self.s.theme;
        let mut label = col().min_w(0.).gap(2.).child(
            title(t, &self.s.tr(name), 16.)
                .w_full()
                .max_lines(0)
                .wrap_anywhere(),
        );
        if let Some(detail) = detail {
            label = label.child(
                crate::ui::line(&detail, 12., 400., t.dim)
                    .w_full()
                    .max_lines(0)
                    .wrap_anywhere(),
            );
        }
        let entry = if wide || self.width < 230. {
            col().gap(8.).child(label.w_full()).child(control)
        } else {
            row()
                .center_y()
                .gap(16.)
                .child(label.grow(1.).shrink())
                .child(control)
        };
        self.entries.push(entry.key(format!("pref-row-{name}")));
    }

    fn note(&mut self, message: &str) {
        let detail = muted(&self.s.theme, message)
            .w_full()
            .max_lines(0)
            .wrap_anywhere();
        let entry = match self.entries.pop() {
            Some(previous) => col().gap(6.).child(previous).child(detail),
            None => detail,
        };
        self.entries.push(entry);
    }

    fn toggle(
        &mut self,
        name: &'static str,
        read: fn(&Settings) -> bool,
        apply: fn(bool) -> Change,
    ) {
        self.switch(name, read(&self.s.settings), move |p| apply(!read(p)));
    }

    fn switch(
        &mut self,
        name: &'static str,
        on: bool,
        change: impl Fn(&Settings) -> Change + 'static,
    ) {
        if !self.matches(name) {
            return;
        }
        let s = self.s;
        let toggle =
            switch_control(s, &format!("pref-{name}"), name, on).on_press(move |s: &mut State| {
                let change = change(&s.settings);
                save(s, change);
            });
        self.push_field(name, options().child(toggle), false);
    }

    fn choices<T: Copy + PartialEq + 'static>(
        &mut self,
        name: &'static str,
        current: T,
        choices: impl IntoIterator<Item = (T, &'static str)> + Clone,
        change: fn(&Settings, T) -> Change,
    ) {
        if !self.matches_options(name, choices.clone().into_iter().map(|(_, label)| label)) {
            return;
        }
        let s = self.s;
        let t = &s.theme;
        let mut controls = row()
            .focus_group()
            .focus_group_axis(rune::FocusGroupAxis::Horizontal)
            .focus_follows()
            .on_key(|_: &mut State, event, _| {
                // Arrow navigation already selects the focused option. Keep
                // Space in the segment instead of toggling playback.
                event.mods.is_empty() && matches!(&event.key, rune::Key::Text(k) if k == " ")
            })
            .center_y()
            .flex_wrap()
            .gap(3.)
            .padding(3.)
            .fill(t.bg)
            .border(1., t.border)
            .radius(19.)
            .max_w(self.width);
        let mut estimate = 6.;
        for (i, (value, label)) in choices.into_iter().enumerate() {
            let text = s.tr(label);
            estimate += 27. + text.chars().count() as f32 * 8.;
            let active = current == value;
            let mut item = hit(
                t,
                &format!("pref-{name}-{i}"),
                &format!("{}, {text}", s.tr(name)),
            )
            .center()
            .radius(16.)
            .px(12.)
            .h(32.)
            .shrink()
            .focus_selected(active)
            .a11y_selected(active);
            let ink = if active {
                item = item.fill(t.active).border(1., t.border);
                title(t, &text, 14.)
            } else {
                body(t, &text).color(t.dim)
            };
            controls = controls.child(item.child(ink.help_when_truncated(text)).on_press(
                move |s: &mut State| match change(&s.settings, value) {
                    Change::Renderer(choice) => crate::renderer::request(s, choice),
                    change => {
                        save(s, change);
                    }
                },
            ));
        }
        let wide = estimate + 240. > self.width;
        if wide {
            controls = controls.self_start();
        }
        self.push_field(name, controls, wide);
    }

    fn link(&mut self, name: &'static str, page: Page) {
        if self.matches(name) {
            self.entries.push(
                options().child(
                    button(
                        &self.s.theme,
                        &format!("pref-link-{name}"),
                        &self.s.tr(name),
                        false,
                    )
                    .on_press(move |s: &mut State| s.navigate(page)),
                ),
            );
        }
    }
}

fn detail(s: &State, name: &str) -> Option<String> {
    Some(s.tr(match name {
        "Frosted glass" => "Blur what’s behind the player bar and menus when your graphics card and transparency settings allow it.",
        "Custom app ID" => "Use your own Discord application ID so your status shows its name. Leave blank for featherplay's default.",
        "Clear activity" => "Remove the track from your profile until the next one starts or you resume.",
        "Prefer song versions" => "Some uploads are music videos with intros or skits in the audio. Play the song version instead when there is one.",
        "Autoplay similar songs when a list ends" => "When a playlist, album or other list ends, play on with songs like its last one. Off, the list starts again from the top. Repeat all always starts it again.",
        "Skip non-music in radio" => "Radio and autoplay leave out user uploads and podcast episodes. Tracks you pick always play.",
        "Skip songs I've disliked" => "Playlists, albums and radio move past songs you've disliked. A song you pick yourself still plays.",
        "Skip explicit songs" => "Playlists, albums and radio move past songs YouTube marks explicit, and lists show them dimmed. A song you pick yourself still plays.",
        "Skip silence" => "Skips the silence before a song starts and after it ends. Everywhere also shortens silences of 2 seconds or more inside a song.",
        "Crossfade" => "The end of a song fades into the next. Songs from the same album play without a fade, and Next and Previous cut.",
        "Fade on skip" => "Next, Previous and a click on another song fade over 2 seconds instead of cutting.",
        "Fade out" => "Before the sleep timer pauses, the music fades out over this long.",
        "Volume step" => "How much the mouse wheel and the Up and Down keys change the volume.",
        "Equalizer" => "Shapes the sound of every song. Custom… lets you set each band.",
        "Even out loudness" => "Brings quiet parts up and loud parts down, for low volume or a noisy room. Strong flattens a lot.",
        "Match song volumes" => "Turns louder songs down to the same level, as YouTube Music's own player does.",
        "Find speakers on the network" => "DLNA speakers and TVs show in Play on. Looks only while the menu is open. Experimental.",
        "Keep the PC awake while playing on a speaker" => "The music comes from this PC, so sleep would stop it.",
        "Keep playing when the output device changes" => "If the device goes away or the system default changes, music plays on through the system default instead of pausing. With no device to play on, it pauses.",
        "Look up synced lyrics on LRCLIB" => "Lines follow the song. While lyrics are on screen, LRCLIB gets the song's title, artist, album and length. Off: only the lyrics that come with the song, synced for some songs.",
        "Lyrics timed by the word" => "Each word lights up as it's sung. While lyrics are on screen, Lyrictified gets the song's title, and Unison (Better Lyrics) its video ID, or for a music video it doesn't know, its title, artist, album and length. Off: neither is asked.",
        "Translate" => "Show a translation under each line. While it's on, the lines on screen go to Google Translate.",
        "Translation language" => "The language of the line under each lyric. Same as the app changes with the Language setting.",
        "Romanize" => "Lyrics in another script, such as Japanese or Korean, also in Latin letters. Sent to Google Translate too.",
        "Turn off the mini player" => "Clicking the tray icon opens the main window instead. Right-click always shows the menu.",
        "Card size" => "How large cards are in Library, Search and discographies.",
        "Track notifications" => "Show a notification when the track changes.",
        "Show tooltips" => "Names and shortcuts when you rest the pointer on a button.",
        "Show settings in search suggestions" => "Matching settings appear below the music results in the search bar.",
        "Shortcuts" => "Liked songs, your pins and what you play lately, first on Home.",
        "Suggest from what you play" => "Off: Shortcuts shows Liked songs and your pins only.",
        "Reconnect automatically" => "When Discord isn't running or restarts, try again while music plays.",
        "Play song button" => "A button under the activity that opens the song in a browser.",
        "Links" => "The title opens the song, the artist their page and the cover the album.",
        "Time" => "What your profile shows of the track's time while it plays.",
        "Status text" => "What your status says in member lists and DMs.",
        "Clear after a pause" => "Remove the track when paused this long.",
        "Scrobble" => "Send what you play to Last.fm and ListenBrainz, once you've played half a track or 4 minutes of it.",
        "Scrobble to Last.fm" => "Off keeps the connection.",
        "Scrobble to ListenBrainz" => "Off keeps the token.",
        "SponsorBlock" => "Skips the intros and outros SponsorBlock users marked in music videos.",
        "Playback speed" => "Faster or slower, at the same pitch.",
        "Sleep timer" => "Adds a Sleep timer button to the player bar, to pause the music after a while.",
        "When I close the window" => "In the tray, the music keeps going. Quit from the tray icon's menu.",
        "Scrobble other media" => "Also scrobble user uploads and podcasts.",
        _ => return None,
    }))
}
