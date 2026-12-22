use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Numbers the temp files, so two writes of one file at once (from two threads) each
/// rename their own instead of one taking the other's.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `path` atomically: a temp file of its own in the same directory, then
/// a rename over the target. Creates the parent directory if needed. Two writes at once both
/// succeed; which lands last is the callers' to order.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    stage(path, |file| file.write_all(bytes))?.commit()
}

/// A malformed cache file should cost at most its read budget, even if it
/// grows between the length check and the read. Callers treat an error as a miss.
pub fn read_cache(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let len = usize::try_from(file.metadata()?.len()).map_err(|_| io::ErrorKind::InvalidData)?;
    if len > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len.saturating_add(1))
        .map_err(io::Error::other)?;
    file.take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// Stage a list with bounded buffering. The caller can still withdraw a
/// login's permission to publish while serialization or disk sync is running.
pub(crate) fn stage_json<'a>(
    path: &'a Path,
    value: &impl serde::Serialize,
    limit: Option<usize>,
) -> io::Result<Staged<'a>> {
    stage(path, |file| {
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()?;
        if let Some(max) = limit
            && writer.get_ref().metadata()?.len() > max as u64
        {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(())
    })
}

pub(crate) struct Staged<'a> {
    path: &'a Path,
    tmp: PathBuf,
    committed: bool,
}

impl Staged<'_> {
    pub fn commit(mut self) -> io::Result<()> {
        fs::rename(&self.tmp, self.path)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

fn stage(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<Staged<'_>> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let (staged, file) = loop {
        let mut tmp_name = name.to_os_string();
        tmp_name.push(format!(
            ".{}-{}.tmp",
            std::process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = dir.join(tmp_name);
        match File::create_new(&tmp) {
            Ok(file) => {
                break (
                    Staged {
                        path,
                        tmp,
                        committed: false,
                    },
                    file,
                );
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let mut file = file;
    write(&mut file)?;
    file.sync_all()?;
    Ok(staged)
}

/// Reads the file at `path` for a loader that falls back to defaults, with `parse`. `None`
/// when there is no file, or when it can't be read or parsed: then it's put aside first
/// (`set_aside`), so the defaults loaded instead don't overwrite it at the next save.
/// `parse`'s error text goes to the log, so it says where, not what (no values).
pub fn read_or_set_aside<T>(
    path: &Path,
    parse: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Option<T> {
    parse_or_set_aside(path, fs::read(path), parse)
}

/// Keep the same recovery policy for files read through a size limit.
pub(crate) fn parse_or_set_aside<T>(
    path: &Path,
    bytes: io::Result<Vec<u8>>,
    parse: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Option<T> {
    let why = match bytes {
        Ok(bytes) => match parse(&bytes) {
            Ok(value) => return Some(value),
            Err(why) => why,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => format!("unreadable: {e}"),
    };
    set_aside(path, &why);
    None
}

/// Moves a file its loader couldn't use to `<name>.broken-<UTC date>-<time>` next to it
/// (copied when it can't be moved), and logs why and where. The new name, if it went.
pub fn set_aside(path: &Path, why: &str) -> Option<PathBuf> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (y, m, d) = crate::stats::civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    let mut name = path.file_name()?.to_os_string();
    name.push(format!(
        ".broken-{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        t / 3600,
        t / 60 % 60,
        t % 60
    ));
    let aside = path.with_file_name(name);
    let moved = fs::rename(path, &aside).or_else(|_| fs::copy(path, &aside).map(drop));
    match moved {
        Ok(()) => {
            log::warn!(
                "{} couldn't be loaded ({why}); kept as {}, defaults used",
                path.display(),
                aside.display()
            );
            Some(aside)
        }
        Err(e) => {
            log::warn!(
                "{} couldn't be loaded ({why}), nor kept aside ({e}); defaults used",
                path.display()
            );
            None
        }
    }
}
