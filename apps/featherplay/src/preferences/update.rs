//! About and the performance harness share the same controller run, stamp
//! and installer. Only the controller decides which downloads can be used.
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, UNIX_EPOCH};

use super::{Form, Page, State, Tab};
use featherplay_controller::{
    controller::{Change, UiEvent},
    log, task,
    updates::{
        self, Banner, CheckError, Kind, Notice, Remote, Running, Stamp, Status, Trigger,
        install::{self, OpenError, Ready},
    },
};
use featherplay_core::{tr, trn};
use featherplay_store::Paths;

#[derive(Default)]
pub(super) struct Update {
    started: bool,
    playing: bool,
    due: Option<u64>,
    held: Option<Notice>,
    command: Option<(String, String)>,
}

pub(crate) fn startup(s: &mut State) {
    if std::mem::replace(&mut s.preferences.update.started, true) {
        return;
    }
    // A check can enter the download phase without a controller event.
    static REDRAW: OnceLock<crate::Post> = OnceLock::new();
    let _ = REDRAW.set(s.post());
    updates::on_change(|| {
        if let Some(post) = REDRAW.get() {
            post.send(|_: &mut State| {});
        }
    });
    start(s, Trigger::Startup);
}

pub(super) fn resume(s: &mut State) {
    if s.settings.check_for_updates
        && s.preferences
            .update
            .due
            .is_some_and(|at| updates::now_unix() >= at)
    {
        start(s, Trigger::Resume);
    }
}

pub(super) fn event(s: &mut State, event: &UiEvent) {
    match event {
        UiEvent::Release(r) => updates::edit_status(|state| state.stamp.latest = Some(r.clone())),
        UiEvent::Player(p) => {
            let previous = std::mem::replace(&mut s.preferences.update.playing, p.playing);
            if p.playing && !previous {
                resume(s);
            }
        }
        UiEvent::ShowWindow => shown(s),
        _ => {}
    }
}

pub(crate) fn shown(s: &mut State) {
    if let Some(notice) = s.preferences.update.held.take() {
        announce(s, notice);
    }
    resume(s);
}

fn announce(s: &mut State, notice: Notice) {
    if s.page == Page::Settings
        && s.preferences.tab == Tab::About
        && s.preferences.search.text.trim().is_empty()
    {
        return;
    }
    s.notice(match notice {
        Notice::Out(r) => tr!("featherplay {} is out", r.version),
        Notice::Ready(v) => tr!("featherplay {} is ready to install", v),
        Notice::InstallFailed(v) => tr!("The update to {} didn't install", v),
        Notice::Unverified(v) => tr!("The update to {} couldn't be verified", v),
    });
}

fn kind() -> Kind {
    static KIND: OnceLock<Kind> = OnceLock::new();
    *KIND.get_or_init(|| {
        let kind = Kind::detect();
        log!("updates: this copy is {kind:?}");
        updates::edit_status(|state| state.kind = kind);
        kind
    })
}

fn start(s: &mut State, trigger: Trigger) -> bool {
    if updates::status().restarting {
        return false;
    }
    let Some(running) = Running::begin(trigger == Trigger::Manual) else {
        if matches!(trigger, Trigger::Startup | Trigger::Resume) {
            s.preferences.update.due = Some(updates::now_unix() + updates::COOLDOWN);
        }
        return false;
    };
    s.preferences.update.due = None;
    s.preferences.update.command = None;
    let check = s.settings.check_for_updates;
    let install = s.settings.install_updates;
    let post = s.post();
    s.transport.runtime.spawn(async move {
        let remote = Remote::github(kind());
        let found = updates::run(
            running,
            Paths::resolve().cache,
            trigger,
            check,
            install,
            remote,
        )
        .await;
        post.send(move |s: &mut State| {
            s.preferences.update.due = Some(found.next_due);
            if let Some(notice) = Notice::of(&found, trigger) {
                if s.hidden {
                    s.preferences.update.held = Some(notice);
                } else {
                    announce(s, notice);
                }
            }
        });
    });
    true
}

fn check(s: &mut State) -> bool {
    if !can_check(&updates::status(), updates::now_unix()) {
        return false;
    }
    start(s, Trigger::Manual)
}

fn can_check(status: &Status, now: u64) -> bool {
    !status.running
        && !status.restarting
        && status.stamp.newer(updates::CURRENT).is_none()
        && updates::may_request(
            status.stamp.checked,
            UNIX_EPOCH + Duration::from_secs(now),
            status.stamp.limited_until(),
        )
}

fn launch(cache: &Path, ready: &Ready) -> Result<(), String> {
    let path = updates::stamp_path(cache);
    let mut stamp = Stamp::load(&path);
    stamp.launched = Some(ready.version.clone());
    if let Err(e) = stamp.save(&path) {
        log!("saving the update check: {}", e.kind());
    }
    let result = install::launch(cache, ready);
    if result.is_err() {
        stamp.launched = None;
        let _ = stamp.save(&path);
    }
    result
}

enum Outcome {
    Started,
    Handed,
    Command(String, String),
}

fn install_ready(kind: Kind, ready: Ready) -> Result<Outcome, String> {
    let cache = Paths::resolve().cache;
    if let Kind::Package(package) = kind {
        log!(
            "update: handing the package for {} to the desktop's installer",
            ready.version
        );
        match install::open_package(&cache, &ready, package) {
            Ok(()) => Ok(Outcome::Handed),
            Err(OpenError::Gone(e)) => Err(e),
            Err(e) => {
                log!("update: {e}; showing the command instead");
                let path = ready.path(&cache).ok_or_else(|| e.to_string())?;
                Ok(Outcome::Command(
                    ready.version,
                    install::install_command(package, &path.to_string_lossy()),
                ))
            }
        }
    } else {
        log!("update: starting the setup for {}", ready.version);
        launch(&cache, &ready).map(|()| Outcome::Started)
    }
}

pub(super) fn restart(s: &mut State) -> bool {
    // Hold the single-writer guard until the UI has handled the result. A
    // second click must never start another installer or race the stamp save.
    let Some(running) = Running::begin(false) else {
        return false;
    };
    let status = updates::status();
    let Some(ready) = status.ready(s.settings.install_updates).cloned() else {
        return false;
    };
    if updates::edit_status(|state| std::mem::replace(&mut state.restarting, true)) {
        return false;
    }
    s.preferences.update.command = None;
    let post = s.post();
    s.transport.runtime.spawn(async move {
        let result = task::blocking(move || install_ready(status.kind, ready))
            .await
            .unwrap_or_else(|e| Err(format!("installer task: {e}")));
        post.send(move |s: &mut State| {
            let _running = running;
            match result {
                Ok(Outcome::Started) => {
                    log!("update: the setup is running; quitting");
                    s.quit();
                }
                Ok(Outcome::Handed) => {
                    log!("update: the installer has the package");
                    updates::edit_status(|state| {
                        state.restarting = false;
                        state.handed = true;
                    });
                }
                Ok(Outcome::Command(version, command)) => {
                    updates::edit_status(|state| state.restarting = false);
                    s.preferences.update.command = Some((version, command));
                }
                Err(e) => {
                    log!("update: {e}");
                    updates::edit_status(|state| {
                        state.restarting = false;
                        state.launch_failed = true;
                    });
                    s.notice(s.tr("The update couldn't start"));
                }
            }
        });
    });
    true
}

fn open_release(s: &mut State, notes: bool) {
    let status = updates::status();
    let Some(release) = status.stamp.newer(updates::CURRENT) else {
        return;
    };
    let url = match (status.banner(s.settings.install_updates), notes) {
        (Banner::Unverified, _) => updates::SITE,
        (Banner::Get, false) => release.get_it(status.kind),
        _ => &release.url,
    };
    if updates::ours(url) || url == updates::SITE {
        super::services::open(s, url);
    }
}

fn checked(status: &Status, now: u64) -> String {
    if status.checking {
        return tr!("Checking for updates…").into();
    }
    match status.stamp.error {
        Some(CheckError::Limited { until }) => {
            let local = featherplay_controller::diagnostics::clock::Stamp::now();
            let wait = until.saturating_sub(now).div_ceil(60);
            let minutes = (u64::from(local.hour) * 60 + u64::from(local.minute) + wait) % (24 * 60);
            tr!(
                "GitHub is busy. Try again after {}.",
                featherplay_platform::system::clock_format().time(minutes)
            )
        }
        Some(CheckError::Offline) => tr!("Couldn't check: no connection.").into(),
        Some(CheckError::Http(code)) => tr!("Couldn't check: GitHub answered {}.", code),
        Some(CheckError::Unreadable) => tr!("Couldn't check: the answer wasn't readable.").into(),
        None if status.stamp.answered > 0 => {
            let mins = now.saturating_sub(status.stamp.answered) / 60;
            match mins {
                0 => tr!("Up to date. Checked just now.").into(),
                1..60 => trn!(
                    "Up to date. Checked {n} minute ago."
                        | "Up to date. Checked {n} minutes ago." % mins
                ),
                60..1440 => trn!(
                    "Up to date. Checked {n} hour ago."
                        | "Up to date. Checked {n} hours ago." % (mins / 60)
                ),
                _ => trn!(
                    "Up to date. Checked {n} day ago."
                        | "Up to date. Checked {n} days ago." % (mins / 1440)
                ),
            }
        }
        _ => String::new(),
    }
}

pub(super) fn controls(f: &mut Form<'_>, cx: &rune::Cx<State>) {
    let s = f.s;
    let status = updates::status();
    f.toggle(
        "Check for updates",
        |p| p.check_for_updates,
        Change::CheckForUpdates,
    );
    if status.kind.downloads() && s.settings.check_for_updates {
        f.toggle(
            "Install updates automatically",
            |p| p.install_updates,
            Change::InstallUpdates,
        );
    }
    if !f.matches("Check for updates") && !f.matches("Restart to update") {
        return;
    }
    let Some(release) = status.stamp.newer(updates::CURRENT) else {
        let now = updates::now_unix();
        // The player can be paused for the entire cooldown. Refresh the
        // relative time and enable the button without relying on player events.
        let stamp = &status.stamp;
        if stamp.answered > 0 && stamp.error.is_none() {
            let next_minute = now + 60 - now.saturating_sub(stamp.answered) % 60;
            cx.wake_at_unix((next_minute * 1000) as i64);
        }
        let retry = stamp
            .checked
            .saturating_add(updates::COOLDOWN)
            .max(stamp.limited_until().unwrap_or_default());
        if retry > now
            && let Ok(ms) = i64::try_from(retry.saturating_mul(1000))
        {
            cx.wake_at_unix(ms);
        }
        let line = checked(&status, now);
        if !line.is_empty() {
            f.note(&line);
        }
        if can_check(&status, now) {
            let label = if status.stamp.error.is_some() {
                "Try again"
            } else {
                "Check for updates"
            };
            f.action("pref-check-now", label, |s| {
                check(s);
            });
        }
        return;
    };
    let banner = status.banner(s.settings.install_updates);
    f.note(&match banner {
        Banner::Unverified => tr!("The update to {} couldn't be verified", release.version),
        Banner::InstallFailed => tr!("The update to {} didn't install", release.version),
        Banner::Ready | Banner::Install => {
            tr!("featherplay {} is ready to install", release.version)
        }
        _ => tr!("featherplay {} is out", release.version),
    });
    match banner {
        Banner::None => return,
        Banner::Downloading => f.note(&s.tr("Downloading the update…")),
        Banner::Starting => f.note(&s.tr("Starting the update…")),
        Banner::Ready | Banner::InstallFailed | Banner::Install | Banner::Handed => {
            if !status.running && !status.restarting {
                let label = match banner {
                    Banner::Ready => "Restart to update",
                    Banner::InstallFailed => "Try again",
                    _ => "Install update",
                };
                f.action("pref-restart", label, |s| {
                    restart(s);
                });
            }
            if let Some((version, command)) = &s.preferences.update.command
                && *version == release.version
            {
                f.note(&s.tr("The installer couldn't open the package."));
                show_command(f, command);
            }
        }
        Banner::DownloadFailed => {
            f.note(&s.tr("The download didn't finish."));
            if !status.running {
                f.action("pref-retry-download", "Try again", |s| {
                    start(s, Trigger::Retry);
                });
            }
        }
        Banner::Scoop => show_command(f, "scoop update featherplay"),
        Banner::Get | Banner::CannotInstall | Banner::Unverified => {
            f.action("pref-release", "Get it", |s| open_release(s, false));
        }
    }
    if !matches!(
        banner,
        Banner::Unverified | Banner::Starting | Banner::CannotInstall
    ) {
        f.action("pref-release-notes", "What's new", |s| {
            open_release(s, true)
        });
    }
}

fn show_command(f: &mut Form<'_>, command: &str) {
    f.note(command);
    let command = command.to_owned();
    f.entries.push(
        crate::ui::button(&f.s.theme, "pref-copy-command", &f.s.tr("Copy"), false)
            .self_start()
            .on_press(move |_: &mut State, tx: &mut rune::Tx| tx.copy(command.clone())),
    );
}

#[cfg(feature = "perf-harness")]
pub(crate) fn perf_about(s: &mut State) {
    s.navigate(Page::Settings);
    s.preferences.editor = None;
    s.preferences.tab = Tab::About;
    s.preferences.search = rune::TextEdit::new(s.tr("About"));
}

#[cfg(feature = "perf-harness")]
pub(crate) fn perf_check(s: &mut State) -> bool {
    s.page == Page::Settings && s.preferences.tab == Tab::About && check(s)
}

#[cfg(feature = "perf-harness")]
pub(crate) fn perf_restart(s: &mut State) -> bool {
    s.page == Page::Settings
        && s.preferences.tab == Tab::About
        && updates::status().banner(s.settings.install_updates) == Banner::Ready
        && restart(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_button_waits_for_the_controller_and_rate_limit() {
        let mut status = Status::default();
        status.stamp.error = Some(CheckError::Limited { until: 42 });
        assert!(!can_check(&status, 41));
        assert!(can_check(&status, 42));
        status.stamp.checked = 42;
        assert!(!can_check(&status, 42 + updates::COOLDOWN - 1));
        assert!(can_check(&status, 42 + updates::COOLDOWN));
        status.stamp.checked = 0;
        status.running = true;
        assert!(!can_check(&status, 42));
        status.running = false;
        status.restarting = true;
        assert!(!can_check(&status, 42));
        status.restarting = false;
        status.stamp.latest = Some(updates::Release {
            version: "99.1.0".into(),
            url: updates::SITE.into(),
            assets: Vec::new(),
        });
        assert!(!can_check(&status, 42));
    }
}
