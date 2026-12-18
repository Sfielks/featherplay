//! `featherplay.log`, appended to line by line, and moved to `featherplay.1.log` (replacing
//! the one before) when the next line would take it past its size limit: two files at most.
//! Each start of the app begins a new one (`start`): the run before is `featherplay.1.log`, so
//! a log someone shares holds this run, not days of earlier ones.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

pub const CURRENT: &str = "featherplay.log";
pub const PREVIOUS: &str = "featherplay.1.log";
/// About 1 MB per file.
pub const LIMIT: u64 = 1024 * 1024;
/// Buffer writes in 8 KiB chunks to avoid a syscall per log line.
const BUF_CAPACITY: usize = 8192;

pub struct LogFile {
    dir: PathBuf,
    limit: u64,
    file: BufWriter<File>,
    size: u64,
}

impl LogFile {
    /// Opens (or creates) `dir/featherplay.log` for appending, creating `dir` too.
    pub fn open(dir: &Path, limit: u64) -> io::Result<LogFile> {
        std::fs::create_dir_all(dir)?;
        let file = append(&dir.join(CURRENT))?;
        let size = file.metadata()?.len();
        Ok(LogFile {
            dir: dir.to_path_buf(),
            limit,
            file: BufWriter::with_capacity(BUF_CAPACITY, file),
            size,
        })
    }

    /// As `open`, but a run of its own: what the file holds from before becomes the one
    /// before (replacing that), and the file starts empty. If the old file can't be moved,
    /// lines are appended to it instead.
    pub fn start(dir: &Path, limit: u64) -> io::Result<LogFile> {
        std::fs::create_dir_all(dir)?;
        let current = dir.join(CURRENT);
        if std::fs::metadata(&current).is_ok_and(|m| m.len() > 0) {
            let _ = std::fs::rename(&current, dir.join(PREVIOUS));
        }
        LogFile::open(dir, limit)
    }

    /// Writes `text` as it is (the caller ends it with a newline), rotating first if needed.
    pub fn write(&mut self, text: &str) -> io::Result<()> {
        let len = text.len() as u64;
        if self.size > 0 && self.size + len > self.limit {
            self.rotate()?;
        }
        self.file.write_all(text.as_bytes())?;
        self.size += len;
        Ok(())
    }

    /// The file becomes the one before (replacing that), and a new one starts.
    fn rotate(&mut self) -> io::Result<()> {
        self.file.flush()?;
        let (current, previous) = (self.dir.join(CURRENT), self.dir.join(PREVIOUS));
        // The open handle doesn't stop a rename: Rust opens files with FILE_SHARE_DELETE.
        // When something else holds the old file, this one starts over instead, so the log
        // never grows past its limit.
        match std::fs::rename(&current, &previous) {
            Ok(()) => self.file = BufWriter::with_capacity(BUF_CAPACITY, append(&current)?),
            Err(_) => self.file.get_ref().set_len(0)?,
        }
        self.size = 0;
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for LogFile {
    fn drop(&mut self) {
        let _ = self.file.flush();
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_default()
    }

    #[test]
    fn lines_are_appended_across_opens() {
        let dir = crate::test_home("log-append");
        LogFile::open(&dir, LIMIT).unwrap().write("one\n").unwrap();
        LogFile::open(&dir, LIMIT).unwrap().write("two\n").unwrap();
        assert_eq!(read(&dir, CURRENT), "one\ntwo\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_start_begins_a_new_file_and_keeps_the_run_before() {
        let dir = crate::test_home("log-start");
        LogFile::start(&dir, LIMIT)
            .unwrap()
            .write("first run\n")
            .unwrap();
        LogFile::start(&dir, LIMIT)
            .unwrap()
            .write("second run\n")
            .unwrap();
        assert_eq!(read(&dir, CURRENT), "second run\n");
        assert_eq!(read(&dir, PREVIOUS), "first run\n");
        // A start that wrote nothing leaves the run before where it is.
        drop(LogFile::start(&dir, LIMIT).unwrap());
        LogFile::start(&dir, LIMIT)
            .unwrap()
            .write("third run\n")
            .unwrap();
        assert_eq!(read(&dir, PREVIOUS), "second run\n");
        assert_eq!(read(&dir, CURRENT), "third run\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_rotates_at_the_size_limit_keeping_two() {
        let dir = crate::test_home("log-rotate");
        let mut log = LogFile::open(&dir, 100).unwrap();
        // 40 bytes a line: two fit under 100, the third rotates.
        let line = |n: usize| format!("{n:039}\n");
        for n in 0..7 {
            log.write(&line(n)).unwrap();
        }
        log.flush().unwrap();
        // 0 1 | 2 3 | 4 5 | 6: the file holds 6, the one before 4 and 5, the rest are gone.
        assert_eq!(read(&dir, CURRENT), line(6));
        assert_eq!(read(&dir, PREVIOUS), line(4) + &line(5));
        let files = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(files, 2, "only the log and the one before it are kept");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_reopened_file_counts_what_it_already_holds() {
        let dir = crate::test_home("log-reopen");
        LogFile::open(&dir, 100)
            .unwrap()
            .write(&"a".repeat(80))
            .unwrap();
        LogFile::open(&dir, 100)
            .unwrap()
            .write(&"b".repeat(30))
            .unwrap();
        assert_eq!(read(&dir, PREVIOUS), "a".repeat(80));
        assert_eq!(read(&dir, CURRENT), "b".repeat(30));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
