//! Files and folders: a folder for the user alone, whether a temporary file is in use, and
//! positioned reads and writes.

use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Makes `dir` with mode 0700, or gives it that mode when others may enter it: on some
/// systems a home folder is open to every user of the PC. Its missing parents are made as
/// usual, and those that are there stay as they are. So does a folder of another user's, or one
/// that a symlink leads to.
pub fn keep_for_user(dir: &Path) -> io::Result<()> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        made => return made,
    }
    if !std::fs::symlink_metadata(dir)?.is_dir() {
        return Ok(());
    }
    // Through a handle, so what was looked at is what changes.
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(dir)?;
    let meta = dir.metadata()?;
    if meta.uid() == super::peer::own_user() && meta.mode() & 0o077 != 0 {
        dir.set_permissions(Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Whether the file can't be opened. An ordinary Unix open is not exclusive, so a file another
/// process has open still counts as free.
pub fn in_use(path: &Path) -> bool {
    OpenOptions::new().read(true).open(path).is_err()
}

/// Writes all of `buf` at `pos`, whatever the file's cursor.
pub fn write_all_at(f: &File, buf: &[u8], pos: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, buf, pos)
}

/// Fills `buf` from `pos`, whatever the file's cursor.
pub fn read_exact_at(f: &File, buf: &mut [u8], pos: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, buf, pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_kept_for_the_user_and_nothing_around_it_changes() {
        let home = std::env::temp_dir().join(format!("featherplay-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o777;
        let open = |p: &Path| {
            std::fs::create_dir_all(p).unwrap();
            std::fs::set_permissions(p, Permissions::from_mode(0o755)).unwrap();
        };
        open(&home);

        let new = home.join("state/featherplay");
        keep_for_user(&new).unwrap();
        assert_eq!(mode(&new), 0o700);

        let old = home.join("featherplay");
        open(&old);
        keep_for_user(&old).unwrap();
        assert_eq!(mode(&old), 0o700);
        assert_eq!(mode(&home), 0o755, "the folder above");

        let elsewhere = home.join("elsewhere");
        open(&elsewhere);
        let link = home.join("link");
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        keep_for_user(&link).unwrap();
        assert_eq!(mode(&elsewhere), 0o755, "a folder a symlink leads to");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
