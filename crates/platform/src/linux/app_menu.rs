//! The AppImage in the desktop's app menu (Settings > General, "Show in the app menu"): a
//! desktop entry, `$XDG_DATA_HOME/applications/dev.candygoogy.featherplay.desktop`
//! (`~/.local/share` without it), whose `Exec` is the AppImage and which opens `featherplay:`
//! links, and the icons, copied out of the AppImage into `$XDG_DATA_HOME/icons/hicolor`.
//! The entry is the one the packages carry (`packaging/linux/`) with the AppImage's path in
//! `Exec` and `TryExec`, and `X-featherplay-AppImage=true` to tell it from the entry the
//! .tar.gz's README installs under the same name (`Exec=featherplay`).
//!
//! A tool that integrates AppImages (AppImageLauncher, Gear Lever) writes an entry of its own
//! under another name, whose `Exec` or `TryExec` names the AppImage. featherplay finds it
//! (`State::ByOtherApp`), writes no second one, and names that entry as its own to the
//! desktop (`identity::desktop_entry`).
//!
//! Whether the entry is there is read from the files, never kept in the settings, so
//! deleting the file by hand is the same as turning the setting off.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::linux::autostart::{key, quote_exec};

/// The entry the packages install, which this one is made from.
const PACKAGED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packaging/linux/dev.candygoogy.featherplay.desktop"
));
/// The key that marks an entry featherplay wrote for an AppImage.
const MARK: &str = "X-featherplay-AppImage";
/// The links the entry opens.
const SCHEME: &str = "x-scheme-handler/featherplay";
/// The largest file read while looking for another app's entry.
const MAX_ENTRY: u64 = 64 * 1024;

/// Whether the AppImage is in the app menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Off,
    /// featherplay's own entry is there.
    On,
    /// Another app's entry starts this AppImage: its file.
    ByOtherApp(PathBuf),
}

/// The folders the entry and the icons go in, and those searched for another app's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppMenu {
    /// `$XDG_DATA_HOME`: `applications/` and `icons/hicolor/`.
    data_home: PathBuf,
    /// `$XDG_DATA_DIRS`, where a system-wide entry from another app would be.
    data_dirs: Vec<PathBuf>,
    /// `$XDG_CONFIG_HOME`, whose `mimeapps.list` `xdg-mime` writes the links' default to.
    config_home: PathBuf,
    /// Whether to run `update-desktop-database` and `xdg-mime` (not for a test's folders).
    run_tools: bool,
}

impl AppMenu {
    /// The current user's folders, as the XDG base directory spec gives them.
    pub fn for_user() -> Result<AppMenu, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let dir = |var: &str, under_home: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| home.as_ref().map(|h| h.join(under_home)))
                .ok_or_else(|| format!("neither {var} nor HOME is set"))
        };
        let data_dirs = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        Ok(AppMenu {
            data_home: dir("XDG_DATA_HOME", ".local/share")?,
            data_dirs: data_dirs
                .split(':')
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect(),
            config_home: dir("XDG_CONFIG_HOME", ".config")?,
            run_tools: true,
        })
    }

    /// Folders of a test's own, named `name`, under the system's temp folder: never the
    /// desktop's. `remove_for_tests` deletes them.
    #[doc(hidden)]
    pub fn for_tests(name: &str) -> AppMenu {
        let root =
            std::env::temp_dir().join(format!("featherplay-test-{name}-{}", std::process::id()));
        AppMenu {
            data_home: root.join("data"),
            data_dirs: vec![root.join("system")],
            config_home: root.join("config"),
            run_tools: false,
        }
    }

    /// Deletes a `for_tests` set of folders; any other is left alone.
    #[doc(hidden)]
    pub fn remove_for_tests(&self) {
        let Some(root) = self.data_home.parent() else {
            return;
        };
        let ours = root.starts_with(std::env::temp_dir())
            && root
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("featherplay-test-"));
        if ours {
            let _ = fs::remove_dir_all(root);
        }
    }

    /// featherplay's entry.
    pub fn entry_file(&self) -> PathBuf {
        self.applications()
            .join(format!("{}.desktop", crate::APP_ID))
    }

    /// Whether featherplay's entry is one it wrote for an AppImage.
    fn marked(&self) -> bool {
        fs::read_to_string(self.entry_file()).is_ok_and(|t| key(&t, MARK) == Some("true"))
    }

    fn applications(&self) -> PathBuf {
        self.data_home.join("applications")
    }

    fn icons(&self) -> PathBuf {
        self.data_home.join("icons").join("hicolor")
    }

    /// Whether the AppImage at `image` is in the app menu, and by whom. An entry under
    /// featherplay's name without the mark is the .tar.gz's, the user's own: another app's.
    pub fn state(&self, image: &Path) -> State {
        let file = self.entry_file();
        if file.is_file() {
            return if self.marked() {
                State::On
            } else {
                State::ByOtherApp(file)
            };
        }
        match self.other_entry(image) {
            Some(file) => State::ByOtherApp(file),
            None => State::Off,
        }
    }

    /// Adds the AppImage at `image`, mounted or extracted at `appdir`, to the app menu: the
    /// entry, the icons it carries, and the links' handler.
    pub fn add(&self, image: &Path, appdir: &Path) -> Result<(), String> {
        let text = entry(image)?;
        let file = self.entry_file();
        let write = || -> io::Result<()> {
            fs::create_dir_all(self.applications())?;
            fs::write(&file, &text)
        };
        write().map_err(|e| format!("{}: {e}", file.display()))?;
        let copied = self.copy_icons(appdir);
        self.after_change(true);
        copied
    }

    /// Takes featherplay's entry and icons away, and the links' default if it names the entry.
    /// Another app's entry stays, and so does the .tar.gz's (no mark) with its icons. What adding made and is left empty goes too: the icon
    /// folders, a `mimeapps.list` that named only featherplay, the desktop's cache of links'
    /// handlers when it lists none.
    pub fn remove(&self) -> Result<(), String> {
        let file = self.entry_file();
        if file.is_file() && !self.marked() {
            return Ok(());
        }
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", file.display())),
        }
        let mut failed = None;
        for icon in self.icon_files() {
            if let Err(e) = fs::remove_file(&icon) {
                failed.get_or_insert(format!("{}: {e}", icon.display()));
            }
        }
        for list in self.mimeapps_lists() {
            if let Err(e) = forget_default(&list) {
                failed.get_or_insert(format!("{}: {e}", list.display()));
            }
        }
        self.after_change(false);
        if self.run_tools {
            let cache = self.applications().join("mimeinfo.cache");
            if fs::read_to_string(&cache).is_ok_and(|t| only_headers(&t)) {
                let _ = fs::remove_file(cache);
            }
        }
        self.remove_empty_folders();
        failed.map_or(Ok(()), Err)
    }

    /// The icon folders, and the applications folder, where they're empty now (`remove_dir`
    /// leaves any that isn't).
    fn remove_empty_folders(&self) {
        if let Ok(sizes) = fs::read_dir(self.icons()) {
            for size in sizes.flatten() {
                let _ = fs::remove_dir(size.path().join("apps"));
                let _ = fs::remove_dir(size.path());
            }
        }
        let _ = fs::remove_dir(self.icons());
        let _ = fs::remove_dir(self.data_home.join("icons"));
        let _ = fs::remove_dir(self.applications());
    }

    /// Points featherplay's AppImage entry, if it's there, at `image` (it moved), and writes
    /// it as this version's (a newer one may add keys); copies the icons again then. The
    /// .tar.gz's entry and another app's are left as they are. Returns whether it changed
    /// anything.
    pub fn refresh(&self, image: &Path, appdir: &Path) -> Result<bool, String> {
        let file = self.entry_file();
        let Ok(text) = fs::read_to_string(&file) else {
            return Ok(false);
        };
        if key(&text, MARK) != Some("true") {
            return Ok(false);
        }
        let wanted = entry(image)?;
        if text == wanted {
            return Ok(false);
        }
        fs::write(&file, wanted).map_err(|e| format!("{}: {e}", file.display()))?;
        let copied = self.copy_icons(appdir);
        self.after_change(true);
        copied.map(|()| true)
    }

    /// The icons under `appdir`'s `usr/share/icons/hicolor`, into the user's hicolor theme.
    fn copy_icons(&self, appdir: &Path) -> Result<(), String> {
        let from = appdir.join("usr/share/icons/hicolor");
        let sizes = fs::read_dir(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        for size in sizes.flatten() {
            for ext in ["png", "svg"] {
                let name = format!("{}.{ext}", crate::APP_ID);
                let icon = size.path().join("apps").join(&name);
                if !icon.is_file() {
                    continue;
                }
                let dir = self.icons().join(size.file_name()).join("apps");
                let copy = fs::create_dir_all(&dir).and_then(|()| fs::copy(&icon, dir.join(&name)));
                copy.map_err(|e| format!("{}: {e}", dir.display()))?;
            }
        }
        Ok(())
    }

    /// featherplay's icons in the user's hicolor theme, at every size.
    fn icon_files(&self) -> Vec<PathBuf> {
        let Ok(sizes) = fs::read_dir(self.icons()) else {
            return Vec::new();
        };
        sizes
            .flatten()
            .flat_map(|size| {
                ["png", "svg"].map(|ext| {
                    size.path()
                        .join("apps")
                        .join(format!("{}.{ext}", crate::APP_ID))
                })
            })
            .filter(|p| p.is_file())
            .collect()
    }

    /// The `mimeapps.list` files a links' default may be in: the config folder's, and the
    /// older place in the applications folder that some versions of `xdg-mime` write.
    fn mimeapps_lists(&self) -> [PathBuf; 2] {
        [
            self.config_home.join("mimeapps.list"),
            self.applications().join("mimeapps.list"),
        ]
    }

    /// Another app's entry in the user's or the system's applications folders whose `Exec` or
    /// `TryExec` names `image`.
    fn other_entry(&self, image: &Path) -> Option<PathBuf> {
        let image = image.to_str().filter(|i| !i.is_empty())?;
        let own = format!("{}.desktop", crate::APP_ID);
        let dirs = std::iter::once(self.applications())
            .chain(self.data_dirs.iter().map(|d| d.join("applications")));
        for dir in dirs {
            let Ok(files) = fs::read_dir(&dir) else {
                continue;
            };
            let mut files: Vec<PathBuf> = files
                .flatten()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
                .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy() != own))
                .collect();
            files.sort();
            for file in files {
                if fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_ENTRY)
                    && let Ok(text) = fs::read_to_string(&file)
                    && starts(&text, image)
                {
                    return Some(file);
                }
            }
        }
        None
    }

    /// The desktop's caches after the entry changed: `update-desktop-database` (the links'
    /// handler) and, when the entry was added, `xdg-mime` making it the links' default.
    /// Either may be missing; neither is needed for the menu itself.
    fn after_change(&self, added: bool) {
        if !self.run_tools {
            return;
        }
        run(Command::new("update-desktop-database")
            .arg("-q")
            .arg(self.applications()));
        if added {
            run(Command::new("xdg-mime")
                .arg("default")
                .arg(format!("{}.desktop", crate::APP_ID))
                .arg(SCHEME));
        }
    }
}

/// Runs a desktop tool, quietly; one that's missing or fails is only logged.
fn run(command: &mut Command) {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => log::info!("app menu: {program} ended with {s}"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => log::info!("app menu: {program}: {e}"),
    }
}

/// featherplay's entry for the AppImage at `image`: the packaged one with the AppImage in
/// `Exec` (links as `%u`) and `TryExec` (the desktop hides an entry whose AppImage is gone),
/// and the mark. A path with a line break or another control character can't be written.
pub fn entry(image: &Path) -> Result<String, String> {
    let path = image.to_string_lossy();
    if !image.is_absolute() || path.chars().any(char::is_control) {
        return Err(format!("can't name {path:?} in a desktop entry"));
    }
    let mut out = String::new();
    for line in PACKAGED.lines() {
        if line
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "Exec")
        {
            out.push_str(&format!("Exec={} %u\n", quote_exec(image)));
            out.push_str(&format!("TryExec={}\n", path.replace('\\', "\\\\")));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&format!("{MARK}=true\n"));
    Ok(out)
}

/// Whether the entry `text` starts the AppImage `image`: its `Exec` or `TryExec` names it.
fn starts(text: &str, image: &str) -> bool {
    ["Exec", "TryExec"].iter().any(|name| {
        key(text, name).is_some_and(|v| {
            // The path, unquoted or quoted, as the program or an argument
            // (`appimage-run /path`), followed by the end, a space or a quote.
            v.match_indices(image).any(|(at, _)| {
                let before = v[..at].chars().next_back();
                let after = v[at + image.len()..].chars().next();
                matches!(before, None | Some(' ' | '"' | '\''))
                    && matches!(after, None | Some(' ' | '"' | '\''))
            })
        })
    })
}

/// Removes featherplay's entry from the links' default in the `mimeapps.list` at `list`,
/// leaving any other app it names; a file that doesn't name it isn't written, and one left
/// with nothing but group headers is deleted.
fn forget_default(list: &Path) -> io::Result<()> {
    let text = match fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    match without_default(&text) {
        Some(changed) if only_headers(&changed) => fs::remove_file(list),
        Some(changed) => replace_text(list, &changed),
        None => Ok(()),
    }
}

/// Writes `text` over the file at `path` through a new file in the same folder renamed over it,
/// so a kill, a power cut or another program writing it at the same moment never leaves it
/// half written: `mimeapps.list` holds every default app the user has set. Its permissions are
/// kept, and a link (a dotfiles manager's) is followed, so the link stays a link.
fn replace_text(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let target = fs::canonicalize(path)?;
    let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a file path",
        ));
    };
    let mode = fs::metadata(&target)?.permissions().mode() & 0o7777;
    let mut part_name = std::ffi::OsString::from(".");
    part_name.push(name);
    part_name.push(format!(".featherplay-{}", std::process::id()));
    let part = dir.join(part_name);
    let _ = fs::remove_file(&part);
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&part, fs::Permissions::from_mode(mode))?;
        fs::rename(&part, &target)?;
        // The rename itself, on the disk.
        fs::File::open(dir)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Whether a desktop file holds nothing but group headers, blank lines and comments.
fn only_headers(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .all(|l| l.is_empty() || l.starts_with('#') || (l.starts_with('[') && l.ends_with(']')))
}

/// `text` (a `mimeapps.list`) without featherplay's entry in any `x-scheme-handler/featherplay`
/// line, a line left empty dropped; `None` if it named the entry nowhere.
fn without_default(text: &str) -> Option<String> {
    let own = format!("{}.desktop", crate::APP_ID);
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=').filter(|(k, _)| k.trim() == SCHEME) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let ids: Vec<&str> = v
            .split(';')
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .collect();
        if !ids.contains(&own.as_str()) {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        changed = true;
        let rest: Vec<&str> = ids.into_iter().filter(|i| *i != own).collect();
        if !rest.is_empty() {
            out.push_str(&format!("{}={};\n", k.trim(), rest.join(";")));
        }
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests;
