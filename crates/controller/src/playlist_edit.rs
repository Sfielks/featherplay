//! Moving and removing songs within one of the account's own playlists (`Playlist::editable`),
//! one or several at once: the page's list changes at once (`move_rows`, `remove_rows`), the
//! write goes out in one request (`Source::move_in_playlist`, `Source::remove_from_playlist`),
//! and on Undo or failure the list goes back as it was (`Moved::put_back`, `Removed::put_back`).
//!
//! Moves and removals name entries, not songs (`EntryId`: a list may have a song twice): each
//! moved song goes right before the row it's dropped on, or to the end of the list with no
//! successor. Several songs are one move each, in the list's order, all before the same row,
//! so they arrive together and in their order whatever was between them.

use featherplay_core::model::TrackId;
use featherplay_ytm::{EntryId, PlaylistMove, PlaylistRemove};

/// A move made on the page's list: what to send, and how to put the list back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    /// One for each song moved, in the list's order (`Source::move_in_playlist`).
    pub moves: Vec<PlaylistMove>,
    /// The list after the move as the rows' places before it: row `i` came from `order[i]`.
    order: Vec<usize>,
}

impl Moved {
    /// Puts the list back as it was before the move, after the write failed. Rows added to
    /// its end since (a later page) stay where they are. `false`, changing nothing, for
    /// lists shorter than the moved one (it was loaded again meanwhile).
    pub fn put_back<T>(&self, rows: &mut Vec<T>, entries: &mut Vec<Option<EntryId>>) -> bool {
        let n = self.order.len();
        if rows.len() < n || entries.len() < n {
            return false;
        }
        let mut back = vec![0; n];
        for (now, &was) in self.order.iter().enumerate() {
            back[was] = now;
        }
        reorder(rows, &back);
        reorder(entries, &back);
        true
    }
}

/// Moves the rows at `picked` (places in the list, in any order) together, in the list's
/// order, to right before the row at `before`, or to the end of the list with `None` (or
/// a place past it). A `before` that's picked itself means the first row after it that
/// isn't. `rows` and `entries` are the page's songs and their entries
/// (`Playlist::entries`), changed alike.
///
/// `None`, changing nothing, when there's nothing to send: no rows picked, a place out of
/// range, lists of different lengths, a picked row or the one it goes before without an
/// entry, or the rows already where they would go.
pub fn move_rows<T>(
    rows: &mut Vec<T>,
    entries: &mut Vec<Option<EntryId>>,
    picked: &[usize],
    before: Option<usize>,
) -> Option<Moved> {
    let n = rows.len();
    if entries.len() != n {
        return None;
    }
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() || picked.last().is_some_and(|&last| last >= n) {
        return None;
    }
    let is_picked = |i: usize| picked.binary_search(&i).is_ok();
    // The first row at or after `before` that stays put; past the end is the end.
    let successor = before.and_then(|b| (b..n).find(|&i| !is_picked(i)));
    let rest: Vec<usize> = (0..n).filter(|&i| !is_picked(i)).collect();
    let at = successor.map_or(rest.len(), |s| {
        rest.iter().position(|&i| i == s).unwrap_or(rest.len())
    });
    let order: Vec<usize> = rest[..at]
        .iter()
        .chain(&picked)
        .chain(&rest[at..])
        .copied()
        .collect();
    if order.iter().enumerate().all(|(i, &was)| i == was) {
        return None;
    }
    let successor = match successor {
        Some(s) => Some(entries[s].clone()?),
        None => None,
    };
    let moves = picked
        .iter()
        .map(|&i| {
            Some(PlaylistMove {
                entry: entries[i].clone()?,
                before: successor.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    reorder(rows, &order);
    reorder(entries, &order);
    Some(Moved { moves, order })
}

/// Reorders the first `order.len()` items of `list` so that item `i` is the one that was
/// at `order[i]`; the rest stay. `order` is a permutation of `0..order.len()`.
fn reorder<T>(list: &mut Vec<T>, order: &[usize]) {
    let rest = list.split_off(order.len());
    let mut old: Vec<Option<T>> = std::mem::take(list).into_iter().map(Some).collect();
    list.extend(order.iter().filter_map(|&was| old[was].take()));
    list.extend(rest);
}

/// One removed row kept with its original position so Undo or a failed write puts it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovedRow<T> {
    /// Original index in the list before the removal.
    pub index: usize,
    pub row: T,
    pub entry: EntryId,
    pub added: Option<u64>,
}

/// A removal taken from a playlist's list at once: what to send (`items`), and how to put
/// the removed rows back on Undo or a failed write (`put_back`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed<T> {
    /// What `Source::remove_from_playlist` sends, in the list's order.
    pub items: Vec<PlaylistRemove>,
    /// Removed rows in ascending original-index order.
    rows: Vec<RemovedRow<T>>,
    /// The list's length before the removal.
    len_before: usize,
    /// Whether the list carried `added` timestamps when the removal happened.
    had_added: bool,
}

impl<T> Removed<T> {
    /// The removed rows, in ascending original-index order.
    pub fn rows(&self) -> &[RemovedRow<T>] {
        &self.rows
    }

    /// Puts the removed rows back at their original places (Undo, or a failed write). Rows
    /// appended to the end since (a later page) stay at the end. `false`, changing nothing,
    /// when the list was replaced with a shorter or mismatched one meanwhile.
    pub fn put_back(
        self,
        rows: &mut Vec<T>,
        entries: &mut Vec<Option<EntryId>>,
        added: &mut Vec<Option<u64>>,
    ) -> bool {
        let kept = self.len_before.saturating_sub(self.rows.len());
        if rows.len() != entries.len()
            || rows.len() < kept
            || (self.had_added && added.len() != rows.len())
        {
            return false;
        }
        // Reinserting in ascending original-index order puts every row back at its exact
        // original place and shifts any later-appended tail past the restored rows.
        for r in self.rows {
            rows.insert(r.index, r.row);
            entries.insert(r.index, Some(r.entry));
            if self.had_added {
                added.insert(r.index, r.added);
            }
        }
        true
    }
}

/// Removes the rows at `picked` (places in the list, in any order) at once from `rows`,
/// `entries`, and (when non-empty) `added`, returning what to send and how to put them back.
///
/// `None`, changing nothing, when there's nothing to send: no rows picked, a place out of
/// range, mismatched list lengths, or a picked row without an entry (`EntryId`).
pub fn remove_rows<T>(
    rows: &mut Vec<T>,
    entries: &mut Vec<Option<EntryId>>,
    added: &mut Vec<Option<u64>>,
    picked: &[usize],
    track_id: impl Fn(&T) -> TrackId,
) -> Option<Removed<T>> {
    let n = rows.len();
    let has_added = !added.is_empty();
    if entries.len() != n || (has_added && added.len() != n) {
        return None;
    }
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() || picked.last().is_some_and(|&last| last >= n) {
        return None;
    }
    // Validate every picked row has an entry before mutating anything.
    let items = picked
        .iter()
        .map(|&i| {
            Some(PlaylistRemove {
                entry: entries[i].clone()?,
                track: track_id(&rows[i]),
            })
        })
        .collect::<Option<Vec<_>>>()?;

    let mut removed = Vec::with_capacity(picked.len());
    for &i in picked.iter().rev() {
        let row = rows.remove(i);
        let entry = entries.remove(i)?;
        let ts = if has_added { added.remove(i) } else { None };
        removed.push(RemovedRow {
            index: i,
            row,
            entry,
            added: ts,
        });
    }
    removed.reverse();
    Some(Removed {
        items,
        rows: removed,
        len_before: n,
        had_added: has_added,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<Option<EntryId>> {
        (0..n).map(|i| Some(EntryId(format!("e{i}")))).collect()
    }

    fn mv(entry: usize, before: Option<usize>) -> PlaylistMove {
        PlaylistMove {
            entry: EntryId(format!("e{entry}")),
            before: before.map(|b| EntryId(format!("e{b}"))),
        }
    }

    #[test]
    fn one_song_goes_before_the_row_it_is_dropped_on_or_to_the_end() {
        let mut rows = vec!['a', 'b', 'c', 'd'];
        let mut ids = entries(4);
        let moved = move_rows(&mut rows, &mut ids, &[3], Some(1)).expect("moved");
        assert_eq!(rows, ['a', 'd', 'b', 'c']);
        assert_eq!(moved.moves, [mv(3, Some(1))]);
        assert_eq!(ids[1], Some(EntryId("e3".into())), "the entries move along");

        let mut rows = vec!['a', 'b', 'c'];
        let mut ids = entries(3);
        let moved = move_rows(&mut rows, &mut ids, &[0], None).expect("to the end");
        assert_eq!(rows, ['b', 'c', 'a']);
        assert_eq!(moved.moves, [mv(0, None)], "the end names no successor");
    }

    #[test]
    fn several_songs_keep_their_order_and_go_together() {
        let mut rows = vec!['a', 'b', 'c', 'd', 'e', 'f'];
        let mut ids = entries(6);
        // Picked in any order, dropped on a picked row: before the next one that isn't.
        let moved = move_rows(&mut rows, &mut ids, &[4, 0, 2], Some(2)).expect("moved");
        assert_eq!(rows, ['b', 'a', 'c', 'e', 'd', 'f']);
        assert_eq!(
            moved.moves,
            [mv(0, Some(3)), mv(2, Some(3)), mv(4, Some(3))]
        );
    }

    #[test]
    fn a_move_that_changes_nothing_or_cant_be_named_sends_nothing() {
        let mut rows = vec!['a', 'b', 'c', 'd'];
        let mut ids = entries(4);
        let before = rows.clone();
        assert_eq!(move_rows(&mut rows, &mut ids, &[1, 2], Some(3)), None);
        assert_eq!(move_rows(&mut rows, &mut ids, &[3], None), None);
        assert_eq!(move_rows(&mut rows, &mut ids, &[], Some(0)), None);
        assert_eq!(move_rows(&mut rows, &mut ids, &[4], Some(0)), None);
        ids[3] = None;
        assert_eq!(move_rows(&mut rows, &mut ids, &[3], Some(0)), None);
        assert_eq!(move_rows(&mut rows, &mut ids, &[0], Some(3)), None);
        assert_eq!(move_rows(&mut rows, &mut entries(3), &[0], None), None);
        assert_eq!(rows, before);
    }

    #[test]
    fn a_failed_move_puts_the_list_back_and_keeps_rows_added_since() {
        let mut rows = vec!['a', 'b', 'c', 'd', 'e'];
        let mut ids = entries(5);
        let (rows_before, ids_before) = (rows.clone(), ids.clone());
        let moved = move_rows(&mut rows, &mut ids, &[1, 3], None).expect("moved");
        assert_eq!(rows, ['a', 'c', 'e', 'b', 'd']);
        rows.push('f');
        ids.push(Some(EntryId("e5".into())));
        assert!(moved.put_back(&mut rows, &mut ids));
        assert_eq!(rows[..5], rows_before[..]);
        assert_eq!(ids[..5], ids_before[..]);
        assert_eq!(rows[5], 'f');
        assert!(
            !moved.put_back(&mut vec!['a'], &mut entries(1)),
            "a list loaded again"
        );
    }

    #[test]
    fn removing_rows_takes_them_in_list_order_and_put_back_restores_with_appended_tail() {
        let mut rows = vec!["v0", "v1", "v2", "v3", "v4"];
        let mut ids = entries(5);
        let mut added = vec![Some(10), Some(20), None, Some(40), Some(50)];
        let (rows_before, ids_before, added_before) = (rows.clone(), ids.clone(), added.clone());

        let removed = remove_rows(&mut rows, &mut ids, &mut added, &[3, 1, 3], |s| {
            TrackId((*s).into())
        })
        .expect("removed");
        assert_eq!(rows, ["v0", "v2", "v4"]);
        assert_eq!(added, [Some(10), None, Some(50)]);
        assert_eq!(
            removed.items,
            [
                PlaylistRemove {
                    entry: EntryId("e1".into()),
                    track: TrackId("v1".into()),
                },
                PlaylistRemove {
                    entry: EntryId("e3".into()),
                    track: TrackId("v3".into()),
                },
            ]
        );

        // Later page appended before Undo or failure.
        rows.push("v5");
        ids.push(Some(EntryId("e5".into())));
        added.push(Some(60));
        assert!(removed.put_back(&mut rows, &mut ids, &mut added));
        assert_eq!(&rows[..5], &rows_before[..]);
        assert_eq!(&ids[..5], &ids_before[..]);
        assert_eq!(&added[..5], &added_before[..]);
        assert_eq!(rows[5], "v5");
        assert_eq!(added[5], Some(60));
    }

    #[test]
    fn removing_invalid_or_missing_entry_changes_nothing() {
        let mut rows = vec!["v0", "v1", "v2"];
        let mut ids = entries(3);
        let mut added = Vec::new();
        let before = rows.clone();
        assert_eq!(
            remove_rows(&mut rows, &mut ids, &mut added, &[], |s| TrackId(
                (*s).into()
            )),
            None
        );
        assert_eq!(
            remove_rows(&mut rows, &mut ids, &mut added, &[3], |s| TrackId(
                (*s).into()
            )),
            None
        );
        ids[1] = None;
        assert_eq!(
            remove_rows(&mut rows, &mut ids, &mut added, &[0, 1], |s| TrackId(
                (*s).into()
            )),
            None
        );
        assert_eq!(rows, before);
        assert_eq!(ids.len(), 3);
    }

    proptest::proptest! {
        #[test]
        fn remove_then_put_back_is_an_exact_inverse_with_appended_tail(
            len in 1usize..20,
            picks in proptest::collection::vec(0usize..20, 1..15),
            tail in 0usize..5,
            with_added in proptest::bool::ANY,
        ) {
            let mut rows: Vec<usize> = (0..len).collect();
            let mut ids: Vec<Option<EntryId>> = (0..len)
                .map(|i| Some(EntryId(format!("e{i}"))))
                .collect();
            let mut added: Vec<Option<u64>> = if with_added {
                (0..len).map(|i| (i % 3 != 0).then_some(1_700_000_000 + i as u64)).collect()
            } else {
                Vec::new()
            };
            let picked: Vec<usize> = picks.into_iter().map(|i| i % len).collect();
            let orig_rows = rows.clone();
            let orig_ids = ids.clone();
            let orig_added = added.clone();

            let removed = remove_rows(&mut rows, &mut ids, &mut added, &picked, |i| {
                TrackId(format!("t{i}"))
            })
            .expect("valid removal");

            let mut expected_picked = picked;
            expected_picked.sort_unstable();
            expected_picked.dedup();
            proptest::prop_assert_eq!(removed.items.len(), expected_picked.len());
            proptest::prop_assert_eq!(rows.len(), len - expected_picked.len());
            proptest::prop_assert_eq!(ids.len(), rows.len());
            if with_added {
                proptest::prop_assert_eq!(added.len(), rows.len());
            }

            for extra in 0..tail {
                rows.push(1000 + extra);
                ids.push(Some(EntryId(format!("tail{extra}"))));
                if with_added {
                    added.push(Some(1_800_000_000 + extra as u64));
                }
            }

            proptest::prop_assert!(removed.put_back(&mut rows, &mut ids, &mut added));
            proptest::prop_assert_eq!(&rows[..len], &orig_rows[..]);
            proptest::prop_assert_eq!(&ids[..len], &orig_ids[..]);
            if with_added {
                proptest::prop_assert_eq!(&added[..len], &orig_added[..]);
            }
            proptest::prop_assert_eq!(rows.len(), len + tail);
        }
    }
}
