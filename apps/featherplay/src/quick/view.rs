use std::borrow::Cow;

use featherplay_core::model::VideoType;
use featherplay_core::{i18n, tr};
use featherplay_ytm::HomeItem;
use rune::{El, Key, KeyEvent, TextStyle, Tx, col, row, text_input};

use super::{Command, How, Input, Status, Target};
use crate::search::query;
use crate::ui::{Icon, Theme, body, hit, muted, title};

fn key<T: Target>(s: &mut T, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.input().edit.is_composing() {
        return false;
    }
    match event.key {
        Key::Up | Key::Down if event.mods.is_empty() => s.input().step(event.key == Key::Down),
        Key::Escape => s.issue(Command::Dismiss),
        Key::Enter if !event.mods.alt => {
            let input = s.input();
            if let Some(i) = input.selected
                && !tx.key_repeat()
            {
                let how = if event.mods.shift {
                    How::Next
                } else if event.mods.ctrl || event.mods.cmd {
                    How::Open
                } else {
                    How::Play
                };
                let rows = input.rows.clone();
                s.issue(Command::Pick(rows, i, how));
            }
        }
        _ => return false,
    }
    true
}

fn field<T: Target>(input: &Input, t: &Theme) -> El {
    let edit = text_input(&input.edit, TextStyle::new(17., 400.).lh(26.))
        .key("quick-input")
        .label(tr!("Quick search"))
        .help(t.tooltip(tr!("Ctrl+Enter opens it in featherplay")))
        .single_line()
        .max_len(2048)
        .grow(1.)
        .min_w(0.)
        .h(40.)
        .py(7.)
        .color(t.text)
        .placeholder(tr!("Search songs, albums, artists, playlists"), t.dim)
        .on_mount(|_: &mut T, tx| tx.focus("quick-input", false))
        .on_edit(|s: &mut T| &mut s.input().edit)
        .on_input_paste(|s: &mut T, paste, _| {
            if !paste
                .text()
                .contains(|ch: char| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
            {
                return false;
            }
            let line = query::single_line(paste.text());
            if !line.is_empty() {
                s.input().edit.paste(&line);
            }
            true
        })
        .on_input_change(|s: &mut T, _| {
            let input = s.input();
            if !input.edit.is_composing() {
                let text = input.edit.text.clone();
                s.issue(Command::Edit(text));
            }
        })
        .on_input_key(key::<T>);
    row()
        .w_full()
        .h(54.)
        .center_y()
        .gap(10.)
        .px(10.)
        .child(Icon::Search.element(22., t.accent))
        .child(edit)
        .child(muted(t, tr!("Esc")))
}

fn option<T: Target>(input: &Input, t: &Theme, i: usize, name: &str) -> El {
    let revision = input.revision;
    let selected = input.selected == Some(i);
    let row = hit(t, &format!("quick-{revision}-{i}"), name)
        .role("option")
        .a11y_selected(selected)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .w_full()
        .px(10.)
        .gap(10.)
        .on_pointer_move_local(move |s: &mut T, _, tx| {
            let input = s.input();
            if input.revision == revision && input.selected != Some(i) {
                input.selected = Some(i);
            } else {
                tx.live_only();
            }
        })
        .on_press(move |s: &mut T| {
            let input = s.input();
            if input.revision == revision {
                let rows = input.rows.clone();
                s.issue(Command::Pick(rows, i, How::Play));
            }
        });
    if selected { row.fill(t.active) } else { row }
}

fn caption(item: &HomeItem) -> (Cow<'_, str>, &'static str) {
    match item {
        HomeItem::Track(t) => (
            t.display_title(),
            match t.video_type {
                VideoType::Episode => tr!("Play episode"),
                VideoType::MusicVideo | VideoType::UserVideo => tr!("Play video"),
                _ => tr!("Play song"),
            },
        ),
        HomeItem::Album(a) => (a.title.as_str().into(), tr!("Play album")),
        HomeItem::Artist(a) => (a.name.as_str().into(), tr!("Play artist")),
        HomeItem::Playlist(p) => (p.title.as_str().into(), tr!("Play playlist")),
    }
}

fn note(t: &Theme, heading: &str, detail: &'static str) -> El {
    col()
        .w_full()
        .h(76.)
        .center()
        .gap(4.)
        .child(title(t, heading, 15.).help_when_truncated(heading))
        .child(muted(t, detail).help_when_truncated(detail))
}

pub(super) fn render<T: Target>(
    input: &Input,
    t: &Theme,
    playing: &str,
    width: f32,
    cover: impl Fn(usize, &HomeItem) -> El,
) -> El {
    let music = &input.rows.music;
    let mut list = col()
        .w_full()
        .role("listbox")
        .label(tr!("Search suggestions"));
    let heading = |text: &str| muted(t, text).px(10.).h(26.);
    list = match input.rows.status {
        Status::Recent if music.results.is_empty() => list.child(note(
            t,
            tr!("Nothing picked here yet"),
            tr!("Type a song, album, artist or playlist. Enter plays it."),
        )),
        Status::Recent => list.child(heading(tr!("Recent"))),
        Status::Waiting => list.child(muted(t, tr!("Searching…")).px(10.).h(36.)),
        Status::Offline => list.child(note(
            t,
            tr!("You're offline"),
            tr!("Search comes back with the connection."),
        )),
        Status::Empty => list.child(note(
            t,
            &tr!("No results for “{}”", input.edit.text.trim()),
            tr!("Check the spelling, or try fewer words."),
        )),
        Status::Results if !music.results.is_empty() => list.child(heading(tr!("Top results"))),
        _ => list,
    };
    for (i, result) in music.results.iter().enumerate() {
        let (name, _) = caption(&result.item);
        let subtitle = &result.subtitle;
        let mut item = option::<T>(input, t, i, &format!("{name} {subtitle}"))
            .h(52.)
            .child(cover(i, &result.item))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .child(title(t, &name, 14.).help_when_truncated(name.as_ref()))
                    .child(muted(t, subtitle).help_when_truncated(subtitle)),
            );
        if let Some(tag) = input.tags[i] {
            item = item.child(muted(t, i18n::text("", tag)).color(t.accent));
        }
        list = list.child(item);
    }
    if !music.queries.is_empty() && input.rows.status == Status::Results {
        list = list.child(heading(tr!("Searches")));
    }
    for (i, q) in music.queries.iter().enumerate() {
        let text = match input.rows.status {
            Status::Empty => tr!("Search for “{}”", q.text),
            Status::Submit => tr!("Open in featherplay").to_string(),
            _ => q.text.clone(),
        };
        list = list.child(
            option::<T>(input, t, music.results.len() + i, &text)
                .h(36.)
                .child(Icon::Search.element(18., t.dim))
                .child(body(t, &text).grow(1.).min_w(0.).help_when_truncated(&text)),
        );
    }
    let selected = input.selected.and_then(|i| music.results.get(i));
    let mut footer = row().w_full().px(10.).h(40.).center_y().gap(8.).child(
        muted(t, playing)
            .grow(1.)
            .min_w(0.)
            .help_when_truncated(playing),
    );
    if let Some(result) = selected {
        footer = footer
            .child(title(t, caption(&result.item).1, 13.))
            .child(muted(t, "↵"));
        if width >= 440. {
            footer = footer
                .child(muted(t, tr!("Play next")))
                .child(muted(t, "⇧ ↵"));
        }
    } else if input.selected.is_some() {
        footer = footer
            .child(body(t, tr!("Open in featherplay")))
            .child(muted(t, "↵"));
    }
    col()
        .w(width)
        .padding(8.)
        .radius(12.)
        .fill(t.panel)
        .border(1., t.border)
        .child(field::<T>(input, t))
        .child(list)
        .child(footer)
}
