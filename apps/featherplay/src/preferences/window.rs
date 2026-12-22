use featherplay_controller::controller::{AccountAction, Action, Change, QueueAction};
use featherplay_core::i18n;
use featherplay_platform::{Feature, supports};
use featherplay_store::{
    Accent, Backdrop, BarVisualizer, CardSize, CloseAction, ColourTheme, LyricsSize, ReduceMotion,
    Renderer, Settings, StripSize, TRANSLATION_FOLLOWS_APP, ThemeMode,
};

use super::{Form, State, editor::Field, options};
#[cfg(not(feature = "probe"))]
use crate::ui::button;

fn languages(f: &mut Form<'_>, lyrics: bool) {
    let p = &f.s.settings;
    let (name, selected, first) = if lyrics {
        (
            "Translation language",
            p.lyrics_translation_target.as_str(),
            (TRANSLATION_FOLLOWS_APP, /* tr */ "Same as the app"),
        )
    } else {
        (
            "Language",
            p.language.as_str(),
            ("system", /* tr */ "System"),
        )
    };
    let choices = [first, ("en", /* tr */ "English")].into_iter().chain(
        i18n::languages()
            .iter()
            .filter(|l| !lyrics || l.code != "qps-ploc")
            .map(|l| (l.code, l.name)),
    );
    let current = choices
        .clone()
        .find(|(code, _)| *code == selected)
        .unwrap_or(first)
        .0;
    if lyrics {
        f.choices(name, current, choices, |_, v| {
            Change::LyricsTranslationTarget(v.into())
        });
    } else {
        f.choices(name, current, choices, |_, v| Change::Language(v.into()));
    }
}

fn contrast(dark: bool) -> ColourTheme {
    if dark {
        ColourTheme::HighContrastDark
    } else {
        ColourTheme::HighContrastLight
    }
}

fn dark(mode: ThemeMode, system_dark: bool) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_dark,
    }
}

// Follow desktop changes without replacing the saved System preference.
pub(crate) fn match_contrast(settings: &mut Settings, dark: bool) {
    if settings.colour_theme.high_contrast() {
        settings.colour_theme = contrast(dark);
    }
}

pub(super) fn save_theme(s: &mut State, change: Change) -> bool {
    let p = &s.settings;
    let paired = match change {
        Change::Theme(mode) if p.colour_theme.high_contrast() => {
            let theme = contrast(dark(mode, s.system_dark));
            (theme != p.colour_theme || p.theme == ThemeMode::System)
                .then_some(Change::ColourTheme(theme))
        }
        Change::ColourTheme(theme)
            if theme.high_contrast() && theme != contrast(dark(p.theme, s.system_dark)) =>
        {
            Some(Change::Theme(if theme == ColourTheme::HighContrastDark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            }))
        }
        _ => None,
    };
    for edit in std::iter::once(change).chain(paired) {
        if !s.send(Action::Account(AccountAction::Set(edit.clone()))) {
            return false;
        }
        edit.apply(&mut s.settings);
    }
    s.update_theme();
    true
}

fn appearance(f: &mut Form<'_>) {
    let s = f.s;
    let p = &s.settings;
    f.choices(
        "Appearance",
        p.theme,
        [
            (ThemeMode::Dark, /* tr */ "Dark"),
            (ThemeMode::Light, "Light"),
            (ThemeMode::System, "System"),
        ],
        |_, v| Change::Theme(v),
    );
    let themes = ColourTheme::ALL.into_iter().zip([
        "Default",
        "Catppuccin Mocha",
        "Catppuccin Latte",
        "Dracula",
        "Nord",
        "Gruvbox Dark",
        "Gruvbox Light",
        /* tr */ "High contrast dark",
        /* tr */ "High contrast light",
    ]);
    f.choices("Theme", p.colour_theme, themes, |_, v| {
        Change::ColourTheme(v)
    });
    #[cfg(not(feature = "probe"))]
    if f.matches("Custom themes") {
        custom_themes(f);
    }
    if p.colour_theme != ColourTheme::Default && !p.colour_theme.high_contrast() {
        f.toggle(
            "Use the theme’s accent",
            |p| p.theme_accent,
            Change::ThemeAccent,
        );
    }
    if p.colour_theme == ColourTheme::Default
        || (!p.theme_accent && !p.colour_theme.high_contrast())
    {
        f.choices(
            "Accent",
            p.accent,
            Accent::ALL.into_iter().zip([
                "From the cover",
                "Red",
                "Rose",
                "Amber",
                "Teal",
                "Violet",
                "Custom…",
            ]),
            |_, v| Change::Accent(v),
        );
        if p.accent == Accent::Custom {
            f.edit(Field::Accent);
        }
    }
    f.choices(
        "Player bar visualizer",
        p.bar_visualizer,
        BarVisualizer::ALL
            .into_iter()
            .zip(["Off", /* tr */ "Bars", /* tr */ "Line"]),
        |_, v| Change::BarVisualizer(v),
    );
    f.choices(
        "Card size",
        p.card_size,
        CardSize::ALL
            .into_iter()
            .zip([/* tr */ "Compact", "Standard", "Large"]),
        |_, v| Change::CardSize(v),
    );
    f.heading("Accessibility");
    f.choices(
        "Zoom",
        p.zoom,
        Settings::ZOOMS
            .into_iter()
            .zip(["80%", "90%", "100%", "110%", "120%", "130%", "140%", "150%"]),
        |_, v| Change::Zoom(v),
    );
    f.choices(
        "Reduce motion",
        p.reduce_motion,
        ReduceMotion::ALL.into_iter().zip(["System", "On", "Off"]),
        |_, v| Change::ReduceMotion(v),
    );
    let system_dark = s.system_dark;
    f.switch("High contrast", p.colour_theme.high_contrast(), move |p| {
        Change::ColourTheme(if p.colour_theme.high_contrast() {
            ColourTheme::Default
        } else {
            contrast(dark(p.theme, system_dark))
        })
    });
    languages(f, false);
}

#[cfg(not(feature = "probe"))]
fn custom_themes(f: &mut Form<'_>) {
    let s = f.s;
    let p = &s.settings;
    let mut list = options();
    for (index, name) in crate::ui::theme_names().into_iter().enumerate() {
        let selected = p.colour_theme == ColourTheme::Custom
            && p.custom_theme.as_deref() == Some(name.as_str());
        list = list.child(
            button(
                &s.theme,
                &format!("pref-theme-custom-{index}"),
                &name,
                selected,
            )
            .on_press(move |s: &mut State| {
                if super::save(s, Change::CustomTheme(Some(name.clone())))
                    && s.settings.colour_theme != ColourTheme::Custom
                {
                    super::save(s, Change::ColourTheme(ColourTheme::Custom));
                }
            }),
        );
    }
    list = list.child(
        button(
            &s.theme,
            "pref-theme-folder",
            &s.tr("Open themes folder"),
            false,
        )
        .on_press(|s: &mut State| {
            let post = s.post();
            s.transport.runtime.spawn_blocking(move || {
                let dir = featherplay_store::Paths::resolve().themes();
                if std::fs::create_dir_all(&dir).is_err()
                    || featherplay_platform::open::path(&dir).is_err()
                {
                    post.send(|s: &mut State| s.notice(s.tr("Couldn't open the themes folder.")));
                }
            });
        }),
    );
    if !s.preferences.refreshing_themes {
        list = list.child(
            button(&s.theme, "pref-theme-refresh", &s.tr("Refresh"), false).on_press(
                |s: &mut State| {
                    if std::mem::replace(&mut s.preferences.refreshing_themes, true) {
                        return;
                    }
                    let post = s.post();
                    s.transport.runtime.spawn_blocking(move || {
                        crate::ui::load_themes(&featherplay_store::Paths::resolve().themes());
                        post.send(|s: &mut State| {
                            s.preferences.refreshing_themes = false;
                            s.update_theme();
                        });
                    });
                },
            ),
        );
    }
    f.field("Custom themes", list, true);
}

pub(super) fn lyrics(f: &mut Form<'_>) {
    let p = &f.s.settings;
    f.heading("Finding lyrics");
    f.toggle("Show lyrics", |p| p.lyrics, Change::Lyrics);
    if !p.lyrics {
        return;
    }
    if !cfg!(feature = "probe") {
        f.toggle(
            "Look up synced lyrics on LRCLIB",
            |p| p.lyrics_lrclib,
            Change::LyricsLrclib,
        );
        f.toggle(
            "Lyrics timed by the word",
            |p| p.lyrics_word_timed,
            Change::LyricsWordTimed,
        );
        f.heading("Translation");
        f.toggle(
            "Translate",
            |p| p.lyrics_translation,
            Change::LyricsTranslation,
        );
        if p.lyrics_translation {
            languages(f, true);
        }
        f.toggle(
            "Romanize",
            |p| p.lyrics_romanization,
            Change::LyricsRomanization,
        );
    }
    f.heading("On screen");
    f.choices(
        "Text size",
        p.lyrics_size,
        LyricsSize::ALL
            .into_iter()
            .zip(["Small", "Medium", "Large"]),
        |_, v| Change::LyricsSize(v),
    );
    f.toggle(
        "Lyrics glow and depth",
        |p| p.lyrics_effects,
        Change::LyricsEffects,
    );
    f.toggle("Mini player lyrics", |p| p.mini_lyrics, Change::MiniLyrics);
    if supports(Feature::DesktopLyrics) {
        f.switch("Desktop lyrics", p.desktop_lyrics.on, |p| {
            let mut strip = p.desktop_lyrics.clone();
            strip.on = !strip.on;
            Change::DesktopLyrics(strip)
        });
        if p.desktop_lyrics.on {
            f.switch("Lock desktop lyrics", p.desktop_lyrics.locked, |p| {
                let mut strip = p.desktop_lyrics.clone();
                strip.locked = !strip.locked;
                Change::DesktopLyrics(strip)
            });
            f.choices(
                "Desktop lyrics size",
                p.desktop_lyrics.size,
                StripSize::ALL.into_iter().zip(["Small", "Medium", "Large"]),
                |p, v| {
                    let mut strip = p.desktop_lyrics.clone();
                    strip.size = v;
                    Change::DesktopLyrics(strip)
                },
            );
        }
    }
}

pub(super) fn window(f: &mut Form<'_>) {
    let s = f.s;
    let p = &s.settings;
    f.heading("Start and close");
    #[cfg(not(feature = "probe"))]
    super::startup_apps::controls(f);
    let tray = crate::desktop::can_hide(s);
    // The probe models an enabled login entry without registering one.
    #[cfg(not(feature = "probe"))]
    let at_login = s.preferences.startup_apps.login == Some(true);
    #[cfg(feature = "probe")]
    let at_login = true;
    if at_login {
        f.toggle(
            if tray {
                "Start in the tray"
            } else {
                /* tr */
                "Start minimised"
            },
            |p| p.start_in_tray,
            Change::StartInTray,
        );
    }
    if tray {
        f.choices(
            "When I close the window",
            p.close_action,
            [
                (CloseAction::Ask, "Ask"),
                (CloseAction::Quit, "Close featherplay"),
                (CloseAction::Tray, "Keep playing in the tray"),
            ],
            |_, v| Change::CloseAction(v),
        );
        f.toggle(
            "Turn off the mini player",
            |p| p.tray_click_opens_window,
            Change::TrayClickOpensWindow,
        );
    }
    f.heading("Look and language");
    appearance(f);
    f.heading("Notifications and hints");
    f.toggle(
        "Track notifications",
        |p| p.notifications,
        Change::Notifications,
    );
    f.toggle("Show tooltips", |p| p.tooltips, Change::Tooltips);
    f.toggle(
        "Show settings in search suggestions",
        |p| p.settings_in_suggestions,
        Change::SettingsInSuggestions,
    );
    f.toggle(
        "Collapse sidebar",
        |p| p.sidebar_collapsed,
        Change::SidebarCollapsed,
    );
    f.toggle(
        "Show library as a list",
        |p| p.library_list_view,
        Change::LibraryListView,
    );
    let name = /* tr */ "Now playing side panel";
    let toggle = super::switch_control(s, "pref-side-panel", name, p.nowplaying_side_open)
        .on_press(|s: &mut State| {
            let open = !s.settings.nowplaying_side_open;
            if s.send(Action::Queue(QueueAction::SidePanelOpen(open))) {
                s.settings.nowplaying_side_open = open;
            }
        });
    f.field(name, options().child(toggle), false);
    if supports(Feature::GlobalHotkeys) {
        f.heading("Keyboard shortcuts");
        f.switch("Global hotkeys", p.hotkeys.is_some(), |p| {
            Change::Hotkeys(p.hotkeys.is_none().then(super::editor::default_keys))
        });
        if p.hotkeys.is_some() {
            for field in [Field::PlayPause, Field::Next, Field::Previous] {
                f.edit(field);
            }
        }
        f.toggle(
            "Quick search from anywhere",
            |p| p.quick_search,
            Change::QuickSearch,
        );
        if p.quick_search {
            f.edit(Field::QuickSearch);
        }
    }
    f.heading("Display");
    if supports(Feature::OwnTitleBar) {
        f.choices(
            "Title bar",
            p.system_title_bar,
            [(false, /* tr */ "Integrated"), (true, "System")],
            |_, value| Change::SystemTitleBar(value),
        );
        #[cfg(target_os = "linux")]
        if f.matches("Title bar") && p.system_title_bar != s.transport.settings.system_title_bar {
            f.note(&s.tr("Restart featherplay to change the title bar."));
        }
    }
    if supports(Feature::Backdrop) {
        f.choices(
            "Background",
            p.backdrop,
            [
                (Backdrop::Solid, /* tr */ "Solid"),
                (Backdrop::Mica, /* tr */ "Mica"),
                (Backdrop::MicaAlt, /* tr */ "Mica Alt"),
            ],
            |_, v| Change::Backdrop(v),
        );
        #[cfg(all(windows, not(feature = "probe")))]
        if f.matches("Background")
            && let Some(message) = s.appearance.background_note(p)
        {
            f.note(&s.tr(message));
        }
    }
    f.toggle("Frosted glass", |p| p.frosted_glass, Change::FrostedGlass);
    f.choices(
        "Draw with",
        p.renderer,
        [
            (Renderer::Gpu, /* tr */ "Graphics card"),
            (Renderer::Software, /* tr */ "Processor"),
        ],
        |_, v| Change::Renderer(v),
    );
    if !f.matches("Draw with") {
        return;
    }
    #[cfg(not(feature = "probe"))]
    if let Some(tier) = s.appearance.renderer() {
        f.note(&s.tr(if tier.is_hardware() {
            "Drawing with the graphics card"
        } else {
            "Drawing with the processor"
        }));
    }
    if let Some(renderer) = s.renderer.pending() {
        f.note(&s.tr(match renderer {
            Renderer::Gpu => "Switching to the graphics card…",
            Renderer::Software => "Switching to the processor…",
        }));
    } else if let Some(reason) = s.renderer.failure() {
        f.note(&s.tr(reason));
    }
}

pub(super) fn home(f: &mut Form<'_>) {
    let p = &f.s.settings;
    f.toggle("Shortcuts", |p| p.shortcuts, Change::Shortcuts);
    if p.shortcuts {
        f.toggle(
            "Suggest from what you play",
            |p| p.shortcut_suggestions,
            Change::ShortcutSuggestions,
        );
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn high_contrast_follows_appearance_and_the_opposite_card_changes_it() {
    use super::save;
    use ColourTheme::{CatppuccinMocha, HighContrastDark, HighContrastLight};
    use ThemeMode::{Dark, Light, System};

    let mut s = crate::probe::start("settings", true).unwrap();
    assert!(save(&mut s, Change::Theme(Light)));
    assert!(save(&mut s, Change::ColourTheme(CatppuccinMocha)));
    assert!(s.theme.dark);
    assert_eq!(s.settings.theme, Light);
    assert!(save(&mut s, Change::ColourTheme(HighContrastLight)));
    assert!(s.theme.high_contrast && !s.theme.dark);
    let mut actions = s.transport.capture_actions();
    assert!(save(&mut s, Change::Theme(Dark)));
    assert_eq!(s.settings.colour_theme, HighContrastDark);
    assert!(s.theme.high_contrast && s.theme.dark);
    assert!(save(&mut s, Change::ColourTheme(HighContrastLight)));
    assert_eq!(s.settings.theme, Light);
    assert!(!s.theme.dark);
    s.transport.restore_actions();
    for expected in [Dark, Light] {
        let mut saved = Settings::default();
        for _ in 0..2 {
            let Action::Account(AccountAction::Set(change)) = actions.try_recv().unwrap() else {
                panic!("expected a settings change")
            };
            change.apply(&mut saved);
        }
        assert_eq!(saved.theme, expected);
        assert_eq!(saved.colour_theme, contrast(expected == Dark));
    }

    s.system_dark = true;
    assert!(save(&mut s, Change::Theme(System)));
    assert_eq!(s.settings.colour_theme, HighContrastDark);
    s.system_dark = false;
    s.update_theme();
    assert_eq!(s.settings.colour_theme, HighContrastLight);
    assert!(!s.theme.dark);
    assert!(save(&mut s, Change::ColourTheme(HighContrastLight)));
    assert_eq!(s.settings.theme, System);
    assert!(save(&mut s, Change::ColourTheme(HighContrastDark)));
    assert_eq!(s.settings.theme, Dark);
}
