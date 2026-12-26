//! Requests and provider ranking stay off the UI thread. A matching line-timed
//! recording is the reference even when a faster word-timed source arrives first.
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use featherplay_controller::{catalog::Source, task};
use featherplay_core::{
    i18n,
    model::{Track, VideoType},
};
use featherplay_lyrics::{
    Line, Lyrics as Text, Part, WordLine, agree, enrich,
    lrc::MAX_LINE,
    lrclib::{self, LrcLib, Record},
    lyrictified, unison,
};
use featherplay_store::LyricsPick;
use featherplay_ytm::{SongLyrics, TimedLine};

use super::{Job, Request, online};
use crate::State;

pub(super) static LIBRARY: LazyLock<Option<LrcLib>> = LazyLock::new(|| LrcLib::new().ok());
pub(super) const DEMO_RECORD: u64 = 1;
/// How long YouTube Music's lines for a slowed or sped-up version may wait for LRCLIB to say
/// whose times they have. After it they show as they are.
const VERSION_CHECK: Duration = Duration::from_secs(5);
/// How long such a version may show nothing before the words that came show without times.
/// LRCLIB mostly answers a request within half a second, but may take its whole time limit.
const WORDS_WAIT: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(super) struct Sheet {
    pub lines: Vec<Line>,
    pub plain: Vec<String>,
    copied: Vec<Line>,
    pub words: Vec<Vec<Part>>,
    pub credit: String,
    pub url: Option<String>,
    pub by: Option<(String, Option<String>)>,
    pub record: Option<u64>,
    pub from_song: bool,
    pub picked: bool,
    pub failed: bool,
    // The session cache owns the sheet, so its optional translations expire
    // with it. Plain and re-timed lines may have different blank rows.
    decorations: Mutex<HashMap<(bool, Language), Rows>>,
}

impl Sheet {
    pub fn failed() -> Self {
        Self {
            failed: true,
            ..Self::default()
        }
    }

    pub fn tappable(&self) -> &[Line] {
        if self.lines.is_empty() {
            &self.copied
        } else {
            &self.lines
        }
    }

    fn timed(lines: Vec<WordLine>, credit: String) -> Self {
        let timed = featherplay_lyrics::words::has_words(&lines);
        let (lines, words) = lines
            .into_iter()
            .map(|line| {
                (
                    Line {
                        start: line.start,
                        text: line.text,
                    },
                    line.parts,
                )
            })
            .unzip();
        Self {
            lines,
            words: if timed { words } else { Vec::new() },
            credit,
            ..Self::default()
        }
    }

    /// Its words to read while nobody knows whose times it has.
    fn untimed(&self) -> Self {
        Self {
            plain: self.lines.iter().map(|line| line.text.clone()).collect(),
            credit: self.credit.clone(),
            url: self.url.clone(),
            by: self.by.clone(),
            ..Self::default()
        }
    }

    fn library(text: Text, id: Option<u64>, file: Option<&str>, words: bool) -> Self {
        let credit = featherplay_core::tr!("Lyrics from LRCLIB").to_string();
        let mut sheet = match text {
            Text::Synced(lines) => {
                if words
                    && let Some(parts) = file.and_then(featherplay_lyrics::words::parse_lyricsfile)
                {
                    Self::timed(parts, credit)
                } else {
                    Self {
                        lines,
                        credit,
                        ..Self::default()
                    }
                }
            }
            Text::Plain(text) => Self {
                plain: plain(&text),
                credit,
                ..Self::default()
            },
        };
        sheet.record = id;
        sheet
    }
}

/// The lines of a plain text. One longer than a song's is cut into pieces of that length: laid
/// out whole, it would keep the window busy.
fn plain(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for mut line in text.lines() {
        while let Some((at, _)) = line.char_indices().nth(MAX_LINE) {
            lines.push(line[..at].into());
            line = &line[at..];
        }
        lines.push(line.into());
    }
    lines
}

/// The record picked for the song, when its word timing is wanted and wasn't asked for yet.
pub(super) fn unasked(pick: Option<&LyricsPick>, key: &Request) -> Option<u64> {
    match pick? {
        LyricsPick::Lrclib {
            id,
            synced: Some(_),
            lyricsfile: None,
            ..
        } if key.library && key.words && key.online => Some(*id),
        _ => None,
    }
}

/// The record's word timing, empty when LRCLIB has none; `None` when it didn't answer.
pub(super) async fn word_file(client: &LrcLib, record: u64) -> Option<Arc<str>> {
    let record = client.record(record).await.ok()?;
    Some(record.and_then(|r| r.lyricsfile).unwrap_or_default())
}

pub(super) fn chosen(pick: Option<LyricsPick>, key: &Request) -> Option<Sheet> {
    match pick? {
        LyricsPick::None => Some(Sheet {
            picked: true,
            ..Sheet::default()
        }),
        LyricsPick::Lrclib {
            id,
            synced,
            plain,
            lyricsfile,
        } if key.library => {
            let record = Record {
                synced_lyrics: synced,
                plain_lyrics: plain,
                ..Record::default()
            };
            let mut selected =
                Sheet::library(record.lyrics()?, Some(id), lyricsfile.as_deref(), key.words);
            selected.picked = true;
            Some(selected)
        }
        _ => None,
    }
}

pub(super) async fn fetch(
    source: Arc<Source>,
    track: Track,
    key: Request,
    pick: Option<LyricsPick>,
    mut show: impl FnMut(Arc<Sheet>, bool),
) {
    if let Some(selected) = chosen(pick, &key) {
        show(Arc::new(selected), true);
        return;
    }
    if let Source::Fixtures(f) = &*source {
        let f = f.clone();
        let sheet = match task::blocking(move || f.demo_lyrics(&track.id)).await {
            Ok(Ok(Some((lines, credit)))) => Sheet {
                lines,
                credit,
                record: Some(DEMO_RECORD),
                ..Sheet::default()
            },
            Ok(Ok(None)) => Sheet::default(),
            _ => Sheet::failed(),
        };
        show(Arc::new(sheet), true);
        return;
    }
    // A probe never reaches any HTTP client, even if its catalog changes.
    if !online(&source) {
        show(Arc::new(Sheet::failed()), true);
        return;
    }
    if !key.words {
        show(Arc::new(reference(&source, &track, &key).await), true);
        return;
    }
    let a = lyrictified(&track);
    let b = unison(&track);
    let c = reference(&source, &track, &key);
    let another_speed = lrclib::at_another_speed(&track.display_title());
    show_best(a, b, c, another_speed, show).await;
}

/// Shows the best of the word providers' answers and the reference as they come.
async fn show_best(
    a: impl Future<Output = Option<Sheet>>,
    b: impl Future<Output = Option<Sheet>>,
    c: impl Future<Output = Sheet>,
    another_speed: bool,
    mut show: impl FnMut(Arc<Sheet>, bool),
) {
    let wait = async { tokio::time::sleep(WORDS_WAIT).await };
    tokio::pin!(a, b, c, wait);
    let mut pending = [true; 3];
    let mut answers = [None, None, None];
    let mut showing = None;
    let mut waiting = another_speed;
    loop {
        let (rank, answer) = tokio::select! {
            result = &mut a, if pending[0] => (0, result),
            result = &mut b, if pending[1] => (1, result),
            result = &mut c, if pending[2] => (2, Some(result)),
            () = &mut wait, if waiting => (3, None),
        };
        if rank < 3 {
            pending[rank] = false;
            answers[rank] = answer.map(Arc::new);
        }
        waiting &= rank < 2;
        if waiting {
            continue;
        }
        // Its lines may have the original's times: only the reference can say so.
        let untimed = another_speed && pending[2];
        let Some(best) = winner(&answers, another_speed) else {
            continue;
        };
        let sheet = answers[best].as_ref().unwrap();
        let done = !pending.contains(&true)
            || (!pending[2] && !sheet.words.is_empty() && !pending[..best].contains(&true));
        let view = Some((best, untimed));
        if done || (showing != view && (!sheet.lines.is_empty() || !sheet.plain.is_empty())) {
            let sheet = if untimed {
                Arc::new(sheet.untimed())
            } else {
                sheet.clone()
            };
            show(sheet, done);
            showing = view;
        }
        if done {
            break;
        }
    }
}

/// The best answer so far. At `another_speed` a reference with the original's times stands
/// alone: what is tapped on its lines fits no others.
fn winner(answers: &[Option<Arc<Sheet>>; 3], another_speed: bool) -> Option<usize> {
    let reference = answers[2].as_ref();
    answers
        .iter()
        .enumerate()
        .filter_map(|(rank, answer)| {
            let answer = answer.as_ref()?;
            if rank != 2
                && let Some(r) = reference
                && ((!r.lines.is_empty() && !agree::agrees(&answer.lines, &r.lines))
                    || (!r.copied.is_empty()
                        && (another_speed || lrclib::same_timing(&r.copied, &answer.lines))))
            {
                return None;
            }
            Some((answer.words.is_empty(), rank))
        })
        .min()
        .map(|(_, rank)| rank)
}

/// The song's own timed lines from YouTube Music, or their words when the times are those of
/// the original it is a slowed or sped-up version of. The lines behind the words stay the same:
/// they are what a saved fit was tapped on. An LRCLIB that just `failed` isn't asked again.
async fn own_lines(
    lines: Vec<Line>,
    credit: String,
    track: &Track,
    library: Option<&LrcLib>,
    failed: bool,
) -> Sheet {
    let artists: Vec<String> = track.artists.iter().map(|a| a.name.clone()).collect();
    let copied = LrcLib::copied_times(
        library.filter(|_| !failed),
        &track.display_title(),
        &artists,
        track.duration,
        &lines,
        tokio::time::sleep(VERSION_CHECK),
    )
    .await;
    let mut sheet = Sheet {
        credit,
        from_song: true,
        ..Sheet::default()
    };
    if copied {
        sheet.plain = lines.iter().map(|line| line.text.clone()).collect();
        sheet.copied = lines;
    } else {
        sheet.lines = lines;
    }
    sheet
}

async fn reference(source: &Source, track: &Track, key: &Request) -> Sheet {
    let mut fallback = None;
    let mut failed = false;
    if key.library {
        let query = lrclib::Query {
            title: track.display_title().into_owned(),
            artist: track
                .artists
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            album: track.album.as_ref().map(|a| a.title.clone()),
            duration: track.duration,
        };
        let found = match LIBRARY.as_ref() {
            Some(client) => client.find(&query).await.ok(),
            None => None,
        };
        match found {
            Some(lrclib::Lookup::Found {
                lyrics,
                id,
                lyricsfile,
                copied_timing,
                ..
            }) => {
                let mut sheet = Sheet::library(lyrics, id, lyricsfile.as_deref(), key.words);
                if !sheet.lines.is_empty() {
                    return sheet;
                }
                sheet.copied = copied_timing.unwrap_or_default();
                fallback = Some(sheet);
            }
            Some(lrclib::Lookup::Missed { .. }) => {}
            None => failed = true,
        }
    }
    match source.lyrics(&track.id).await {
        Ok(Some(SongLyrics::Timed(t))) => {
            let line = |line: TimedLine| Line {
                start: line.start,
                text: line.text,
            };
            let lines = t.lines.into_iter().map(line).collect();
            let library = LIBRARY.as_ref().filter(|_| key.library);
            let credit = t.source.unwrap_or_default();
            own_lines(lines, credit, track, library, failed).await
        }
        result => fallback.unwrap_or_else(|| match result {
            Ok(Some(SongLyrics::Plain(p))) => Sheet {
                plain: plain(&p.text),
                credit: p.source.unwrap_or_default(),
                from_song: true,
                failed,
                ..Sheet::default()
            },
            Ok(None) if !failed => Sheet::default(),
            _ => Sheet::failed(),
        }),
    }
}

async fn lyrictified(track: &Track) -> Option<Sheet> {
    static CLIENT: LazyLock<Option<lyrictified::Lyrictified>> =
        LazyLock::new(|| lyrictified::Lyrictified::new().ok());
    let query = lyrictified::Query {
        song: track.display_title().into_owned(),
        artists: track.artists.iter().map(|a| a.name.clone()).collect(),
    };
    let lookup = CLIENT.as_ref()?.find(&query);
    let lyrictified::Lookup::Found { lines, .. } =
        tokio::time::timeout(Duration::from_secs(15), lookup)
            .await
            .ok()?
            .ok()?
    else {
        return None;
    };
    let mut sheet = Sheet::timed(
        lines,
        featherplay_core::tr!("Lyrics from Lyrictified").to_string(),
    );
    sheet.url = Some("https://api.lyrictified.xyz/".into());
    Some(sheet)
}

async fn unison(track: &Track) -> Option<Sheet> {
    static CLIENT: LazyLock<Option<unison::Unison>> = LazyLock::new(|| unison::Unison::new().ok());
    let song = track
        .artists
        .first()
        .filter(|_| track.video_type == VideoType::MusicVideo)
        .map(|artist| unison::SongQuery {
            song: featherplay_core::scrobble::clean_title(&track.title, track.video_type),
            artist: artist.name.clone(),
            album: track.album.as_ref().map(|a| a.title.clone()),
            duration: track.duration,
        });
    let lookup = CLIENT.as_ref()?.find_track(&track.id.0, song.as_ref());
    let unison::Lookup::Words {
        lines,
        video,
        submitter,
        curator,
        ..
    } = tokio::time::timeout(Duration::from_secs(12), lookup)
        .await
        .ok()?
        .ok()?
    else {
        return None;
    };
    let mut sheet = Sheet::timed(
        lines,
        featherplay_core::tr!("Lyrics from Unison").to_string(),
    );
    sheet.url = unison::song_page(video.as_deref().unwrap_or(&track.id.0));
    sheet.by = submitter.map(|name| (name, curator.as_deref().and_then(unison::curator_page)));
    Some(sheet)
}

type Language = Option<&'static str>;
pub(super) type Rows = Arc<[Option<String>]>;

#[derive(Default)]
pub(super) struct Decorations {
    pub revision: u64,
    request: Option<(Language, bool, bool)>,
    job: Option<Job>,
    pub translated: Rows,
    pub romanized: Rows,
}

impl Decorations {
    pub fn clear(&mut self) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            ..Self::default()
        };
    }
}

pub(crate) fn language(target: &str) -> &'static str {
    let supported = |code: &str| {
        i18n::languages()
            .iter()
            .map(|l| l.code)
            .find(|&lang| lang != "qps-ploc" && lang == code)
    };
    if target == "en" {
        "en"
    } else {
        supported(target)
            .or_else(|| supported(i18n::selected()))
            .unwrap_or("en")
    }
}

/// What the translator is asked for. The words only leave this PC while a line
/// can be seen with what is added to it.
pub(super) fn wanted(s: &State) -> Option<(Language, bool, bool)> {
    let translation = s
        .settings
        .lyrics_translation
        .then(|| language(&s.settings.lyrics_translation_target));
    let romanize = s.settings.lyrics_romanization;
    if !s.settings.lyrics || (translation.is_none() && !romanize) || !super::added_visible(s) {
        return None;
    }
    let synced = !s.lyrics.lines().is_empty();
    let any = synced || !s.lyrics.sheet.as_ref()?.plain.is_empty();
    any.then_some((translation, romanize, synced))
}

pub(super) fn decorate(s: &mut State) {
    let on = s.settings.lyrics_translation || s.settings.lyrics_romanization;
    if !s.settings.lyrics || !on || !online(&s.source()) {
        if s.lyrics.extra.request.is_some() {
            s.lyrics.extra.clear();
        }
        return;
    }
    let Some(request) = wanted(s) else {
        // What came stays for when it is seen again. The rest is not waited for.
        if s.lyrics.extra.job.is_some() {
            s.lyrics.extra.clear();
        }
        return;
    };
    if s.lyrics.extra.request == Some(request) {
        return;
    }
    let (translation, romanize, synced) = request;
    let Some(sheet) = s.lyrics.sheet.clone() else {
        return;
    };
    s.lyrics.extra.clear();
    s.lyrics.extra.request = Some(request);
    let revision = s.lyrics.extra.revision;
    let post = s.post();
    s.lyrics.extra.job = Some(Job(task::boxed_on(&s.transport.runtime, async move {
        let lines = if synced {
            sheet
                .tappable()
                .iter()
                .map(|line| line.text.clone())
                .collect()
        } else {
            sheet.plain.clone()
        };
        let Ok(client) = enrich::Client::new() else {
            return;
        };
        let (translated, romanized) = tokio::join!(
            async {
                if let Some(target) = translation {
                    decorated(&sheet, synced, &client, &lines, Some(target)).await
                } else {
                    None
                }
            },
            async {
                if romanize {
                    decorated(&sheet, synced, &client, &lines, None).await
                } else {
                    None
                }
            }
        );
        post.send(move |s: &mut State| {
            let extra = &mut s.lyrics.extra;
            if extra.revision != revision {
                return;
            }
            extra.revision = extra.revision.wrapping_add(1);
            extra.job = None;
            if let Some(batch) = translated {
                extra.translated = batch;
            }
            if let Some(batch) = romanized {
                extra.romanized = batch;
            }
        });
    })));
}

async fn decorated(
    sheet: &Sheet,
    synced: bool,
    client: &enrich::Client,
    lines: &[String],
    target: Language,
) -> Option<Rows> {
    let key = (synced, target);
    let cache = || sheet.decorations.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(rows) = cache().get(&key).cloned() {
        return Some(rows);
    }
    let batch = match target {
        Some(code) => translate_song(client, lines, code).await,
        None => client.romanize(lines).await,
    }
    .ok()?;
    let rows: Rows = batch.lines.into();
    cache().insert(key, rows.clone());
    Some(rows)
}

const FIRST_CHUNK: usize = 8;

/// Probe the first lines before sending the rest of a song in the target language.
async fn translate_song(
    client: &enrich::Client,
    lines: &[String],
    target: &str,
) -> Result<enrich::Batch, enrich::Error> {
    let split = first_chunk_len(lines);
    let mut batch = client.translate(&lines[..split], target).await?;
    if already_in_target(batch.detected_language.as_deref(), target) {
        batch.lines = vec![None; lines.len()];
        return Ok(batch);
    }
    if split < lines.len() {
        // A chorus already asked in the first request isn't sent again: it goes blank
        // here and takes the first answer for its text.
        let known: HashMap<&str, Option<String>> = lines[..split]
            .iter()
            .map(|line| line.trim())
            .zip(batch.lines.iter().cloned())
            .collect();
        let rest: Vec<String> = lines[split..]
            .iter()
            .map(|line| {
                if known.contains_key(line.trim()) {
                    String::new()
                } else {
                    line.clone()
                }
            })
            .collect();
        let answered = client.translate(&rest, target).await?;
        batch.lines.extend(
            lines[split..]
                .iter()
                .zip(answered.lines)
                .map(|(line, answer)| known.get(line.trim()).cloned().unwrap_or(answer)),
        );
    }
    Ok(batch)
}

/// The lines up to and including the `FIRST_CHUNK`th non-blank one.
fn first_chunk_len(lines: &[String]) -> usize {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .nth(FIRST_CHUNK - 1)
        .map_or(lines.len(), |(index, _)| index + 1)
}

/// Whether the language Google detected is already `target`: the same language, unless
/// both name a region or script and those differ (`pt-PT` isn't `pt-BR`, `zh-TW` isn't
/// `zh-CN`). A bare `pt` counts for `pt-BR`: a Portuguese song needs no Portuguese line under
/// each line, so it sends no more than the first chunk, as an English song does for `en`.
fn already_in_target(detected: Option<&str>, target: &str) -> bool {
    let Some(detected) = detected else {
        return false;
    };
    let (language, detail) = detected.split_once(['-', '_']).unwrap_or((detected, ""));
    let (want, want_detail) = target.split_once(['-', '_']).unwrap_or((target, ""));
    language.eq_ignore_ascii_case(want)
        && (detail.is_empty() || want_detail.is_empty() || detail.eq_ignore_ascii_case(want_detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Lyrics;
    use featherplay_lyrics::tap::Timing;

    fn lines(delay: u64) -> Vec<Line> {
        (0..8)
            .map(|i| Line {
                start: Duration::from_millis(delay + 4_000 * i),
                text: format!("Sung line number {i}"),
            })
            .collect()
    }

    /// A record picked before its word timing was kept is asked about, once: not when words
    /// aren't wanted, not offline, and not when the answer is there already.
    #[test]
    fn a_pick_is_asked_for_its_word_timing_until_it_is_known() {
        let pick = |synced: Option<&str>, file: Option<&str>| LyricsPick::Lrclib {
            id: 7,
            synced: synced.map(String::from),
            plain: Some("One".into()),
            lyricsfile: file.map(Arc::from),
        };
        let line = Some("[00:01.00]One");
        let key = |library, words, online| Request {
            id: featherplay_core::model::TrackId("a".into()),
            library,
            words,
            online,
            fixture: false,
        };
        let all = key(true, true, true);
        assert_eq!(unasked(Some(&pick(line, None)), &all), Some(7));
        assert_eq!(unasked(Some(&pick(line, Some(""))), &all), None);
        assert_eq!(unasked(Some(&pick(line, Some("words:"))), &all), None);
        assert_eq!(unasked(Some(&pick(None, None)), &all), None);
        assert_eq!(unasked(Some(&LyricsPick::None), &all), None);
        assert_eq!(unasked(None, &all), None);
        for key in [
            key(false, true, true),
            key(true, false, true),
            key(true, true, false),
        ] {
            assert_eq!(unasked(Some(&pick(line, None)), &key), None);
        }
        // "It has none" shows the picked lines as they were.
        let sheet = chosen(Some(pick(line, Some(""))), &all).unwrap();
        assert_eq!((sheet.lines.len(), sheet.words.len()), (1, 0));
    }

    /// The answer is kept with the pick, shown while the song plays, and never put on
    /// another pick.
    #[cfg(feature = "probe")]
    #[test]
    fn word_timing_that_comes_later_is_kept_with_the_pick() {
        use crate::lyrics::time_pick;
        use featherplay_store::LyricsChoice;

        const FILE: &str = "version: '1.0'\nlines:\n  - text: One two\n    start_ms: 1000\n    end_ms: 2000\n    words:\n      - text: One\n        start_ms: 1000\n        end_ms: 1500\n      - text: ' two'\n        start_ms: 1500\n        end_ms: 2000\n";
        let mut s = crate::probe::start("lyrics", true).unwrap();
        let key = s.lyrics.request.as_mut().unwrap();
        (key.library, key.words) = (true, true);
        let song = key.id.clone();
        let pick = |id| LyricsPick::Lrclib {
            id,
            synced: Some("[00:01.00]One two".into()),
            plain: None,
            lyricsfile: None,
        };
        let choose = |s: &mut crate::State, id| {
            s.lyrics.save(LyricsChoice {
                pick: Some(pick(id)),
                ..LyricsChoice::default()
            });
        };
        let kept = |s: &crate::State| match s.lyrics.choice().pick {
            Some(LyricsPick::Lrclib { lyricsfile, .. }) => lyricsfile,
            _ => panic!("the pick is gone"),
        };
        choose(&mut s, 8);
        time_pick(&mut s, song.clone(), 7, FILE.into());
        assert_eq!(kept(&s), None, "another pick since");

        choose(&mut s, 7);
        time_pick(&mut s, song.clone(), 7, "".into());
        assert_eq!(kept(&s).as_deref(), Some(""));

        choose(&mut s, 7);
        time_pick(&mut s, song, 7, FILE.into());
        assert_eq!(kept(&s).as_deref(), Some(FILE));
        let sheet = s.lyrics.sheet.as_ref().unwrap();
        assert!(sheet.picked);
        assert_eq!(sheet.words[0].len(), 2);
    }

    #[test]
    fn a_plain_line_longer_than_a_songs_is_cut_and_nothing_is_lost() {
        let long = "é".repeat(2 * MAX_LINE + 1);
        let lines = plain(&format!("First\n\n{long}\nLast"));
        let lengths: Vec<_> = lines.iter().map(|l| l.chars().count()).collect();
        assert_eq!(lengths, [5, 0, MAX_LINE, MAX_LINE, 1, 4]);
        assert_eq!(lines[2..5].concat(), long);
        assert_eq!(plain(&"é".repeat(MAX_LINE)).len(), 1);
    }

    #[test]
    fn translation_checks_eight_sung_lines_and_respects_regional_targets() {
        let mut lines: Vec<_> = (0..12).map(|i| format!("Verse {i}")).collect();
        lines.insert(1, String::new());
        lines.insert(4, "  ".into());
        assert_eq!(first_chunk_len(&lines), 10);
        assert_eq!(first_chunk_len(&lines[..5]), 5);
        assert!(already_in_target(Some("pt"), "pt-BR"));
        assert!(already_in_target(Some("PT_br"), "pt-BR"));
        assert!(!already_in_target(Some("pt-PT"), "pt-BR"));
        assert!(!already_in_target(None, "en"));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn copied_timing_reverts_on_done_unless_the_user_tapped() {
        use crate::lyrics::{MiniLines, finish_taps, install, tap_line};

        let mut s = crate::probe::start("lyrics", true).unwrap();
        let copied = lines(1000);
        let sheet = Sheet {
            plain: copied.iter().map(|line| line.text.clone()).collect(),
            copied,
            ..Sheet::default()
        };
        install(&mut s, Arc::new(sheet), true);
        assert!(!MiniLines::new(&s).synced);
        s.lyrics.taps = Some(Vec::new());
        assert!(MiniLines::new(&s).synced);
        finish_taps(&mut s);
        assert!(!MiniLines::new(&s).synced);
        s.lyrics.taps = Some(Vec::new());
        s.position_ms = 1500;
        let lyric = s.lyrics.lines()[0].start;
        tap_line(&mut s, lyric);
        finish_taps(&mut s);
        assert!(s.lyrics.choice().tapped);
        assert_eq!(s.lyrics.active(1500), Some(0));
        assert_eq!(s.lyrics.active(1499), None);
        s.lyrics.immersive = true;
        s.lyrics.karaoke = true;
        s.lyrics.set_timing(Timing::default(), false);
        assert!(!MiniLines::new(&s).synced);
        assert!(!s.lyrics.karaoke);
        assert!(s.lyrics.immersive);
    }

    #[test]
    fn nudging_across_zero_does_not_destroy_original_starts_or_speed() {
        let mut lyrics = Lyrics {
            sheet: Some(Arc::new(Sheet {
                lines: lines(100),
                ..Sheet::default()
            })),
            timing: Timing {
                speed: 1.1,
                offset_ms: 0,
            },
            ..Lyrics::default()
        };
        lyrics.nudge(-1);
        assert_eq!(lyrics.active(0), Some(0));
        assert_eq!(lyrics.active(4_009), Some(0));
        assert_eq!(lyrics.active(4_010), Some(1));
        lyrics.nudge(1);
        assert_eq!(lyrics.active(109), None);
        assert_eq!(lyrics.active(110), Some(0));
        assert_eq!(lyrics.active(4_510), Some(1));
    }

    fn sped_up() -> Track {
        let mut track = featherplay_controller::fixtures::Fixtures::load()
            .unwrap()
            .radio()
            .unwrap()
            .remove(0);
        track.video_type = VideoType::Song;
        track.title = "Song - Sped Up".into();
        track.artists = vec![track.artists[0].clone(); 3];
        track
    }

    /// A word answer that is there at once, or after six seconds, and a reference that takes
    /// twenty: an LRCLIB that failed, so it isn't searched again, then YouTube Music's lines.
    #[tokio::test(start_paused = true)]
    async fn words_wait_four_seconds_for_a_versions_reference_and_then_show_untimed() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", silent.local_addr().unwrap());
        let client = LrcLib::with_base(&base).unwrap();
        let mut track = sped_up();
        track.duration = Some(Duration::from_secs(130));
        // When, how many plain and timed lines, whether by the word, and whether that is all.
        let untimed = |at| (at, 8, 0, false, false);
        let timed = |at| (at, 0, 8, true, true);
        for (another_speed, answered, want) in [
            (true, 0, [untimed(4), timed(20)]),
            (true, 6, [untimed(6), timed(20)]),
            (false, 0, [(0, 0, 8, true, false), timed(20)]),
        ] {
            let start = tokio::time::Instant::now();
            let words = async {
                tokio::time::sleep(Duration::from_secs(answered)).await;
                Some(Sheet {
                    lines: lines(0),
                    words: vec![Vec::new(); 8],
                    credit: "Words".into(),
                    ..Sheet::default()
                })
            };
            let reference = async {
                tokio::time::sleep_until(start + Duration::from_secs(20)).await;
                own_lines(lines(0), "Source".into(), &track, Some(&client), true).await
            };
            let mut shown = Vec::new();
            let none = std::future::pending();
            show_best(words, none, reference, another_speed, |sheet, done| {
                assert_eq!((&sheet.credit[..], sheet.record), ("Words", None));
                shown.push((
                    start.elapsed().as_secs(),
                    sheet.plain.len(),
                    sheet.lines.len(),
                    !sheet.words.is_empty(),
                    done,
                ));
            })
            .await;
            assert_eq!(
                shown, want,
                "another speed {another_speed}, at {answered} s"
            );
        }
    }

    /// The times of a sped-up song of 103 s that carries the original's, up to 119 s
    /// (2026-12-26): known without LRCLIB, and what was tapped on them still fits. Lines that
    /// could be the version's own wait for LRCLIB once, not once for each artist.
    #[tokio::test(start_paused = true)]
    async fn a_versions_lines_show_as_words_to_tap_only_when_known_to_be_copied() {
        let mut track = sped_up();
        track.duration = Some(Duration::from_secs(103));
        let copy: Vec<Line> = (0..18)
            .map(|i| Line {
                start: Duration::from_secs(7 * i),
                text: format!("Sung line number {i}"),
            })
            .collect();
        let ask = async |track: &Track, library: Option<&LrcLib>| {
            own_lines(copy.clone(), "Source".into(), track, library, false).await
        };
        let sheet = ask(&track, None).await;
        assert!(sheet.lines.is_empty() && sheet.from_song);
        assert_eq!((sheet.plain.len(), sheet.tappable()), (18, &copy[..]));
        let lyrics = Lyrics {
            sheet: Some(Arc::new(sheet)),
            timing: Timing {
                speed: 0.8,
                offset_ms: 0,
            },
            tapped: true,
            ..Lyrics::default()
        };
        assert_eq!(lyrics.active(78_399), Some(13));
        assert_eq!(lyrics.active(78_400), Some(14));

        // An LRCLIB that takes the searches and never answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", silent.local_addr().unwrap());
        let client = LrcLib::with_base(&base).unwrap();
        track.duration = Some(Duration::from_secs(130));
        let asked = tokio::time::Instant::now();
        assert_eq!(ask(&track, Some(&client)).await.lines, copy);
        assert!((VERSION_CHECK..VERSION_CHECK * 2).contains(&asked.elapsed()));
        // No other speed in the title: not asked about.
        track.title = "Song".into();
        track.duration = Some(Duration::from_secs(103));
        assert_eq!(ask(&track, Some(&client)).await.lines, copy);
        assert!(asked.elapsed() < VERSION_CHECK * 2);
    }

    #[test]
    fn reference_overrules_a_faster_answer_for_another_recording() {
        let early = Arc::new(Sheet {
            lines: lines(100),
            ..Sheet::default()
        });
        let mut answers = [Some(early.clone()), None, None];
        assert_eq!(winner(&answers, false), Some(0));
        answers[2] = Some(Arc::new(Sheet {
            lines: lines(60_000),
            ..Sheet::default()
        }));
        assert_eq!(winner(&answers, false), Some(2));
        answers[2] = Some(Arc::new(Sheet {
            copied: early.lines.clone(),
            ..Sheet::default()
        }));
        assert_eq!(winner(&answers, false), Some(2));
        // Another timing beats copied lines, but not for a slowed or sped-up version.
        answers[0] = Some(Arc::new(Sheet {
            lines: lines(60_000),
            ..Sheet::default()
        }));
        assert_eq!(winner(&answers, true), Some(2));
        assert_eq!(winner(&answers, false), Some(0));
        let mut lyrics = Lyrics {
            sheet: answers[2].clone(),
            ..Lyrics::default()
        };
        assert_eq!(lyrics.active(4_100), None);
        lyrics.taps = Some(Vec::new());
        assert_eq!(lyrics.active(4_100), Some(1));
    }
}
