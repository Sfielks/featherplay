//! One controller import at a time. Stop is a request, so removal must
//! wait for Done or Failed, including after a ListenBrainz disconnect.
use featherplay_controller::controller::{
    AccountEvent, Action, ListenBrainzStatus, PastListens, UiEvent,
};
#[cfg(not(feature = "probe"))]
use featherplay_controller::{
    controller::{AccountAction, Change},
    stats, task,
};
use featherplay_core::{tr, trn};
use rune::{El, col, el, row};

use super::{count, date, enter, reset};
use crate::ui::{body, button, muted, section};
use crate::{Page, State};

#[derive(Default)]
pub(super) struct Past {
    connection: Option<ListenBrainzStatus>,
    revision: u64,
    saved: Option<(u32, Option<i64>)>,
    import: Option<Progress>,
    failed: bool,
    pub(super) confirm: bool,
    pub(super) removing: bool,
}

#[derive(Default)]
struct Progress {
    counts: Option<(u32, Option<u32>)>,
    stopping: bool,
}

impl Past {
    /// Only a terminal event releases the import lock. Late progress cannot
    /// restart a stopped job or replace an earlier failure.
    fn finished(&mut self, news: &PastListens) -> bool {
        let Some(job) = &mut self.import else {
            return false;
        };
        match *news {
            PastListens::Going(n, total) => {
                if !job.stopping {
                    job.counts = Some((n, total));
                }
                false
            }
            PastListens::Done(_) | PastListens::Failed => {
                self.failed = !job.stopping && matches!(news, PastListens::Failed);
                self.import = None;
                true
            }
        }
    }

    fn can_start(&self) -> bool {
        !cfg!(feature = "probe")
            && self.connection == Some(ListenBrainzStatus::SignedIn)
            && self.import.is_none()
            && !self.removing
            && matches!(self.saved, Some((0, _)))
    }

    fn line(&self) -> String {
        if let Some(job) = &self.import {
            if job.stopping {
                return tr!("Stopping…").into();
            }
            return match job.counts {
                None => tr!("Asking ListenBrainz…").into(),
                Some((n, Some(total))) => tr!("Bringing in… {} of {}", count(n), count(total)),
                Some((n, None)) => tr!("Bringing in… {}", count(n)),
            };
        }
        match self.saved {
            Some((n, Some(last))) if n > 0 => trn!(
                "{} listen brought in, the latest from {}."
                | "{} listens brought in, the latest from {}." % n,
                count(n), date(last.div_euclid(86_400))),
            None => tr!("Loading").into(),
            _ if self.connection == Some(ListenBrainzStatus::SignedIn) => tr!("Bring in your ListenBrainz listens from before featherplay.").into(),
            _ => tr!("Connect ListenBrainz under Services to bring in your listens from before featherplay.").into(),
        }
    }
}

/// The controller checks both scrobblers in response to LastfmStatus.
/// The user may visit an empty Stats page before opening Services.
#[cfg(not(feature = "probe"))]
pub(super) fn check_connection(s: &mut State) {
    if s.stats.past.connection.is_none() {
        s.send(Action::Account(AccountAction::LastfmStatus));
    }
}

/// Also builds the index used by song menus and artist and album pages.
pub(crate) fn warm(s: &mut State) {
    if !s.settings.keep_listening_stats || s.stats.past.removing || s.stats.past.import.is_some() {
        return;
    }
    #[cfg(feature = "probe")]
    {
        s.stats.past.saved = Some((0, None));
    }
    #[cfg(not(feature = "probe"))]
    {
        let past = &mut s.stats.past;
        past.revision = past.revision.wrapping_add(1);
        let revision = past.revision;
        let post = s.post();
        task::blocking_detached(&s.transport.runtime, move || {
            let saved = stats::brought_in(&super::directory());
            post.send(move |s: &mut State| {
                if s.stats.past.revision == revision && s.settings.keep_listening_stats {
                    s.stats.past.saved = Some(saved);
                }
            });
        });
    }
}

fn refresh(s: &mut State) {
    s.stats.past.saved = None;
    warm(s);
    if s.library() == Page::Stats && s.settings.keep_listening_stats {
        enter(s);
    }
}

pub(crate) fn event(s: &mut State, event: &UiEvent) {
    let past = &mut s.stats.past;
    match event {
        UiEvent::AccountNotice(AccountEvent::ListenBrainz(status, _)) => {
            past.connection = Some(*status);
            if *status != ListenBrainzStatus::SignedIn {
                stop(s);
            }
        }
        // Stop and failure can both leave a useful partial import.
        UiEvent::PastListens(news) if past.finished(news) => refresh(s),
        _ => {}
    }
}

fn start(s: &mut State) {
    if s.settings.keep_listening_stats
        && s.stats.past.can_start()
        && s.send(Action::PastListens(true))
    {
        let past = &mut s.stats.past;
        past.revision = past.revision.wrapping_add(1);
        past.confirm = false;
        past.failed = false;
        past.import = Some(Progress::default());
    }
}

fn stop(s: &mut State) {
    if let Some(job) = &mut s.stats.past.import
        && !job.stopping
    {
        job.stopping = true;
        s.send(Action::PastListens(false));
    }
}

fn toggle(s: &mut State) {
    let on = !s.settings.keep_listening_stats;
    #[cfg(not(feature = "probe"))]
    if !s.send(Action::Account(AccountAction::Set(
        Change::KeepListeningStats(on),
    ))) {
        return;
    }
    s.settings.keep_listening_stats = on;
    reset(s);
    if on {
        warm(s);
    } else {
        stop(s);
        s.stats.past.saved = None;
        s.stats.past.failed = false;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Remove {
    Imported,
    All,
}

fn remove(s: &mut State, what: Remove) {
    let past = &mut s.stats.past;
    if s.page != Page::Settings || past.removing || past.import.is_some() {
        return;
    }
    match what {
        Remove::All if !past.confirm => return,
        Remove::Imported if !matches!(past.saved, Some((1.., _))) => return,
        _ => {}
    }
    past.removing = true;
    past.revision = past.revision.wrapping_add(1);
    past.failed = false;
    reset(s);
    #[cfg(feature = "probe")]
    {
        s.stats.cleared = true;
        removed(s, what, true);
    }
    #[cfg(not(feature = "probe"))]
    {
        let post = s.post();
        // Queue the clear behind any plays already waiting to be written.
        task::blocking_detached(&s.transport.runtime, move || {
            task::write_in_order(move || {
                let dir = super::directory();
                let result = match what {
                    Remove::All => stats::remove(&dir, None),
                    Remove::Imported => stats::remove(&dir, Some(&|r| r.src.is_some())),
                };
                post.send(move |s: &mut State| removed(s, what, result.is_ok()));
            });
        });
    }
}

fn removed(s: &mut State, what: Remove, ok: bool) {
    s.stats.past.removing = false;
    match (what, ok) {
        (Remove::All, true) => {
            s.stats.ask = Default::default();
            s.notice(tr!("Listening stats cleared"));
        }
        (Remove::All, false) => s.notice(tr!("The listening stats couldn't be cleared")),
        (Remove::Imported, false) => s.notice(tr!("The listens couldn't be taken out")),
        (Remove::Imported, true) => {}
    }
    refresh(s);
}

pub(super) fn past_controls(s: &State, empty: bool) -> El {
    let t = &s.theme;
    let past = &s.stats.past;
    let mut group = col().gap(6.);
    if !empty || past.import.is_some() {
        group = group.child(muted(t, &past.line()).max_lines(0).wrap_anywhere());
    }
    if past.failed {
        group = group.child(
            body(
                t,
                tr!("The listens couldn't be brought in. Try again later."),
            )
            .max_lines(0)
            .wrap_anywhere(),
        );
    }
    if let Some(job) = &past.import {
        if let Some((n, Some(total))) = job.counts
            && total > 0
        {
            let fraction = (n as f32 / total as f32).min(1.);
            group = group.child(
                el().max_w(300.)
                    .h(3.)
                    .fill(t.border)
                    .role("progressbar")
                    .label(format!("{:.0}%", fraction * 100.))
                    .child(el().w_frac(fraction).h(3.).fill(t.accent)),
            );
        }
        if !job.stopping {
            group = group.child(
                button(t, "stats-stop", tr!("Stop"), false)
                    .self_start()
                    .on_press(|s: &mut State| stop(s)),
            );
        }
    } else if past.can_start() {
        let label = if empty {
            tr!("Bring in past listens from ListenBrainz")
        } else {
            tr!("Bring in")
        };
        group = group.child(
            button(t, "stats-import", label, false)
                .self_start()
                .max_w_frac(1.)
                .on_press(|s: &mut State| start(s)),
        );
    } else if !empty && !past.removing && matches!(past.saved, Some((1.., _))) {
        group = group.child(
            button(t, "stats-remove", tr!("Take them out"), false)
                .self_start()
                .on_press(|s: &mut State| remove(s, Remove::Imported)),
        );
    }
    group
}

pub(crate) fn settings(s: &State, width: f32) -> El {
    let t = &s.theme;
    let on = s.settings.keep_listening_stats;
    let past = &s.stats.past;
    let detail = tr!(
        "Stats in the sidebar, and play counts on artist and album pages and the song menu. Kept on this PC; nothing is sent. Off: they're hidden, and nothing new is recorded."
    );
    let label = tr!("Listening stats");
    let mut group = col()
        .gap(10.)
        .key("stats-controls")
        .on_unmount(|s: &mut State, tx| {
            s.stats.past.confirm = false;
            tx.live_only();
        })
        .child(section(t, tr!("Stats")))
        .child(
            row()
                .center_y()
                .justify_between()
                .gap(8.)
                .child(body(t, label).grow(1.).max_lines(0).wrap_anywhere())
                .child(
                    button(
                        t,
                        "stats-enabled",
                        if on { tr!("On") } else { tr!("Off") },
                        on,
                    )
                    .min_w(66.)
                    .role("switch")
                    .checked(on)
                    .label(label)
                    .on_press(|s: &mut State| toggle(s)),
                ),
        )
        .child(
            muted(t, detail)
                .max_lines(0)
                .wrap_anywhere()
                .max_w(width.min(620.)),
        );
    if on {
        group = group
            .child(body(t, tr!("Past listens")))
            .child(past_controls(s, false));
    }
    if past.removing || past.import.is_some() {
        return group;
    }
    group = group.child(body(t, tr!("Clear listening stats")));
    if past.confirm {
        group
            .child(
                muted(
                    t,
                    tr!("Clear every play kept on this PC? This can't be undone."),
                )
                .max_lines(0)
                .wrap_anywhere(),
            )
            .child(
                row()
                    .gap(8.)
                    .child(
                        button(t, "stats-cancel", tr!("Cancel"), false)
                            .on_press(|s: &mut State| s.stats.past.confirm = false),
                    )
                    .child(
                        button(t, "stats-confirm", tr!("Clear"), true)
                            .on_press(|s: &mut State| remove(s, Remove::All)),
                    ),
            )
    } else {
        group.child(muted(t, tr!("Removes every play kept on this PC. Scrobbles you sent stay where they are.")).max_lines(0).wrap_anywhere())
            .child(button(t, "stats-clear", tr!("Clear…"), false).self_start()
                .on_press(|s: &mut State| s.stats.past.confirm = true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_keeps_the_import_locked_until_the_controller_finishes() {
        let mut past = Past {
            import: Some(Progress {
                stopping: true,
                counts: None,
            }),
            ..Past::default()
        };
        let progress = PastListens::Going(20, Some(40));
        assert!(!past.finished(&progress));
        assert!(
            past.import
                .as_ref()
                .is_some_and(|job| job.stopping && job.counts.is_none())
        );
        assert!(past.finished(&PastListens::Done(20)));
        assert!(!past.finished(&progress));
        assert!(!past.finished(&PastListens::Failed));
        assert!(past.import.is_none());
        assert!(!past.failed);
    }
}
