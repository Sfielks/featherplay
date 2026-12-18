//! Listen together's window part (`ui/together.slint`): the title bar's room pill and its
//! details, the share sheet after Start a room, Join a room's box and the "Join Alex's room?"
//! confirm. The room is the controller's (`controller/together.rs`): this module sends it
//! `Action::Together` and fills `Together` from `UiEvent::Together` (the room as it is) and
//! `UiEvent::TogetherNotice` (its news, as toasts, the confirm or the Join box's error).
//!
//! Every join goes through the confirm: a code or link typed in the Join box and a
//! `featherplay://join/…` link handed over by the desktop are only looked up (`Look`), and
//! the controller's answer (`Ask`) opens the confirm. While it's open, further answers (a page
//! opening links in a loop) are dropped.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use featherplay_core::{tr, trn};
use featherplay_integrations::together::{Control, RoomSettings};
use featherplay_platform::tray::RoomMenu;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::Ctx;
use crate::controller::{
    Action, SitOut, TogetherAction, TogetherNotice, TogetherPhase, TogetherView,
};
use crate::pages::settings;
use crate::toast;
use crate::ui::{PlayOn, Player, RoomPerson, Together};

/// What friends read about the relay ("How it works").
const PRIVACY: &str = "https://github.com/candygoogy/featherplay/blob/main/docs/privacy.md";
/// How long the link's button reads "Copied".
const COPIED_FOR: Duration = Duration::from_secs(2);
/// The longest name the relay keeps.
const NAME_CHARS: usize = 24;

#[derive(Default)]
struct Shown {
    view: Option<TogetherView>,
    /// The code the confirm would join.
    asked: Option<String>,
    /// Join's box was cancelled while its code was being looked up: the answer, when it
    /// comes, opens no confirm and says no error. Only the latest lookup's answer ever
    /// comes (the controller drops an earlier one's), so this is about that one: a new
    /// lookup clears it.
    look_dropped: bool,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
    /// Puts "Copied" back to the link's label: one timer, so a second copy restarts it.
    static COPIED: slint::Timer = slint::Timer::default();
}

pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    let saved = settings::listen_together();
    t.set_available(!saved.relay.trim().is_empty());
    t.set_relay(if saved.relay == settings::LISTEN_TOGETHER_RELAY {
        SharedString::new()
    } else {
        saved.relay.as_str().into()
    });
    t.set_name_text(saved.name.as_str().into());
    t.set_saved_everyone(saved.everyone);
    t.set_saved_skip(saved.skip_unplayable);

    let c = ctx.clone();
    t.on_copy_link(move || copy_link(&c));
    let c = ctx.clone();
    t.on_pick_control(move |i| change(&c, |s| s.control = control(i)));
    let c = ctx.clone();
    t.on_set_skip(move |on| change(&c, |s| s.skip_unplayable = on));
    let c = ctx.clone();
    t.on_set_lock(move |on| change(&c, |s| s.locked = on));
    let c = ctx.clone();
    t.on_pick_saved_control(move |i| saved_change(&c, |s| s.control = control(i)));
    let c = ctx.clone();
    t.on_set_saved_skip(move |on| saved_change(&c, |s| s.skip_unplayable = on));
    let c = ctx.clone();
    t.on_remove(move |id| c.send(Action::Together(TogetherAction::Remove(id.into()))));
    let c = ctx.clone();
    t.on_leave(move || c.send(Action::Together(TogetherAction::Leave)));
    let c = ctx.clone();
    t.on_catch_up(move || c.send(Action::Together(TogetherAction::CatchUp)));
    let c = ctx.clone();
    t.on_rejoin(move || c.send(Action::Together(TogetherAction::Rejoin)));
    let c = ctx.clone();
    t.on_look(move |text| look(&c, &text));
    let c = ctx.clone();
    t.on_join_confirmed(move || join_confirmed(&c));
    let c = ctx.clone();
    t.on_cancel_join(move || {
        let Some(ui) = c.window() else { return };
        let t = ui.global::<Together>();
        let looking = t.get_join() == 1 && t.get_joining();
        SHOWN.with(|s| {
            let mut s = s.borrow_mut();
            s.asked = None;
            s.look_dropped = looking;
        });
        t.set_join(0);
        t.set_joining(false);
    });
    let c = ctx.clone();
    t.on_name_committed(move |name| name_committed(&c, &name));
    let c = ctx.clone();
    t.on_away_tick(move || away_tick(&c));
    let c = ctx.clone();
    t.on_sit_out_tick(move || sit_out_tick(&c));
    let c = ctx.clone();
    t.on_sit_out_why(move || {
        toast::show(
            &c,
            tr!("Not available in your country, and no other copy found."),
        );
    });
    t.on_how_it_works(|| {
        if let Err(e) = featherplay_platform::open::url(PRIVACY) {
            log!("listen together: opening {PRIVACY}: {e}");
        }
    });
}

fn control(i: i32) -> Control {
    if i == 1 {
        Control::Everyone
    } else {
        Control::Host
    }
}

/// Start a room, this PC its host: the share sheet opens at once, its link filled in as the
/// relay names the room.
pub fn start(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    if !t.get_available() {
        toast::show(ctx, tr!("Listen together isn't available right now"));
        return;
    }
    if !t.get_in_room() {
        ctx.send(Action::Together(TogetherAction::Start));
    }
    t.set_copied(false);
    t.set_share_open(true);
}

/// Join a room: its box, empty.
pub fn open_join(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    if !t.get_available() {
        toast::show(ctx, tr!("Listen together isn't available right now"));
        return;
    }
    if t.get_join() == 2 {
        return;
    }
    t.set_join_text(SharedString::new());
    t.set_join_error(SharedString::new());
    t.set_joining(false);
    t.set_join(1);
}

/// The song menu's Listen together…: the room's details while in one, else a room started.
pub fn from_song_menu(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    if t.get_in_room() {
        t.set_details_open(true);
    } else {
        start(ctx);
    }
}

/// The song menu's Play on…: the bar's popup, wherever its button is.
pub fn play_on_from_song_menu(ctx: &Ctx) {
    if let Some(ui) = ctx.window() {
        ui.global::<PlayOn>().set_open(true);
    }
}

/// Join's box: the code or link looked up; the confirm follows (`Ask`).
fn look(ctx: &Ctx, text: &str) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    t.set_join_error(SharedString::new());
    t.set_joining(true);
    SHOWN.with(|s| s.borrow_mut().look_dropped = false);
    ctx.send(Action::Together(TogetherAction::Look(
        text.trim().to_string(),
    )));
}

fn join_confirmed(ctx: &Ctx) {
    let code = SHOWN.with(|s| s.borrow_mut().asked.take());
    if let Some(ui) = ctx.window() {
        let t = ui.global::<Together>();
        t.set_join(0);
        t.set_joining(false);
    }
    if let Some(code) = code {
        ctx.send(Action::Together(TogetherAction::Join(code)));
    }
}

/// The name for rooms, cut to what the relay keeps, saved when it changed.
fn name_committed(ctx: &Ctx, name: &str) {
    let name = clip_name(name);
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    if t.get_name_text().as_str() != name {
        t.set_name_text(name.as_str().into());
    }
    if settings::listen_together().name != name {
        settings::set_listen_together_name(&name);
        ctx.send(Action::Together(TogetherAction::Name(name)));
    }
}

/// `name` trimmed and cut to `NAME_CHARS` characters.
fn clip_name(name: &str) -> String {
    name.trim()
        .chars()
        .take(NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// The host changes the room's settings (`edit`); saved as the defaults too.
fn change(ctx: &Ctx, edit: impl FnOnce(&mut RoomSettings)) {
    let Some(mut s) = SHOWN.with(|s| s.borrow().view.as_ref().map(|v| v.settings)) else {
        return;
    };
    edit(&mut s);
    send_settings(ctx, s);
}

/// Settings' defaults for the rooms this PC hosts (the room too while hosting one).
fn saved_change(ctx: &Ctx, edit: impl FnOnce(&mut RoomSettings)) {
    let hosting = SHOWN.with(|s| {
        s.borrow()
            .view
            .as_ref()
            .filter(|v| v.host)
            .map(|v| v.settings)
    });
    let saved = settings::listen_together();
    let mut s = hosting.unwrap_or(RoomSettings {
        control: control(i32::from(saved.everyone)),
        skip_unplayable: saved.skip_unplayable,
        locked: false,
    });
    edit(&mut s);
    send_settings(ctx, s);
}

fn send_settings(ctx: &Ctx, s: RoomSettings) {
    settings::set_listen_together_defaults(s.control == Control::Everyone, s.skip_unplayable);
    if let Some(ui) = ctx.window() {
        let t = ui.global::<Together>();
        t.set_saved_everyone(s.control == Control::Everyone);
        t.set_saved_skip(s.skip_unplayable);
    }
    ctx.send(Action::Together(TogetherAction::Settings(s)));
}

fn copy_link(ctx: &Ctx) {
    let Some(link) = SHOWN.with(|s| s.borrow().view.as_ref().and_then(|v| v.link.clone())) else {
        return;
    };
    let Some(ui) = ctx.window() else { return };
    ui.invoke_copy_text(link.into());
    ui.global::<Together>().set_copied(true);
    let weak = ui.as_weak();
    COPIED.with(|t| {
        t.start(slint::TimerMode::SingleShot, COPIED_FOR, move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<Together>().set_copied(false);
            }
        });
    });
}

/// The controller's room, or none: the pill, the details, the share sheet's link, the guest's
/// controls and line; a toast when the host went away.
pub fn apply(ctx: &Ctx, view: Option<TogetherView>) {
    let Some(view) = view else {
        SHOWN.with(|s| s.borrow_mut().view = None);
        COPIED.with(slint::Timer::stop);
        let Some(ui) = ctx.window() else { return };
        let t = ui.global::<Together>();
        t.set_in_room(false);
        t.set_host_away(false);
        t.set_phase(0);
        t.set_host(false);
        t.set_code(SharedString::new());
        t.set_link(SharedString::new());
        t.set_pill_label(SharedString::new());
        t.set_title(SharedString::new());
        t.set_summary(SharedString::new());
        t.set_copied(false);
        t.set_details_open(false);
        t.set_share_open(false);
        t.set_people(ModelRc::default());
        t.set_looking(false);
        t.set_sit_out_line(SharedString::new());
        t.set_sat_out(false);
        t.set_rejoin_counting(false);
        crate::shell::set_tray_menu(&ui.global::<Player>());
        return;
    };
    let was_host_away = SHOWN.with(|s| s.borrow().view.as_ref().is_some_and(|b| b.host_away));
    let Some(ui) = ctx.window() else {
        SHOWN.with(|s| s.borrow_mut().view = Some(view));
        return;
    };
    let t = ui.global::<Together>();
    let host_name = host_name(&view);
    if view.host_away && !was_host_away {
        toast::show(ctx, &tr!("Waiting for {} to come back…", host_name));
    }
    let now = Instant::now();
    let shown = texts(&view, host_name, now);
    t.set_in_room(true);
    t.set_host_away(view.host_away && still_to_come(view.host_due, now));
    t.set_phase(match view.phase {
        TogetherPhase::Connecting => 0,
        TogetherPhase::Open => 1,
        TogetherPhase::Reconnecting => 2,
        TogetherPhase::Lost => 3,
    });
    t.set_host(view.host);
    t.set_code(view.code.as_deref().unwrap_or_default().into());
    t.set_link(
        view.link
            .as_deref()
            .map(|l| l.trim_start_matches("https://"))
            .unwrap_or_default()
            .into(),
    );
    t.set_pill_label(shown.pill.into());
    t.set_title(shown.title.into());
    t.set_summary(shown.summary.into());
    t.set_everyone(view.settings.control == Control::Everyone);
    t.set_skip_unplayable(view.settings.skip_unplayable);
    t.set_locked(view.settings.locked);
    t.set_suggest_lock(view.suggest_lock);
    t.set_following(view.following);
    t.set_looking(view.sitting_out == Some(SitOut::Looking));
    t.set_sit_out_line(shown.sit_out.into());
    t.set_sat_out(view.sitting_out == Some(SitOut::NoCopy));
    t.set_rejoin_counting(
        view.sitting_out == Some(SitOut::NoCopy) && still_to_come(view.rejoin_due, now),
    );
    let people: Vec<RoomPerson> = view
        .members
        .iter()
        .map(|m| {
            let you = view.you.as_deref() == Some(m.id.as_str());
            RoomPerson {
                id: m.id.as_str().into(),
                name: m.name.as_str().into(),
                initial: initial(&m.name).into(),
                tone: tone(&m.id),
                tag: match (you, m.host) {
                    (true, true) => tr!("You, host"),
                    (false, true) => tr!("Host"),
                    (true, false) => tr!("You"),
                    (false, false) => "",
                }
                .into(),
                line: if view.host && view.cant_hear.contains(&m.id) {
                    tr!("Can't hear this song in their country. Back at the next one.").into()
                } else {
                    SharedString::new()
                },
                removable: !m.host && !you,
            }
        })
        .collect();
    t.set_people(ModelRc::new(VecModel::from(people)));
    SHOWN.with(|s| s.borrow_mut().view = Some(view));
    crate::shell::set_tray_menu(&ui.global::<Player>());
}

/// The tray menu's room entry: End the room or Leave the room while in one, so a window
/// closed to the tray still says the room goes on.
pub fn tray_room() -> Option<RoomMenu> {
    SHOWN.with(|s| s.borrow().view.as_ref().map(|v| RoomMenu { host: v.host }))
}

/// A countdown's moment, not reached yet: its timer runs until then.
fn still_to_come(due: Option<Instant>, now: Instant) -> bool {
    due.is_some_and(|d| d > now)
}

/// Once a second while the details show the host away: the wait counted down, its timer
/// stopped at 0:00 (the relay's next word, or the room's end, comes as a new view).
fn away_tick(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let now = Instant::now();
    let summary = SHOWN.with(|s| {
        let shown = s.borrow();
        let view = shown.view.as_ref()?;
        Some((
            summary_text(view, host_name(view), now),
            still_to_come(view.host_due, now),
        ))
    });
    if let Some((summary, counting)) = summary {
        let t = ui.global::<Together>();
        t.set_summary(summary.into());
        t.set_host_away(t.get_host_away() && counting);
    }
}

/// Once a second while a guest sits a song out with the host's song end known: the line's
/// "in 2:31" counted down, its timer stopped at 0:00 (a host gone quiet).
fn sit_out_tick(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let now = Instant::now();
    let line = SHOWN.with(|s| {
        let shown = s.borrow();
        let view = shown.view.as_ref()?;
        Some((sit_out_text(view, now), still_to_come(view.rejoin_due, now)))
    });
    if let Some((line, counting)) = line {
        let t = ui.global::<Together>();
        t.set_sit_out_line(line.into());
        t.set_rejoin_counting(t.get_rejoin_counting() && counting);
    }
}

/// The host's name as the room shows it ("Host" until the relay says).
fn host_name(view: &TogetherView) -> &str {
    view.members
        .iter()
        .find(|m| m.host)
        .map_or_else(|| tr!("Host"), |m| m.name.as_str())
}

/// A name's first word ("Alexandria" of "Alexandria Wolfensteiner").
fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// A name's first letter, for its avatar.
fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

/// A member's colour: the same for the same id in every app in the room.
fn tone(id: &str) -> i32 {
    let sum = id
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    (sum % 6) as i32
}

/// The words the pill and the details show.
struct Texts {
    pill: String,
    title: String,
    summary: String,
    /// A guest sitting the song out: the line under Now playing's title.
    sit_out: String,
}

/// The words at `now` (the host's wait is counted down to it).
fn texts(view: &TogetherView, host: &str, now: Instant) -> Texts {
    let n = view.members.len().max(1);
    let pill = match view.phase {
        TogetherPhase::Connecting => tr!("Connecting…").to_string(),
        TogetherPhase::Reconnecting => tr!("Reconnecting…").to_string(),
        TogetherPhase::Lost => tr!("Lost the room").to_string(),
        TogetherPhase::Open if view.host && n == 1 => tr!("Room open").to_string(),
        TogetherPhase::Open if view.host => trn!("{n} listening" | "{n} listening" % n),
        TogetherPhase::Open if view.catching_up => tr!("Catching up…").to_string(),
        TogetherPhase::Open => tr!("With {}", host),
    };
    let title = if view.host {
        tr!("Your room").to_string()
    } else {
        tr!("{}'s room", host)
    };
    Texts {
        pill,
        title,
        summary: summary_text(view, host, now),
        sit_out: sit_out_text(view, now),
    }
}

fn summary_text(view: &TogetherView, host: &str, now: Instant) -> String {
    // A lost room plays alone: who controls it no longer says anything (a guest has every
    // control back), the lost room's own words do.
    if view.phase == TogetherPhase::Lost {
        return tr!("Lost the room. Your music keeps playing.").to_string();
    }
    if view.host_away {
        return match view.host_due {
            Some(due) => tr!(
                "Waiting for {} to come back… {}",
                host,
                minutes(due.saturating_duration_since(now))
            ),
            None => tr!("Waiting for {} to come back…", host),
        };
    }
    let n = view.members.len().max(1);
    let who = match (view.settings.control, view.host) {
        (Control::Everyone, _) => tr!("Everyone can pause and skip").to_string(),
        (Control::Host, true) => tr!("Only you can pause and skip").to_string(),
        (Control::Host, false) => tr!("Only {} can pause and skip", first_name(host)),
    };
    trn!("{n} listening · {}" | "{n} listening · {}" % n, who)
}

fn sit_out_text(view: &TogetherView, now: Instant) -> String {
    match (&view.sitting_out, view.rejoin_due) {
        (Some(SitOut::Looking), _) => {
            tr!("Not available in your country. Looking for another copy…").to_string()
        }
        (Some(SitOut::NoCopy), Some(due)) => tr!(
            "You'll rejoin at the next song, in {}.",
            minutes(due.saturating_duration_since(now))
        ),
        (Some(SitOut::NoCopy), None) => tr!("You'll rejoin at the next song.").to_string(),
        (None, _) => String::new(),
    }
}

/// A wait as "1:52" (whole seconds, rounded up, so it reads 0:00 only at its end).
fn minutes(left: Duration) -> String {
    let secs = left.as_millis().div_ceil(1000);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The room's news: the confirm, the Join box's error, or a toast.
pub fn notice(ctx: &Ctx, notice: TogetherNotice) {
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    // The answer to a look cancelled with Join's box: dropped.
    if matches!(
        notice,
        TogetherNotice::Ask(_)
            | TogetherNotice::Unavailable
            | TogetherNotice::NoRoom
            | TogetherNotice::Full
            | TogetherNotice::Locked
            | TogetherNotice::Removed
            | TogetherNotice::RateLimited
            | TogetherNotice::Update
    ) && SHOWN.with(|s| std::mem::take(&mut s.borrow_mut().look_dropped))
    {
        return;
    }
    let joining = t.get_join() == 1;
    let refused = |text: &str| {
        t.set_joining(false);
        if joining {
            t.set_join_error(text.into());
        } else {
            t.set_share_open(false);
            toast::show(ctx, text);
        }
    };
    match notice {
        TogetherNotice::Ask(peek) => {
            // One question at a time: a second link while it's open is dropped.
            if t.get_join() == 2 {
                return;
            }
            if peek.locked {
                return refused(tr!("That room is locked."));
            }
            let title = match &peek.host {
                Some(host) => tr!("Join {}'s room?", host),
                None => tr!("Join room {}?", peek.code),
            };
            let detail = match peek.members {
                0 | 1 => tr!("You'll hear what they play, at the same moment.").to_string(),
                n => trn!(
                    "{n} listening. You'll hear what they play, at the same moment."
                        | "{n} listening. You'll hear what they play, at the same moment." % n
                ),
            };
            SHOWN.with(|s| s.borrow_mut().asked = Some(peek.code.clone()));
            t.set_ask_title(title.into());
            t.set_ask_detail(detail.into());
            t.set_joining(false);
            t.set_join(2);
        }
        TogetherNotice::Unavailable => refused(tr!("Listen together isn't available right now")),
        TogetherNotice::NoRoom => refused(tr!(
            "No room with that code. Check it with your friend, or ask for the link."
        )),
        TogetherNotice::Full => refused(tr!("That room is full.")),
        TogetherNotice::Locked => refused(tr!("That room is locked.")),
        TogetherNotice::Removed => refused(tr!("The host removed you from this room.")),
        TogetherNotice::RateLimited => refused(tr!("Too many tries. Wait a minute and try again.")),
        TogetherNotice::Update => refused(tr!("Listen together needs a newer featherplay.")),
        TogetherNotice::Joined(name) => toast::show(ctx, &tr!("{} joined", name)),
        TogetherNotice::HostPaused(host) => toast::show(ctx, &tr!("{} paused the room.", host)),
        TogetherNotice::PausedForYou => toast::show_with(
            ctx,
            tr!("Paused for you. The room plays on."),
            tr!("Catch up"),
            |c| c.send(Action::Together(TogetherAction::CatchUp)),
        ),
        TogetherNotice::OtherCopy => toast::show(ctx, tr!("Playing another copy of this song")),
        TogetherNotice::Ended { reason, host } => {
            let text = match reason.as_str() {
                "removed" => tr!("The host removed you from this room.").to_string(),
                "idle" => tr!("The room ended. The music keeps playing here.").to_string(),
                _ => tr!("{} ended the room. The music keeps playing here.", host),
            };
            toast::show(ctx, &text);
        }
        // Ended while this featherplay couldn't reach it: who ended it, or why, isn't known.
        TogetherNotice::Gone => {
            toast::show(ctx, tr!("The room ended. The music keeps playing here."));
        }
        TogetherNotice::Lost => toast::show_with(
            ctx,
            tr!("Lost the room. Your music keeps playing."),
            tr!("Rejoin"),
            |c| c.send(Action::Together(TogetherAction::Rejoin)),
        ),
        TogetherNotice::HostControls => {
            let host = SHOWN.with(|s| s.borrow().view.as_ref().map(|v| host_name(v).to_string()));
            let host = host.unwrap_or_else(|| tr!("Host").to_string());
            toast::show(ctx, &tr!("Only {} can pause and skip", host));
        }
    }
}

/// `--snapshot`: Listen together's screens (`listen-<which>` in `snapshot/table.rs`): the
/// share sheet of a room just opened, Join's box with a code typed, the confirm, the host's
/// details with a guest who can't hear the song, a guest sitting a song out (Now playing),
/// the room lost (its toast with Rejoin), and a guest of a host with a 24-character name.
pub fn snapshot(ctx: &Rc<Ctx>, which: &str) {
    use featherplay_integrations::together::Member;
    let Some(ui) = ctx.window() else { return };
    let t = ui.global::<Together>();
    let member = |id: &str, name: &str, host: bool| Member {
        id: id.into(),
        name: name.into(),
        host,
    };
    let mut view = TogetherView {
        phase: TogetherPhase::Open,
        code: Some("ABCD-2345".into()),
        link: Some("https://featherplay.candygoogy.dev/join/ABCD-2345".into()),
        host: true,
        you: Some("m1".into()),
        members: vec![member("m1", "Tess", true)],
        settings: RoomSettings::default(),
        host_away: false,
        host_due: None,
        following: true,
        catching_up: false,
        sitting_out: None,
        other_copy: false,
        cant_hear: Vec::new(),
        suggest_lock: false,
        rejoin_due: None,
    };
    let guests = |host: &str| {
        vec![
            member("m1", host, true),
            member("m2", "Tess", false),
            member("m3", "Sam", false),
        ]
    };
    t.set_name_text("Tess".into());
    match which {
        "share" => {
            apply(ctx, Some(view));
            t.set_share_open(true);
        }
        "join" | "confirm" => {
            t.set_name_text(SharedString::new());
            open_join(ctx);
            t.set_join_text("ABCD-2345".into());
            if which == "confirm" {
                ask_for_snapshot(ctx, "Alex", 3);
            }
        }
        "details" => {
            view.members = vec![
                member("m1", "Tess", true),
                member("m2", "Sam", false),
                member("m3", "Guest 3", false),
            ];
            view.cant_hear = vec!["m2".into()];
            apply(ctx, Some(view));
            t.set_details_open(true);
        }
        "guest" | "lost" | "long" => {
            view.host = false;
            view.you = Some("m2".into());
            view.members = guests(if which == "long" {
                "Alexandria Wolfensteiner"
            } else {
                "Alex"
            });
            if which == "guest" {
                view.sitting_out = Some(SitOut::NoCopy);
                // The board's "in 2:31".
                view.rejoin_due = Some(Instant::now() + Duration::from_secs(151));
            }
            if which == "lost" {
                view.phase = TogetherPhase::Lost;
            }
            apply(ctx, Some(view));
            match which {
                "lost" => notice(ctx, TogetherNotice::Lost),
                "long" => t.set_details_open(true),
                _ => {}
            }
        }
        _ => {}
    }
}

/// `--snapshot`: the confirm for `host`'s room of `members`.
fn ask_for_snapshot(ctx: &Rc<Ctx>, host: &str, members: u32) {
    let peek = featherplay_integrations::together::socket::Peek {
        code: "ABCD-2345".into(),
        host: Some(host.into()),
        members,
        locked: false,
    };
    notice(ctx, TogetherNotice::Ask(peek));
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::time::Instant;

    use featherplay_integrations::together::{Member, RoomSettings};

    use super::{TogetherPhase, TogetherView, clip_name, initial, minutes, summary_text};

    #[test]
    fn the_hosts_wait_counts_down_in_minutes_and_seconds() {
        assert_eq!(minutes(Duration::from_secs(120)), "2:00");
        assert_eq!(minutes(Duration::from_millis(151_200)), "2:32");
        assert_eq!(minutes(Duration::from_millis(400)), "0:01");
        assert_eq!(minutes(Duration::ZERO), "0:00");
    }

    #[test]
    fn a_name_is_trimmed_and_cut_to_what_the_relay_keeps() {
        assert_eq!(clip_name("  Tess  "), "Tess");
        assert_eq!(
            clip_name("Alexandria Wolfensteiner!!"),
            "Alexandria Wolfensteiner"
        );
        assert_eq!(clip_name("ÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉ").chars().count(), 24);
    }

    #[test]
    fn an_avatar_shows_the_first_letter_or_digit() {
        assert_eq!(initial("sam"), "S");
        assert_eq!(initial("  ✨ émile"), "É");
        assert_eq!(initial("✨"), "?");
    }

    /// A lost room's details say it's lost, not who could pause and skip in it (its guest has
    /// every control back).
    #[test]
    fn a_lost_rooms_details_say_so_instead_of_who_controls() {
        let member = |id: &str, name: &str, host: bool| Member {
            id: id.into(),
            name: name.into(),
            host,
        };
        let mut view = TogetherView {
            phase: TogetherPhase::Open,
            code: Some("ABCD-2345".into()),
            link: None,
            host: false,
            you: Some("m2".into()),
            members: vec![member("m1", "Alex", true), member("m2", "Ana", false)],
            settings: RoomSettings::default(),
            host_away: false,
            host_due: None,
            following: true,
            catching_up: false,
            sitting_out: None,
            other_copy: false,
            cant_hear: Vec::new(),
            suggest_lock: false,
            rejoin_due: None,
        };
        let now = Instant::now();
        assert_eq!(
            summary_text(&view, "Alex", now),
            "2 listening · Only Alex can pause and skip"
        );
        view.phase = TogetherPhase::Lost;
        assert_eq!(
            summary_text(&view, "Alex", now),
            "Lost the room. Your music keeps playing."
        );
    }
}
