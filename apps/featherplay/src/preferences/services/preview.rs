//! Discord's own outgoing activity model, rendered locally beside the options.
use std::time::{Duration, SystemTime};

use featherplay_controller::{controller::now_playing, presence::Status};
use featherplay_core::tr;
use featherplay_integrations::{NowPlaying, discord};
use featherplay_store::{DiscordOptions, DiscordStatusText};
use rune::{Align, Color, Cx, El, col, el, row};

use crate::preferences::{Tab, index, section_icon};
use crate::ui::{Theme, brand, meta, motion, title, track_duration};
use crate::{State, art};

pub(super) const GAP: f32 = 32.;
pub(super) const CARD: &str = "discord-profile";
pub(super) const STATUS: &str = "discord-status";
pub(super) const ACTIVITY: &str = "discord-activity";
pub(super) const LINKS: &str = "discord-links";
pub(super) const TIME: &str = "discord-time";
pub(super) const BUTTON: &str = "discord-button";

// Width inside the form's two insets. Keep 480 for settings when possible,
// then let them narrow to 400 once the profile reaches its minimum.
pub(super) fn width(inner: f32, searching: bool) -> Option<f32> {
    (!searching && inner >= 400. + GAP + 340.).then(|| (inner - GAP - 480.).clamp(340., 400.))
}

fn sample() -> NowPlaying {
    NowPlaying {
        track_id: Some("sample".into()),
        title: tr!("Song title").into(),
        artist: tr!("Artist").into(),
        artist_id: Some("sample".into()),
        album: Some(tr!("Album").into()),
        album_id: None,
        art_url: None,
        playing: true,
        position: Duration::from_secs(72),
        duration: Some(Duration::from_secs(210)),
        speed: 1.,
    }
}

fn labels(o: &DiscordOptions, card: &discord::Card) -> (&'static str, String) {
    let heading = if o.valid_custom_app_id().is_some() {
        tr!("Listening to Custom app")
    } else {
        tr!("Listening to featherplay")
    };
    let named = match card.status_text {
        DiscordStatusText::App => None,
        DiscordStatusText::Artist => card.state.as_deref(),
        DiscordStatusText::Title => Some(card.details.as_str()),
    };
    (
        heading,
        named.map_or_else(|| heading.to_owned(), |name| tr!("Listening to {}", name)),
    )
}

fn note(t: &Theme, text: &str) -> El {
    let ink = if t.themed || t.high_contrast {
        t.dim
    } else {
        Color::srgb(if t.dark { 0x909090 } else { 0x6b6b6b })
    };
    meta(t, text)
        .color(ink)
        .w_full()
        .max_lines(0)
        .wrap_anywhere()
}

struct Profile<'a> {
    s: &'a State,
    live: bool,
}

pub(super) fn pane(s: &State, cx: &Cx<State>, width: f32) -> El {
    let status = s.preferences.services.discord;
    let live = s.settings.discord && status == Some(Status::Connected);
    let caption = match status {
        _ if live => tr!("Preview · how friends see you"),
        Some(Status::Unavailable) => tr!("Preview · This build has no Discord app ID"),
        _ if !s.settings.discord => tr!("Preview · Discord status is off"),
        Some(Status::Connecting) => tr!("Preview · Connecting to Discord…"),
        _ => tr!("Preview · Not connected to Discord"),
    };
    let hint = if s.current().is_some() {
        tr!("Hover an option to see what it changes.")
    } else {
        tr!(
            "Nothing is playing, so a sample song stands in. Hover an option to see what it changes."
        )
    };
    // Measure only heights. On a short page the banner scrolls out first,
    // keeping the activity above the player. Rune clamps to the section end.
    let viewport = cx.layout_with(index::LIST, |r| r[3]);
    let end = cx.layout_with("pref-discord-profile", |r| r[3]);
    let top = viewport
        .zip(end)
        .map_or(20., |(h, end)| (h - end - 12.).min(20.));
    let profile = Profile { s, live };
    col()
        .w(width)
        .self_start()
        .gap(12.)
        .sticky_top(top)
        .child(
            col()
                .key("pref-discord-profile")
                .gap(12.)
                .child(note(&s.theme, caption))
                .child(profile.card().layer_opacity(if live { 1. } else { 0.5 })),
        )
        .child(note(&s.theme, hint))
}

impl Profile<'_> {
    // Share hover across columns without committing a new view on pointer
    // motion. Keep the mark behind the content and out of text measurement.
    fn mark(&self, part: &'static str, node: El, radius: f32) -> El {
        if !self.live || self.s.theme.hover_held {
            return node;
        }
        let t = &self.s.theme;
        let mut rim = el()
            .key(part)
            .w_full()
            .h_full()
            .radius(radius)
            .border(if part == CARD { 2. } else { 1. }, Color::TRANSPARENT)
            .group_border(t.dim);
        if part != CARD {
            rim = rim.group_fill(t.selected());
        }
        // The text and time need breathing room inside the outline. The
        // other parts already have their own padding.
        let (x, y) = if matches!(part, LINKS | TIME) {
            (Some(-8.), Some(-4.))
        } else {
            (Some(0.), Some(0.))
        };
        node.child(motion::row(
            el().pin(x, y, x, y)
                .hover_group_shared(part)
                .hover_passes_below()
                .child(rim)
                .a11y_hidden(),
        ))
    }

    fn card(&self) -> El {
        let s = self.s;
        let t = &s.theme;
        let o = &s.settings.discord_options;
        // Even when paused the preview shows what friends will see on resume.
        let track = s.current().map_or_else(sample, |track| {
            now_playing(track, true, Duration::from_millis(s.position_ms))
        });
        let card = discord::card(&track, SystemTime::now(), o);
        let (heading, status) = labels(o, &card);
        let mut pill = col()
            .self_start()
            .max_w_full()
            .px(8.)
            .py(3.)
            .radius(6.)
            .fill(t.hover);
        if self.live && !t.hover_held {
            pill = pill.hover_group_shared(STATUS);
        }
        let pill = self.mark(STATUS, pill, 6.).child(
            meta(t, &status)
                .group_color(t.text)
                .help_when_truncated(&status),
        );
        let view = col()
            .key("pref-discord-preview")
            .role("group")
            .label(tr!("Discord preview"))
            .fill(t.bg)
            .border(
                1.,
                if t.high_contrast {
                    t.border
                } else {
                    t.overlay(0.051, 0.078)
                },
            )
            .radius(16.)
            .shadow(8., 24., Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }))
            .child(self.banner())
            .child(
                col()
                    .px(16.)
                    .pb(16.)
                    .gap(16.)
                    .child(col().gap(4.).child(title(t, tr!("You"), 20.)).child(pill))
                    .child(self.activity(&track, &card, heading)),
            );
        self.mark(CARD, view, 16.)
    }

    fn banner(&self) -> El {
        let s = self.s;
        let t = &s.theme;
        let dominant = s
            .current()
            .and_then(art::track_url)
            .and_then(|url| art::dominant_for(s, &url));
        let (from, to) = if let Some(colour) = dominant {
            let wash = t.cover_wash(colour).alpha(1.);
            (wash, wash.brightness(1.4))
        } else if t.dark {
            (Color::srgb(0x2e2e2e), Color::srgb(0x5c5c5c))
        } else {
            (Color::srgb(0x8a8a8a), Color::srgb(0xb8b8b8))
        };
        #[cfg(not(feature = "probe"))]
        let photo = crate::account::active_identity(s).and_then(|id| id.photo.as_deref());
        #[cfg(feature = "probe")]
        let photo: Option<&str> = None;
        // Reuse the sidebar photo only once it has decoded.
        let face = if let Some(url) = photo.filter(|url| art::dominant_for(s, url).is_some()) {
            s.image(Some(url), 76.)
                .clip_rounded(38.)
                .role("image")
                .label(tr!("Your profile picture"))
        } else {
            row()
                .size(76., 76.)
                .radius(38.)
                .fill(if t.themed {
                    t.raised
                } else {
                    Color::srgb(if t.dark { 0x3a3a3a } else { 0xe0e0e0 })
                })
                .center()
                .child(section_icon(Tab::Account, 36., t.text))
        };
        col()
            .h(164.)
            .child(
                el().pin(Some(1.), Some(1.), Some(1.), None)
                    .h(112.)
                    .clip_corners([15., 15., 0., 0.])
                    .linear_gradient(120f32.to_radians(), [(0., from), (1., to)]),
            )
            .child(
                row()
                    .absolute(16., 68.)
                    .size(88., 88.)
                    .radius(44.)
                    .center()
                    .fill(t.bg)
                    .child(face)
                    .child(
                        el().absolute(62., 62.)
                            .size(24., 24.)
                            .radius(12.)
                            .fill(Color::srgb(if t.dark { 0x9fd5a6 } else { 0x1a7431 }))
                            .border(5., t.bg),
                    ),
            )
    }

    fn activity(&self, track: &NowPlaying, card: &discord::Card, heading: &str) -> El {
        let s = self.s;
        let t = &s.theme;
        let cover = s
            .current()
            .map_or_else(|| s.image(None, 80.), |track| s.cover(track, 80.));
        let art = cover.child(
            row()
                .absolute(60., 60.)
                .size(26., 26.)
                .radius(13.)
                .center()
                .fill(t.bg)
                .border(3., t.panel)
                .child(brand(14.)),
        );
        let text = |line: El, value: &str, linked, ink| {
            let label = line.help_when_truncated(value);
            if linked {
                col()
                    .self_start()
                    .max_w_full()
                    .hover_group_pointer()
                    .hit()
                    .child(label)
                    .child(
                        el().pin(Some(0.), None, Some(0.), Some(2.))
                            .h(1.)
                            .group_fill(ink),
                    )
            } else {
                label
            }
        };
        let mut links = self.mark(LINKS, col(), 8.).child(text(
            title(t, &card.details, 14.),
            &card.details,
            card.details_url.is_some(),
            t.text,
        ));
        if let Some(artist) = &card.state {
            links = links.child(text(
                meta(t, artist),
                artist,
                card.state_url.is_some(),
                t.dim,
            ));
        }
        let mut lines = col().min_w(0.).grow(1.).gap(2.).child(links);
        if let Some(album) = &card.image_text {
            lines = lines.child(meta(t, album).help_when_truncated(album));
        }
        if card.start.is_some() && card.end.is_none() {
            let secs = track.position.as_secs();
            let clock = if secs >= 3600 {
                format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
            } else {
                format!("{}:{:02}", secs / 60, secs % 60)
            };
            lines = lines.child(
                self.mark(TIME, col().key("pref-discord-elapsed"), 8.)
                    .child(meta(t, &tr!("{} elapsed", clock))),
            );
        }
        let block = col().padding(14.).gap(12.).radius(12.).fill(t.panel);
        let mut block = self
            .mark(ACTIVITY, block, 12.)
            .child(title(t, heading, 12.).help_when_truncated(heading))
            .child(row().gap(14.).center_y().child(art).child(lines));
        if let Some(total) = track.duration.filter(|_| card.end.is_some()) {
            let progress = (track.position.as_secs_f32() / total.as_secs_f32()).clamp(0., 1.);
            let rail = row()
                .h(4.)
                .grow(1.)
                .radius(2.)
                .fill(t.overlay(0.149, 0.122))
                .child(el().h(4.).radius(2.).fill(t.text).grow(progress))
                .child(el().grow(1. - progress));
            let bar = self
                .mark(TIME, row().key("pref-discord-progress"), 8.)
                .gap(10.)
                .center_y()
                .child(track_duration(t, track.position))
                .child(rail)
                .child(track_duration(t, total));
            block = block.child(bar);
        }
        if let Some((label, _)) = &card.button {
            // A picture of the button, with no press target or tab stop.
            let button = row()
                .key("pref-discord-play")
                .h(34.)
                .center()
                .fill(t.hover)
                .radius(6.);
            let button = self
                .mark(BUTTON, button, 6.)
                .child(title(t, label, 12.).help_when_truncated(label));
            block = block.child(
                col().gap(8.).child(button).child(
                    note(t, tr!("Discord shows this button to others, not to you."))
                        .align(Align::Center),
                ),
            );
        }
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::services::step_minutes;

    #[test]
    fn profile_uses_the_music_and_only_the_committed_valid_custom_id() {
        let mut options = DiscordOptions::default();
        let mut track = sample();
        assert_eq!(track.position, Duration::from_secs(72));
        assert_eq!(track.duration, Some(Duration::from_secs(210)));
        track.title = "Evening".into();
        track.artist = "Sample Artist".into();
        for (choice, name) in [
            (DiscordStatusText::Artist, "Sample Artist"),
            (DiscordStatusText::Title, "Evening"),
        ] {
            options.status_text = choice;
            let card = discord::card(&track, SystemTime::now(), &options);
            assert_eq!(labels(&options, &card).1, tr!("Listening to {}", name));
            assert!(card.details_url.is_some() && card.state_url.is_some());
        }
        options.status_text = DiscordStatusText::App;
        for (id, expected) in [
            ("invalid", tr!("Listening to featherplay")),
            ("123456789012345678", tr!("Listening to Custom app")),
            ("", tr!("Listening to featherplay")),
        ] {
            options.custom_app_id = id.into();
            let card = discord::card(&track, SystemTime::now(), &options);
            assert_eq!(labels(&options, &card), (expected, expected.to_owned()));
        }
    }

    #[test]
    fn pause_stepper_accepts_typed_values_between_presets() {
        for (minutes, shorter, longer) in [(0, 0, 1), (10, 5, 15), (25, 20, 30), (120, 60, 120)] {
            assert_eq!(step_minutes(minutes, false), shorter);
            assert_eq!(step_minutes(minutes, true), longer);
        }
    }

    #[cfg(feature = "probe")]
    #[test]
    fn discord_section_keeps_the_card_beside_options_and_out_of_search() {
        use crate::preferences::{Form, Query, services};
        use featherplay_store::DiscordTime;
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("still-settings-discord", true).unwrap();
        let mut rt = Runtime::new(
            s,
            |s, cx| {
                let filter = Query::new(&s.preferences.search.text, 2);
                let mut form = Form {
                    s,
                    width: cx.window_size().0 - 48.,
                    inset: 24.,
                    filter: &filter,
                    topic: None,
                    count: 0,
                    entries: Vec::new(),
                    groups: Vec::new(),
                };
                services::discord(&mut form, cx, !filter.is_empty());
                crate::ui::plain_scroll(index::LIST).children(form.groups)
            },
            (820., 700.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        rt.frame(0.1);
        let key = "pref-discord-preview";
        let [x, _, w, _] = rt.presented(key).unwrap().0;
        let [left, _, switch, _] = rt.presented("pref-Discord status").unwrap().0;
        assert!(x > left + switch && w >= 340. && x + w <= 821.);
        assert!(rt.find("pref-discord-progress").is_some());
        assert!(rt.find("pref-discord-play").is_some());
        rt.set_viewport((1352., 1024.), 1.);
        rt.frame(0.);
        for (option, part) in [
            ("pref-Play song button", BUTTON),
            ("pref-Time", TIME),
            ("pref-Status text", STATUS),
        ] {
            let (x, y) = rt.find(option).unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.);
            rt.frame(0.2);
            let elements = rt.elements();
            for other in [BUTTON, TIME, STATUS] {
                let lit = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(other))
                    .and_then(|e| e.effective_fill)
                    .is_some_and(|c| c.a > 0.);
                assert_eq!(lit, part == other, "{option} -> {other}");
            }
        }
        rt.pointer_leave();
        let (_, minus) = rt.find("pref-discord-shorter").unwrap();
        let (_, toggle) = rt.find("pref-Clear after a pause").unwrap();
        assert!((minus - toggle).abs() < 2.);
        assert!(rt.find("pref-row-Minutes").is_none());
        rt.click("pref-edit-Minutes");
        rt.frame(0.);
        assert!(rt.find("pref-save").is_some());
        assert!(rt.find("pref-discord-longer").is_none());
        rt.click("pref-cancel");
        rt.frame(0.);
        assert!(rt.find("pref-discord-longer").is_some());
        rt.set_viewport((820., 430.), 1.);
        rt.frame(0.);
        rt.frame(0.1);
        for offset in [200., 260.] {
            rt.update(|_, tx| tx.scroll_to_y(index::LIST, offset));
            rt.frame(0.);
            let [_, y, _, h] = rt.presented(key).unwrap().0;
            assert!((y + h - 418.).abs() < 2., "card bottom at {}", y + h);
        }
        rt.update(|s, _| {
            s.player = None;
            s.settings.discord_options.time = DiscordTime::Elapsed;
            s.settings.discord_options.play_button = false;
        });
        rt.frame(0.);
        assert!(rt.find("pref-discord-progress").is_none());
        assert!(rt.find("pref-discord-play").is_none());
        assert!(rt.find("pref-discord-elapsed").is_some());
        rt.update(|s, _| s.settings.discord_options.time = DiscordTime::Off);
        rt.frame(0.);
        assert!(rt.find("pref-discord-elapsed").is_none());
        rt.set_viewport((812., 700.), 1.);
        rt.frame(0.);
        assert!(rt.find(key).is_none());
        assert!(rt.find("pref-Links").is_some());
        rt.set_viewport((920., 700.), 1.);
        rt.update(|s, _| {
            s.settings.discord = false;
            s.preferences.services.discord = Some(Status::Unavailable);
        });
        rt.frame(0.);
        assert!(rt.find(key).is_some());
        assert!(rt.find("pref-Links").is_none());
        rt.update(|s, _| s.preferences.search = rune::TextEdit::new("Custom app ID"));
        rt.frame(0.);
        assert!(rt.find(key).is_none());
        assert!(rt.find("pref-edit-Custom app ID").is_some());
    }

    /// Where the Discord chapter ends up at one window width.
    #[cfg(feature = "probe")]
    #[derive(Debug)]
    struct Chapter {
        list: f32,
        /// From the end of the last row to the next chapter.
        gap: f32,
        /// The same distance after the chapter above.
        normal: f32,
        preview: bool,
    }

    #[cfg(feature = "probe")]
    fn chapter(width: f32, status: Status, on: bool) -> Chapter {
        let mut s = crate::probe::start("still-settings-discord", true).unwrap();
        s.settings.reduce_motion = featherplay_store::ReduceMotion::On;
        s.settings.discord = on;
        s.preferences.services.discord = Some(status);
        let mut rt = crate::shell::app(s).headless_runtime((width, 900.), rune::Env::new(true, 1.));
        for _ in 0..4 {
            rt.frame(0.1);
        }
        let elements = rt.elements();
        let rect = |key: &str| {
            let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
            found.unwrap_or_else(|| panic!("no {key}")).rect
        };
        // Rows sit in rounded panels. The preview's own card is not one.
        let panel = rt.state.theme.panel;
        let after = |tab: Tab, next: Tab| {
            let [x, y, _, h] = rect(&format!("preferences-section-{}", tab as usize));
            let end = elements
                .iter()
                .filter(|e| e.radius == 16. && e.effective_fill == Some(panel))
                .map(|e| e.rect)
                .filter(|r| r[0] == x && r[1] >= y && r[1] < y + h)
                .map(|r| r[1] + r[3])
                .fold(f32::NAN, f32::max);
            rect(&format!("preferences-section-{}", next as usize))[1] - end
        };
        // Probe builds leave out Local API, so Window comes next.
        Chapter {
            list: rect(index::LIST)[2],
            gap: after(Tab::Discord, Tab::Window),
            normal: after(Tab::Scrobbling, Tab::Discord),
            preview: rt.find("pref-discord-preview").is_some(),
        }
    }

    /// 1920 is wide enough for the page to grow for the preview.
    #[cfg(feature = "probe")]
    const WIDTHS: [f32; 3] = [860., 1280., 1920.];

    // `cargo nextest run -p featherplay --features probe --run-ignored only -E 'test(unavailable_discord)'`
    #[cfg(feature = "probe")]
    #[test]
    #[ignore = "known fault: an unavailable Discord still reserves room for its preview"]
    fn unavailable_discord_leaves_no_block_before_the_next_chapter() {
        let _scope = rune::tooling::HeadlessScopeGuard::enter();
        let mut faults = Vec::new();
        for width in WIDTHS {
            for on in [false, true] {
                let c = chapter(width, Status::Unavailable, on);
                if (c.gap - c.normal).abs() > 1. || c.list > 920. {
                    faults.push(format!("{width} px, switched on {on}: {c:?}"));
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn connected_discord_keeps_its_preview_and_the_normal_gap() {
        let _scope = rune::tooling::HeadlessScopeGuard::enter();
        for (width, preview, list) in [
            (860., false, 708.),
            (1280., true, 920.),
            (1920., true, 1352.),
        ] {
            let c = chapter(width, Status::Connected, true);
            assert_eq!((c.preview, c.list), (preview, list), "{width} px: {c:?}");
            assert_eq!(c.normal, 40., "{width} px: {c:?}");
            assert!((c.gap - c.normal).abs() <= 1., "{width} px: {c:?}");
        }
    }
}
