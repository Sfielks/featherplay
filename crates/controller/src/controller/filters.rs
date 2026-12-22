//! Listening filters: the artists the user blocked (`{config}/filters.json`) and "Skip
//! explicit songs" (a setting). The player passes over what they pick when moving on, the
//! window dims those rows and lists the blocked artists in Settings. A guest in a
//! listen-together room hears the host's songs whatever their filters: the room's songs are
//! the host's pick, as a song one picks still plays (`together.rs`).

use featherplay_core::filters::ListenFilters;
use featherplay_core::model::ArtistRef;
use featherplay_core::player::Input;
use featherplay_store::BlockedArtists;

use super::{Controller, UiEvent};

impl Controller {
    /// At the start: the blocked artists saved last, to the player and the window.
    pub(super) fn restore_filters(&mut self) {
        let blocked = BlockedArtists::load(&self.paths);
        if !blocked.artists.is_empty() {
            log!("{} blocked artists", blocked.artists.len());
        }
        self.blocked = Some(blocked);
        self.apply_filters();
    }

    /// The filters as they stand.
    pub(super) fn listen_filters(&self) -> ListenFilters {
        ListenFilters {
            artists: self
                .blocked
                .as_ref()
                .map(|b| b.artists.clone())
                .unwrap_or_default(),
            skip_explicit: self.settings.skip_explicit,
        }
    }

    /// The filters the player moves on with: none for a guest in a room (`together.rs`).
    pub(super) fn player_filters(&self) -> ListenFilters {
        if self.together.guest_in_room() {
            ListenFilters::default()
        } else {
            self.listen_filters()
        }
    }

    /// Tells the player and the window the filters (after a change or at the start).
    pub(super) fn apply_filters(&mut self) {
        self.input(Input::SetFilters(self.player_filters()));
        (self.ui.events)(UiEvent::Filters(self.listen_filters()));
    }

    /// Blocks `artist` (`on`) or unblocks it, and saves the list off this thread.
    pub(super) fn block_artist(&mut self, artist: ArtistRef, on: bool) {
        let mut filters = self.listen_filters();
        let changed = if on {
            filters.block(artist)
        } else {
            filters.unblock(&artist)
        };
        if !changed {
            return;
        }
        log!(
            "{} an artist: {} blocked",
            if on { "blocked" } else { "unblocked" },
            filters.artists.len()
        );
        let blocked = self
            .blocked
            .get_or_insert_with(|| BlockedArtists::load(&self.paths));
        blocked.artists = filters.artists;
        let copy = blocked.clone();
        crate::task::write_in_order(move || {
            if let Err(e) = copy.save() {
                log!("couldn't save the blocked artists: {e}");
            }
        });
        self.apply_filters();
    }
}
