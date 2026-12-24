//! An import while it lasts: what the file asks for, what was found and chosen, and how far
//! its playlists are written. It outlives its page and the app, as one file per import.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use featherplay_core::model::{LikeStatus, PlaylistId, Track, TrackId, VideoType};
use featherplay_ytm::PlaylistPrivacy;
use serde::{Deserialize, Serialize};

use super::matching::Doubt;
use super::{Import, Song};
use crate::playlist_write::{Made, New};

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
            Self::Waits | Self::Missing => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub song: Song,
    pub state: State,
    /// It is in the playlist that was made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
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
    /// Of those that are ready: not in the playlist that was made.
    pub new: usize,
}

/// A playlist that is being written, or was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Writing {
    /// Whose it is. Another account sees the matches, and not this.
    pub account: String,
    pub new: New,
    /// The places of its songs in `Wish::songs`.
    places: Vec<usize>,
    /// None until the service said that it's there. A create without an answer is never
    /// sent again.
    pub made: Option<Made>,
    /// How many songs the finished playlist listed, if that could be read.
    pub counted: Option<usize>,
}

impl Writing {
    /// All of its songs were sent.
    pub fn done(&self) -> bool {
        let sent = self.made.as_ref().map(|made| made.sent);
        sent == Some(self.new.songs.len())
    }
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
                State::LeftOut(_) => {}
            }
        }
        counts
    }

    /// The file has the songs themselves, so there is nothing to check.
    pub fn exact(&self) -> bool {
        self.songs.iter().all(Item::exact)
    }

    /// What is still to be searched, each song once however often the file has it.
    pub fn waiting(&self) -> Vec<(usize, Song)> {
        let mut seen = HashMap::new();
        let mut waiting = Vec::new();
        for (at, item) in self.songs.iter().enumerate() {
            let named = item.track().is_none_or(|track| !track.title.is_empty());
            if (item.state == State::Waits || item.exact() && !named)
                && seen.insert(&item.song, ()).is_none()
            {
                waiting.push((at, item.song.clone()));
            }
        }
        waiting
    }

    /// The answer for the song at `at`, and for every other one that is the same.
    pub fn found(&mut self, at: usize, found: &Found) {
        let Some(song) = self.songs.get(at).map(|item| item.song.clone()) else {
            return;
        };
        for item in &mut self.songs {
            let open =
                item.state == State::Waits || item.exact() && matches!(item.state, State::Sure(_));
            if open && item.song == song {
                item.state = match found {
                    Found::Sure(track) => State::Sure(slim(track.clone().into())),
                    Found::Doubtful(offers) => {
                        State::Check(offers.iter().cloned().map(slim).collect())
                    }
                    Found::Missing => State::Missing,
                };
            }
        }
    }

    /// `offers` are the ones that were shown: the first ones, or those of a person's search.
    pub fn choose(&mut self, at: usize, offers: Vec<Offer>, one: usize) {
        if let Some(item) = self.songs.get_mut(at).filter(|_| one < offers.len()) {
            let offers = offers.into_iter().map(slim).collect();
            item.state = State::Chosen { at: one, offers };
        }
    }

    pub fn leave_out(&mut self, at: usize) {
        if let Some(item) = self.songs.get_mut(at)
            && !matches!(item.state, State::LeftOut(_))
        {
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

    pub fn search_missing_again(&mut self) {
        for item in &mut self.songs {
            if item.state == State::Missing {
                item.state = State::Waits;
            }
        }
    }

    /// The playlist is about to be made, with every song that is ready.
    pub fn begin(&mut self, name: String, privacy: PlaylistPrivacy, account: String) {
        let (places, songs) = self.ready(|_| true);
        self.name.clone_from(&name);
        self.writing = Some(Writing {
            account,
            new: New {
                name,
                privacy,
                songs,
            },
            places,
            made: None,
            counted: None,
        });
    }

    fn ready(&self, also: impl Fn(&Item) -> bool) -> (Vec<usize>, Vec<TrackId>) {
        let ready = self.songs.iter().enumerate().filter(|(_, item)| also(item));
        ready
            .filter_map(|(at, item)| Some((at, item.track()?.id.clone())))
            .unzip()
    }

    /// The songs that became ready since go in after the others. False without a playlist.
    pub fn add_new(&mut self) -> bool {
        let (places, songs) = self.ready(|item| !item.added);
        match &mut self.writing {
            Some(writing) if writing.done() && !songs.is_empty() => {
                writing.places.extend(places);
                writing.new.songs.extend(songs);
                writing.counted = None;
                if let Some(made) = &mut writing.made {
                    made.again();
                }
                true
            }
            _ => false,
        }
    }

    pub fn came(&mut self, made: Made) {
        let Some(writing) = &mut self.writing else {
            return;
        };
        for place in writing.places.iter().take(made.sent) {
            if let Some(item) = self.songs.get_mut(*place) {
                item.added = true;
            }
        }
        writing.made = Some(made);
    }

    /// The playlist is gone, or there never was one.
    pub fn unmade(&mut self) {
        self.writing = None;
        for item in &mut self.songs {
            item.added = false;
        }
    }

    /// The playlist that was made for `account`.
    pub fn playlist(&self, account: &str) -> Option<&PlaylistId> {
        let writing = self.writing.as_ref().filter(|w| w.account == account)?;
        writing.made.as_ref().map(|made| &made.id)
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
            lists: lists.collect(),
        }
    }

    /// Nothing is left to do in any of its playlists.
    pub fn finished(&self) -> bool {
        self.lists.iter().all(|list| {
            let counts = list.counts();
            let written = list.writing.as_ref().is_some_and(Writing::done);
            written && counts.waits + counts.check + counts.missing + counts.new == 0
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
    }
}
