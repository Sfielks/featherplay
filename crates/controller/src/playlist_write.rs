//! Makes a playlist with any number of songs, in their order, the same song more than once
//! too. The service makes one with up to `CREATE` songs and drops a double there without a
//! word; what is added after that keeps its doubles. A song that leads nowhere is dropped
//! without a word in both, so in the end the playlist is counted. Its songs are never
//! compared by id alone: a video can come back as another one, at its place.
//!
//! No write is repeated unless the playlist shows that it did nothing.
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use featherplay_core::model::{PlaylistId, TrackId};
use featherplay_ytm::{ApiError, PlaylistPrivacy};
use serde::{Deserialize, Serialize};

/// The most songs of a create, and of an add.
const CREATE: usize = 1000;
const ADD: usize = 500;
/// The most songs of a playlist.
pub const MOST: usize = 5000;
/// Of the playlists with one name, so many are looked into.
const SEVERAL: usize = 5;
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
    fn songs(&self, list: &PlaylistId) -> impl Future<Output = Result<Listed, ApiError>> + Send;
    /// How far it is, before each part is sent, so that nothing is sent twice if the app
    /// goes meanwhile. For whoever keeps it. Nothing is sent when it says no.
    fn keep(&self, _: &Made) -> impl Future<Output = bool> + Send {
        async { true }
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

/// What a playlist lists. One that doesn't play is None: it is there, without saying which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed(pub Vec<Option<TrackId>>);

impl Listed {
    /// The places of those `songs` that aren't in it. As many others at the place of some are
    /// those under another id.
    fn lacks(&self, songs: &[TrackId]) -> Vec<usize> {
        let mut places: HashMap<&TrackId, VecDeque<usize>> = HashMap::new();
        for (at, song) in self.0.iter().enumerate() {
            if let Some(song) = song {
                places.entry(song).or_default().push_back(at);
            }
        }
        let mut others = vec![true; self.0.len()];
        let found = songs.iter().map(|song| {
            let at = places.get_mut(song)?.pop_front()?;
            others[at] = false;
            Some(at)
        });
        let found: Vec<Option<usize>> = found.collect();
        let mut lacks = Vec::new();
        let (mut at, mut from) = (0, 0);
        while at < songs.len() {
            if let Some(place) = found[at] {
                (at, from) = (at + 1, place + 1);
                continue;
            }
            let end = (at..songs.len()).find(|i| found[*i].is_some());
            let to = end.and_then(|end| found[end]).unwrap_or(others.len());
            let end = end.unwrap_or(songs.len());
            let here = others.get(from..to).unwrap_or_default();
            if here.iter().filter(|other| **other).count() < end - at {
                lacks.extend(at..end);
            }
            at = end;
        }
        lacks
    }
}

/// A playlist that is there, with the first `sent` songs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub id: PlaylistId,
    pub sent: usize,
    /// The places of those that were sent and aren't in it, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<usize>,
    /// Nobody has seen yet which ones came: a create says only that there is a playlist.
    #[serde(default)]
    pub unseen: bool,
    /// The first ones that were in it once. Whatever a person takes out is not missing.
    #[serde(default)]
    known: usize,
    /// How many songs it has, once that was read.
    pub has: Option<usize>,
    /// So many more were sent, and their answer never came.
    open: usize,
}

impl Made {
    /// Bounds used by check, write_rest and the import's two parallel vectors.
    pub(crate) fn valid(&self, songs: usize) -> bool {
        !self.id.0.is_empty()
            && self.known <= self.sent
            && self.sent <= songs
            && self.open <= ADD.min(songs - self.sent)
            && (self.open == 0 || self.has.is_some())
            && self.has.is_none_or(|n| n <= usize::MAX - MOST)
            && self.missing.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .missing
                .iter()
                .all(|i| (self.known..self.sent).contains(i))
    }

    fn new(id: PlaylistId, sent: usize) -> Self {
        Self {
            id,
            sent,
            missing: Vec::new(),
            unseen: true,
            known: 0,
            has: None,
            open: 0,
        }
    }

    /// It goes on after a while, in which a person can have changed the playlist.
    pub fn again(&mut self) {
        if self.open == 0 {
            self.has = None;
        }
    }

    /// How many of `songs` are settled: those that were sent, and a part whose answer never
    /// came.
    pub fn settled(&self, songs: usize) -> usize {
        songs.min(self.sent + self.open)
    }

    /// The missing ones are taken out of the songs, to be sent once more after the others.
    pub fn drop_missing(&mut self) -> Vec<usize> {
        let missing = std::mem::take(&mut self.missing);
        self.sent -= missing.len();
        self.known = self.sent;
        missing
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

/// Why not all songs were sent. `write_rest` can go on from there.
#[derive(Clone, Debug, PartialEq)]
pub enum Halt {
    Failed(ApiError),
    /// `Account::keep` said no.
    Unkept,
}

/// The songs that one create takes: up to the first double.
fn first_part(songs: &[TrackId]) -> usize {
    let mut seen = std::collections::HashSet::new();
    let all = songs.iter().take(CREATE);
    all.take_while(|song| seen.insert(*song)).count()
}

/// Makes it, with the first of its songs. `write_rest` adds the others.
pub async fn create(account: &impl Account, new: &New) -> Result<Made, Unmade> {
    let sent = first_part(&new.songs);
    let id = create_with(account, new, &new.songs[..sent]).await?;
    Ok(Made::new(id, sent))
}

/// The New playlist form sends its selection in one request. It needs the
/// same lost-reply check as a copy, but has no later parts to append.
pub async fn create_once(account: &impl Account, new: &New) -> Result<PlaylistId, Unmade> {
    create_with(account, new, &new.songs).await
}

async fn create_with(
    account: &impl Account,
    new: &New,
    songs: &[TrackId],
) -> Result<PlaylistId, Unmade> {
    // Without this nobody could tell a new one from an older one of the same name.
    let before = account.named(&new.name).await.map_err(Unmade::Failed)?;
    if !account.may() {
        return Err(Unmade::Failed(ApiError::SignInRequired));
    }
    match account.create(new, songs).await {
        Ok(id) => Ok(id),
        Err(e) if e.refused() => Err(Unmade::Failed(e)),
        Err(_) => look(account, &new.name, before).await.ok_or(Unmade::Unsure),
    }
}

/// A person says that the playlist whose answer was lost is there. None if no playlist of its
/// name, or more than one, has its songs.
pub async fn find(account: &impl Account, new: &New) -> Result<Option<Made>, ApiError> {
    let unread = || ApiError::Parse("the library wasn't read to its end".into());
    let named = account.named(&new.name).await?.ok_or_else(unread)?;
    let sent = first_part(&new.songs);
    let mut fits = Vec::new();
    for id in named.into_iter().take(SEVERAL) {
        let list = account.songs(&id).await?;
        if list.lacks(&new.songs[..sent]).len() * 2 < sent {
            fits.push(id);
        }
    }
    let one = fits.pop().filter(|_| fits.is_empty());
    Ok(one.map(|id| Made::new(id, sent)))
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

/// Reads it once it had time to settle, again while it has fewer than `wanted`.
async fn settled(
    account: &impl Account,
    list: &PlaylistId,
    wanted: usize,
) -> Result<Listed, ApiError> {
    let mut last = Err(ApiError::NotFound);
    for wait in SETTLES {
        account.pause(wait).await;
        match account.songs(list).await {
            Ok(now) if now.0.len() >= wanted => return Ok(now),
            Ok(now) => last = Ok(now),
            // One that was read before it stands.
            Err(e) if last.is_err() => last = Err(e),
            Err(_) => {}
        }
    }
    last
}

/// How many songs it has, and so whether a part whose answer never came is among them.
async fn reread(account: &impl Account, made: &mut Made) -> Result<usize, ApiError> {
    let wanted = made.has.unwrap_or(made.sent) + made.open;
    let now = settled(account, &made.id, wanted).await?.0.len();
    if made.open == 0 {
        made.unseen |= made.known < made.sent && now < made.sent;
    } else if made.has != Some(now) {
        made.unseen |= now != wanted;
        made.sent += made.open;
    }
    (made.has, made.open) = (Some(now), 0);
    Ok(now)
}

/// Adds the songs after the first `made.sent`, part after part, and calls `each` with how
/// many were sent after every one. `made` says how far it came, also when it stops. A part
/// of which only some came is never sent again: `check` sees which.
pub async fn write_rest(
    account: &impl Account,
    made: &mut Made,
    songs: &[TrackId],
    mut each: impl FnMut(usize) + Send,
) -> Result<(), Halt> {
    let mut tries = 0;
    while let Some(left) = songs.get(made.sent..).filter(|left| !left.is_empty()) {
        let has = match made.has {
            Some(has) if made.open == 0 => has,
            _ => {
                let before = made.sent;
                let now = reread(account, made).await.map_err(Halt::Failed)?;
                if made.sent != before {
                    tries = 0;
                    each(made.sent);
                    continue;
                }
                now
            }
        };
        let part = &left[..left.len().min(ADD)];
        if !account.may() {
            return Err(Halt::Failed(ApiError::SignInRequired));
        }
        tries += 1;
        made.open = part.len();
        if !account.keep(made).await {
            made.open = 0;
            return Err(Halt::Unkept);
        }
        // The ordered writer may have waited through a change of login. Leave
        // the checkpoint pending so a later resume checks the playlist first.
        if !account.may() {
            return Err(Halt::Failed(ApiError::SignInRequired));
        }
        match account.append(&made.id, part).await {
            Ok(came) => {
                made.unseen |= came != part.len();
                made.sent += part.len();
                (made.has, made.open, tries) = (Some(has + came), 0, 0);
                each(made.sent);
            }
            Err(e) if e.refused() => {
                made.open = 0;
                return Err(Halt::Failed(e));
            }
            Err(e) if tries == TRIES => return Err(Halt::Failed(e)),
            Err(_) => {}
        }
    }
    Ok(())
}

/// How many songs it has in the end, and in `made` which ones are missing. Nothing is written.
pub async fn check(
    account: &impl Account,
    made: &mut Made,
    songs: &[TrackId],
) -> Result<usize, ApiError> {
    if made.open > 0 {
        reread(account, made).await?;
    }
    let wanted = made.has.unwrap_or(made.sent);
    let now = settled(account, &made.id, wanted).await?;
    let has = now.0.len();
    if made.unseen || has < wanted {
        made.missing = now.lacks(&songs[..made.sent]);
        made.missing.retain(|at| *at >= made.known);
        made.unseen = false;
    }
    made.has = Some(has);
    Ok(has)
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
