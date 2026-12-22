//! What this program is, what it is made with, and what helps when it breaks.

use featherplay_core::tr;
use rune::{El, Family, ScrollSpec, TextStyle, col, row};

use super::form::{End, Form, Row, stacked};
use super::services::{copy_diagnostics, open, open_logs};
use super::{Open, State};
use crate::ui::parts;
use crate::ui::tokens::{Type, radius};

const MIT: &str = include_str!("../../../../LICENSE");
const MANROPE: &str = include_str!("../../ui/fonts/manrope/OFL.txt");
const INTER: &str = include_str!("../../ui/fonts/inter/OFL.txt");

fn updates(f: &Form<'_>) -> Row {
    #[cfg(not(feature = "probe"))]
    return super::update::row(f);
    #[cfg(feature = "probe")]
    f.press("pref-check-now", "Check for updates", |_| {})
        .text(tr!("Up to date. Checked just now.").into())
}

/// The state of the updates, and under it what is running.
pub(super) fn version(f: &Form<'_>) -> Row {
    let look = f.look;
    let link = |key: &str, label: &'static str, url: &'static str| {
        f.word(key, &f.tr(label), move |s: &mut State| open(s, url))
    };
    let words = col()
        .grow(1.)
        .flex_basis(0.)
        .min_w(0.)
        .child(parts::words(
            &format!("featherplay {}", env!("CARGO_PKG_VERSION")),
            Type::SettingTitle,
            look.ink,
        ))
        .child(f.note(&f.tr("A fast, lightweight desktop player for YouTube Music.")));
    let links = row().gap(16.).shrink().children([
        link(
            "pref-site",
            "Website",
            featherplay_controller::updates::SITE,
        ),
        link("pref-source", "Source code", env!("CARGO_PKG_REPOSITORY")),
    ]);
    let mark = crate::ui::brand(36.);
    let who = row().w_full().gap(12.).center_y().child(mark);
    let who = if stacked(f.s.class()) {
        who.items_start().child(words.gap(4.).child(links))
    } else {
        who.child(words).child(links)
    };
    updates(f).under([who.pt(8.)])
}

pub(super) fn logs(f: &Form<'_>) -> Row {
    Row::new(
        End::Under,
        [
            f.pill(
                "pref-diagnostics",
                &f.tr("Copy diagnostics"),
                copy_diagnostics,
            ),
            f.pill("pref-logs", &f.tr("Open log folder"), open_logs),
        ],
    )
}

/// A command to run in a terminal, and Copy.
#[cfg(not(feature = "probe"))]
pub(super) fn command(f: &Form<'_>, command: &str, copy: El) -> El {
    let mut line = row()
        .w_full()
        .gap(12.)
        .center_y()
        .py(8.)
        .pl(12.)
        .pr(8.)
        .radius(radius::FIELD)
        .fill(f.look.raised);
    if let Some(edge) = f.look.edge {
        line = line.border(1., edge);
    }
    let text = parts::words(command, Type::SecondLine, f.look.ink)
        .font(mono())
        .selectable(true)
        .wrap_anywhere()
        .grow(1.)
        .flex_basis(0.);
    line.child(text).child(copy)
}

fn mono() -> TextStyle {
    TextStyle::new(12., 400.).lh(18.).family(Family::Mono)
}

struct Credit {
    name: &'static str,
    licence: String,
    text: Option<String>,
}

/// The main components. `THIRD_PARTY.md` has every one. The names of licences
/// stay as their authors wrote them.
fn credits() -> Vec<Credit> {
    let credit = |name, licence: &str, text: Option<&str>| Credit {
        name,
        licence: licence.to_owned(),
        text: text.map(|text| text.trim().replace("\r\n", "\n")),
    };
    // Rune comes under the same licence, from other authors.
    let rune = MIT
        .lines()
        .map(|line| {
            if line.starts_with("Copyright") {
                "Copyright (c) 2026 Anomaly"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut all = vec![
        credit("featherplay", "MIT License", Some(MIT)),
        credit("Rune", "MIT License", Some(&rune)),
        credit(
            "Manrope",
            tr!("SIL Open Font License 1.1. The heading face, embedded."),
            Some(MANROPE),
        ),
    ];
    if !cfg!(windows) {
        all.push(credit(
            "Inter",
            tr!("SIL Open Font License 1.1. The body face, embedded."),
            Some(INTER),
        ));
    }
    all.push(credit("ytmapi-rs", "MIT License", None));
    all.push(credit(
        tr!("rodio and cpal"),
        "MIT or Apache 2.0; Apache 2.0",
        None,
    ));
    all.push(credit("Symphonia", "Mozilla Public License 2.0", None));
    all.push(credit("QuickJS-NG", "MIT License", None));
    all.push(credit(
        tr!("tokio and reqwest"),
        "MIT License; MIT or Apache 2.0",
        None,
    ));
    let platform: &[(&str, &str)] = if cfg!(windows) {
        &[
            (
                "tray-icon, global-hotkey, keyring, windows-rs",
                "MIT or Apache 2.0",
            ),
            (
                "webview2-com, souvlaki, discord-rich-presence",
                "MIT License",
            ),
        ]
    } else {
        &[
            (
                "global-hotkey, keyring, x11rb, arboard",
                "MIT or Apache 2.0",
            ),
            ("zbus, discord-rich-presence", "MIT License"),
            ("ksni", "The Unlicense"),
            (
                "rustls, AWS-LC",
                "Apache 2.0, ISC or MIT; ISC, Apache 2.0, MIT and BSD 3-Clause",
            ),
        ]
    };
    all.extend(
        platform
            .iter()
            .map(|(names, licence)| credit(names, licence, None)),
    );
    all.push(credit(
        "yt-dlp",
        tr!("The Unlicense. Downloaded on first run, not bundled."),
        None,
    ));
    all.push(credit(
        "Deno",
        tr!("MIT License. Downloaded on first run, not bundled."),
        None,
    ));
    all.push(credit(
        tr!("Every other component"),
        tr!("Listed with its licence in THIRD_PARTY.md in the source repository."),
        None,
    ));
    all
}

pub(super) fn licences(f: &Form<'_>) -> El {
    let look = f.look;
    let one = |(i, credit): (usize, Credit)| {
        let words = col()
            .grow(1.)
            .flex_basis(0.)
            .min_w(0.)
            .child(parts::words(credit.name, Type::RowTitle, look.ink))
            .child(f.note(&credit.licence));
        let open = f.s.preferences.open == Some(Open::Licence(i));
        let show = credit.text.is_some().then(|| {
            let key = format!("pref-licence-{i}");
            let (word, label) = if open {
                (
                    f.tr("Hide licence"),
                    tr!("Hide the licence of {}", credit.name),
                )
            } else {
                (
                    f.tr("Show licence"),
                    tr!("Show the licence of {}", credit.name),
                )
            };
            f.word(&key, &word, move |s: &mut State| {
                s.preferences.open = (!open).then_some(Open::Licence(i));
            })
            .label(label)
            .expanded(open)
        });
        let text = credit.text.filter(|_| open).map(|text| {
            let mut paper = col()
                .key("pref-licence-text")
                .role("document")
                .label(credit.name)
                .focusable(true)
                .focus_ring(2., 2., look.ink)
                .w_full()
                .max_h(180.)
                .mt(8.)
                .padding(12.)
                .radius(radius::FIELD)
                .fill(look.raised)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    parts::words(&text, Type::SecondLine, look.ink2)
                        .font(mono())
                        .wrap_anywhere(),
                );
            if let Some(edge) = look.edge {
                paper = paper.border(1., edge);
            }
            paper
        });
        col()
            .role("listitem")
            .w_full()
            .py(8.)
            .child(
                row()
                    .w_full()
                    .gap(16.)
                    .center_y()
                    .child(words)
                    .children(show),
            )
            .children(text)
    };
    col()
        .role("list")
        .label(f.tr("Licences"))
        .w_full()
        .children(credits().into_iter().enumerate().map(one))
        .child(
            f.note(&f.tr("featherplay is not affiliated with Google or YouTube."))
                .pt(8.),
        )
}
