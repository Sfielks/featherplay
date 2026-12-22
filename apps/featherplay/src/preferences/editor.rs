//! An edit is a draft until Save or Return. A stale input event cannot
//! commit another field or replace a new draft.
use featherplay_controller::controller::{AccountAction, Action, ApiKeys, Change, Token};
use featherplay_integrations::{local_api::AMUSE_PORT, parse_hotkey, same_hotkey};
use featherplay_store::{
    AccentColour, DiscordOptions, Hotkeys, Settings, settings::is_valid_discord_app_id,
};
use rune::{TextEdit, col};

use super::{Form, State, input, options, save};
use crate::ui::{body, button};

pub(super) struct Editor {
    pub(super) field: Field,
    draft: TextEdit,
    secret: Option<TextEdit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Accent,
    PlayPause,
    Previous,
    Next,
    QuickSearch,
    Port,
    DiscordId,
    Minutes,
    Proxy,
    Brainz,
    Lastfm,
}

pub(super) fn default_keys() -> Hotkeys {
    Hotkeys {
        play_pause: "Ctrl+Alt+Space".into(),
        next: "Ctrl+Alt+Right".into(),
        previous: "Ctrl+Alt+Left".into(),
    }
}

pub(super) fn valid_keys(keys: Option<&Hotkeys>, quick: Option<&str>) -> bool {
    const RESERVED: [&str; 6] = [
        "Ctrl+Alt+Delete",
        "Alt+Tab",
        "Alt+F4",
        "Alt+Space",
        "Super+L",
        "Super+D",
    ];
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
    fn name(self) -> &'static str {
        match self {
            Self::Accent => "Custom colour",
            Self::PlayPause => "Play or pause",
            Self::Previous => "Previous",
            Self::Next => "Next",
            Self::QuickSearch => "Quick search",
            Self::Port => "Port",
            Self::DiscordId => "Custom app ID",
            Self::Minutes =>
            /* tr */
            {
                "Minutes"
            }
            Self::Proxy => "Proxy",
            Self::Brainz => "ListenBrainz token",
            Self::Lastfm => "Last.fm API settings",
        }
    }

    fn value(self, p: &Settings) -> String {
        match self {
            Self::Accent => p.custom_accent.to_string(),
            Self::PlayPause => p
                .hotkeys
                .as_ref()
                .map(|k| k.play_pause.clone())
                .unwrap_or_default(),
            Self::Next => p
                .hotkeys
                .as_ref()
                .map(|k| k.next.clone())
                .unwrap_or_default(),
            Self::Previous => p
                .hotkeys
                .as_ref()
                .map(|k| k.previous.clone())
                .unwrap_or_default(),
            Self::QuickSearch => p.quick_search_key.clone(),
            Self::Port => p.local_api_port.to_string(),
            Self::DiscordId => p.discord_options.custom_app_id.clone(),
            Self::Minutes => p.discord_options.clear_after_minutes.to_string(),
            Self::Proxy => featherplay_proxy::split_credentials(&p.proxy)
                .ok()
                .flatten()
                .map(|(address, _)| address)
                .unwrap_or_default(),
            Self::Brainz | Self::Lastfm => String::new(),
        }
    }

    fn secure(self) -> bool {
        matches!(
            self,
            Self::DiscordId | Self::Proxy | Self::Brainz | Self::Lastfm
        )
    }

    fn change(self, p: &Settings, raw: &str) -> Result<Change, &'static str> {
        let v = raw.trim();
        Ok(match self {
            Self::Accent => Change::CustomAccent(
                AccentColour::parse(v)
                    .ok_or("Type a colour as # and 6 letters or digits, like #4390EE.")?,
            ),
            Self::PlayPause | Self::Next | Self::Previous => {
                let mut keys = p
                    .hotkeys
                    .clone()
                    .ok_or(/* tr */ "Turn on global hotkeys first.")?;
                match self {
                    Self::PlayPause => keys.play_pause = v.into(),
                    Self::Next => keys.next = v.into(),
                    _ => keys.previous = v.into(),
                }
                Change::Hotkeys(Some(keys))
            }
            Self::QuickSearch => Change::QuickSearchKey(v.into()),
            Self::Port => Change::LocalApiPort(port(v)?),
            Self::DiscordId | Self::Minutes => {
                let mut o = p.discord_options.clone();
                if self == Self::DiscordId {
                    if !is_valid_discord_app_id(v) {
                        return Err(
                            /* tr */ "Enter a Discord application ID of 17 to 20 digits.",
                        );
                    }
                    o.custom_app_id = v.into();
                } else {
                    o.clear_after_minutes = v
                        .parse::<u32>()
                        .ok()
                        .filter(|m| *m <= DiscordOptions::MAX_MINUTES)
                        .ok_or(/* tr */ "Enter a number from 0 to 1440.")?;
                }
                Change::DiscordOptions(o)
            }
            Self::Proxy => {
                featherplay_proxy::split_credentials(v)
                    .map_err(|_| /* tr */ "Invalid proxy address.")?;
                Change::Proxy(v.into())
            }
            Self::Brainz => return Err("Paste your user token first."),
            Self::Lastfm => return Err("Enter both the API key and the shared secret."),
        })
    }

    pub(super) fn begin(self, s: &mut State, tx: &mut rune::Tx) {
        let mut draft = TextEdit::new(self.value(&s.settings));
        draft.set_secure(self.secure());
        s.preferences.editor = Some(Editor {
            field: self,
            draft,
            secret: (self == Self::Lastfm).then(|| TextEdit::default().secure()),
        });
        tx.focus(format!("pref-edit-{}", self.name()), true);
    }

    fn commit(self, s: &mut State) {
        if s.page != crate::Page::Settings {
            return;
        }
        let Some(editor) = s.preferences.editor.as_ref().filter(|e| e.field == self) else {
            return;
        };
        if self == Self::Lastfm && !cfg!(feature = "probe") {
            let Some(secret) = editor.secret.as_ref() else {
                return;
            };
            let key = editor.draft.text.trim();
            let secret = secret.text.trim();
            let valid =
                |text: &str| text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
            if !valid(key) || !valid(secret) {
                s.notice(s.tr("A Last.fm API key and its shared secret are 32 letters and digits each. Copy them again from last.fm/api/accounts."));
                return;
            }
            let keys = ApiKeys {
                key: key.to_owned(),
                secret: secret.to_owned(),
            };
            if s.send(Action::Account(AccountAction::LastfmKeys(Some(keys)))) {
                s.preferences.editor = None;
                s.settings.lastfm_enabled = false;
            }
            return;
        }
        if self == Self::Brainz && !cfg!(feature = "probe") && !editor.draft.text.trim().is_empty()
        {
            let token = Token(editor.draft.text.trim().to_owned());
            if s.send(Action::Account(AccountAction::ListenbrainzSave(token))) {
                s.preferences.editor = None;
            }
            return;
        }
        match self.change(&s.settings, &editor.draft.text) {
            Ok(change) => {
                if save(s, change) {
                    s.preferences.editor = None;
                }
            }
            Err(message) => s.notice(s.tr(message)),
        }
    }
}

// The Discord ID is always editable, even when another service has a draft.
// Keep the saved value masked and do not write on blur or Escape.
fn discord_id(s: &State, id: &str, label: &str) -> rune::El {
    use featherplay_core::tr;

    let saved = &s.settings.discord_options.custom_app_id;
    let fallback;
    let draft = match &s.preferences.discord_id {
        Some(edit) => edit,
        None => {
            fallback = TextEdit::new(saved).secure();
            &fallback
        }
    };
    let dirty = &draft.text != saved && !draft.text.is_empty();
    let clearable = !draft.text.is_empty() || !saved.is_empty();
    let t = &s.theme;
    let field = input(s, id, label, draft)
        .secure()
        .placeholder(tr!("Default (featherplay)"), t.dim)
        .min_w(112.)
        .max_w(196.)
        .on_edit(|s: &mut State| {
            s.preferences.discord_id.get_or_insert_with(|| {
                TextEdit::new(&s.settings.discord_options.custom_app_id).secure()
            })
        })
        .on_input_key(|s: &mut State, event: &rune::KeyEvent, _| {
            event.key == rune::Key::Escape && s.preferences.discord_id.take().is_some()
        })
        .on_submit(|s: &mut State, _| apply_id(s, false));
    let apply = button(t, "pref-discord-apply", tr!("Apply"), dirty)
        .label(tr!("Apply custom app ID"))
        .disabled(!dirty)
        .layer_opacity(if dirty { 1. } else { 0.4 })
        .on_press(|s: &mut State| apply_id(s, false));
    let clear = button(t, "pref-discord-default", tr!("Clear"), false)
        .label(tr!("Clear custom app ID"))
        .disabled(!clearable)
        .layer_opacity(if clearable { 1. } else { 0.4 })
        .on_press(|s: &mut State| apply_id(s, true));
    options().gap(8.).child(field).child(apply).child(clear)
}

fn apply_id(s: &mut State, clear: bool) {
    if s.page != crate::Page::Settings {
        return;
    }
    let raw = if clear {
        ""
    } else if let Some(edit) = &s.preferences.discord_id {
        edit.text.trim()
    } else {
        return;
    };
    if raw == s.settings.discord_options.custom_app_id {
        s.preferences.discord_id = None;
        return;
    }
    match Field::DiscordId.change(&s.settings, raw) {
        Ok(change) => {
            if save(s, change) {
                s.preferences.discord_id = None;
            }
        }
        Err(message) => s.notice(s.tr(message)),
    }
}

impl Form<'_> {
    pub(super) fn edit(&mut self, field: Field) {
        let name = field.name();
        if !self.matches(name) {
            return;
        }
        let s = self.s;
        let t = &s.theme;
        let label = s.tr(name);
        let id = format!("pref-edit-{name}");
        if field == Field::DiscordId {
            let controls = discord_id(s, &id, &label);
            let stacked = self.width < 720.;
            let controls = if stacked { controls } else { controls.w(363.) };
            self.push_field(name, controls, stacked);
        } else if let Some(editor) = s.preferences.editor.as_ref().filter(|e| e.field == field) {
            let cancel = move |s: &mut State, event: &rune::KeyEvent, tx: &mut rune::Tx| {
                if event.key != rune::Key::Escape {
                    return false;
                }
                s.preferences.editor = None;
                tx.focus(format!("pref-edit-{name}"), true);
                true
            };
            let first = input(s, &id, &label, &editor.draft)
                .on_edit_opt(move |s: &mut State| {
                    s.preferences
                        .editor
                        .as_mut()
                        .filter(|e| e.field == field)
                        .map(|e| &mut e.draft)
                })
                .on_input_key(cancel)
                .on_submit(move |s: &mut State, tx| {
                    if field == Field::Lastfm {
                        tx.focus("pref-shared-secret", true);
                    } else {
                        field.commit(s);
                    }
                });
            let first = if field.secure() {
                first.secure()
            } else {
                first
            };
            let mut fields = col().gap(8.);
            if let Some(secret) = &editor.secret {
                let key = s.tr("API key");
                let name = s.tr("Shared secret");
                let second = input(s, "pref-shared-secret", &name, secret)
                    .secure()
                    .on_edit_opt(|s: &mut State| s.preferences.editor.as_mut()?.secret.as_mut())
                    .on_input_key(cancel)
                    .on_submit(|s: &mut State, _| Field::Lastfm.commit(s));
                fields = fields
                    .child(body(t, &key))
                    .child(first.label(key))
                    .child(body(t, &name))
                    .child(second);
            } else {
                fields = fields.child(first);
            }
            let actions = options()
                .child(
                    button(t, "pref-save", &s.tr("Save"), true)
                        .on_press(move |s: &mut State| field.commit(s)),
                )
                .child(
                    button(t, "pref-cancel", &s.tr("Cancel"), false)
                        .on_press(|s: &mut State| s.preferences.editor = None),
                );
            self.field(name, fields.child(actions), true);
        } else {
            let value = field.value(&s.settings);
            let mut line = options();
            if !value.is_empty() {
                line = line.child(body(t, &value).max_lines(0).wrap_anywhere());
            }
            let edit = button(t, &id, &s.tr("Edit"), false)
                .label(format!("{} {label}", s.tr("Edit")))
                .on_press(move |s: &mut State, tx: &mut rune::Tx| field.begin(s, tx));
            self.field(name, line.child(edit), field == Field::Proxy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
