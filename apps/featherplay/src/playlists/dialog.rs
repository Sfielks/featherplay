//! The playlist tools, destination picker and confirmation forms share one
//! overlay. A destructive action always names the list that was confirmed.
use featherplay_controller::controller::PlayingFrom;
use featherplay_controller::link::Link;
use featherplay_core::{tr, trn};
use featherplay_ytm::HomeItem;
use rune::{GrowthSpec, TextStyle, Tx, col, text_input};

use super::*;
use crate::menus::{choice, failure, frame, request};
use crate::ui::{body, muted, scroll};

pub(crate) fn panel(s: &State, width: f32) -> Option<El> {
    let d = s.playlists.dialog.as_ref()?;
    if !menus::current(s, &d.source) {
        return None;
    }
    Some(match &d.mode {
        Mode::Tools => {
            if let Some(p) = active(s, &d.source) {
                tools(s, width, d, p)
            } else {
                // Before the first page arrives only the link is known.
                let id = browse::playlist_id(s)?;
                let actions =
                    scroll("playlist-actions").child(menus::copy(s, Link::Playlist(id.clone())));
                frame(s, width, &s.tr("Playlist menu"), 144., actions)
            }
        }
        Mode::Add(_) => destinations(s, width, d),
        Mode::Delete(target) => {
            let revision = s.playlists.revision;
            let heading = tr!("Delete “{}”?", target.title);
            let detail =
                s.tr("It's removed from your library on every device. This can't be undone.");
            let view = scroll("playlist-delete-warning")
                .gap(10.)
                .child(body(&s.theme, &target.title).wrap_anywhere())
                .child(muted(&s.theme, &detail).wrap())
                .child(
                    button(&s.theme, "playlist-delete-confirm", &s.tr("Delete"), false)
                        .border(1., s.theme.danger)
                        .on_press(move |s: &mut State| {
                            if s.playlists.revision == revision {
                                delete(s);
                            }
                        }),
                );
            frame(s, width, &heading, 226., view)
        }
        Mode::SaveQueue | Mode::Rename(_) => form(s, width, &d.mode),
        // It has a surface of its own.
        Mode::Create(_) => return None,
    })
}

// An editable header also appears on a collaborator's playlist. Only
// library ownership or a successful create authorizes rename and delete.
fn owns(s: &State, d: &Dialog, p: &Playlist) -> bool {
    s.signed_in
        && (p.summary.owned
            || s.playlists.created.contains(&p.summary.id)
            || matches!(&d.library, Some(Ok(page)) if page.rows.iter().any(|r| same(&r.id,&p.summary.id))))
}

fn tools(s: &State, width: f32, d: &Dialog, p: &Playlist) -> El {
    let selection = s
        .playlists
        .selection
        .visible(&d.source, browse::playlist_order(s));
    let n = selection.len();
    let heading = if n == 0 {
        p.summary.title.clone()
    } else {
        trn!("{n} song" | "{n} songs" % n)
    };
    let mut list = scroll("playlist-actions").gap(3.);
    let item = |key: &str, label: &'static str, action: Bulk| {
        choice(s, key, &s.tr(label)).on_press(move |s: &mut State| bulk(s, action))
    };
    if browse::playlist_order(s).map_or(!p.tracks.is_empty(), |rows| !rows.is_empty()) {
        if !s.following() {
            list = list
                .child(item("playlist-next", "Play next", Bulk::Next))
                .child(item("playlist-queue", "Add to queue", Bulk::Queue));
        }
        list = list.child(item("playlist-add", "Add to playlist", Bulk::Add));
    }
    if n > 0 {
        if s.signed_in
            && p.editable
            && selection
                .iter()
                .all(|&i| p.entries.get(i).is_some_and(Option::is_some))
        {
            if browse::custom_order(s) {
                if selection[0] > 0 {
                    list = list.child(item("playlist-up", /* tr */ "Move up", Bulk::Up));
                }
                if selection[n - 1] + 1 < p.tracks.len() {
                    list = list.child(item("playlist-down", /* tr */ "Move down", Bulk::Down));
                }
            }
            list = list.child(item(
                "playlist-remove",
                /* tr */ "Remove from playlist",
                Bulk::Remove,
            ));
        }
        list = list.child(
            choice(s, "playlist-unpick", &s.tr("Clear selection")).on_press(|s: &mut State| {
                s.playlists.selection = Selection::default();
                close(s);
            }),
        );
        return frame(s, width, &heading, 356., list);
    }
    if !s.following() && !p.tracks.is_empty() {
        list = list.child(choice(s, "playlist-radio", &s.tr("Start radio")).on_press(radio));
    }
    list = list.child(menus::copy(s, Link::Playlist(p.summary.id.clone())));
    let owner = owns(s, d, p);
    if owner {
        list = list
            .child(
                choice(s, "playlist-rename", &s.tr("Rename…"))
                    .on_press(|s: &mut State| edit(s, false)),
            )
            .child(
                choice(s, "playlist-delete", &s.tr("Delete…"))
                    .on_press(|s: &mut State| edit(s, true)),
            );
    } else if p.editable && s.signed_in {
        list = match &d.library {
            None => list.child(muted(&s.theme, &s.tr("Loading"))),
            Some(
                Err(_)
                | Ok(LibraryRead {
                    complete: false, ..
                }),
            ) => list.child(retry(s)),
            Some(Ok(_)) => list,
        };
    }
    if !owner && (p.saved.is_some() || !s.signed_in) {
        let label = if p.saved == Some(true) {
            "Remove from library"
        } else {
            "Save to library"
        };
        list = list.child(
            choice(s, "playlist-save", &s.tr(label))
                .disabled(saving(s))
                .on_press(toggle),
        );
    }
    list = list.child(choice(s, "playlist-create", &s.tr("New playlist…")).on_press(create));
    frame(s, width, &heading, 392., list)
}

fn retry(s: &State) -> El {
    choice(s, "playlist-retry", &s.tr("Try again")).on_press(|s: &mut State| {
        if let Some(d) = s.playlists.dialog.take() {
            show(s, d.source, d.mode, "");
        }
    })
}

// Include the fixed back button and any retry row in the same keyboard
// order as the virtual list. Offscreen choices have no focus targets yet.
pub(crate) fn step_picker(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(d) = &s.playlists.dialog else {
        return false;
    };
    let (retry, count) = match &d.library {
        Some(Ok(page)) => (!page.complete, page.rows.len()),
        Some(Err(_)) => (true, 0),
        None => (false, 0),
    };
    let first = 2 + usize::from(retry);
    let at = match tx.focused() {
        Some("picker-back") => Some(0),
        Some("destination-new") => Some(1),
        Some("playlist-retry") if retry => Some(2),
        Some(k) => k
            .strip_prefix("destination-")
            .and_then(|row| row.split_once('-'))
            .map(|(_, i)| i)
            .and_then(|i| i.parse::<usize>().ok())
            .filter(|&i| i < count)
            .map(|i| first + i),
        None => None,
    };
    let Some(next) = menus::menu_step(event, at, first + count) else {
        return false;
    };
    s.wheel.stop();
    match next {
        0 => tx.focus("picker-back", true),
        1 => {
            tx.scroll_to_instant("playlist-destinations", 0., 0.);
            tx.focus("destination-new", true);
        }
        2 if retry => tx.focus("playlist-retry", true),
        _ => {
            let i = next - first;
            let key = format!("destination-{}-{i}", s.playlists.revision);
            tx.scroll_into_view(&key);
            tx.focus_when_shown(key, true);
        }
    }
    true
}

fn destinations(s: &State, width: f32, d: &Dialog) -> El {
    let mut list = scroll("playlist-destinations").gap(3.).child(
        choice(s, "destination-new", &s.tr("New playlist…")).on_press(|s: &mut State| {
            if let Some(Dialog {
                source,
                mode: Mode::Add(ids),
                ..
            }) = s.playlists.dialog.take()
            {
                show(s, source, Mode::Create(ids), "");
            }
        }),
    );
    match &d.library {
        Some(Ok(page)) if page.rows.is_empty() && page.complete => {
            list = list.child(muted(&s.theme, &s.tr("No playlists yet")))
        }
        Some(Ok(page)) => {
            let revision = s.playlists.revision;
            if !page.complete {
                list = list.child(retry(s));
            }
            list = list.child(
                col()
                    .w_full()
                    .key("playlist-choices")
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        page.rows.len(),
                        36.,
                        move |_: &State, i| format!("destination-{revision}-{i}").into(),
                        move |s: &State, i| destination_row(s, revision, i),
                    )
                    .virtual_rows_version(revision),
            );
        }
        Some(Err(_)) => list = list.child(retry(s)),
        None => list = list.child(muted(&s.theme, &s.tr("Loading"))),
    }
    frame(s, width, &s.tr("Add to playlist"), 406., list)
}

fn destination_row(s: &State, revision: u64, index: usize) -> El {
    let Some(p) = s
        .playlists
        .dialog
        .as_ref()
        .filter(|_| s.playlists.revision == revision)
        .and_then(|d| d.library.as_ref()?.as_ref().ok())
        .and_then(|page| page.rows.get(index))
    else {
        return el();
    };
    choice(s, "playlist-destination", &p.title)
        .help_when_truncated(&p.title)
        .on_press(move |s: &mut State| {
            if s.playlists.revision == revision {
                save_to(s, index);
            }
        })
}

fn form(s: &State, width: f32, mode: &Mode) -> El {
    let (heading, ok) = match mode {
        Mode::SaveQueue => ("Save Up next as a playlist", "Save"),
        _ => ("Rename playlist", "Rename"),
    };
    let t = &s.theme;
    let revision = s.playlists.revision;
    let submit_current = move |s: &mut State| {
        if s.playlists.revision == revision {
            submit(s);
        }
    };
    let input = text_input(&s.playlists.draft, TextStyle::new(14., 400.).lh(21.))
        .key("playlist-name")
        .label(s.tr("Name"))
        .single_line()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .color(t.text)
        .placeholder(s.tr("Playlist name"), t.dim)
        .on_edit(|s: &mut State| &mut s.playlists.draft)
        .on_submit(move |s: &mut State, _: &mut Tx| submit_current(s));
    let rename = matches!(mode, Mode::Rename(_));
    let input = if rename {
        input.autofocus().select_all_on_focus(true)
    } else {
        input
    };
    let mut view = scroll("playlist-form").gap(12.).child(
        row()
            .h(40.)
            .center_y()
            .px(10.)
            .fill(t.raised)
            .radius(9.)
            .border(1., t.border)
            .child(input),
    );
    let count = match mode {
        Mode::SaveQueue => s
            .player
            .as_deref()
            .map_or(0, |p| usize::from(p.current.is_some()) + p.upcoming.len()),
        _ => 0,
    };
    if count > 0 {
        view = view.child(muted(t, &trn!("{n} song" | "{n} songs" % count)));
    }
    if !rename {
        view = view.child(muted(t, &s.tr("Who can see it")));
        for (i, (privacy, label)) in [
            (PlaylistPrivacy::Private, "Private"),
            (PlaylistPrivacy::Unlisted, "Unlisted"),
            (PlaylistPrivacy::Public, "Public"),
        ]
        .into_iter()
        .enumerate()
        {
            view = view.child(
                button(
                    t,
                    &format!("playlist-privacy-{i}"),
                    &s.tr(label),
                    s.playlists.privacy == privacy,
                )
                .on_press(move |s: &mut State| s.playlists.privacy = privacy),
            );
        }
    }
    view = view.child(
        button(
            t,
            "playlist-submit",
            &s.tr(ok),
            !s.playlists.draft.text.trim().is_empty(),
        )
        .on_press(submit_current),
    );
    frame(
        s,
        width,
        &s.tr(heading),
        if rename { 176. } else { 372. },
        view,
    )
}

pub(super) fn submit(s: &mut State) {
    let title = s.playlists.draft.text.trim().to_owned();
    if title.is_empty() {
        s.notice(s.tr("Enter a playlist name."));
        return;
    }
    let Some(d) = s.playlists.dialog.take() else {
        return;
    };
    let privacy = std::mem::take(&mut s.playlists.privacy);
    s.playlists.draft = TextEdit::default();
    s.playlists.sheet.leave(&title, privacy);
    if !menus::account(s, &d.source, "Sign in to add songs to your playlists") {
        return;
    }
    match d.mode {
        Mode::Create(ids) => {
            let name = title.clone();
            request(
                s,
                d.source,
                move |src| async move { src.create_playlist(&name, &ids, privacy).await },
                move |s, result| match result {
                    Ok(id) => created(s, id, &title),
                    Err(e) => failure(s, "Couldn't create the playlist.", &e),
                },
            );
        }
        Mode::Rename(target) => {
            if title == target.title || !target.current(s, &d.source) {
                return;
            }
            let id = target.id.clone();
            let name = title.clone();
            request(
                s,
                d.source,
                move |src| async move { src.rename_playlist(&id, &name).await },
                move |s, result| match result {
                    Ok(()) => {
                        crate::home::playlist_changed(s, &target.id, Some(&title));
                        refresh(s, &target.id);
                        s.notice(tr!("Renamed to {}", format!("“{title}”")));
                    }
                    Err(e) => failure(s, /* tr */ "Couldn't rename the playlist.", &e),
                },
            );
        }
        Mode::SaveQueue if s.player.as_deref().is_some_and(|p| p.queue_savable()) => {
            s.send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
                title: Some(title),
                privacy,
            }));
        }
        _ => {}
    }
}

fn save_to(s: &mut State, index: usize) {
    let Some(Dialog {
        source,
        mode: Mode::Add(ids),
        library: Some(Ok(page)),
    }) = s.playlists.dialog.take()
    else {
        return;
    };
    let Some(dest) = page.rows.get(index).filter(|p| destination(p)) else {
        return;
    };
    if !menus::account(s, &source, "Sign in to add songs to your playlists") {
        return;
    }
    let id = dest.id.clone();
    let target = id.clone();
    let name = dest.title.clone();
    request(
        s,
        source,
        move |src| async move { src.add_to_playlist(&target, &ids).await },
        move |s, result| match result {
            Ok(()) => {
                s.notice(tr!("Saved to {}", name));
                refresh(s, &id);
            }
            Err(e) => failure(s, /* tr */ "Couldn't add to playlist.", &e),
        },
    );
}

fn edit(s: &mut State, delete: bool) {
    let Some(d) = s.playlists.dialog.take() else {
        return;
    };
    let Some(p) = active(s, &d.source) else {
        return;
    };
    if !matches!(d.mode, Mode::Tools) || !owns(s, &d, p) {
        return;
    }
    let target = EditTarget {
        id: p.summary.id.clone(),
        title: p.summary.title.clone(),
        sidebar: false,
    };
    confirm(s, d.source, target, delete);
}

pub(crate) fn sidebar_edit(s: &mut State, id: &str, delete: bool) {
    let Some((title, true)) = s.home.sidebar_playlist(id) else {
        return;
    };
    let target = EditTarget {
        id: PlaylistId(id.into()),
        title: title.into(),
        sidebar: true,
    };
    confirm(s, s.source(), target, delete);
}

fn confirm(s: &mut State, source: Arc<Source>, target: EditTarget, delete: bool) {
    if delete {
        show(s, source, Mode::Delete(target), "");
    } else {
        let draft = target.title.clone();
        show(s, source, Mode::Rename(target), &draft);
    }
}

fn delete(s: &mut State) {
    let Some(Dialog {
        source,
        mode: Mode::Delete(target),
        ..
    }) = s.playlists.dialog.take()
    else {
        return;
    };
    if !target.current(s, &source)
        || !menus::account(s, &source, "Sign in to add songs to your playlists")
    {
        return;
    }
    let id = target.id.clone();
    request(
        s,
        source,
        move |src| async move { src.delete_playlist(&id).await },
        move |s, result| match result {
            Ok(()) => {
                s.playlists.created.remove(&target.id);
                gone(s, &named(&target.id.0, &target.title));
                s.notice(tr!("Deleted {}", format!("“{}”", target.title)));
            }
            Err(e) => failure(s, /* tr */ "Couldn't delete the playlist.", &e),
        },
    );
}

fn toggle(s: &mut State) {
    let Some(d) = s.playlists.dialog.take() else {
        return;
    };
    toggle_library(s, d.source);
}

pub(crate) fn toggle_library(s: &mut State, source: Arc<Source>) {
    if !menus::account(s, &source, "Sign in to save playlists to your library") {
        return;
    }
    let Some(p) = active(s, &source) else { return };
    let Some(saved) = p.saved else { return };
    let list = p.summary.clone();
    update_saved(s, source, list, saved);
}

pub(crate) fn sidebar_remove(s: &mut State, id: &str) {
    let source = s.source();
    if !menus::account(s, &source, "Sign in to save playlists to your library") {
        return;
    }
    let Some((title, false)) = s.home.sidebar_playlist(id) else {
        return;
    };
    let list = named(id, title);
    update_saved(s, source, list, true);
}

/// A playlist of which only this is known.
fn named(id: &str, title: &str) -> PlaylistSummary {
    PlaylistSummary {
        id: PlaylistId(id.into()),
        title: title.to_owned(),
        author: None,
        count: None,
        views: None,
        avatar: None,
        thumbnail: None,
        owned: false,
    }
}

/// It is not in the library any more.
fn gone(s: &mut State, list: &PlaylistSummary) {
    crate::home::playlist_changed(s, &list.id, None);
    s.playlist_deleted(&list.id);
    browse::changed(s, &HomeItem::Playlist(list.clone()), None, false);
}

fn update_saved(s: &mut State, source: Arc<Source>, list: PlaylistSummary, saved: bool) {
    // A page and the sidebar can write its id in two ways.
    let id = PlaylistId(bare_playlist_id(&list.id.0).to_owned());
    if !s.playlists.saving.insert(id.clone()) {
        return;
    }
    let target = id.clone();
    request(
        s,
        source,
        move |src| async move {
            if saved {
                src.remove_playlist_from_library(&target).await
            } else {
                src.save_to_library(&target).await
            }
        },
        move |s, result| {
            s.playlists.saving.remove(&id);
            match result {
                Ok(()) => {
                    if saved {
                        gone(s, &list);
                        let title = format!("“{}”", list.title);
                        s.notice(tr!("Removed {} from your library", title));
                    } else {
                        s.notice(tr!("Saved {} to your library", list.title));
                        browse::changed(s, &HomeItem::Playlist(list.clone()), None, true);
                        refresh(s, &id);
                    }
                }
                Err(e) => failure(s, /* tr */ "Couldn't update your library.", &e),
            }
        },
    );
}

fn radio(s: &mut State) {
    let Some(d) = s.playlists.dialog.take() else {
        return;
    };
    let Some(p) = active(s, &d.source) else {
        return;
    };
    if s.following() {
        crate::rooms::blocked_pick(s);
        return;
    }
    let id = p.summary.id.clone();
    let from = PlayingFrom::named(tr!("{} radio", p.summary.title));
    let token = s.transport.catalog.request_play();
    request(
        s,
        d.source.clone(),
        move |src| async move { src.playlist_radio(&id).await },
        move |s, result| {
            if !s.transport.catalog.still_wanted(token) || s.following() {
                return;
            }
            match result {
                Ok(tracks) if !tracks.is_empty() => {
                    s.edit_queue(
                        QueueAction::PlayFrom {
                            tracks,
                            start: 0,
                            radio: true,
                            from,
                        },
                        d.source,
                    );
                }
                Ok(_) => s.notice(s.tr("This playlist has no radio")),
                Err(e) => failure(s, "Couldn't start the radio.", &e),
            }
        },
    );
}
