//! Opening a URL or a folder with the desktop's default app (`xdg-open`), and a downloaded
//! package with the desktop's installer (`default_app`, `with_default_app`).

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long `with_default_app` waits for its opener to say whether the app started. `gio
/// open` returns as soon as it has; an `xdg-open` that runs the app itself may not return
/// until the app quits, so a longer wait counts as started.
const OPENER_WAIT: Duration = Duration::from_secs(15);

/// Opens `url` in the default browser. It may take a moment: call it off the UI thread.
pub fn url(url: &str) -> Result<(), String> {
    xdg_open(OsStr::new(url))
}

/// Opens `path` in the file manager, or its default app for a file. It may take a moment:
/// call it off the UI thread.
pub fn path(path: &Path) -> Result<(), String> {
    xdg_open(path.as_os_str())
}

/// How long opening a URL or a folder waits for `xdg-open` to say whether it worked. On a
/// desktop it doesn't know (i3, sway, Hyprland), or with `$BROWSER` set, xdg-open runs the
/// browser itself and returns only once that quits: a longer wait counts as opened, and it's
/// reaped in the background.
const XDG_OPEN_WAIT: Duration = Duration::from_secs(3);

fn xdg_open(target: &OsStr) -> Result<(), String> {
    run_briefly("xdg-open", target, XDG_OPEN_WAIT)
}

/// Starts `program target` and waits up to `limit` for it (`wait_briefly`).
fn run_briefly(program: &str, target: &OsStr, limit: Duration) -> Result<(), String> {
    let child = Command::new(program)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    wait_briefly(child, limit).map_err(|e| format!("{program} {e}"))
}

/// The desktop entry that opens files of `mime` by default (`org.gnome.Software.desktop`), as
/// `xdg-mime query default` says, or `gio mime` where xdg-utils isn't installed. None when
/// there's none, or neither tool. Nothing is opened. It may take a moment: off the UI thread.
pub fn default_app(mime: &str) -> Option<String> {
    if let Some(out) = output("xdg-mime", &["query", "default", mime]) {
        let id = out.trim();
        return (!id.is_empty()).then(|| id.to_string());
    }
    output("gio", &["mime", mime]).and_then(|out| gio_default(&out))
}

/// The default app in `gio mime`'s answer: its first line, "Default application for
/// “type”: org.gnome.Software.desktop" (translated, so only its last word is read), or "No
/// default applications for “type”".
pub fn gio_default(out: &str) -> Option<String> {
    let first = out.lines().next()?.trim();
    let id = first.rsplit([' ', ':']).next()?;
    (id.ends_with(".desktop") && id.len() > ".desktop".len()).then(|| id.to_string())
}

/// What `program args` prints, if it runs and succeeds; untranslated (`LC_ALL=C`).
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Opens the file at `path` with its default app, through `gio open` (GLib's own choice, as
/// the file manager makes it), or `xdg-open` where there's no `gio`. The path is an argument,
/// never part of a shell command. Ok once the opener says the app started; an error if it
/// says it couldn't. It may take a moment: off the UI thread.
pub fn with_default_app(path: &Path) -> Result<(), String> {
    let started = |program: &str, args: &[&OsStr]| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    };
    let (name, child) = match started("gio", &[OsStr::new("open"), path.as_os_str()]) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            ("xdg-open", started("xdg-open", &[path.as_os_str()]))
        }
        other => ("gio open", other),
    };
    let child = child.map_err(|e| format!("{name}: {e}"))?;
    wait_briefly(child, OPENER_WAIT).map_err(|e| format!("{name}: {e}"))
}

/// Waits up to `limit` for `child` to end: an error if it ended unsuccessfully; Ok if it
/// succeeded, or is still running (then it's reaped in the background when it ends).
fn wait_briefly(mut child: Child, limit: Duration) -> Result<(), String> {
    let until = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("ended with {status}")),
            Ok(None) if Instant::now() >= until => {
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An opener that doesn't return (xdg-open running the browser itself) counts as opened
    /// once the wait is over; one that fails says so.
    #[test]
    fn an_opener_that_stays_open_counts_as_opened_after_the_wait() {
        let started = Instant::now();
        let slow = run_briefly("sleep", OsStr::new("10"), Duration::from_millis(200));
        assert_eq!(slow, Ok(()));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "it waited for the opener"
        );
        assert!(run_briefly("false", OsStr::new("x"), Duration::from_secs(5)).is_err());
        assert_eq!(
            run_briefly("true", OsStr::new("x"), Duration::from_secs(5)),
            Ok(())
        );
    }

    #[test]
    fn gio_names_the_default_app_on_its_first_line() {
        let cases = [
            (
                "Default application for “application/x-rpm”: org.gnome.Software.desktop\n\
                 Registered applications:\n\torg.gnome.Software.desktop\n",
                Some("org.gnome.Software.desktop"),
            ),
            (
                "Standardanwendung für »application/x-rpm«: org.kde.discover.desktop\n",
                Some("org.kde.discover.desktop"),
            ),
            (
                "No default applications for “application/vnd.debian.binary-package”\n\
                 Registered applications:\n\tgdebi.desktop\n",
                None,
            ),
            ("", None),
            ("Default application for “x”: .desktop\n", None),
        ];
        for (out, want) in cases {
            assert_eq!(gio_default(out).as_deref(), want, "{out:?}");
        }
    }

    #[test]
    fn an_opener_that_fails_is_an_error_and_one_still_running_is_not() {
        // Not on the test's own output, which the one left running would hold open.
        let sh = |script: &str| {
            Command::new("/bin/sh")
                .args(["-c", script])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        assert_eq!(wait_briefly(sh("exit 0"), Duration::from_secs(5)), Ok(()));
        assert!(wait_briefly(sh("exit 4"), Duration::from_secs(5)).is_err());
        let began = Instant::now();
        assert_eq!(
            wait_briefly(sh("sleep 5"), Duration::from_millis(200)),
            Ok(())
        );
        assert!(began.elapsed() < Duration::from_secs(3));
    }
}
