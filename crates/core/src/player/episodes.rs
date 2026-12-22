//! Local podcast positions. Only a fresh queue entry looks up a bookmark. A seek, a
//! restored session and a stream retry already know where to start.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Phase, Player, Track, TrackId, VideoType};

const CAP: usize = 256;
/// Reject implausible offsets even before duration is known.
const MAX_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// The anonymous library has its own key. Signed-in keys are the account switcher's
/// (empty for the session's default, otherwise a number and optional page id).
pub const SIGNED_OUT: &str = "signed-out";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    owner: String,
    id: TrackId,
    position_ms: u64,
}

/// Oldest first, across all identities on this installation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Mark>")]
pub struct EpisodeMarks(Arc<Vec<Mark>>);

#[derive(Default)]
pub(super) struct Episodes {
    marks: EpisodeMarks,
    dirty: bool,
    owner: Option<String>,
    waiting: bool,
    current: Option<TrackId>,
    /// Until the stream confirms the length or a seek supersedes the saved start.
    pub(super) automatic: bool,
}

impl From<Vec<Mark>> for EpisodeMarks {
    fn from(marks: Vec<Mark>) -> Self {
        // Keep only the newest occurrence of each key, including in hand-edited files.
        let mut kept = Vec::new();
        for mark in marks.into_iter().rev() {
            if mark.owner.len() <= 64
                && !mark.id.0.is_empty()
                && mark.id.0.len() <= 128
                && (1..=MAX_MS).contains(&mark.position_ms)
                && !kept
                    .iter()
                    .any(|m: &Mark| m.id == mark.id && m.owner == mark.owner)
            {
                kept.push(mark);
                if kept.len() == CAP {
                    break;
                }
            }
        }
        kept.reverse();
        Self(Arc::new(kept))
    }
}

impl EpisodeMarks {
    /// Only the anonymous library survives replacement of the stored credentials.
    pub fn forget_signed_in(&mut self) {
        if self.0.iter().any(|m| m.owner != SIGNED_OUT) {
            Arc::make_mut(&mut self.0).retain(|m| m.owner == SIGNED_OUT);
        }
    }
}

impl Player {
    /// Install the local file at startup, before the first input.
    pub fn restore_episode_marks(&mut self, marks: EpisodeMarks) {
        self.episodes.marks = marks;
    }

    /// None while a room owns playback. Never transfer the running episode's
    /// position to the next identity.
    pub fn set_episode_owner(&mut self, owner: Option<&str>) {
        self.episode_context(owner, false);
    }

    /// Remember a local selection during startup without reading a position from
    /// either library. A successful refresh starts tracking it where it is.
    pub fn wait_for_episode_login(&mut self) {
        self.episode_context(None, true);
    }

    fn episode_context(&mut self, owner: Option<&str>, waiting: bool) {
        if self.episodes.owner.as_deref() != owner || self.episodes.waiting != waiting {
            self.checkpoint_episode();
            if !self.episodes.waiting || owner.is_none() || owner == Some(SIGNED_OUT) {
                self.episodes.current = None;
            }
            if self.episodes.automatic
                && let Phase::Resolving { start, .. } = &mut self.phase
            {
                // A room or another account took over before the stream arrived.
                *start = Duration::ZERO;
                self.position = Duration::ZERO;
            }
            self.episodes.automatic = false;
            self.episodes.owner = owner.map(str::to_owned);
            self.episodes.waiting = waiting;
        }
    }

    /// Account slots can be reused by an entirely different login.
    pub fn forget_signed_in_episodes(&mut self) {
        self.set_episode_owner(None);
        self.episodes.current = None;
        self.episodes.marks.forget_signed_in();
        // Replacing credentials can cancel an anonymous save or block a completion.
        // Republish the surviving positions even if there were no signed-in marks.
        self.episodes.dirty = true;
    }

    /// The writer shares this checkpoint. A later change copies the marks only
    /// if a previous save is still holding them.
    pub fn changed_episode_marks(&mut self) -> Option<EpisodeMarks> {
        std::mem::take(&mut self.episodes.dirty).then(|| self.episodes.marks.clone())
    }

    pub(super) fn checkpoint_episode(&mut self) {
        if self.announced {
            self.episodes.record(self.position);
        }
    }
}

impl Episodes {
    pub(super) fn local(&self, t: &Track) -> bool {
        (self.waiting || self.owner.is_some()) && t.video_type == VideoType::Episode
    }

    pub(super) fn enter(&mut self, track: Option<&Track>, explicit: Option<Duration>) -> Duration {
        let episode = track.filter(|t| self.local(t));
        self.current = episode.map(|t| t.id.clone());
        self.automatic = false;
        if let Some(position) = explicit {
            return position;
        }
        if let Some(t) = episode
            && let Some(i) = self.index()
        {
            let at = Duration::from_millis(self.marks.0[i].position_ms);
            if t.duration.is_none_or(|end| at < end) {
                self.automatic = true;
                return at;
            }
        }
        Duration::ZERO
    }

    fn index(&self) -> Option<usize> {
        let owner = self.owner.as_ref()?;
        let id = self.current.as_ref()?;
        self.marks
            .0
            .iter()
            .rposition(|m| &m.id == id && &m.owner == owner)
    }

    pub(super) fn record(&mut self, at: Duration) {
        let (Some(owner), Some(id)) = (&self.owner, &self.current) else {
            return;
        };
        let position_ms = at.as_millis().min(u128::from(MAX_MS)) as u64;
        if let Some(i) = self.index() {
            if self.marks.0[i].position_ms == position_ms {
                return;
            }
            let marks = Arc::make_mut(&mut self.marks.0);
            let mut mark = marks.remove(i);
            if position_ms != 0 {
                mark.position_ms = position_ms;
                marks.push(mark);
            }
            self.dirty = true;
        } else if position_ms != 0 && owner.len() <= 64 && (1..=128).contains(&id.0.len()) {
            let marks = Arc::make_mut(&mut self.marks.0);
            if marks.len() == CAP {
                marks.remove(0);
            }
            marks.push(Mark {
                owner: owner.clone(),
                id: id.clone(),
                position_ms,
            });
            self.dirty = true;
        }
    }

    pub(super) fn complete(&mut self) {
        self.record(Duration::ZERO);
        self.current = None;
        self.automatic = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn episode_resume_keeps_only_the_latest_valid_mark_per_key(
            marks in prop::collection::vec((0..4u8, 0..240u8, 0..=MAX_MS * 2), 0..800),
        ) {
            let mut input = Vec::new();
            let mut expected = std::collections::HashMap::new();
            for (i, (owner, id, ms)) in marks.into_iter().enumerate() {
                let key = (owner.to_string(), TrackId(id.to_string()));
                if (1..=MAX_MS).contains(&ms) {
                    expected.insert(key.clone(), i);
                }
                input.push(Mark { owner: key.0, id: key.1, position_ms: ms });
            }
            // Evict the least recently updated keys, even when an old key was refreshed.
            let mut latest: Vec<_> = expected.into_values().collect();
            latest.sort_unstable();
            let skip = latest.len().saturating_sub(CAP);
            let wanted: Vec<_> = latest[skip..].iter().map(|&i| input[i].clone()).collect();
            let stored = EpisodeMarks::from(input);
            prop_assert_eq!(stored.0.as_ref(), &wanted);
        }
    }
}
