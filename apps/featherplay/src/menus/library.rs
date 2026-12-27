//! Save and Remove alternate for one song. A press changes the next menu
//! immediately, but the next write waits for the previous reply.
use super::*;

pub(super) struct Writing {
    before: Arc<LibraryToggle>,
    after: Arc<LibraryToggle>,
    queued: usize,
}

impl Menus {
    /// Opening a row says nothing about when it was read. Only a dated
    /// live read or a confirmed write can replace a known pair.
    pub(super) fn library_actions(&mut self, track: &mut Track) {
        if let Some(write) = self.library_writes.get(&track.id) {
            let latest = if write.queued.is_multiple_of(2) {
                &write.after
            } else {
                &write.before
            };
            track.library = Some(latest.clone());
        } else if let Some(last) = self.library.get_mut(&track.id) {
            last.used = Some(Instant::now());
            track.library = Some(last.value.clone());
        } else if let Some(pair) = actions(track) {
            remember(
                &mut self.library,
                &track.id,
                pair.clone(),
                None,
                Some(Instant::now()),
            );
        } else {
            track.library = None;
        }
    }
}

pub(super) fn toggle(s: &mut State, origin: Arc<Source>, track: Track) {
    let Some(before) = actions(&track) else {
        return;
    };
    if !account(s, &origin, "Sign in to save songs to your library") {
        return;
    }
    if let Some(write) = s.menus.library_writes.get_mut(&track.id) {
        write.queued += 1;
        return;
    }
    let mut after = before.clone();
    Arc::make_mut(&mut after).saved = !before.saved;
    let write = Writing {
        before: before.clone(),
        after,
        queued: 0,
    };
    s.menus.library_writes.insert(track.id.clone(), write);
    send(s, origin, track);
}

fn send(s: &State, origin: Arc<Source>, track: Track) {
    let write = &s.menus.library_writes[&track.id];
    let before = write.before.clone();
    let after = write.after.clone();
    let action = before.clone();
    request(
        s,
        origin.clone(),
        move |src| async move { src.song_library(action.token()).await },
        move |s, result| {
            let Some(write) = s.menus.library_writes.get_mut(&track.id) else {
                return;
            };
            // Menus may have been reset and the same row opened again.
            // Only one half of this pair was borrowed from that row.
            if !Arc::ptr_eq(&write.before, &before) || !Arc::ptr_eq(&write.after, &after) {
                return;
            }
            if result.is_ok() {
                let now = Instant::now();
                remember(
                    &mut s.menus.library,
                    &track.id,
                    after.clone(),
                    Some(now),
                    Some(now),
                );
            }
            if write.queued > 0 {
                write.queued -= 1;
                std::mem::swap(&mut write.before, &mut write.after);
                return send(s, origin, track);
            }
            s.menus.library_writes.remove(&track.id);
            if let Some((open, _)) = &mut s.menus.open.song
                && open.id == track.id
            {
                open.library = s
                    .menus
                    .library
                    .get(&track.id)
                    .map(|known| known.value.clone())
                    .or_else(|| track.library.clone());
            }
            match result {
                Ok(()) => {
                    let event = in_library(after.saved);
                    let message = messages::of_songs(s, &[track], None, event);
                    s.tell(if after.saved { message } else { message.gone() });
                }
                Err(e) => failure(s, /* tr */ "Couldn't update your library.", &e),
            }
            if s.library() == Page::Library {
                browse::refresh(s);
            }
        },
    );
}
