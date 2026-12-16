//! Choosing the explicit version when YouTube Music lists both explicit and clean
//! editions (search results, suggestions, artist albums/singles, discography).
//!
//! Restricted accounts receive no `MUSIC_EXPLICIT_BADGE` items from YouTube Music, so
//! clean items with no explicit counterpart in the same list are left untouched.

use std::collections::HashMap;
use std::hash::Hash;

use featherplay_core::model::{ArtistRef, Track, VideoType};
use serde_json::Value;

use crate::AlbumSummary;

const EXPLICIT_ICON: &str = "MUSIC_EXPLICIT_BADGE";

/// Whether `v[field]` holds an inline `MUSIC_EXPLICIT_BADGE` (`badges` on list rows and
/// watch-panel items, `subtitleBadges` on two-row cards).
pub(super) fn has_explicit_badge(v: &Value, field: &str) -> bool {
    v.get(field).and_then(Value::as_array).is_some_and(|list| {
        list.iter().any(|b| {
            b.pointer("/musicInlineBadgeRenderer/icon/iconType")
                .and_then(Value::as_str)
                == Some(EXPLICIT_ICON)
        })
    })
}

/// Normalises a title or artist name for matching two editions of the same work:
/// lowercased, trimmed, with internal whitespace collapsed.
pub(super) fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word.to_lowercase());
    }
    out
}

/// Matching key for a song or music video: `(title, artists)`. `None` when either is empty
/// so untitled/unattributed rows never collapse into each other.
pub(super) fn track_key(t: &Track) -> Option<(String, Vec<String>)> {
    if !matches!(t.video_type, VideoType::Song | VideoType::MusicVideo) {
        return None;
    }
    title_artists_key(&t.title, &t.artists)
}

/// Matching key for an album summary: `(title, artists)`.
pub(super) fn album_key(a: &AlbumSummary) -> Option<(String, Vec<String>)> {
    title_artists_key(&a.title, &a.artists)
}

fn title_artists_key(title: &str, artists: &[ArtistRef]) -> Option<(String, Vec<String>)> {
    let t = norm(title);
    if t.is_empty() {
        return None;
    }
    let a: Vec<String> = artists
        .iter()
        .map(|a| norm(&a.name))
        .filter(|n| !n.is_empty())
        .collect();
    if a.is_empty() {
        return None;
    }
    Some((t, a))
}

/// Matching key for a song (ATV only) in `prefer_explicit`.
pub(super) fn song_key(t: &Track) -> Option<(String, Vec<String>)> {
    (t.video_type == VideoType::Song)
        .then(|| title_artists_key(&t.title, &t.artists))
        .flatten()
}

/// When a list has both a preferred item (`preferred == true`, e.g. explicit or ATV song)
/// and a non-preferred item (`preferred == false`) with the same key, keeps the preferred
/// item(s) and drops the non-preferred duplicate(s), promoting the first preferred item to
/// the earliest index any item with that key held.
///
/// Keys with only non-preferred items (non-explicit songs, or a restricted account), keys
/// with multiple preferred items, and items with `None` key stay untouched in their order.
pub(super) fn prefer_marked<T, K>(
    items: Vec<(T, bool)>,
    mut key: impl FnMut(&T) -> Option<K>,
) -> Vec<T>
where
    K: Eq + Hash,
{
    let keys: Vec<Option<K>> = items.iter().map(|(item, _)| key(item)).collect();
    let mut earliest: HashMap<&K, usize> = HashMap::new();
    let mut first_pref: HashMap<&K, usize> = HashMap::new();
    for (i, ((_, pref), k)) in items.iter().zip(&keys).enumerate() {
        let Some(k) = k.as_ref() else { continue };
        earliest.entry(k).or_insert(i);
        if *pref {
            first_pref.entry(k).or_insert(i);
        }
    }
    if first_pref.is_empty() {
        return items.into_iter().map(|(item, _)| item).collect();
    }
    // Map: earliest slot index -> index of the preferred item promoted into it.
    let mut promote_to: HashMap<usize, usize> = HashMap::new();
    let mut promoted_from: HashMap<usize, bool> = HashMap::new();
    for (k, &pref_idx) in &first_pref {
        let early = earliest[k];
        if early < pref_idx {
            promote_to.insert(early, pref_idx);
            promoted_from.insert(pref_idx, true);
        }
    }
    let has_pref: Vec<bool> = keys
        .iter()
        .map(|k| k.as_ref().is_some_and(|k| first_pref.contains_key(k)))
        .collect();
    let mut slots: Vec<Option<(T, bool)>> = items.into_iter().map(Some).collect();
    let mut out = Vec::with_capacity(slots.len());
    for i in 0..slots.len() {
        if let Some(&from) = promote_to.get(&i) {
            if let Some((item, _)) = slots[from].take() {
                out.push(item);
            }
            continue;
        }
        if promoted_from.contains_key(&i) {
            continue;
        }
        let Some((item, pref)) = slots[i].take() else {
            continue;
        };
        if has_pref[i] && !pref {
            continue;
        }
        out.push(item);
    }
    out
}

/// Prefers songs (ATV) over music videos (OMV) with the same `(title, artists)`, then
/// explicit songs over clean songs with the same `(title, artists)`.
pub(super) fn prefer_explicit_songs(items: Vec<(Track, bool)>) -> Vec<Track> {
    // Pass 1: if both an ATV Song and an OMV MusicVideo share `(title, artists)`, drop the
    // OMV duplicate and promote the Song (preserving each track's explicit flag).
    let with_song_pref: Vec<((Track, bool), bool)> = items
        .into_iter()
        .map(|(t, exp)| {
            let is_song = t.video_type == VideoType::Song;
            ((t, exp), is_song)
        })
        .collect();
    let songs_first = prefer_marked(with_song_pref, |(t, _)| track_key(t));
    // Pass 2: among ATV Songs, prefer explicit over clean.
    prefer_marked(songs_first, song_key)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn clean_ranked_above_explicit_promotes_explicit_and_drops_clean() {
        let items = vec![
            (("a", "clean"), false),
            (("b", "other"), false),
            (("a", "explicit"), true),
        ];
        let out = prefer_marked(items, |(k, _)| Some(*k));
        assert_eq!(out, vec![("a", "explicit"), ("b", "other")]);
    }

    #[test]
    fn explicit_ranked_above_clean_drops_clean() {
        let items = vec![
            (("a", "explicit"), true),
            (("a", "clean"), false),
            (("b", "other"), false),
        ];
        let out = prefer_marked(items, |(k, _)| Some(*k));
        assert_eq!(out, vec![("a", "explicit"), ("b", "other")]);
    }

    #[test]
    fn clean_only_and_multiple_explicit_editions_are_kept() {
        let items = vec![
            (("a", "clean1"), false),
            (("b", "exp1"), true),
            (("a", "clean2"), false),
            (("b", "exp2"), true),
        ];
        let out = prefer_marked(items, |(k, _)| Some(*k));
        assert_eq!(
            out,
            vec![
                ("a", "clean1"),
                ("b", "exp1"),
                ("a", "clean2"),
                ("b", "exp2")
            ]
        );
    }

    proptest! {
        #[test]
        fn prefer_marked_invariants(
            input in prop::collection::vec((prop::option::of(0u8..6), any::<bool>()), 0..40)
        ) {
            let tagged: Vec<_> = input
                .iter()
                .enumerate()
                .map(|(i, &(k, p))| ((i, k, p), p))
                .collect();
            let out = prefer_marked(tagged, |&(_, k, _)| k);
            prop_assert!(out.len() <= input.len());

            let explicit_keys: std::collections::HashSet<u8> = input
                .iter()
                .filter_map(|&(k, p)| p.then_some(k).flatten())
                .collect();

            // Every preferred item survives, and no non-preferred duplicate of an explicit key survives.
            let expected_explicit: usize = input.iter().filter(|&&(_, p)| p).count();
            let actual_explicit: usize = out.iter().filter(|&&(_, _, p)| p).count();
            prop_assert_eq!(actual_explicit, expected_explicit);
            for &(_, k, p) in &out {
                if let Some(k) = k
                    && explicit_keys.contains(&k)
                {
                    prop_assert!(p, "clean duplicate of explicit key {k} survived");
                }
            }
            // Items with no explicit key (clean-only or None) keep their exact original relative order.
            let unaffected_in: Vec<usize> = input
                .iter()
                .enumerate()
                .filter(|&(_, &(k, _))| k.is_none_or(|k| !explicit_keys.contains(&k)))
                .map(|(i, _)| i)
                .collect();
            let unaffected_out: Vec<usize> = out
                .iter()
                .filter(|&&(_, k, _)| k.is_none_or(|k| !explicit_keys.contains(&k)))
                .map(|&(i, _, _)| i)
                .collect();
            prop_assert_eq!(unaffected_out, unaffected_in);
        }
    }
}
