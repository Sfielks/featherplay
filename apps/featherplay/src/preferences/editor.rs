//! What is typed: values, codes, sign-ins and the keys of a shortcut. A value
//! is a draft until Save or Enter, and Escape puts back what was saved. What
//! is wrong with it stands under it.

use featherplay_controller::controller::{AccountAction, Action, ApiKeys, Change, Token};
use featherplay_core::tr;
use featherplay_integrations::{local_api::AMUSE_PORT, parse_hotkey, same_hotkey};
use featherplay_proxy::ProxyAuth;
use featherplay_store::{
    AccentColour, DiscordOptions, Hotkeys, Settings, settings::is_valid_discord_app_id,
};
use rune::{El, Key, KeyEvent, TextEdit, Tx};

use super::form::{End, Form, Row};
use super::table::Entry;
use super::{Open, State, save};
use crate::ui::parts::button::pill;
use crate::ui::parts::{Say, choice, setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Colour,
    Port,
    DiscordId,
    Minutes,
    Proxy,
    Token,
    ApiKey,
    ApiSecret,
    ProxyUser,
    ProxyPassword,
}

pub(super) const FIELDS: usize = 10;

/// What was typed and is not saved, and what is the matter with one of them.
#[derive(Default)]
pub(super) struct Drafts {
    edits: [Option<TextEdit>; FIELDS],
    wrong: Option<(Field, String)>,
}

impl Drafts {
    pub(super) fn text(&self, field: Field) -> &str {
        self.edits[field as usize]
            .as_ref()
            .map_or("", |edit| edit.text.trim())
    }

    pub(super) fn drop(&mut self, field: Field) -> bool {
        if self.wrong.as_ref().is_some_and(|(at, _)| *at == field) {
            self.wrong = None;
        }
        self.edits[field as usize].take().is_some()
    }

    pub(super) fn fail(&mut self, field: Field, why: String) {
        self.wrong = Some((field, why));
    }

    pub(super) fn wrong(&self, field: Field) -> Option<&str> {
        self.wrong
            .as_ref()
            .filter(|(at, _)| *at == field)
            .map(|(_, why)| why.as_str())
    }
}

fn port(text: &str) -> Result<u16, &'static str> {
    let n = text
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|n| *n >= Settings::LOCAL_API_MIN_PORT)
        .ok_or("Pick a port from 1024 to 65535.")?;
    if n == AMUSE_PORT {
        return Err("9863 is the Amuse switch's port. Pick another one.");
    }
    Ok(n)
}

impl Field {
    fn key(self) -> String {
        format!("pref-edit-{self:?}")
    }

    /// As it is saved. A proxy's sign-in is never part of it.
    pub(super) fn value(self, p: &Settings) -> String {
        match self {
            Self::Colour => p.custom_accent.to_string(),
            Self::Port => p.local_api_port.to_string(),
            Self::DiscordId => p.discord_options.custom_app_id.clone(),
            Self::Minutes => p.discord_options.clear_after_minutes.to_string(),
            Self::Proxy => featherplay_proxy::split_credentials(&p.proxy)
                .ok()
                .flatten()
                .map(|(address, _)| address)
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn secure(self) -> bool {
        matches!(
            self,
            Self::DiscordId | Self::Token | Self::ApiKey | Self::ApiSecret | Self::ProxyPassword
        )
    }

    fn change(self, p: &Settings, v: &str) -> Result<Change, &'static str> {
        Ok(match self {
            Self::Colour => Change::CustomAccent(
                AccentColour::parse(v)
                    .ok_or("Type a colour as # and 6 letters or digits, like #4390EE.")?,
            ),
            Self::Port => Change::LocalApiPort(port(v)?),
            Self::DiscordId | Self::Minutes => {
                let mut o = p.discord_options.clone();
                if self == Self::DiscordId {
                    if !is_valid_discord_app_id(v) {
                        return Err("Enter a Discord application ID of 17 to 20 digits.");
                    }
                    o.custom_app_id = v.into();
                } else {
                    o.clear_after_minutes = v
                        .parse::<u32>()
                        .ok()
                        .filter(|m| *m <= DiscordOptions::MAX_MINUTES)
                        .ok_or("Enter a number from 0 to 1440.")?;
                }
                Change::DiscordOptions(o)
            }
            Self::Proxy => {
                featherplay_proxy::split_credentials(v).map_err(|_| "Invalid proxy address.")?;
                Change::Proxy(v.into())
            }
            _ => return Err("Enter both the API key and the shared secret."),
        })
    }

    fn draft(self, s: &mut State) -> &mut TextEdit {
        let saved = self.value(&s.settings);
        s.preferences.drafts.edits[self as usize].get_or_insert_with(|| {
            let mut edit = TextEdit::new(saved);
            edit.set_secure(self.secure());
            edit
        })
    }

    pub(super) fn commit(self, s: &mut State) {
        if s.page != crate::Page::Settings || s.preferences.drafts.edits[self as usize].is_none() {
            return;
        }
        let text = s.preferences.drafts.text(self).to_owned();
        if text == self.value(&s.settings) {
            s.preferences.drafts.drop(self);
            return;
        }
        match self.change(&s.settings, &text) {
            Ok(change) => {
                if save(s, change) {
                    s.preferences.drafts.drop(self);
                }
            }
            Err(why) => {
                let why = s.tr(why);
                s.preferences.drafts.fail(self, why);
            }
        }
    }

    fn submit(self, s: &mut State, tx: &mut Tx) {
        match self {
            Self::ApiKey => tx.focus(Self::ApiSecret.key(), true),
            Self::ApiSecret => save_keys(s, tx),
            Self::Token => save_token(s, tx),
            Self::ProxyUser => tx.focus(Self::ProxyPassword.key(), true),
            Self::ProxyPassword => save_login(s, tx),
            _ => self.commit(s),
        }
    }
}

/// Opens fields under a row, and leaves with what was typed in them.
pub(super) fn begin(s: &mut State, open: Open, first: Field, tx: &mut Tx) {
    s.preferences.open = Some(open);
    tx.focus_when_shown(first.key(), tx.focus_visible());
}

pub(super) fn end(s: &mut State) {
    s.preferences.open = None;
    for field in [
        Field::Token,
        Field::ApiKey,
        Field::ApiSecret,
        Field::ProxyUser,
        Field::ProxyPassword,
    ] {
        s.preferences.drafts.drop(field);
    }
}

pub(super) fn save_keys(s: &mut State, _: &mut Tx) {
    let drafts = &s.preferences.drafts;
    let [key, secret] = [Field::ApiKey, Field::ApiSecret].map(|f| drafts.text(f).to_owned());
    let valid = |text: &str| text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid(&key) || !valid(&secret) {
        let at = if valid(&key) {
            Field::ApiSecret
        } else {
            Field::ApiKey
        };
        let why = s.tr("A Last.fm API key and its shared secret are 32 letters and digits each. Copy them again from last.fm/api/accounts.");
        s.preferences.drafts.fail(at, why);
        return;
    }
    let keys = ApiKeys { key, secret };
    if s.send(Action::Account(AccountAction::LastfmKeys(Some(keys)))) {
        end(s);
        s.settings.lastfm_enabled = false;
    }
}

pub(super) fn save_token(s: &mut State, _: &mut Tx) {
    let token = s.preferences.drafts.text(Field::Token).to_owned();
    if token.is_empty() {
        let why = s.tr("Paste your user token first.");
        s.preferences.drafts.fail(Field::Token, why);
    } else if s.send(Action::Account(AccountAction::ListenbrainzSave(Token(
        token,
    )))) {
        end(s);
    }
}

pub(super) fn save_login(s: &mut State, _: &mut Tx) {
    let drafts = &s.preferences.drafts;
    // A password may begin or end with a space.
    let password = drafts.edits[Field::ProxyPassword as usize]
        .as_ref()
        .map_or("", |edit| edit.text.as_str());
    let Some(auth) = ProxyAuth::from_raw_pair(drafts.text(Field::ProxyUser), password) else {
        return end(s);
    };
    if save(s, Change::ProxyAuth(Some(auth))) {
        end(s);
    }
}

impl Form<'_> {
    /// A line to type in. `shown` stands in it until something is typed.
    pub(super) fn field(&self, field: Field, name: &str, shown: String, empty: &str) -> El {
        let drafts = &self.s.preferences.drafts;
        let fallback;
        let edit = match &drafts.edits[field as usize] {
            Some(edit) => edit,
            None => {
                fallback = TextEdit::new(shown);
                &fallback
            }
        };
        let key = field.key();
        let say = Say::new(&key, name);
        let line = choice::field(self.look, say, edit, empty, drafts.wrong(field))
            .on_edit(move |s: &mut State| field.draft(s))
            .on_input_change(move |s: &mut State, _| {
                if s.preferences.drafts.wrong(field).is_some() {
                    s.preferences.drafts.wrong = None;
                }
            })
            .on_input_key(move |s: &mut State, event: &KeyEvent, _| {
                if event.key != Key::Escape || !event.mods.is_empty() {
                    return false;
                }
                if s.preferences.open.is_some() && s.preferences.open.is_some_and(Open::has_fields)
                {
                    end(s);
                    return true;
                }
                s.preferences.drafts.drop(field)
            })
            .on_submit(move |s: &mut State, tx: &mut Tx| field.submit(s, tx));
        if field.secure() { line.secure() } else { line }
    }

    /// A value to type, with Save once it is another one.
    pub(super) fn value(&self, e: &Entry, field: Field, wide: f32, empty: &str) -> Vec<El> {
        let saved = field.value(&self.s.settings);
        let drafts = &self.s.preferences.drafts;
        let dirty = drafts.edits[field as usize].is_some() && drafts.text(field) != saved;
        let line = self
            .field(field, &e.label(self.s), saved, empty)
            .w(wide)
            .shrink();
        let mut all = vec![line];
        if dirty {
            all.push(self.save(field));
        }
        all
    }

    pub(super) fn save(&self, field: Field) -> El {
        let key = format!("pref-save-{field:?}");
        pill(self.look, Say::new(&key, &self.tr("Save")), false, None)
            .on_press(move |s: &mut State| field.commit(s))
    }

    pub(super) fn wrong_in(&self, field: Field) -> Option<El> {
        self.s
            .preferences
            .drafts
            .wrong(field)
            .map(|why| self.wrong(why))
    }
}

/// The keys that work in any app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keys {
    PlayPause,
    Next,
    Previous,
    QuickSearch,
}

pub(super) fn default_keys() -> Hotkeys {
    Hotkeys {
        play_pause: "Ctrl+Alt+Space".into(),
        next: "Ctrl+Alt+Right".into(),
        previous: "Ctrl+Alt+Left".into(),
    }
}

const RESERVED: [&str; 6] = [
    "Ctrl+Alt+Delete",
    "Alt+Tab",
    "Alt+F4",
    "Alt+Space",
    "Super+L",
    "Super+D",
];

pub(super) fn valid_keys(keys: Option<&Hotkeys>, quick: Option<&str>) -> bool {
    let mut list = Vec::new();
    if let Some(keys) = keys {
        list.extend([
            keys.play_pause.as_str(),
            keys.previous.as_str(),
            keys.next.as_str(),
        ]);
    }
    list.extend(quick);
    list.iter().enumerate().all(|(i, k)| {
        parse_hotkey(k).is_ok()
            && !RESERVED
                .iter()
                .chain(&list[..i])
                .any(|other| same_hotkey(k, other))
    })
}

/// A press with its modifiers, as the settings write it. `base` is what the key
/// types on its own, which Alt and Shift may turn into something else.
fn typed(event: &KeyEvent, base: Option<char>) -> Option<String> {
    let letter = |c: char| match c {
        ' ' => "Space".to_owned(),
        c => c.to_uppercase().collect(),
    };
    let key = match &event.key {
        Key::Text(text) => letter(base.or_else(|| text.chars().next())?),
        Key::Command(c) => letter(base.unwrap_or(*c)),
        Key::Function(n) => format!("F{n}"),
        key @ (Key::Left
        | Key::Right
        | Key::Up
        | Key::Down
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown
        | Key::Insert
        | Key::Delete
        | Key::Enter
        | Key::Backspace
        | Key::Tab) => format!("{key:?}"),
        _ => return None,
    };
    let m = event.mods;
    let mut all = String::new();
    for (held, name) in [
        (m.ctrl || m.cmd, "Ctrl+"),
        (m.alt, "Alt+"),
        (m.shift, "Shift+"),
        (m.logo, "Super+"),
    ] {
        if held {
            all.push_str(name);
        }
    }
    Some(all + &key)
}

impl Keys {
    fn name(self) -> &'static str {
        match self {
            Self::PlayPause => "Play or pause",
            Self::Next => "Next",
            Self::Previous => "Previous",
            Self::QuickSearch => "Quick search",
        }
    }

    fn of(self, keys: &Hotkeys) -> &str {
        match self {
            Self::PlayPause => &keys.play_pause,
            Self::Next => &keys.next,
            _ => &keys.previous,
        }
    }

    /// None while they are off.
    fn now(self, p: &Settings) -> Option<&str> {
        match self {
            Self::QuickSearch => p.quick_search.then_some(p.quick_search_key.as_str()),
            _ => p.hotkeys.as_ref().map(|keys| self.of(keys)),
        }
    }

    fn default(self) -> String {
        match self {
            Self::QuickSearch => Settings::QUICK_SEARCH_KEY.to_owned(),
            _ => self.of(&default_keys()).to_owned(),
        }
    }

    fn problem(self, s: &State, text: &str) -> Option<String> {
        if parse_hotkey(text).is_err() {
            return Some(s.tr(if cfg!(windows) {
                "A shortcut needs Ctrl, Alt, Shift or Win."
            } else {
                "A shortcut needs Ctrl, Alt, Shift or Super."
            }));
        }
        if RESERVED.iter().any(|other| same_hotkey(text, other)) {
            return Some(tr!("{} belongs to the system. Pick another key.", text));
        }
        [
            Self::PlayPause,
            Self::Next,
            Self::Previous,
            Self::QuickSearch,
        ]
        .into_iter()
        .find(|&other| {
            other != self
                && other
                    .now(&s.settings)
                    .is_some_and(|keys| same_hotkey(text, keys))
        })
        .map(|other| {
            let name = s.tr(other.name());
            tr!("featherplay already uses {0} for {1}.", text, name)
        })
    }

    fn set(self, s: &mut State, text: String) {
        if let Some(why) = self.problem(s, &text) {
            s.preferences.misheard = Some((self, why));
            return;
        }
        let change = if self == Self::QuickSearch {
            Change::QuickSearchKey(text)
        } else {
            let Some(mut keys) = s.settings.hotkeys.clone() else {
                return;
            };
            match self {
                Self::PlayPause => keys.play_pause = text,
                Self::Next => keys.next = text,
                _ => keys.previous = text,
            }
            Change::Hotkeys(Some(keys))
        };
        save(s, change);
        s.preferences.stop_hearing();
    }

    fn hear(self, s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
        if s.preferences.hearing != Some(self) {
            return false;
        }
        let plain = event.mods.is_empty();
        match event.key {
            Key::Escape if plain => s.preferences.stop_hearing(),
            Key::Tab if plain || event.mods == rune::Mods::SHIFT => {
                s.preferences.stop_hearing();
                return false;
            }
            _ => {
                if let Some(text) = typed(event, tx.key_base()) {
                    self.set(s, text);
                }
            }
        }
        true
    }
}

impl super::Preferences {
    pub(super) fn stop_hearing(&mut self) {
        self.hearing = None;
        self.misheard = None;
    }
}

impl Form<'_> {
    pub(super) fn keys(&self, e: &Entry, keys: Keys) -> Row {
        let s = self.s;
        let prefs = &s.preferences;
        let now = keys.now(&s.settings).unwrap_or_default();
        let first = keys.default();
        let hearing = prefs.hearing == Some(keys);
        let (key, label) = (format!("pref-{}", e.name), e.label(s));
        let ask = s.tr("Press the new keys");
        let arrows = now
            .split('+')
            .map(|key| match key {
                "Left" => "←",
                "Right" => "→",
                "Up" => "↑",
                "Down" => "↓",
                key => key,
            })
            .collect::<Vec<_>>()
            .join("+");
        let recorder = setting::recorder(
            self.look,
            Say::new(&key, &label),
            &arrows,
            hearing.then_some(ask.as_str()),
        )
        .on_key_preview(move |s: &mut State, event, tx| keys.hear(s, event, tx))
        .on_focus_change(move |s: &mut State, on, tx| {
            if on || s.preferences.hearing != Some(keys) {
                tx.live_only();
            } else {
                s.preferences.stop_hearing();
            }
        })
        .on_press(move |s: &mut State| {
            let hearing = s.preferences.hearing == Some(keys);
            s.preferences.stop_hearing();
            s.preferences.hearing = (!hearing).then_some(keys);
        });
        let mut row = Row::new(End::Keys, []);
        if !hearing && !same_hotkey(now, &first) {
            let key = format!("pref-reset-{}", e.name);
            let word = self
                .word(&key, &s.tr("Reset"), move |s: &mut State| {
                    keys.set(s, keys.default());
                })
                .label(format!("{} {label}", s.tr("Reset")));
            row.controls.push(word);
        }
        row.controls.push(recorder);
        if hearing {
            row = row.text(s.tr("Press the new keys. Esc cancels."));
        }
        let wrong = prefs
            .misheard
            .as_ref()
            .filter(|(at, _)| *at == keys)
            .map(|(_, why)| self.wrong(why));
        row.under(wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn proxy_label_uses_only_the_public_address() {
        let settings = Settings {
            proxy: "http://example:example@localhost:8080".into(),
            ..Settings::default()
        };
        assert_eq!(Field::Proxy.value(&settings), "http://localhost:8080");
    }

    #[test]
    fn port_roundtrips_only_in_the_assignable_range() {
        for p in u16::MIN..=u16::MAX {
            let actual = port(&format!(" {p} ")).ok();
            assert_eq!(
                actual,
                ((1024..=65535).contains(&p) && p != 9863).then_some(p)
            );
        }
        for bad in ["", "65536", "1e4", "-1", "１２３４"] {
            assert!(port(bad).is_err());
        }
    }

    #[test]
    fn shortcuts_distinguish_modifiers_and_reject_equivalent_bindings() {
        let keys = default_keys();
        assert!(valid_keys(Some(&keys), Some(Settings::QUICK_SEARCH_KEY)));
        for key in ["K", "Alt+F4", "ctrl+alt+space"] {
            assert!(!valid_keys(Some(&keys), Some(key)));
        }
    }

    #[test]
    fn a_press_is_written_the_way_shortcuts_are_read() {
        let ctrl_alt = Mods {
            ctrl: true,
            cmd: true,
            alt: true,
            ..Mods::default()
        };
        let shift = Mods {
            shift: true,
            ..ctrl_alt
        };
        for (key, base, mods, expected) in [
            (Key::Text("@".into()), Some('q'), ctrl_alt, "Ctrl+Alt+Q"),
            (Key::Command(' '), None, ctrl_alt, "Ctrl+Alt+Space"),
            (Key::Text("!".into()), Some('1'), shift, "Ctrl+Alt+Shift+1"),
            (Key::PageDown, None, ctrl_alt, "Ctrl+Alt+PageDown"),
            (Key::Function(9), None, ctrl_alt, "Ctrl+Alt+F9"),
            (Key::Left, None, ctrl_alt, "Ctrl+Alt+Left"),
        ] {
            let text = typed(&KeyEvent { key, mods }, base).unwrap();
            assert_eq!(text, expected);
            assert!(parse_hotkey(&text).is_ok(), "{text}");
        }
    }
}
