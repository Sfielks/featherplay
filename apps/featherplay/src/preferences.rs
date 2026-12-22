//! Settings are read from the window's live copy. Resolve edits on dispatch so
//! repeated key presses between frames always see the previous accepted value.
//!
//! `table` lists them, `rows` says what each holds, `form` and `editor` are what
//! they are made with, and `page` puts them on the screen.
mod about;
mod editor;
mod filter;
mod form;
mod page;
mod playback;
pub(crate) mod recovery;
mod rows;
mod services;
mod startup_apps;
mod table;
#[cfg(all(test, feature = "probe"))]
mod tests;
#[cfg(not(feature = "probe"))]
mod update;
mod window;

pub(crate) use form::close_list as close_dropdown;
pub(crate) use page::{interrupt, list_key, page_key, poll, view, wheel};
#[cfg(all(feature = "perf-harness", not(feature = "probe")))]
pub(crate) use update::{perf_about, perf_check, perf_restart};
#[cfg(not(feature = "probe"))]
pub(crate) use update::{shown, startup};
pub(crate) use window::match_contrast;

use featherplay_controller::controller::{AccountAction, Action, Change, UiEvent};
use rune::{El, TextEdit, Tx};

use crate::State;
use filter::Query;
use page::Aim;
use table::Tab;

#[derive(Default)]
pub(crate) struct Preferences {
    tab: Tab,
    /// Where each section was left.
    places: [f32; 10],
    position: rune::ScrollPos,
    /// The row somebody was sent to, until the next press.
    landed: Option<&'static str>,
    /// Where to scroll next, and for how many frames more.
    aim: Option<(Aim, u8)>,
    seen: [bool; 10],
    search: TextEdit,
    drafts: editor::Drafts,
    open: Option<Open>,
    hearing: Option<editor::Keys>,
    misheard: Option<(editor::Keys, String)>,
    dropdown: Option<&'static str>,
    slides: playback::Slides,
    devices: Vec<featherplay_audio::OutputDevice>,
    scanning: bool,
    #[cfg(not(feature = "probe"))]
    refreshing_themes: bool,
    services: services::Services,
    startup_apps: startup_apps::Entries,
    #[cfg(not(feature = "probe"))]
    update: update::Update,
}

/// What is open under a row, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    LastfmKeys,
    Token,
    ProxyLogin,
    /// Questions before a step that cannot be taken back.
    ClearStats,
    Regenerate,
    ResetLyrics,
    Blocked,
    Licence(usize),
}

impl Open {
    fn has_fields(self) -> bool {
        matches!(self, Self::LastfmKeys | Self::Token | Self::ProxyLogin)
    }
}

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
        self.drafts = editor::Drafts::default();
        self.open = None;
        self.dropdown = None;
        self.stop_hearing();
    }

    fn aim_at(&mut self, aim: Aim) {
        self.aim = Some((aim, 4));
    }

    /// Something is being typed or answered.
    fn editing(&self) -> bool {
        self.open.is_some() || self.hearing.is_some()
    }
}

pub(crate) fn leave(s: &mut State) {
    s.scene.keep_find(&s.preferences.search.text);
    let p = &mut s.preferences;
    p.search = TextEdit::default();
    p.reset_edits();
    p.landed = None;
    p.seen.fill(false);
    interrupt(s);
}

/// Back in the page, with the search it was left with.
pub(crate) fn find_again(s: &mut State, text: String) {
    s.preferences.search = TextEdit::new(text);
}

pub(crate) fn suggestions(s: &State, query: &str) -> Vec<String> {
    let query = Query::new(query, 3);
    if query.is_empty() || !s.settings.settings_in_suggestions {
        return Vec::new();
    }
    table::all()
        .filter(|(_, entry)| entry.offered && entry.available(s))
        .filter_map(|(_, entry)| {
            let label = entry.label(s);
            query.matches(&[&label, entry.words]).then_some(label)
        })
        .take(3)
        .collect()
}

/// Show one setting by its name, or look for something. Nothing ends a search.
pub(crate) fn search(s: &mut State, title: String) {
    if title.is_empty() {
        return page::found_enough(s);
    }
    let named = table::all().find(|(_, entry)| entry.available(s) && entry.label(s) == title);
    if let Some((tab, entry)) = named {
        return page::land(s, tab, entry);
    }
    s.preferences.search = TextEdit::new(title);
    page::searched(s);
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
            if !s.preferences.search.text.is_empty() {
                page::found_enough(s);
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
        page::found_enough(s);
        tx.focus("preferences-search", false);
    };
    crate::search::search_box(s, width, &s.preferences.search, clear, |input| {
        input
            .on_edit(|s: &mut State| &mut s.preferences.search)
            .on_input_change(|s: &mut State, _| page::searched(s))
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

/// Settings at a page that shows this text, however long it is.
#[cfg(all(test, feature = "probe"))]
pub(crate) fn preview_text(s: &mut State, text: String) {
    preview_discord(s);
    s.settings.discord_options.clear_on_pause = true;
    s.preferences.drafts.fail(editor::Field::Minutes, text);
}

#[cfg(feature = "probe")]
pub(crate) fn preview_discord(s: &mut State) {
    s.preferences.tab = Tab::Discord;
    s.settings.discord = true;
    s.preferences.services.discord = Some(featherplay_controller::presence::Status::Connected);
}
