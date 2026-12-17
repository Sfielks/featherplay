//! Local find, sort, selection and bulk actions on a playlist's loaded rows.
//!
//! No Slint or I/O lives here: the UI binds `PlaylistView` (or the standalone `Selection`
//! model), applies local filter/sort/selection updates synchronously, and forwards the
//! returned controller `Action`s (remove with Undo hold, add to playlist, play next).

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

use featherplay_core::model::{PlaylistId, Track, TrackId};
use featherplay_ytm::{EntryId, Playlist};

use crate::controller::{Action, PlaylistAction, QueueAction};
use crate::playlist_edit::{self, Removed};

/// How a playlist's loaded rows are ordered locally (changes the view only, never the
/// playlist itself).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlaylistSort {
    /// The playlist's own order as loaded (and reordered).
    #[default]
    Custom,
    Title,
    Artist,
    /// When each song was added (`Playlist::added`, from `playlistItemData.voteSortValue`).
    /// Rows without a timestamp always sort last.
    DateAdded,
}

/// Sort direction for [`PlaylistSort`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

/// How a click updates the current selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectMode {
    /// Plain click: select only this row and move the range anchor here.
    Single,
    /// Ctrl+click: toggle this row and move the range anchor here.
    Toggle,
    /// Shift+click: select the range from the anchor to this row (anchor stays put).
    Range,
    /// Ctrl+Shift+click: add the range from the anchor to this row to the selection.
    AddRange,
}

impl SelectMode {
    /// Maps keyboard modifiers from a row click (matching drag-reorder's click/Ctrl/Shift).
    pub fn from_modifiers(ctrl: bool, shift: bool) -> Self {
        match (ctrl, shift) {
            (false, false) => Self::Single,
            (true, false) => Self::Toggle,
            (false, true) => Self::Range,
            (true, true) => Self::AddRange,
        }
    }
}

/// Standalone index selection model (single, toggle, range, add-range) for any list of rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates the selection for a click on `index` in a list of `len` rows.
    /// Out-of-range clicks are ignored.
    pub fn click(&mut self, index: usize, mode: SelectMode, len: usize) {
        if index >= len {
            return;
        }
        match mode {
            SelectMode::Single => {
                self.selected.clear();
                self.selected.insert(index);
                self.anchor = Some(index);
            }
            SelectMode::Toggle => {
                if !self.selected.remove(&index) {
                    self.selected.insert(index);
                }
                self.anchor = Some(index);
            }
            SelectMode::Range | SelectMode::AddRange => {
                if let Some(a) = self.anchor.filter(|&a| a < len) {
                    if mode == SelectMode::Range {
                        self.selected.clear();
                    }
                    let (lo, hi) = if a <= index { (a, index) } else { (index, a) };
                    self.selected.extend(lo..=hi);
                } else {
                    if mode == SelectMode::Range {
                        self.selected.clear();
                    }
                    self.selected.insert(index);
                    self.anchor = Some(index);
                }
            }
        }
    }

    /// Selects every row in `0..len`.
    pub fn select_all(&mut self, len: usize) {
        self.selected = (0..len).collect();
        if self.anchor.is_some_and(|a| a >= len) {
            self.anchor = None;
        }
    }

    /// Clears the selection and its range anchor.
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Drops any selected indices at or past `len`.
    pub fn truncate(&mut self, len: usize) {
        self.selected.retain(|&i| i < len);
        if self.anchor.is_some_and(|a| a >= len) {
            self.anchor = None;
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    pub fn count(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    /// The first and last selected indices, when at least one row is selected.
    pub fn bounds(&self) -> Option<(usize, usize)> {
        let first = *self.selected.first()?;
        let last = *self.selected.last()?;
        Some((first, last))
    }

    /// Selected indices in ascending order.
    pub fn indices(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }
}

/// Local view over a loaded playlist: find, sort, selection and selection actions.
///
/// Selection is tracked by underlying row index and pruned to matching rows when the search
/// query changes, so sorting preserves the picked songs and bulk actions never touch rows
/// hidden by the filter.
#[derive(Clone, Debug)]
pub struct PlaylistView {
    id: PlaylistId,
    editable: bool,
    tracks: Vec<Track>,
    entries: Vec<Option<EntryId>>,
    added: Vec<Option<u64>>,
    query: String,
    sort: PlaylistSort,
    direction: SortDirection,
    /// Underlying indices of matching rows in the current display order.
    visible: Vec<usize>,
    /// Selected underlying row indices (always a subset of `visible`).
    selected: BTreeSet<usize>,
    /// Range anchor as an underlying row index.
    anchor: Option<usize>,
}

impl PlaylistView {
    pub fn new(playlist: Playlist) -> Self {
        let mut view = Self {
            id: playlist.summary.id,
            editable: playlist.editable,
            tracks: playlist.tracks,
            entries: playlist.entries,
            added: playlist.added,
            query: String::new(),
            sort: PlaylistSort::Custom,
            direction: SortDirection::Ascending,
            visible: Vec::new(),
            selected: BTreeSet::new(),
            anchor: None,
        };
        view.recompute();
        view
    }

    /// Appends a continuation page's rows and reapplies the active filter and sort.
    pub fn append(
        &mut self,
        tracks: Vec<Track>,
        entries: Vec<Option<EntryId>>,
        added: Vec<Option<u64>>,
    ) {
        if tracks.is_empty() {
            return;
        }
        let prev = self.tracks.len();
        let added_count = tracks.len();
        self.tracks.extend(tracks);
        if self.entries.len() == prev && entries.len() == added_count {
            self.entries.extend(entries);
        } else if !self.entries.is_empty() || !entries.is_empty() {
            self.entries.resize(prev, None);
            self.entries.extend(entries);
            self.entries.resize(self.tracks.len(), None);
        }
        if self.added.len() == prev && added.len() == added_count {
            self.added.extend(added);
        } else if !self.added.is_empty() || !added.is_empty() {
            self.added.resize(prev, None);
            self.added.extend(added);
            self.added.resize(self.tracks.len(), None);
        }
        self.recompute();
    }

    pub fn playlist_id(&self) -> &PlaylistId {
        &self.id
    }

    pub fn editable(&self) -> bool {
        self.editable
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn entries(&self) -> &[Option<EntryId>] {
        &self.entries
    }

    pub fn added(&self) -> &[Option<u64>] {
        &self.added
    }

    /// Whether at least one loaded row carries a date-added timestamp (`voteSortValue`).
    pub fn has_date_added(&self) -> bool {
        self.added.iter().any(Option::is_some)
    }

    /// Whether drag/keyboard reordering is valid on the current view (editable playlist in
    /// unfiltered ascending custom order).
    pub fn can_reorder(&self) -> bool {
        self.editable
            && self.sort == PlaylistSort::Custom
            && self.direction == SortDirection::Ascending
            && self.query.trim().is_empty()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Updates the local search filter (case-insensitive multi-term match across title,
    /// artists and album) and prunes hidden rows from the selection.
    pub fn set_query(&mut self, query: impl Into<String>) {
        let query = query.into();
        if self.query == query {
            return;
        }
        self.query = query;
        self.recompute();
    }

    pub fn sort(&self) -> (PlaylistSort, SortDirection) {
        (self.sort, self.direction)
    }

    /// Changes the local sort order on the loaded rows. Selected rows stay selected.
    pub fn set_sort(&mut self, sort: PlaylistSort, direction: SortDirection) {
        if self.sort == sort && self.direction == direction {
            return;
        }
        self.sort = sort;
        self.direction = direction;
        self.recompute();
    }

    /// Underlying indices of matching rows in display order.
    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// Number of visible (matching) rows.
    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    /// Total number of loaded rows, ignoring the search filter.
    pub fn total_len(&self) -> usize {
        self.tracks.len()
    }

    pub fn visible_track(&self, visible_index: usize) -> Option<&Track> {
        let &u = self.visible.get(visible_index)?;
        self.tracks.get(u)
    }

    pub fn visible_tracks(&self) -> Vec<&Track> {
        self.visible
            .iter()
            .filter_map(|&u| self.tracks.get(u))
            .collect()
    }

    /// Updates selection for a click on display row `visible_index`.
    pub fn click(&mut self, visible_index: usize, mode: SelectMode) {
        let Some(&clicked) = self.visible.get(visible_index) else {
            return;
        };
        match mode {
            SelectMode::Single => {
                self.selected.clear();
                self.selected.insert(clicked);
                self.anchor = Some(clicked);
            }
            SelectMode::Toggle => {
                if !self.selected.remove(&clicked) {
                    self.selected.insert(clicked);
                }
                self.anchor = Some(clicked);
            }
            SelectMode::Range | SelectMode::AddRange => {
                let anchor_pos = self
                    .anchor
                    .and_then(|a| self.visible.iter().position(|&u| u == a));
                if let Some(a) = anchor_pos {
                    if mode == SelectMode::Range {
                        self.selected.clear();
                    }
                    let (lo, hi) = if a <= visible_index {
                        (a, visible_index)
                    } else {
                        (visible_index, a)
                    };
                    for &u in &self.visible[lo..=hi] {
                        self.selected.insert(u);
                    }
                } else {
                    if mode == SelectMode::Range {
                        self.selected.clear();
                    }
                    self.selected.insert(clicked);
                    self.anchor = Some(clicked);
                }
            }
        }
    }

    /// Selects every currently visible row (never hidden rows).
    pub fn select_all(&mut self) {
        self.selected = self.visible.iter().copied().collect();
    }

    /// Clears the selection and its range anchor.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    pub fn is_visible_selected(&self, visible_index: usize) -> bool {
        self.visible
            .get(visible_index)
            .is_some_and(|u| self.selected.contains(u))
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    /// Display indices of the selected rows, in ascending display order.
    pub fn selected_visible(&self) -> Vec<usize> {
        self.visible
            .iter()
            .enumerate()
            .filter_map(|(vis, u)| self.selected.contains(u).then_some(vis))
            .collect()
    }

    /// Underlying indices of the selected rows, in ascending playlist order.
    pub fn selected_underlying(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    /// First and last selected display indices, when at least one row is selected.
    pub fn selection_bounds(&self) -> Option<(usize, usize)> {
        let mut iter = self
            .visible
            .iter()
            .enumerate()
            .filter_map(|(vis, u)| self.selected.contains(u).then_some(vis));
        let first = iter.next()?;
        let last = iter.next_back().unwrap_or(first);
        Some((first, last))
    }

    /// Optimistically removes the selected rows from the playlist at once and returns the
    /// [`Removed`] undo token together with the [`Action`] to send to the controller (which
    /// holds the removal for ~5 s before sending `ACTION_REMOVE_VIDEO`).
    ///
    /// Returns `None`, changing nothing, when the playlist isn't editable, nothing is
    /// selected, or any selected row lacks an `EntryId`.
    pub fn remove_selected(&mut self) -> Option<(Removed<Track>, Action)> {
        if !self.editable || self.selected.is_empty() {
            return None;
        }
        let picked = self.selected_underlying();
        let removed = playlist_edit::remove_rows(
            &mut self.tracks,
            &mut self.entries,
            &mut self.added,
            &picked,
            |t| t.id.clone(),
        )?;
        let action = Action::Playlist(PlaylistAction::Remove {
            playlist: self.id.clone(),
            items: removed.items.clone(),
        });
        self.clear_selection();
        self.recompute();
        Some((removed, action))
    }

    /// Restores rows taken by [`remove_selected`] (on Undo or a failed write) at their
    /// original positions and reapplies the active filter and sort.
    pub fn restore_removed(&mut self, removed: Removed<Track>) -> bool {
        if !removed.put_back(&mut self.tracks, &mut self.entries, &mut self.added) {
            return false;
        }
        self.clear_selection();
        self.recompute();
        true
    }

    /// Builds an [`Action::AddToPlaylist`] for the selected songs in display order.
    /// `None` when nothing is selected.
    pub fn add_selected_to_playlist(&self, target: PlaylistId) -> Option<Action> {
        let tracks: Vec<TrackId> = self
            .visible
            .iter()
            .filter(|u| self.selected.contains(u))
            .filter_map(|&u| self.tracks.get(u).map(|t| t.id.clone()))
            .collect();
        if tracks.is_empty() {
            return None;
        }
        Some(Action::AddToPlaylist {
            playlist: target,
            tracks,
        })
    }

    /// Builds an [`Action::Queue`] (`PlayNextAll`) for the selected songs in display order.
    /// `None` when nothing is selected.
    pub fn play_selected_next(&self) -> Option<Action> {
        let tracks = self.selected_tracks();
        if tracks.is_empty() {
            return None;
        }
        Some(Action::Queue(QueueAction::PlayNextAll(tracks)))
    }

    /// Builds an [`Action::Queue`] (`Enqueue`) for the selected songs in display order
    /// (for read-only playlists' selection bar). `None` when nothing is selected.
    pub fn add_selected_to_queue(&self) -> Option<Action> {
        let tracks = self.selected_tracks();
        if tracks.is_empty() {
            return None;
        }
        Some(Action::Queue(QueueAction::Enqueue(tracks)))
    }

    fn selected_tracks(&self) -> Vec<Track> {
        self.visible
            .iter()
            .filter(|u| self.selected.contains(u))
            .filter_map(|&u| self.tracks.get(u).cloned())
            .collect()
    }

    fn recompute(&mut self) {
        let tokens: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut indices: Vec<usize> = (0..self.tracks.len())
            .filter(|&i| matches_query(&self.tracks[i], &tokens))
            .collect();

        match self.sort {
            PlaylistSort::Custom => {
                if self.direction == SortDirection::Descending {
                    indices.reverse();
                }
            }
            PlaylistSort::Title => {
                let keys: Vec<String> = self
                    .tracks
                    .iter()
                    .map(|t| t.display_title().to_lowercase())
                    .collect();
                let dir = self.direction;
                indices
                    .sort_by(|&a, &b| cmp_dir(keys[a].cmp(&keys[b]), dir).then_with(|| a.cmp(&b)));
            }
            PlaylistSort::Artist => {
                let titles: Vec<String> = self
                    .tracks
                    .iter()
                    .map(|t| t.display_title().to_lowercase())
                    .collect();
                let artists: Vec<Option<String>> = self
                    .tracks
                    .iter()
                    .map(|t| {
                        let joined = t
                            .artists
                            .iter()
                            .map(|a| a.name.trim())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(", ");
                        (!joined.is_empty()).then(|| joined.to_lowercase())
                    })
                    .collect();
                let dir = self.direction;
                indices.sort_by(|&a, &b| {
                    cmp_opt_last(artists[a].as_deref(), artists[b].as_deref(), dir)
                        .then_with(|| titles[a].cmp(&titles[b]))
                        .then_with(|| a.cmp(&b))
                });
            }
            PlaylistSort::DateAdded => {
                let added = &self.added;
                let dir = self.direction;
                indices.sort_by(|&a, &b| {
                    let ta = added.get(a).copied().flatten();
                    let tb = added.get(b).copied().flatten();
                    cmp_opt_last(ta, tb, dir).then_with(|| a.cmp(&b))
                });
            }
        }

        let visible_set: HashSet<usize> = indices.iter().copied().collect();
        self.selected.retain(|u| visible_set.contains(u));
        if self.anchor.is_some_and(|a| !visible_set.contains(&a)) {
            self.anchor = None;
        }
        self.visible = indices;
    }
}

fn cmp_dir(ord: Ordering, dir: SortDirection) -> Ordering {
    match dir {
        SortDirection::Ascending => ord,
        SortDirection::Descending => ord.reverse(),
    }
}

/// Orders `Some` values by `dir` and always places `None` after `Some`.
fn cmp_opt_last<T: Ord>(a: Option<T>, b: Option<T>, dir: SortDirection) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => cmp_dir(a.cmp(&b), dir),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn matches_query(track: &Track, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let display = track.display_title().to_lowercase();
    let raw = track.title.to_lowercase();
    let artists: Vec<String> = track
        .artists
        .iter()
        .map(|a| a.name.to_lowercase())
        .collect();
    let album = track.album.as_ref().map(|a| a.title.to_lowercase());
    tokens.iter().all(|tok| {
        display.contains(tok)
            || raw.contains(tok)
            || artists.iter().any(|a| a.contains(tok))
            || album.as_deref().is_some_and(|a| a.contains(tok))
    })
}

#[cfg(test)]
mod tests {
    use featherplay_core::model::{AlbumId, AlbumRef, ArtistRef, LikeStatus, VideoType};
    use featherplay_ytm::{PlaylistRemove, PlaylistSummary};

    use super::*;

    fn mk_track(id: &str, title: &str, artist: &str, album: Option<&str>) -> Track {
        Track {
            id: TrackId(id.into()),
            title: title.into(),
            artists: if artist.is_empty() {
                Vec::new()
            } else {
                vec![ArtistRef {
                    id: None,
                    name: artist.into(),
                }]
            },
            album: album.map(|a| AlbumRef {
                id: AlbumId(format!("alb_{a}")),
                title: a.into(),
            }),
            duration: None,
            video_type: VideoType::Song,
            thumbnail: None,
            like: LikeStatus::Indifferent,
            counterpart: None,
            library: None,
        }
    }

    fn mk_playlist(editable: bool, tracks: Vec<Track>, added: Vec<Option<u64>>) -> Playlist {
        let entries = (0..tracks.len())
            .map(|i| Some(EntryId(format!("e{i}"))))
            .collect();
        Playlist {
            summary: PlaylistSummary {
                id: PlaylistId("PLtest".into()),
                title: "Test".into(),
                author: None,
                count: u32::try_from(tracks.len()).ok(),
                views: None,
                avatar: None,
                thumbnail: None,
                owned: editable,
            },
            tracks,
            pages: 1,
            entries,
            added,
            editable,
            saved: None,
        }
    }

    fn sample_view(editable: bool) -> PlaylistView {
        let tracks = vec![
            mk_track("t0", "Zebra", "Beta Band", Some("Moonlight")),
            mk_track("t1", "alpha", "Alpha Duo", Some("Sunrise")),
            mk_track("t2", "Middle", "", None),
            mk_track("t3", "Echoes", "alpha duo", Some("Discovery")),
        ];
        let added = vec![Some(300), Some(100), None, Some(200)];
        PlaylistView::new(mk_playlist(editable, tracks, added))
    }

    #[test]
    fn find_matches_title_artist_and_album_case_insensitively() {
        let mut view = sample_view(true);
        assert_eq!(view.len(), 4);
        assert_eq!(view.total_len(), 4);

        view.set_query("ALPHA");
        assert_eq!(view.visible(), &[1, 3]);

        view.set_query("discovery");
        assert_eq!(view.visible(), &[3]);

        view.set_query("alpha sunrise");
        assert_eq!(view.visible(), &[1]);

        view.set_query("   ");
        assert_eq!(view.visible(), &[0, 1, 2, 3]);
    }

    #[test]
    fn sort_changes_only_the_view_and_puts_missing_metadata_last() {
        let mut view = sample_view(true);
        let original_ids: Vec<_> = view.tracks().iter().map(|t| t.id.0.clone()).collect();
        assert!(view.has_date_added());
        assert!(view.can_reorder());

        view.set_sort(PlaylistSort::Title, SortDirection::Ascending);
        assert_eq!(view.visible(), &[1, 3, 2, 0]);
        assert!(!view.can_reorder(), "drag-reorder disabled while sorted");

        view.set_sort(PlaylistSort::Title, SortDirection::Descending);
        assert_eq!(view.visible(), &[0, 2, 3, 1]);

        view.set_sort(PlaylistSort::Artist, SortDirection::Ascending);
        // Alpha Duo (alpha, Echoes), Beta Band (Zebra), missing artist last (Middle).
        assert_eq!(view.visible(), &[1, 3, 0, 2]);

        view.set_sort(PlaylistSort::Artist, SortDirection::Descending);
        // Beta Band, Alpha Duo (tie-broken by title: alpha, Echoes), missing artist still last.
        assert_eq!(view.visible(), &[0, 1, 3, 2]);

        view.set_sort(PlaylistSort::DateAdded, SortDirection::Ascending);
        // 100, 200, 300, None last.
        assert_eq!(view.visible(), &[1, 3, 0, 2]);

        view.set_sort(PlaylistSort::DateAdded, SortDirection::Descending);
        // 300, 200, 100, None still last.
        assert_eq!(view.visible(), &[0, 3, 1, 2]);

        view.set_sort(PlaylistSort::Custom, SortDirection::Ascending);
        assert_eq!(view.visible(), &[0, 1, 2, 3]);
        assert!(view.can_reorder());

        // Underlying playlist order was never mutated.
        let after_ids: Vec<_> = view.tracks().iter().map(|t| t.id.0.clone()).collect();
        assert_eq!(after_ids, original_ids);
    }

    #[test]
    fn selection_supports_single_toggle_range_and_add_range() {
        let mut sel = Selection::new();
        sel.click(2, SelectMode::Single, 6);
        assert_eq!(sel.indices(), [2]);
        assert_eq!(sel.anchor(), Some(2));

        sel.click(4, SelectMode::from_modifiers(true, false), 6);
        assert_eq!(sel.indices(), [2, 4]);
        assert_eq!(sel.anchor(), Some(4));

        sel.click(2, SelectMode::Toggle, 6);
        assert_eq!(sel.indices(), [4]);
        assert_eq!(sel.anchor(), Some(2));

        sel.click(4, SelectMode::Single, 6);
        sel.click(1, SelectMode::from_modifiers(false, true), 6);
        assert_eq!(sel.indices(), [1, 2, 3, 4]);
        assert_eq!(sel.anchor(), Some(4));
        assert_eq!(sel.bounds(), Some((1, 4)));

        sel.clear();
        sel.click(0, SelectMode::Single, 6);
        sel.click(4, SelectMode::Toggle, 6);
        sel.click(5, SelectMode::from_modifiers(true, true), 6);
        assert_eq!(sel.indices(), [0, 4, 5]);

        sel.select_all(6);
        assert_eq!(sel.count(), 6);
        sel.truncate(3);
        assert_eq!(sel.indices(), [0, 1, 2]);
    }

    #[test]
    fn filter_prunes_hidden_selection_and_sort_keeps_selected_songs() {
        let mut view = sample_view(true);
        view.click(0, SelectMode::Single); // t0 (Zebra, Beta Band)
        view.click(1, SelectMode::Toggle); // t1 (alpha, Alpha Duo)
        assert_eq!(view.selected_underlying(), [0, 1]);

        // Sorting preserves the same selected songs at their new display positions.
        view.set_sort(PlaylistSort::Title, SortDirection::Ascending);
        assert_eq!(view.visible(), &[1, 3, 2, 0]);
        assert_eq!(view.selected_visible(), [0, 3]);
        assert_eq!(view.selection_bounds(), Some((0, 3)));

        // Filtering hides t0 -> pruned from selection so bulk actions only hit visible rows.
        view.set_query("alpha");
        assert_eq!(view.visible(), &[1, 3]);
        assert_eq!(view.selected_underlying(), [1]);
        assert_eq!(view.selected_visible(), [0]);

        // Select all picks only the filtered visible rows.
        view.select_all();
        assert_eq!(view.selected_underlying(), [1, 3]);
    }

    #[test]
    fn selection_actions_remove_restore_add_and_play_next() {
        let mut view = sample_view(true);
        view.set_sort(PlaylistSort::Title, SortDirection::Ascending);
        // visible order: t1 (alpha), t3 (Echoes), t2 (Middle), t0 (Zebra)
        view.click(0, SelectMode::Single);
        view.click(1, SelectMode::Range);

        // Play next and add to playlist use display order: [t1, t3].
        match view.play_selected_next().expect("play next") {
            Action::Queue(QueueAction::PlayNextAll(tracks)) => {
                let ids: Vec<_> = tracks.iter().map(|t| t.id.0.as_str()).collect();
                assert_eq!(ids, ["t1", "t3"]);
            }
            other => panic!("unexpected action: {other:?}"),
        }
        match view.add_selected_to_queue().expect("enqueue") {
            Action::Queue(QueueAction::Enqueue(tracks)) => {
                let ids: Vec<_> = tracks.iter().map(|t| t.id.0.as_str()).collect();
                assert_eq!(ids, ["t1", "t3"]);
            }
            other => panic!("unexpected action: {other:?}"),
        }
        match view
            .add_selected_to_playlist(PlaylistId("PLdest".into()))
            .expect("add to playlist")
        {
            Action::AddToPlaylist { playlist, tracks } => {
                assert_eq!(playlist, PlaylistId("PLdest".into()));
                assert_eq!(tracks, [TrackId("t1".into()), TrackId("t3".into())]);
            }
            other => panic!("unexpected action: {other:?}"),
        }

        // Remove hides the selected rows immediately and emits Remove with their entries.
        let (removed, action) = view.remove_selected().expect("remove");
        assert_eq!(view.total_len(), 2);
        assert_eq!(view.selected_count(), 0);
        match action {
            Action::Playlist(PlaylistAction::Remove { playlist, items }) => {
                assert_eq!(playlist, PlaylistId("PLtest".into()));
                assert_eq!(
                    items,
                    [
                        PlaylistRemove {
                            entry: EntryId("e1".into()),
                            track: TrackId("t1".into()),
                        },
                        PlaylistRemove {
                            entry: EntryId("e3".into()),
                            track: TrackId("t3".into()),
                        },
                    ]
                );
            }
            other => panic!("unexpected action: {other:?}"),
        }

        // Undo restores the removed songs in their original places and reapplies the sort.
        assert!(view.restore_removed(removed));
        assert_eq!(view.total_len(), 4);
        assert_eq!(view.visible(), &[1, 3, 2, 0]);

        // Read-only playlists cannot remove, but still allow play next / add to queue / add to playlist.
        let mut readonly = sample_view(false);
        readonly.click(0, SelectMode::Single);
        assert!(readonly.remove_selected().is_none());
        assert!(readonly.play_selected_next().is_some());
        assert!(readonly.add_selected_to_queue().is_some());
        assert!(
            readonly
                .add_selected_to_playlist(PlaylistId("PL2".into()))
                .is_some()
        );
    }

    proptest::proptest! {
        #[test]
        fn sort_and_filter_preserve_matching_multiset_and_are_idempotent(
            specs in proptest::collection::vec(
                ("[a-zA-Z0-9 ]{1,12}", "[a-zA-Z ]{0,10}", proptest::option::of(1u64..10_000)),
                0..25
            ),
            query in "[a-z ]{0,6}",
            sort_idx in 0usize..4,
            desc in proptest::bool::ANY,
        ) {
            let tracks: Vec<Track> = specs
                .iter()
                .enumerate()
                .map(|(i, (title, artist, _))| mk_track(&format!("t{i}"), title, artist, None))
                .collect();
            let added: Vec<Option<u64>> = specs.iter().map(|(_, _, ts)| *ts).collect();
            let sort = [
                PlaylistSort::Custom,
                PlaylistSort::Title,
                PlaylistSort::Artist,
                PlaylistSort::DateAdded,
            ][sort_idx];
            let dir = if desc { SortDirection::Descending } else { SortDirection::Ascending };

            let mut view = PlaylistView::new(mk_playlist(true, tracks.clone(), added));
            view.set_query(query.clone());
            view.set_sort(sort, dir);

            // Never mutates underlying tracks.
            proptest::prop_assert_eq!(view.tracks(), tracks.as_slice());

            // Visible indices are unique and in bounds.
            let vis = view.visible().to_vec();
            let unique: HashSet<usize> = vis.iter().copied().collect();
            proptest::prop_assert_eq!(unique.len(), vis.len());
            proptest::prop_assert!(vis.iter().all(|&i| i < tracks.len()));

            // Re-applying the same sort is idempotent.
            view.set_sort(PlaylistSort::Custom, SortDirection::Ascending);
            view.set_sort(sort, dir);
            proptest::prop_assert_eq!(view.visible(), vis.as_slice());
        }

        #[test]
        fn selection_invariants_hold_under_arbitrary_clicks_and_filters(
            len in 0usize..15,
            ops in proptest::collection::vec((0u8..7, 0usize..20), 0..40),
        ) {
            let tracks: Vec<Track> = (0..len)
                .map(|i| mk_track(&format!("t{i}"), &format!("Song {i}"), &format!("Art {}", i % 3), None))
                .collect();
            let added = (0..len).map(|i| Some(100 + i as u64)).collect();
            let mut view = PlaylistView::new(mk_playlist(true, tracks, added));

            for (op, arg) in ops {
                match op {
                    0 => view.click(arg, SelectMode::Single),
                    1 => view.click(arg, SelectMode::Toggle),
                    2 => view.click(arg, SelectMode::Range),
                    3 => view.click(arg, SelectMode::AddRange),
                    4 => view.select_all(),
                    5 => view.clear_selection(),
                    _ => view.set_query(if arg % 2 == 0 { "" } else { "Art 1" }),
                }
                let vis_set: HashSet<usize> = view.visible().iter().copied().collect();
                let under = view.selected_underlying();
                let vis = view.selected_visible();
                proptest::prop_assert_eq!(view.selected_count(), under.len());
                proptest::prop_assert_eq!(view.selected_count(), vis.len());
                proptest::prop_assert!(under.iter().all(|u| vis_set.contains(u)));
                proptest::prop_assert!(vis.iter().all(|&v| v < view.len()));
            }
        }
    }
}
