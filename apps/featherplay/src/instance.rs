//! One featherplay at a time. It hides in the notification area, so starting it again from
//! the Start menu would otherwise run a second copy: two tray icons, two sets of hotkeys,
//! two writers of the queue and settings, double scrobbles. `start` runs first in a windowed
//! run, before any window, tray icon, hotkey or store: it claims the home's guard, and if
//! another featherplay holds it, asks that one to show its window and exits. How the guard
//! and the asking work is `featherplay_platform::instance`'s.
//!
//! A `featherplay://join/<code>` link (what Windows and Linux desktops start featherplay with
//! once the installer or the desktop file registered the scheme) is handed over the same way:
//! the running featherplay shows its window and looks the room up (`join_look`), and the
//! window asks "Join Ana's room?" before anything joins.
//!
//! One guard per home: a run with `FEATHERPLAY_HOME` set derives its names from that home,
//! so a dev build and the installed app don't stop each other, and tests don't meet the
//! user's app.

use std::time::{Duration, Instant};

use featherplay_controller::controller::{Action, TogetherAction};
use featherplay_integrations::together::RoomCode;
use featherplay_platform::instance;
pub use featherplay_platform::instance::{
    Claim, Guard, Running, claim, key, mutex_name, show_message,
};
pub use featherplay_platform::session_end::Ask;

/// How long a second launch keeps trying: the first may still be starting (its end-session
/// window not made yet) or closing (saving its session).
const HANDOFF: Duration = Duration::from_secs(10);
/// How long it waits for the first to let go between two asks.
const RETRY: Duration = Duration::from_millis(250);

/// The key for this run's environment.
pub fn key_here() -> String {
    key(std::env::var_os("FEATHERPLAY_HOME").as_deref())
}

/// Asks the featherplay of this key to show its window. True once one answered that it
/// did; false if none did (none is running, it is still starting, or it is closing).
pub fn ask_to_show(key: &str) -> bool {
    ask(key, Ask::Show)
}

/// Asks the featherplay of this key for `what`, as `ask_to_show` does.
pub fn ask(key: &str, what: Ask) -> bool {
    instance::ask(key, what).unwrap_or_else(|e| {
        log!("single instance: {e}");
        false
    })
}

/// The scheme a join link opens featherplay with, matched in any case as URL schemes are.
const SCHEME: &str = "featherplay:";

/// A launch for a `featherplay:` link (the installer's and the desktop file's registration):
/// the room to look up, or None for a link that isn't a strict join link, which is ignored.
/// Such a launch takes nothing else from its command line: Windows puts the link in quotes
/// (`"%1"`) without escaping a quote inside it, so a crafted link could add flags after
/// itself. None (not a link launch) when no argument is a link.
pub fn link_launch(args: &[String]) -> Option<Option<RoomCode>> {
    let link = args.iter().find(|a| is_link(a))?;
    Some(join_link(link))
}

/// Whether a command-line argument is a `featherplay:` link (a join link, or something that
/// only looks like one).
fn is_link(arg: &str) -> bool {
    arg.get(..SCHEME.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(SCHEME))
}

/// The room a `featherplay:` argument opens; None for anything but a strict join link, which
/// the launch then ignores (it is outside input: a web page can start the link).
fn join_link(arg: &str) -> Option<RoomCode> {
    RoomCode::from_app_link(arg)
}

/// What a join link asks of the controller, by its code's number (`Ask::Join`): a look-up,
/// never a join, so the window asks "Join Ana's room?" first. None for a number no code has.
pub fn join_look(code: u32) -> Option<Action> {
    RoomCode::from_number(code).map(|c| Action::Together(TogetherAction::Look(c.to_string())))
}

/// What `main` does after `start`.
pub enum Start {
    /// The first featherplay of this home: run, keeping the guard (if the mutex could be
    /// made at all) on the main thread until the end.
    Run(Option<Guard>),
    /// Another one showed its window: exit without creating anything.
    Exit,
}

/// Call on the main thread, first thing in a windowed run. Another featherplay of this home
/// is asked for `what` (its window; with `--quick-search`, the quick search box; with a join
/// link, the room's look-up). With none running, this one starts as usual.
pub fn start(what: Ask) -> Start {
    let key = key_here();
    let mut running = match claim(&mutex_name(&key)) {
        Ok(Claim::First(guard)) => return Start::Run(Some(guard)),
        Ok(Claim::Running(running)) => running,
        Err(e) => {
            log!("single instance: {e}; starting anyway");
            return Start::Run(None);
        }
    };
    let deadline = Instant::now() + HANDOFF;
    loop {
        if ask(&key, what) {
            log!("featherplay is already running; {}", answered(what));
            return Start::Exit;
        }
        // Starting (no window yet) or closing (it said no): if it ends, this run takes over.
        running = match running.wait(RETRY) {
            Ok(guard) => return Start::Run(Some(guard)),
            Err(running) => running,
        };
        if Instant::now() >= deadline {
            log!("featherplay is already running but didn't answer; not starting another");
            return Start::Exit;
        }
    }
}

/// What the running featherplay did for this launch, as the log says it.
fn answered(what: Ask) -> &'static str {
    match what {
        Ask::Show => "it showed its window",
        Ask::QuickSearch => "it opened the quick search",
        Ask::Join(_) => "it looked up the room",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop rig (`scripts/rig/desktop/app.sh`) reads this line from a second launch.
    #[test]
    fn a_plain_second_launch_logs_that_the_window_showed() {
        assert_eq!(answered(Ask::Show), "it showed its window");
    }

    /// A join link reaches the controller as a look-up whatever launch carried it, never as
    /// a join; anything else on the command line under the scheme is ignored.
    #[test]
    fn a_join_link_asks_to_look_the_room_up_and_nothing_else_does() {
        let link = "featherplay://join/abcd-2345";
        assert!(is_link(link) && is_link("FeatherPlay://join/x"));
        assert!(!is_link("--quick-search") && !is_link("featherplay"));
        let code = join_link(link).expect("a join link");
        let look = join_look(code.to_number());
        assert!(
            matches!(&look, Some(Action::Together(TogetherAction::Look(c))) if c == "ABCD-2345"),
            "{look:?}"
        );
        for ignored in [
            "featherplay://join/ABCD-2345\"",
            "featherplay://join/ABCD-2345?x=1",
            "featherplay://join/ABCD-2345/../../x",
            "featherplay://settings",
            "featherplay:",
        ] {
            assert_eq!(join_link(ignored), None, "{ignored}");
        }
        assert!(join_look(u32::MAX).is_none());
    }

    /// A link launch takes the link alone: flags a crafted link carried after its quote, or
    /// any other argument, are dropped; a launch without a link is parsed as usual.
    #[test]
    fn a_link_launch_takes_nothing_but_the_link() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let code = RoomCode::parse("ABCD-2345");
        // (case, arguments, the launch: None for no link, Some(None) for an ignored one)
        type Case<'a> = (&'a str, &'a [&'a str], Option<Option<RoomCode>>);
        let cases: [Case; 5] = [
            ("a plain launch", &[], None),
            ("other flags only", &["--quick-search", "--play", "x"], None),
            (
                "a join link",
                &["featherplay://join/ABCD-2345"],
                Some(code.clone()),
            ),
            (
                "flags injected after the link",
                &[
                    "featherplay://join/ABCD-2345",
                    "--snapshot",
                    "home",
                    "--out",
                    "x.png",
                ],
                Some(code),
            ),
            (
                "a link that isn't a join",
                &["--unregister", "featherplay://x"],
                Some(None),
            ),
        ];
        for (case, a, want) in cases {
            assert_eq!(link_launch(&args(a)), want, "{case}");
        }
    }
}
