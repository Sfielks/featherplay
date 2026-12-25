//! An import while it lasts: what the file asks for, what was found and chosen, and how far
//! its playlists are written. It outlives its page and the app, as one file per import.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use featherplay_core::model::{LikeStatus, PlaylistId, Track, TrackId, VideoType};
use featherplay_ytm::PlaylistPrivacy;
use serde::{Deserialize, Serialize};

use super::matching::Doubt;
use super::{Import, LeftOut, Song};
use crate::playlist_write::{MOST, Made, New};

const VERSION: u32 = 1;
/// The folder of the unfinished imports.
const FOLDER: &str = "imports";

/// A song that can be the wanted one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub track: Track,
    /// Why it isn't sure, the weightiest first. None for a sure one, and for what a person
    /// searched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doubts: Vec<Doubt>,
}

impl From<Track> for Offer {
    fn from(track: Track) -> Self {
        Self {
            track,
            doubts: Vec::new(),
        }
    }
}

/// What a search brought.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Sure(Track),
    Doubtful(Vec<Offer>),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    /// Not searched yet.
    Waits,
    Sure(Offer),
    /// A person has to say which. At least one.
    Check(Vec<Offer>),
    Missing,
    /// It was asked for, and every time the service had no answer for it.
    Failed,
    /// A person said this one.
    Chosen {
        at: usize,
        offers: Vec<Offer>,
    },
    /// A person left it out. What it was before.
    LeftOut(Box<State>),
}

impl State {
    fn offers(&self) -> &[Offer] {
        match self {
            Self::Sure(offer) => std::slice::from_ref(offer),
            Self::Check(offers) | Self::Chosen { offers, .. } => offers,
            Self::LeftOut(was) => was.offers(),
            Self::Waits | Self::Missing | Self::Failed => &[],
        }
    }

    /// What the search says of a song that waits for it. Of one that the file named itself it
    /// says the name, and a person's answer stays.
    fn found(&mut self, song: &Song, found: &Found) {
        match (&mut *self, found) {
            (Self::LeftOut(was), _) => was.found(song, found),
            (Self::Waits, Found::Doubtful(offers)) => {
                *self = Self::Check(offers.iter().cloned().map(slim).collect());
            }
            (Self::Waits | Self::Sure(_), Found::Sure(track)) => {
                *self = Self::Sure(slim(track.clone().into()));
            }
            (Self::Waits | Self::Sure(_), Found::Missing) => *self = Self::Missing,
            (Self::Chosen { offers, .. }, Found::Sure(track)) => {
                let own = |offer: &&mut Offer| Some(&offer.track.id.0) == song.id.as_ref();
                if let Some(offer) = offers.iter_mut().find(own) {
                    offer.track = slim(track.clone().into()).track;
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub song: Song,
    pub state: State,
    /// It is in the playlist that was made: the service said so, or it was seen there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
    /// The file has only its id, and its name was asked for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    named: bool,
}

impl Item {
    /// The song that goes into the playlist.
    pub fn track(&self) -> Option<&Track> {
        match &self.state {
            State::Sure(offer) => Some(&offer.track),
            State::Chosen { at, offers } => offers.get(*at).map(|offer| &offer.track),
            _ => None,
        }
    }

    pub fn offers(&self) -> &[Offer] {
        self.state.offers()
    }

    /// Which of the offers it is.
    pub fn one(&self) -> Option<usize> {
        match self.state {
            State::Sure(_) => Some(0),
            State::Chosen { at, .. } => Some(at),
            _ => None,
        }
    }

    /// The file named the song itself, not a name to look for.
    fn exact(&self) -> bool {
        self.song.id.is_some()
    }

    /// Asked for once, however it is answered.
    fn wants_name(&self) -> bool {
        let nameless = |track: &Track| track.title.is_empty();
        self.exact() && !self.named && self.track().is_some_and(nameless)
    }
}

/// How the songs of one playlist stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub waits: usize,
    /// Have a song that goes in.
    pub ready: usize,
    pub check: usize,
    pub missing: usize,
    /// Had no answer from the service.
    pub failed: usize,
    /// Of those that are ready: not in the playlist that was made.
    pub new: usize,
}

/// A playlist that is being written, or was, in the account of its `Job`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Writing {
    pub new: New,
    /// The places of its songs in `Wish::songs`.
    places: Vec<usize>,
    /// None until the service said that it's there. A create without an answer is never
    /// sent again.
    pub made: Option<Made>,
    /// The service said no to the rest.
    #[serde(default)]
    pub refused: bool,
}

/// One playlist of the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    pub name: String,
    pub songs: Vec<Item>,
    #[serde(default)]
    pub writing: Option<Writing>,
    /// Makes itself once its songs are found, as the one before it was made.
    #[serde(default)]
    pub follows: Option<(PlaylistPrivacy, bool)>,
}

impl Wish {
    pub fn counts(&self) -> Counts {
        let mut counts = Counts {
            all: self.songs.len(),
            ..Counts::default()
        };
        for item in &self.songs {
            match item.state {
                State::Waits => counts.waits += 1,
                State::Sure(_) | State::Chosen { .. } => {
                    counts.ready += 1;
                    counts.new += usize::from(!item.added);
                }
                State::Check(_) => counts.check += 1,
                State::Missing => counts.missing += 1,
                State::Failed => counts.failed += 1,
                State::LeftOut(_) => {}
            }
        }
        counts
    }

    /// The file has the songs themselves, so there is nothing to check.
    pub fn exact(&self) -> bool {
        self.songs.iter().all(Item::exact)
    }

    /// What is still to be searched, each song once however often the file has it. Whatever
    /// the search says of one, `found` or `failed`, it isn't here again by itself.
    pub fn waiting(&self) -> Vec<(usize, Song)> {
        let mut seen = HashSet::new();
        let mut waiting = Vec::new();
        for (at, item) in self.songs.iter().enumerate() {
            if (item.state == State::Waits || item.wants_name()) && seen.insert(&item.song) {
                waiting.push((at, item.song.clone()));
            }
        }
        waiting
    }

    /// The answer for the song at `at`, and for every other one that is the same.
    pub fn found(&mut self, at: usize, found: &Found) {
        for at in self.same(at) {
            let gone = *found == Found::Missing && self.fixed(at);
            let item = &mut self.songs[at];
            item.named = true;
            if !gone {
                item.state.found(&item.song, found);
            }
        }
    }

    /// The service had no answer for the song at `at`, as often as it was asked.
    pub fn failed(&mut self, at: usize) {
        for at in self.same(at) {
            let item = &mut self.songs[at];
            item.named = true;
            if item.state == State::Waits {
                item.state = State::Failed;
            }
        }
    }

    fn same(&self, at: usize) -> Vec<usize> {
        let Some(song) = self.songs.get(at).map(|item| &item.song) else {
            return Vec::new();
        };
        let all = self.songs.iter().enumerate();
        all.filter(|(_, item)| item.song == *song)
            .map(|(at, _)| at)
            .collect()
    }

    /// The song at `at` is in the playlist, or may be: it's changed there and not here.
    pub fn fixed(&self, at: usize) -> bool {
        if self.songs.get(at).is_none_or(|item| item.added) {
            return true;
        }
        let Some(writing) = &self.writing else {
            return false;
        };
        let place = writing.places.iter().position(|place| *place == at);
        place.is_some_and(|place| match &writing.made {
            None => true,
            Some(made) if place < made.sent => made.unseen,
            Some(made) => place < made.settled(writing.places.len()),
        })
    }

    /// `offers` are the ones that were shown: the first ones, or those of a person's search.
    pub fn choose(&mut self, at: usize, offers: Vec<Offer>, one: usize) {
        if !self.fixed(at) && one < offers.len() {
            let item = &mut self.songs[at];
            let offers = offers.into_iter().map(slim).collect();
            item.state = State::Chosen { at: one, offers };
        }
    }

    pub fn leave_out(&mut self, at: usize) {
        if !self.fixed(at) && !matches!(self.songs[at].state, State::LeftOut(_)) {
            let item = &mut self.songs[at];
            let was = std::mem::replace(&mut item.state, State::Waits);
            item.state = State::LeftOut(Box::new(was));
        }
    }

    pub fn put_back(&mut self, at: usize) {
        if let Some(item) = self.songs.get_mut(at)
            && let State::LeftOut(was) = &mut item.state
        {
            item.state = std::mem::replace(was, State::Waits);
        }
    }

    /// Takes the first answer of every song that nobody checked.
    pub fn take_first(&mut self) {
        for item in &mut self.songs {
            if let State::Check(offers) = &mut item.state {
                let offers = std::mem::take(offers);
                item.state = State::Chosen { at: 0, offers };
            }
        }
    }

    /// Those of `which` that weren't found, or that had no answer, wait again.
    pub fn search_again(&mut self, which: impl Fn(usize, &State) -> bool) {
        for (at, item) in self.songs.iter_mut().enumerate() {
            if matches!(item.state, State::Missing | State::Failed) && which(at, &item.state) {
                (item.state, item.named) = (State::Waits, false);
            }
        }
    }

    /// The playlist is about to be made, with every song that is ready and has room in it.
    pub fn begin(&mut self, name: String, privacy: PlaylistPrivacy) {
        let (places, songs) = self.ready().take(MOST).unzip();
        self.name.clone_from(&name);
        self.writing = Some(Writing {
            new: New {
                name,
                privacy,
                songs,
            },
            places,
            made: None,
            refused: false,
        });
    }

    fn ready(&self) -> impl Iterator<Item = (usize, TrackId)> {
        let all = self.songs.iter().enumerate();
        all.filter_map(|(at, item)| Some((at, item.track()?.id.clone())))
    }

    /// How many more songs the playlist takes.
    pub fn room(&self) -> usize {
        let there = self.songs.iter().filter(|item| item.added).count();
        MOST - there.min(MOST)
    }

    /// Whatever isn't in the playlist goes in after the others, also what became ready since.
    /// False if there is nothing to do.
    pub fn go_on(&mut self) -> bool {
        let ready: Vec<_> = self.ready().collect();
        let Some(writing) = &mut self.writing else {
            return false;
        };
        let songs = &mut writing.new.songs;
        let Some(made) = &mut writing.made else {
            return false;
        };
        writing.refused = false;
        made.again();
        // First it is seen which ones are there.
        if made.unseen {
            return true;
        }
        songs.truncate(made.settled(songs.len()));
        writing.places.truncate(songs.len());
        for at in made.drop_missing().into_iter().rev() {
            songs.remove(at);
            writing.places.remove(at);
        }
        let there: HashSet<usize> = writing.places.iter().copied().collect();
        let rest = ready.into_iter().filter(|(at, _)| !there.contains(at));
        for (at, song) in rest.take(MOST.saturating_sub(songs.len())) {
            writing.places.push(at);
            songs.push(song);
        }
        songs.len() > made.sent
    }

    pub fn came(&mut self, made: Made) {
        let Some(writing) = &mut self.writing else {
            return;
        };
        for (at, place) in writing.places.iter().enumerate().take(made.sent) {
            if let Some(item) = self.songs.get_mut(*place) {
                item.added |= !made.unseen;
                item.added &= made.missing.binary_search(&at).is_err();
            }
        }
        writing.made = Some(made);
    }

    /// How many of its songs aren't in the playlist, though a person still wants them. None if
    /// nobody knows: some of what was sent didn't come, or an answer was lost.
    pub fn lacks(&self) -> Option<usize> {
        let writing = self.writing.as_ref()?;
        let made = writing.made.as_ref()?;
        if made.unseen || made.settled(usize::MAX) > made.sent {
            return None;
        }
        let there = |at: &&usize| {
            let item = self.songs.get(**at);
            item.is_some_and(|item| !item.added && item.track().is_some())
        };
        Some(writing.places.iter().filter(there).count())
    }

    /// The playlist is gone, or there never was one.
    pub fn unmade(&mut self) {
        self.writing = None;
        for item in &mut self.songs {
            item.added = false;
        }
    }

    pub fn playlist(&self) -> Option<&PlaylistId> {
        let made = self.writing.as_ref()?.made.as_ref();
        made.map(|made| &made.id)
    }
}

/// Without what only a row of the library needs.
fn slim(mut offer: Offer) -> Offer {
    offer.track.library = None;
    offer.track.counterpart = None;
    offer.track.like = LikeStatus::Indifferent;
    offer
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    version: u32,
    /// Also the name of its file.
    pub id: u64,
    /// The name of the file it came from.
    pub file: String,
    /// Whose it is, as `Source::whose` says it: what was made is in that account, and only
    /// there it goes on. None until it was first asked.
    #[serde(default)]
    pub owner: Option<String>,
    /// What the file has besides.
    #[serde(default)]
    pub left_out: LeftOut,
    /// In the order of the file. At least one.
    pub lists: Vec<Wish>,
}

impl Job {
    /// Of the playlists of `import`, those at `chosen`.
    pub fn new(id: u64, file: &str, import: Import, chosen: impl Fn(usize) -> bool) -> Self {
        let lists = import.lists.into_iter().enumerate();
        let lists = lists.filter(|(at, _)| chosen(*at)).map(|(_, list)| Wish {
            name: list.name,
            songs: list.songs.into_iter().map(item).collect(),
            writing: None,
            follows: None,
        });
        Self {
            version: VERSION,
            id,
            file: file.to_owned(),
            owner: None,
            left_out: import.left_out,
            lists: lists.collect(),
        }
    }

    /// Nothing is left to do in any of its playlists.
    pub fn finished(&self) -> bool {
        self.lists.iter().all(|list| {
            let counts = list.counts();
            let open = counts.waits + counts.check + counts.missing + counts.failed + counts.new;
            list.lacks() == Some(0) && open == 0
        })
    }

    fn path(id: u64, config: &Path) -> PathBuf {
        config.join(FOLDER).join(format!("{id}.json"))
    }

    pub fn save(&self, config: &Path) -> std::io::Result<()> {
        featherplay_store::write_json(&Self::path(self.id, config), self)
    }

    pub fn remove(id: u64, config: &Path) {
        if let Err(e) = featherplay_store::remove_file(&Self::path(id, config)) {
            log!("import: its file stays: {e}");
        }
    }

    /// All of them, with those that were put aside.
    pub fn remove_all(config: &Path) -> std::io::Result<()> {
        match std::fs::remove_dir_all(config.join(FOLDER)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Every import that was kept, the newest first, and how many could not be read. Those
    /// are put aside.
    pub fn load_all(config: &Path) -> (Vec<Self>, usize) {
        let Ok(folder) = std::fs::read_dir(config.join(FOLDER)) else {
            return (Vec::new(), 0);
        };
        let ids = folder.flatten().filter_map(|file| {
            let name = file.file_name();
            name.to_str()?.strip_suffix(".json")?.parse::<u64>().ok()
        });
        let mut ids: Vec<u64> = ids.collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        let mut bad = 0;
        let jobs = ids.into_iter().filter_map(|id| {
            let job = featherplay_store::read_or_set_aside(&Self::path(id, config), |bytes| {
                let job: Self = serde_json::from_slice(bytes)
                    .map_err(|e| format!("line {}, column {}", e.line(), e.column()))?;
                job.checked(id)
            });
            bad += usize::from(job.is_none());
            job
        });
        (jobs.collect(), bad)
    }

    fn checked(mut self, id: u64) -> Result<Self, String> {
        if self.version != VERSION {
            return Err(format!("version {}", self.version));
        }
        if self.lists.is_empty() || self.lists.iter().any(|list| list.songs.is_empty()) {
            return Err("a playlist without songs".into());
        }
        self.id = id;
        Ok(self)
    }
}

fn item(song: Song) -> Item {
    let state = match &song.id {
        None => State::Waits,
        Some(id) => State::Sure(Offer::from(Track {
            id: TrackId(id.clone()),
            title: song.title.clone(),
            artists: Vec::new(),
            album: None,
            duration: song
                .seconds
                .map(|s| std::time::Duration::from_secs(s.into())),
            video_type: VideoType::Song,
            thumbnail: None,
            like: LikeStatus::Indifferent,
            counterpart: None,
            library: None,
            explicit: false,
        })),
    };
    Item {
        song,
        state,
        added: false,
        named: false,
    }
}
