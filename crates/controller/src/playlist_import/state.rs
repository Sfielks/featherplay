//! An import while it lasts: what the file asks for, what was found and chosen, and how far
//! its playlists are written. It outlives its page and the app, as one file per import and
//! one beside it for what came after that was written.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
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

    /// The file named the song itself and nobody asked here whether it is still there.
    pub fn unasked(&self) -> bool {
        self.exact() && !self.named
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
    /// Complete library before create. Missing in older saves or on a partial read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Vec<PlaylistId>>,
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

    /// The file has the songs themselves, not names to look for, so there is nothing to check.
    pub fn exact(&self) -> bool {
        self.songs.iter().all(Item::exact)
    }

    /// Some of them are only known from the file.
    pub fn unasked(&self) -> bool {
        self.songs.iter().any(Item::unasked)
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

    /// The playlist is about to be made, with every song that is ready and has room in it. It
    /// doesn't make itself any more, also when it is taken back.
    pub fn begin(&mut self, name: String, privacy: PlaylistPrivacy) {
        let (places, songs) = self.ready().take(MOST).unzip();
        self.name.clone_from(&name);
        self.follows = None;
        self.writing = Some(Writing {
            new: New {
                name,
                privacy,
                songs,
            },
            places,
            made: None,
            before: None,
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
        writing.before = None;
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

    /// It was made, and nobody has read yet which songs came.
    pub fn unseen(&self) -> bool {
        self.playlist().is_some() && self.lacks().is_none()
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
    offer.track.like_known = false;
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
    /// The number of its last whole writing. What changed since is in the file of that number.
    #[serde(default)]
    saves: u64,
}

/// What is to be written of an import. A search of hours would write all of it again and
/// again, so what only a few songs changed goes behind the last whole writing.
pub enum Save {
    Whole(Box<Job>),
    Parts {
        id: u64,
        saves: u64,
        parts: Vec<Part>,
    },
}

/// One line of the file beside.
#[derive(Serialize, Deserialize)]
pub enum Part {
    /// Its playlist and its place.
    Song(usize, usize, Item),
    List(usize, Wish),
}

/// Up to this it isn't worth writing all of it.
const BESIDE: u64 = 1024 * 1024;

impl Save {
    /// Returns whether the next one had better be whole: a lot is beside it.
    pub fn write(&self, config: &Path) -> std::io::Result<bool> {
        match self {
            Self::Whole(job) => {
                // Prepare a fresh journal before publishing its generation. Until the
                // rename succeeds the old base still needs every line of its own.
                let path = Job::path(job.id, config);
                if featherplay_store::is_held(&path) {
                    return Err(ErrorKind::WouldBlock.into());
                }
                fs::create_dir_all(config.join(FOLDER))?;
                let beside = Job::beside(job.id, job.saves, config);
                File::create_new(&beside)?;
                if let Err(e) = featherplay_store::write_json(&path, &**job) {
                    _ = fs::remove_file(beside);
                    return Err(e);
                }
                Job::drop_beside(job.id, Some(job.saves), config);
                Ok(false)
            }
            Self::Parts { id, saves, parts } => {
                let mut lines = Vec::new();
                for part in parts {
                    serde_json::to_writer(&mut lines, part)?;
                    lines.push(b'\n');
                }
                // It is there once the whole one is.
                let beside = Job::beside(*id, *saves, config);
                let mut file = std::fs::OpenOptions::new().append(true).open(beside)?;
                let before = file.metadata()?.len();
                if let Err(e) = file.write_all(&lines).and_then(|()| file.sync_data()) {
                    // Half a line would hide whatever comes after it.
                    _ = file.set_len(before);
                    return Err(e);
                }
                let whole = std::fs::metadata(Job::path(*id, config))?.len();
                Ok(before + lines.len() as u64 > BESIDE.max(2 * whole))
            }
        }
    }
}

/// The imports that a start couldn't open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// Another program had the file. The next start tries again.
    pub later: usize,
    /// Damaged, and put aside.
    pub aside: usize,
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
            saves: 0,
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

    /// What was written since the whole one with this number.
    fn beside(id: u64, saves: u64, config: &Path) -> PathBuf {
        config.join(FOLDER).join(format!("{id}.{saves}.more"))
    }

    fn drop_beside(id: u64, but: Option<u64>, config: &Path) {
        let Ok(folder) = std::fs::read_dir(config.join(FOLDER)) else {
            return;
        };
        for file in folder.flatten() {
            let name = file.file_name();
            let saves = name.to_str().and_then(|name| {
                let saves = name
                    .strip_prefix(&format!("{id}."))?
                    .strip_suffix(".more")?;
                saves.parse::<u64>().ok()
            });
            if saves.is_some()
                && saves != but
                && let Err(e) = featherplay_store::remove_file(&file.path())
            {
                log!("import: an old part of it stays: {e}");
            }
        }
    }

    /// All of it.
    pub fn whole(&mut self) -> Save {
        self.saves += 1;
        Save::Whole(Box::new(self.clone()))
    }

    /// The songs at these places of one playlist, with every other one that is the same.
    pub fn songs(&mut self, list: usize, places: &[usize]) -> Save {
        let mut parts = Vec::new();
        if let Some(wish) = self.lists.get(list) {
            let all: std::collections::BTreeSet<usize> =
                places.iter().flat_map(|at| wish.same(*at)).collect();
            let part = |at: usize| Part::Song(list, at, wish.songs[at].clone());
            parts.extend(all.into_iter().map(part));
        }
        self.parts(parts)
    }

    /// One playlist, with how far it is written.
    pub fn list(&mut self, list: usize) -> Save {
        let part = self.lists.get(list).cloned();
        self.parts(
            part.map(|wish| Part::List(list, wish))
                .into_iter()
                .collect(),
        )
    }

    /// Beside the whole one, if there is one.
    fn parts(&mut self, parts: Vec<Part>) -> Save {
        if self.saves == 0 {
            return self.whole();
        }
        Save::Parts {
            id: self.id,
            saves: self.saves,
            parts,
        }
    }

    /// Changes nothing on the disk unless every record that should be there is good.
    fn load(id: u64, config: &Path) -> io::Result<Self> {
        let invalid = || io::Error::from(ErrorKind::InvalidData);
        #[derive(Deserialize)]
        struct Header {
            version: u64,
        }
        let bytes = fs::read(Self::path(id, config))?;
        if serde_json::from_slice::<Header>(&bytes)?.version > u64::from(VERSION) {
            return Err(ErrorKind::Unsupported.into());
        }
        let mut job: Self = serde_json::from_slice(&bytes)?;
        if job.version != VERSION || job.id != id || id == u64::MAX || job.saves == u64::MAX {
            return Err(invalid());
        }
        let beside = Self::beside(id, job.saves, config);
        let bytes = match fs::read(&beside) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                job.check()?;
                File::create_new(beside)?;
                return Ok(job);
            }
            Err(e) => return Err(e),
        };
        let mut whole = 0;
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            let part = match serde_json::from_slice(line) {
                Ok(part) => part,
                Err(e) if e.is_eof() && !line.ends_with(b"\n") => break,
                Err(e) => return Err(e.into()),
            };
            match part {
                Part::Song(list, at, item) => {
                    let wish = job.lists.get_mut(list).ok_or_else(invalid)?;
                    *wish.songs.get_mut(at).ok_or_else(invalid)? = item;
                }
                Part::List(list, wish) => *job.lists.get_mut(list).ok_or_else(invalid)? = wish,
            }
            whole += line.len();
        }
        job.check()?;
        if whole < bytes.len() {
            File::options()
                .write(true)
                .open(beside)?
                .set_len(whole as u64)?;
        } else if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            // A whole record whose newline alone was lost.
            File::options()
                .append(true)
                .open(beside)?
                .write_all(b"\n")?;
        }
        // What a save that never got through, or one that was replaced, left behind.
        Self::drop_beside(id, Some(job.saves), config);
        Ok(job)
    }

    fn check(&self) -> io::Result<()> {
        let valid = |list: &Wish| {
            if list.songs.is_empty() {
                return false;
            }
            let Some(w) = &list.writing else { return true };
            let n = w.new.songs.len();
            let mut seen = HashSet::new();
            n <= MOST
                && n == w.places.len()
                && w.places
                    .iter()
                    .all(|&at| at < list.songs.len() && seen.insert(at))
                && w.made.as_ref().is_none_or(|made| made.valid(n))
        };
        if self.lists.is_empty() || !self.lists.iter().all(valid) {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    pub fn remove(id: u64, config: &Path) -> io::Result<()> {
        match fs::remove_file(Self::path(id, config)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        Self::drop_beside(id, None, config);
        Ok(())
    }

    /// A partial clear must leave every surviving base with its journal.
    pub fn remove_all(config: &Path) -> io::Result<()> {
        let path = config.join(FOLDER);
        let folder = match fs::read_dir(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            other => other?,
        };
        for file in folder {
            let file = file?.path();
            if file.extension().is_some_and(|ext| ext == "json") {
                fs::remove_file(file)?;
            }
        }
        fs::remove_dir_all(path)
    }

    /// The newest first, and how many are missing from them.
    pub fn load_all(config: &Path) -> (Vec<Self>, Missing) {
        let mut jobs = Vec::new();
        let mut bad = Missing::default();
        let folder = match fs::read_dir(config.join(FOLDER)) {
            Ok(folder) => folder,
            Err(e) => {
                bad.later = usize::from(e.kind() != ErrorKind::NotFound);
                return (jobs, bad);
            }
        };
        let mut bases = HashSet::new();
        let mut journals = Vec::new();
        let mut complete = true;
        for file in folder {
            let Ok(file) = file else {
                complete = false;
                bad.later += 1;
                continue;
            };
            let name = file.file_name();
            let Some((id, suffix)) = name.to_str().and_then(|n| n.split_once('.')) else {
                continue;
            };
            let Ok(id) = id.parse::<u64>() else { continue };
            if suffix == "json" || suffix.starts_with("json.broken-") {
                bases.insert(id);
            }
            if suffix
                .strip_suffix(".more")
                .is_some_and(|n| n.parse::<u64>().is_ok())
            {
                journals.push((id, file.path()));
            }
            if suffix != "json" {
                continue;
            }
            match Self::load(id, config) {
                Ok(job) => jobs.push(job),
                // A newer version made it and will find it as it was.
                Err(e) if e.kind() == ErrorKind::Unsupported => {}
                // Its songs stay beside it, so nothing that was in it is lost.
                Err(e)
                    if matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof)
                        && featherplay_store::set_aside(&file.path(), "damaged").is_some() =>
                {
                    bad.aside += 1;
                }
                Err(_) => bad.later += 1,
            }
        }
        // A held or damaged base still owns its journal. An incomplete listing
        // can't tell us which imports were removed.
        if complete {
            for (id, path) in journals {
                if !bases.contains(&id) {
                    _ = featherplay_store::remove_file(&path);
                }
            }
        }
        jobs.sort_unstable_by_key(|job| std::cmp::Reverse(job.id));
        (jobs, bad)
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
            like_known: false,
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
