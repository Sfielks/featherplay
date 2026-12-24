//! Makes a playlist with any number of songs, in their order, the same song more than once
//! too. The service makes one with up to `CREATE` songs and drops a double there without a
//! word; what is added after that keeps its doubles. A song that leads nowhere is dropped
//! without a word in both, so in the end the playlist is counted. Its songs are never
//! compared by id: a video can come back as another one.
//!
//! No write is repeated unless the playlist shows that it did nothing.
use std::time::Duration;

use featherplay_core::model::{PlaylistId, TrackId};
use featherplay_ytm::{ApiError, PlaylistPrivacy};
use serde::{Deserialize, Serialize};

/// The most songs of a create, and of an add.
const CREATE: usize = 1000;
const ADD: usize = 500;
/// The waits before the reads that look for what was written.
const SETTLES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(5),
];
/// How often a part is sent, when each time its answer was lost and it did nothing.
const TRIES: usize = 2;
/// The most letters of a name.
pub const NAME: usize = 150;

/// Where the playlist is made.
pub trait Account: Sync {
    /// Still the account it was begun for. Asked before every write.
    fn may(&self) -> bool;
    /// The account's own playlists with this name, if all of them could be read.
    fn named(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<Vec<PlaylistId>>, ApiError>> + Send;
    fn create(
        &self,
        new: &New,
        songs: &[TrackId],
    ) -> impl Future<Output = Result<PlaylistId, ApiError>> + Send;
    /// Returns how many came.
    fn append(
        &self,
        list: &PlaylistId,
        songs: &[TrackId],
    ) -> impl Future<Output = Result<usize, ApiError>> + Send;
    /// How many songs it lists, with those that don't play.
    fn count(&self, list: &PlaylistId) -> impl Future<Output = Result<usize, ApiError>> + Send;
    /// How far it is, before each part is sent, so that nothing is sent twice if the app
    /// goes meanwhile. For whoever keeps it.
    fn keep(&self, _: &Made) -> impl Future<Output = ()> + Send {
        async {}
    }
    /// What was written takes a while to show.
    fn pause(&self, time: Duration) -> impl Future<Output = ()> + Send {
        tokio::time::sleep(time)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct New {
    pub name: String,
    pub privacy: PlaylistPrivacy,
    pub songs: Vec<TrackId>,
}

/// A playlist that is there, with the first `sent` songs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub id: PlaylistId,
    pub sent: usize,
    /// How many songs it has, once that was read.
    pub has: Option<usize>,
    /// The next part was sent, and its answer never came.
    open: bool,
}

impl Made {
    /// It goes on after a while, in which a person can have changed the playlist.
    pub fn again(&mut self) {
        if !self.open {
            self.has = None;
        }
    }
}

/// Why there is no playlist, as far as anybody knows.
#[derive(Clone, Debug, PartialEq)]
pub enum Unmade {
    /// Nothing was written.
    Failed(ApiError),
    /// The answer was lost, and the library doesn't show it. It can be there.
    Unsure,
}

/// Why not all songs are in it.
#[derive(Clone, Debug, PartialEq)]
pub enum Halt {
    /// `write_rest` can go on from there.
    Failed(ApiError),
    /// It has a number of songs that explains nothing. Whatever was added now could be
    /// there twice.
    Unclear,
}

/// The songs that one create takes: up to the first double.
fn first_part(songs: &[TrackId]) -> usize {
    let mut seen = std::collections::HashSet::new();
    let all = songs.iter().take(CREATE);
    all.take_while(|song| seen.insert(*song)).count()
}

/// It surely did nothing.
fn refused(e: &ApiError) -> bool {
    matches!(
        e,
        ApiError::AuthExpired | ApiError::SignInRequired | ApiError::NotFound
    )
}

/// Makes it, with the first of its songs. `write_rest` adds the others.
pub async fn create(account: &impl Account, new: &New) -> Result<Made, Unmade> {
    // Without this nobody could tell a new one from an older one of the same name.
    let before = account.named(&new.name).await.map_err(Unmade::Failed)?;
    if !account.may() {
        return Err(Unmade::Failed(ApiError::SignInRequired));
    }
    let sent = first_part(&new.songs);
    let id = match account.create(new, &new.songs[..sent]).await {
        Ok(id) => id,
        Err(e) if refused(&e) => return Err(Unmade::Failed(e)),
        Err(_) => look(account, &new.name, before)
            .await
            .ok_or(Unmade::Unsure)?,
    };
    Ok(Made {
        id,
        sent,
        has: None,
        open: false,
    })
}

/// The one of this name that was not there before.
async fn look(
    account: &impl Account,
    name: &str,
    before: Option<Vec<PlaylistId>>,
) -> Option<PlaylistId> {
    let before = before?;
    for wait in SETTLES {
        account.pause(wait).await;
        if let Ok(Some(mut now)) = account.named(name).await {
            now.retain(|id| !before.contains(id));
            if now.len() == 1 {
                return now.pop();
            }
        }
    }
    None
}

/// Counts it once it had time to settle, again while it has fewer than `wanted`.
async fn settled(
    account: &impl Account,
    list: &PlaylistId,
    wanted: usize,
) -> Result<usize, ApiError> {
    let mut last = Err(ApiError::NotFound);
    for wait in SETTLES {
        account.pause(wait).await;
        match account.count(list).await {
            Ok(n) if n >= wanted => return Ok(n),
            Ok(n) => last = Ok(n),
            // One that was read before it stands.
            Err(e) if last.is_err() => last = Err(e),
            Err(_) => {}
        }
    }
    last
}

/// Adds the songs after the first `made.sent`, part after part, and calls `each` with how
/// many are in after every one. `made` says how far it came, also when it stops.
pub async fn write_rest(
    account: &impl Account,
    made: &mut Made,
    songs: &[TrackId],
    mut each: impl FnMut(usize) + Send,
) -> Result<(), Halt> {
    let mut tries = 0;
    while let Some(left) = songs.get(made.sent..).filter(|left| !left.is_empty()) {
        let part = &left[..left.len().min(ADD)];
        let has = match made.has {
            Some(has) if !made.open => has,
            before => {
                let wanted = before.map_or(made.sent, |has| has + part.len());
                let now = settled(account, &made.id, wanted).await;
                let now = now.map_err(Halt::Failed)?;
                match before {
                    Some(has) if now == has + part.len() => {
                        made.sent += part.len();
                        (made.has, made.open, tries) = (Some(now), false, 0);
                        each(made.sent);
                        continue;
                    }
                    Some(has) if now != has => return Err(Halt::Unclear),
                    _ => (made.has, made.open) = (Some(now), false),
                }
                now
            }
        };
        if !account.may() {
            return Err(Halt::Failed(ApiError::SignInRequired));
        }
        tries += 1;
        made.open = true;
        account.keep(made).await;
        match account.append(&made.id, part).await {
            Ok(came) => {
                made.sent += part.len();
                (made.has, made.open, tries) = (Some(has + came), false, 0);
                each(made.sent);
            }
            Err(e) if refused(&e) => {
                made.open = false;
                return Err(Halt::Failed(e));
            }
            Err(e) if tries == TRIES => return Err(Halt::Failed(e)),
            Err(_) => {}
        }
    }
    Ok(())
}

/// How many songs it has in the end, if that can be read.
pub async fn count(account: &impl Account, made: &Made) -> Option<usize> {
    settled(account, &made.id, made.sent).await.ok()
}

/// What the service refuses in a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadName {
    /// More than `NAME` letters.
    Long,
    /// A `<` and a `>` after it.
    Brackets,
}

pub fn bad_name(name: &str) -> Option<BadName> {
    let name = name.trim();
    if name.chars().count() > NAME {
        return Some(BadName::Long);
    }
    let after = name.split_once('<').map(|(_, after)| after);
    after
        .is_some_and(|after| after.contains('>'))
        .then_some(BadName::Brackets)
}

/// The name of another list, made so that the service takes it.
pub fn fitting_name(name: &str) -> String {
    let brackets = bad_name(name) == Some(BadName::Brackets);
    let kept = name.trim().chars().take(NAME);
    let name: String = kept.filter(|c| !brackets || !"<>".contains(*c)).collect();
    name.trim().to_owned()
}
