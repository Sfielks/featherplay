//! The log: one file per run, named by when the run started in local time,
//! `featherplay-2026-12-18_18-09-42.log` (`-2`, `-3`… for a second run begun in the same
//! second). Each start keeps the newest `KEEP_RUNS` runs, so a log someone shares is the run
//! where the problem happened, not days of earlier ones.
//!
//! A run's file trims itself: when the next record would take it past `CAP`, it keeps the
//! run's first `HEAD` bytes and its newest `TAIL`, cut where records begin, with `MARKER`
//! between them, and replaces the file with that.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use super::clock::Stamp;

const PREFIX: &str = "featherplay-";
/// How big a run's file may grow before it trims itself.
pub const CAP: u64 = 2 * 1024 * 1024;
/// What a trim keeps of the run's start…
const HEAD: usize = 256 * 1024;
/// …and of its newest records.
const TAIL: usize = 1024 * 1024;
/// After a trim that failed (another program holds the file), how much more is written
/// before the next try.
const RETRY: u64 = 64 * 1024;
/// The line between the run's start and its newest records once the file has trimmed.
const MARKER: &str = "[... earlier log entries omitted ...]\n";
/// How many runs are kept.
pub const KEEP_RUNS: usize = 5;
/// 0.11.1's log and the one before it, which a start removes.
const OLD: [&str; 2] = ["featherplay.log", "featherplay.1.log"];
/// Buffer writes in 8 KiB chunks to avoid a syscall per log line.
const BUF_CAPACITY: usize = 8192;

/// A run's file name, ordered by the run's start, then its `-N`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    /// `2026-12-18_18-09-42` (`Stamp::run`).
    stamp: String,
    /// 1, or 2, 3… for later runs begun in the same second.
    run: u32,
}

impl Name {
    fn file(&self) -> String {
        match self.run {
            1 => format!("{PREFIX}{}.log", self.stamp),
            n => format!("{PREFIX}{}-{n}.log", self.stamp),
        }
    }

    /// The name `file` makes, read back; any other file is `None`.
    fn parse(name: &str) -> Option<Name> {
        let rest = name.strip_prefix(PREFIX)?.strip_suffix(".log")?;
        let stamp = rest.get(..19).filter(|s| is_stamp(s))?;
        let run = match &rest[19..] {
            "" => 1,
            n => number(n.strip_prefix('-')?)?,
        };
        Some(Name {
            stamp: stamp.to_string(),
            run,
        })
    }
}

/// `YYYY-MM-DD_HH-MM-SS`.
fn is_stamp(s: &str) -> bool {
    s.len() == 19
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

/// A `-N` as `Name::file` writes it: 2 or more, no leading zero.
fn number(s: &str) -> Option<u32> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&n| n >= 2)
}

/// A temporary file a trim left when it was cut short (`featherplay_store::write_atomic`'s
/// `<name>.<pid>-<n>.tmp`).
fn is_leftover(name: &str) -> bool {
    name.strip_suffix(".tmp")
        .and_then(|n| n.rsplit_once(".log."))
        .is_some_and(|(log, _)| Name::parse(&format!("{log}.log")).is_some())
}

/// The run files in `dir`, oldest first.
fn files(dir: &Path) -> Vec<(Name, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(Name, PathBuf)> = entries
        .flatten()
        .filter_map(|e| Some((Name::parse(e.file_name().to_str()?)?, e.path())))
        .collect();
    found.sort();
    found
}

/// The run files in `dir`, oldest first: the running one is last.
pub fn paths(dir: &Path) -> Vec<PathBuf> {
    files(dir).into_iter().map(|(_, path)| path).collect()
}

/// Removes every run file in `dir` but `this`.
pub fn remove_others(dir: &Path, this: Option<&Path>) {
    for path in paths(dir) {
        if Some(path.as_path()) != this {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub struct LogFile {
    path: PathBuf,
    /// `None` between closing the file for a trim and opening it again.
    file: Option<BufWriter<File>>,
    size: u64,
    /// A trim waits until the file holds this much (after one that failed).
    retry_at: u64,
    /// Puts the trimmed text in place of the file: `featherplay_store::write_atomic`, or a
    /// failing stand-in in the tests.
    replace: fn(&Path, &[u8]) -> io::Result<()>,
}

impl LogFile {
    /// A new run's file, named by `stamp`, in `dir` (created if needed). 0.11.1's files and
    /// an interrupted trim's temporary files go, and so do runs older than the newest
    /// `KEEP_RUNS` (this one included).
    pub fn start(dir: &Path, stamp: &Stamp) -> io::Result<LogFile> {
        std::fs::create_dir_all(dir)?;
        for old in OLD {
            let _ = std::fs::remove_file(dir.join(old));
        }
        for e in std::fs::read_dir(dir)?.flatten() {
            if e.file_name().to_str().is_some_and(is_leftover) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let mut name = Name {
            stamp: stamp.run(),
            run: 1,
        };
        let file = loop {
            let path = dir.join(name.file());
            match OpenOptions::new().append(true).create_new(true).open(&path) {
                Ok(file) => break file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && name.run < 100 => {
                    name.run += 1;
                }
                Err(e) => return Err(e),
            }
        };
        let others: Vec<PathBuf> = files(dir)
            .into_iter()
            .filter(|(n, _)| *n != name)
            .map(|(_, path)| path)
            .collect();
        // The run just begun always stays, even if a clock set back makes it look older.
        for old in &others[..others.len().saturating_sub(KEEP_RUNS - 1)] {
            let _ = std::fs::remove_file(old);
        }
        Ok(LogFile::new(dir.join(name.file()), file, 0))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// For a one-off command (`--unregister`) and the tests: appends to the newest run's
    /// file, or starts a run if there's none.
    pub fn open(dir: &Path, stamp: &Stamp) -> io::Result<LogFile> {
        match files(dir).pop() {
            Some((_, path)) => {
                let file = append(&path)?;
                let size = file.metadata()?.len();
                Ok(LogFile::new(path, file, size))
            }
            None => LogFile::start(dir, stamp),
        }
    }

    fn new(path: PathBuf, file: File, size: u64) -> LogFile {
        LogFile {
            path,
            file: Some(BufWriter::with_capacity(BUF_CAPACITY, file)),
            size,
            retry_at: 0,
            replace: featherplay_store::write_atomic,
        }
    }

    /// Writes `text`, one record (the caller ends it with a newline), trimming the file
    /// first if it would pass `CAP`.
    pub fn write(&mut self, text: &str) -> io::Result<()> {
        let len = text.len() as u64;
        if self.size > 0 && self.size + len > CAP && self.size >= self.retry_at {
            self.trim();
        }
        let file = match &mut self.file {
            Some(file) => file,
            None => self
                .file
                .insert(BufWriter::with_capacity(BUF_CAPACITY, append(&self.path)?)),
        };
        file.write_all(text.as_bytes())?;
        self.size += len;
        Ok(())
    }

    /// Closes the file, replaces it with its trimmed text and opens it again. When that
    /// fails, the file stays whole and grows past the cap until the next try, `RETRY` later.
    fn trim(&mut self) {
        let replaced = (|| {
            if let Some(mut file) = self.file.take() {
                file.flush()?;
            }
            let text = std::fs::read(&self.path)?;
            (self.replace)(&self.path, &trimmed(&text))
        })();
        if let Ok(file) = append(&self.path) {
            self.size = file.metadata().map_or(self.size, |m| m.len());
            self.file = Some(BufWriter::with_capacity(BUF_CAPACITY, file));
        }
        self.retry_at = match replaced {
            Ok(()) => 0,
            Err(_) => self.size + RETRY,
        };
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

impl Drop for LogFile {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// `text` trimmed: the run's start (up to `HEAD`, or what an earlier trim kept before its
/// marker), `MARKER`, then the records of about the last `TAIL`. Cuts only where a record
/// begins.
fn trimmed(text: &[u8]) -> Vec<u8> {
    let marker = line_starts(text)
        .take_while(|&at| at <= HEAD)
        .find(|&at| text[at..].starts_with(MARKER.as_bytes()));
    let head = marker.unwrap_or_else(|| {
        records(text)
            .take_while(|&at| at <= HEAD)
            .last()
            .unwrap_or(0)
    });
    let from = text.len().saturating_sub(TAIL).max(head + 1);
    let tail = records(text).find(|&at| at >= from).unwrap_or(text.len());
    [&text[..head], MARKER.as_bytes(), &text[tail..]].concat()
}

/// Where each line begins.
fn line_starts(text: &[u8]) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0)
        .chain(
            text.iter()
                .enumerate()
                .filter(|&(_, &b)| b == b'\n')
                .map(|(i, _)| i + 1),
        )
        .filter(move |&at| at < text.len())
}

/// Where each record begins: a line that starts with its date (`2026-12-18 18:09:42.123`);
/// a record's further lines are indented.
fn records(text: &[u8]) -> impl Iterator<Item = usize> + '_ {
    line_starts(text).filter(move |&at| {
        let line = &text[at..];
        line.len() >= 10
            && line[..4].iter().all(u8::is_ascii_digit)
            && line[4] == b'-'
            && line[7] == b'-'
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn at(second: u16) -> Stamp {
        Stamp {
            year: 2026,
            month: 12,
            day: 18,
            hour: 18,
            minute: 9,
            second,
            millis: 0,
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        paths(dir)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_default()
    }

    /// Record `n` as the log writes it, about 70 bytes; every tenth has a second line.
    fn record(n: usize) -> String {
        let mut text = format!("2026-12-18 18:09:42.000 [   0.000] record {n:06} padding\n");
        if n.is_multiple_of(10) {
            text += &format!("    more of {n:06}\n");
        }
        text
    }

    /// Each record's second line follows its first, and the marker sits between two whole
    /// records: no record was cut.
    fn assert_whole(text: &str) {
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if let Some(n) = line.strip_prefix("    more of ") {
                assert!(
                    lines[i - 1].ends_with(&format!("record {n} padding")),
                    "a cut record at line {i}: {line}"
                );
            }
        }
    }

    const RUN: &str = "featherplay-2026-12-18_18-09-42.log";

    #[test]
    fn each_start_writes_its_own_dated_file() {
        let dir = crate::test_home("log-start");
        LogFile::start(&dir, &at(42))
            .unwrap()
            .write("first run\n")
            .unwrap();
        LogFile::start(&dir, &at(43))
            .unwrap()
            .write("second run\n")
            .unwrap();
        assert_eq!(names(&dir), [RUN, "featherplay-2026-12-18_18-09-43.log"]);
        assert_eq!(read(&dir, RUN), "first run\n");
        assert_eq!(
            read(&dir, "featherplay-2026-12-18_18-09-43.log"),
            "second run\n"
        );
    }

    #[test]
    fn two_starts_in_one_second_get_two_files() {
        let dir = crate::test_home("log-same-second");
        drop(LogFile::start(&dir, &at(42)).unwrap());
        drop(LogFile::start(&dir, &at(42)).unwrap());
        assert_eq!(names(&dir), [RUN, "featherplay-2026-12-18_18-09-42-2.log"]);
    }

    #[test]
    fn the_sixth_start_keeps_the_newest_five_runs() {
        let dir = crate::test_home("log-keep");
        for s in 1..=6 {
            drop(LogFile::start(&dir, &at(s)).unwrap());
        }
        assert_eq!(
            names(&dir),
            [2, 3, 4, 5, 6].map(|s| format!("featherplay-2026-12-18_18-09-{s:02}.log"))
        );
    }

    #[test]
    fn a_start_removes_0_11_1s_logs_and_a_cut_short_trims_file() {
        let dir = crate::test_home("log-leftovers");
        for old in [
            "featherplay.log",
            "featherplay.1.log",
            "featherplay-2026-12-18_18-09-41.log.4242-0.tmp",
        ] {
            std::fs::write(dir.join(old), "left behind\n").unwrap();
        }
        drop(LogFile::start(&dir, &at(42)).unwrap());
        let left: Vec<String> = std::fs::read_dir(&*dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, [RUN]);
    }

    #[test]
    fn an_open_appends_to_the_newest_run() {
        let dir = crate::test_home("log-open");
        // With no run yet, an open starts one.
        LogFile::open(&dir, &at(42))
            .unwrap()
            .write("one\n")
            .unwrap();
        LogFile::open(&dir, &at(43))
            .unwrap()
            .write("two\n")
            .unwrap();
        assert_eq!(names(&dir), [RUN]);
        assert_eq!(read(&dir, RUN), "one\ntwo\n");
    }

    #[test]
    fn a_run_past_the_cap_keeps_its_start_and_its_newest_records() {
        let dir = crate::test_home("log-trim");
        let mut log = LogFile::start(&dir, &at(42)).unwrap();
        let mut n = 0;
        let mut written = 0;
        while written <= CAP {
            written += record(n).len() as u64;
            log.write(&record(n)).unwrap();
            n += 1;
        }
        log.flush().unwrap();
        let text = read(&dir, RUN);
        assert!((text.len() as u64) < CAP, "{} bytes", text.len());
        assert!(text.starts_with(&(record(0) + &record(1))));
        assert!(text.ends_with(&record(n - 1)));
        assert_eq!(text.matches(MARKER).count(), 1);
        let (head, tail) = text.split_once(MARKER).unwrap();
        assert!(
            head.len() <= HEAD && head.len() > HEAD - 200,
            "{}",
            head.len()
        );
        assert!(tail.starts_with("2026-12-18 "), "{}", &tail[..40]);
        assert!(tail.len() >= TAIL - 200, "{}", tail.len());
        assert_whole(&text);

        // A second trim keeps the same start and still one marker.
        while written <= 2 * CAP {
            written += record(n).len() as u64;
            log.write(&record(n)).unwrap();
            n += 1;
        }
        log.flush().unwrap();
        let again = read(&dir, RUN);
        assert!((again.len() as u64) < CAP);
        assert_eq!(again.matches(MARKER).count(), 1);
        assert_eq!(again.split_once(MARKER).unwrap().0, head);
        assert!(again.ends_with(&record(n - 1)));
        assert_whole(&again);
    }

    static TRIES: AtomicUsize = AtomicUsize::new(0);

    fn held(_: &Path, _: &[u8]) -> io::Result<()> {
        TRIES.fetch_add(1, Ordering::Relaxed);
        Err(io::Error::other("another program holds the file"))
    }

    #[test]
    fn a_failed_trim_keeps_the_file_whole_and_tries_again_later() {
        let dir = crate::test_home("log-trim-fails");
        let mut log = LogFile::start(&dir, &at(42)).unwrap();
        log.replace = held;
        let mut n = 0;
        let mut written = 0;
        // Past the cap, and 100 KiB more: a try at the cap, another 64 KiB later.
        while written <= CAP + 100 * 1024 {
            written += record(n).len() as u64;
            log.write(&record(n)).unwrap();
            n += 1;
        }
        log.flush().unwrap();
        assert_eq!(TRIES.load(Ordering::Relaxed), 2);
        let text = read(&dir, RUN);
        assert_eq!(text, (0..n).map(record).collect::<String>());

        // Once the file can be replaced, the next try trims it.
        log.replace = featherplay_store::write_atomic;
        while written <= CAP + 200 * 1024 {
            written += record(n).len() as u64;
            log.write(&record(n)).unwrap();
            n += 1;
        }
        log.flush().unwrap();
        let text = read(&dir, RUN);
        assert!((text.len() as u64) < CAP);
        assert!(text.starts_with(&record(0)) && text.ends_with(&record(n - 1)));
    }

    #[test]
    fn other_files_are_not_run_files() {
        for name in [
            "featherplay.log",
            "featherplay.1.log",
            "crash-20261218-180942.txt",
            "featherplay-2026-12-18_18-09-42-1.log",
            "featherplay-2026-12-18_18-09-42-02.log",
            "featherplay-2026-12-18 18-09-42.log",
            "featherplay-2026-12-18_18-09-42.log.4242-0.tmp",
        ] {
            assert_eq!(Name::parse(name), None, "{name}");
        }
    }

    proptest::proptest! {
        /// A run file's name reads back as what it was made from.
        #[test]
        fn a_name_reads_back(second in 0u16..60, run in 1u32..1000) {
            let name = Name { stamp: at(second).run(), run };
            proptest::prop_assert_eq!(Name::parse(&name.file()), Some(name));
        }

        /// What reads as a run file's name is written back the same way.
        #[test]
        fn a_read_name_writes_back(
            s in "featherplay-[0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{2}-[0-9]{2}-[0-9]{2}(-[0-9]{1,3})?\\.log",
        ) {
            if let Some(name) = Name::parse(&s) {
                proptest::prop_assert_eq!(name.file(), s);
            }
        }
    }
}
