use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Numbers the temp files, so two writes of one file at once (from two threads) each
/// rename their own instead of one taking the other's.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `path` atomically: a temp file of its own in the same directory, then
/// a rename over the target. Creates the parent directory if needed. Two writes at once both
/// succeed; which lands last is the callers' to order.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = name.to_os_string();
    tmp_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = dir.join(tmp_name);

    let result = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Reads the file at `path` for a loader that falls back to defaults, with `parse`. `None`
/// when there is no file, or when it can't be read or parsed: then it's put aside first
/// (`set_aside`), so the defaults loaded instead don't overwrite it at the next save.
/// `parse`'s error text goes to the log, so it says where, not what (no values).
pub fn read_or_set_aside<T>(
    path: &Path,
    parse: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Option<T> {
    let why = match fs::read(path) {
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
