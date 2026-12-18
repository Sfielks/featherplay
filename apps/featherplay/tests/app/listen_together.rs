//! Listen together's window part on the offscreen platform (no window is shown, no relay is
//! reached: the scene keeps the actions): Start a room opens the share sheet; Join a room looks
//! the code up and joins only from the confirm, which ignores a second link while open; the
//! pill opens the room's details, where the host picks who controls, removes someone and
//! locks the room; a guest of a room only the host controls has no Previous or Next, but has
//! them back once the room is lost, whose details then say so; while the host is away, the
//! details count its wait down; a guest sitting a song out is told when they rejoin, and why
//! in a toast; a following guest's Up next has Save but no Clear; in a room, the tray menu
//! offers to end or leave it. The pill shows left of the window buttons in every layout, over
//! Up next, and on Now playing too with the window's own title bar.

use featherplay::controller::{
    Action, SitOut, TogetherAction, TogetherNotice, TogetherPhase, TogetherView, UiEvent,
};
use featherplay::snapshot::Scene;
use featherplay::ui::{PlayOn, Toast, Together};
use featherplay::{app, shell, together};
use featherplay_integrations::together::socket::Peek;
use featherplay_integrations::together::{Control, Member, RoomSettings};
use featherplay_platform::tray::{RoomMenu, TrayChoice};
use slint::{ComponentHandle, LogicalPosition};

use crate::support::{self, label};

/// The centre of the visible element named `name`, the lowest one if several are.
fn centre(scene: &Scene, name: &str) -> Option<LogicalPosition> {
    label::rects(scene, name)
        .iter()
        .map(|r| LogicalPosition::new(r.origin.x + r.width() / 2.0, r.origin.y + r.height() / 2.0))
        .reduce(|low, c| if c.y > low.y { c } else { low })
}

fn click(scene: &Scene, name: &str) {
    let at = centre(scene, name).unwrap_or_else(|| panic!("no {name:?} to press"));
    support::click(scene, at);
    scene.settle();
}

fn playing() -> Scene {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.settle();
    scene
}

fn member(id: &str, name: &str, host: bool) -> Member {
    Member {
        id: id.into(),
        name: name.into(),
        host,
    }
}

/// A room open with `members`, this PC `you`.
fn room(host: bool, you: &str, members: Vec<Member>, control: Control) -> TogetherView {
    TogetherView {
        phase: TogetherPhase::Open,
        code: Some("ABCD-2345".into()),
        link: Some("https://featherplay.candygoogy.dev/join/ABCD-2345".into()),
        host,
        you: Some(you.into()),
        members,
        settings: RoomSettings {
            control,
            ..RoomSettings::default()
        },
        host_away: false,
        host_due: None,
        following: true,
        catching_up: false,
        sitting_out: None,
        other_copy: false,
        cant_hear: Vec::new(),
        suggest_lock: false,
        rejoin_due: None,
    }
}

fn show(scene: &Scene, view: TogetherView) {
    app::on_event(UiEvent::Together(Some(Box::new(view))));
    scene.settle();
}

fn ask(host: &str) -> UiEvent {
    UiEvent::TogetherNotice(TogetherNotice::Ask(Peek {
        code: "ABCD-2345".into(),
        host: Some(host.into()),
        members: 2,
        locked: false,
    }))
}

#[test]
fn the_room_sheets_start_from_the_saved_name_and_room_settings() {
    // A home of this process's own, with a name and room defaults saved by an earlier run.
    let home = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("together-saved-{}", std::process::id()));
    std::fs::create_dir_all(home.join("config")).expect("config dir");
    std::fs::write(
        home.join("config/settings.toml"),
        "listen_together_name = \"Alex\"\nlisten_together_everyone = true\n\
         listen_together_skip_unplayable = true\n",
    )
    .expect("settings");
    // SAFETY: set before the scene starts any other thread.
    unsafe { std::env::set_var("FEATHERPLAY_HOME", &home) };

    let scene = playing();
    let together = scene.ui.global::<Together>();
    assert_eq!(
        together.get_name_text(),
        "Alex",
        "the saved name isn't in the field"
    );
    assert!(together.get_saved_everyone(), "the saved Everyone was lost");
    assert!(together.get_saved_skip(), "the saved skip was lost");
}

#[test]
fn start_a_room_opens_the_share_sheet_with_the_link_once_the_room_has_one() {
    let scene = playing();
    scene.take_actions();
    click(&scene, "Play on");
    click(&scene, "Start a room");
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Start))),
        "{sent:?}"
    );
    let together = scene.ui.global::<Together>();
    assert!(together.get_share_open(), "no share sheet");

    show(
        &scene,
        room(true, "m1", vec![member("m1", "Tess", true)], Control::Host),
    );
    assert!(
        centre(&scene, "ABCD-2345").is_some(),
        "the code isn't shown"
    );
    click(&scene, "Everyone");
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(|a| matches!(
            a,
            Action::Together(TogetherAction::Settings(s)) if s.control == Control::Everyone
        )),
        "{sent:?}"
    );
    click(&scene, "Done");
    assert!(!together.get_share_open());
    // The pill stays, on every page.
    assert_eq!(together.get_pill_label().as_str(), "Room open");
    assert!(centre(&scene, "Listen together").is_some(), "no pill");
}

#[test]
fn a_join_goes_through_the_confirm_which_ignores_a_second_link() {
    let scene = playing();
    click(&scene, "Play on");
    click(&scene, "Join a room");
    let together = scene.ui.global::<Together>();
    assert_eq!(together.get_join(), 1, "no Join box");
    together.set_join_text("featherplay.candygoogy.dev/join/ABCD-2345".into());
    scene.settle();
    scene.take_actions();
    click(&scene, "Join");
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Look(_)))),
        "{sent:?}"
    );
    assert!(
        !sent
            .iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Join(_)))),
        "joined without asking: {sent:?}"
    );

    app::on_event(ask("Alex"));
    scene.settle();
    assert_eq!(together.get_join(), 2, "no confirm");
    assert_eq!(together.get_ask_title().as_str(), "Join Alex's room?");
    // A page opening links again while the question is open: dropped.
    app::on_event(ask("Mallory"));
    scene.settle();
    assert_eq!(together.get_ask_title().as_str(), "Join Alex's room?");

    click(&scene, "Join");
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Join(c)) if c == "ABCD-2345")),
        "{sent:?}"
    );
    assert_eq!(together.get_join(), 0);
}

#[test]
fn a_join_cancelled_while_its_code_is_looked_up_opens_no_confirm() {
    let scene = playing();
    let together = scene.ui.global::<Together>();
    let look = |scene: &Scene| {
        click(scene, "Play on");
        click(scene, "Join a room");
        together.set_join_text("ABCD-2345".into());
        scene.settle();
        click(scene, "Join");
    };
    look(&scene);
    assert!(together.get_joining(), "not looking the code up");
    click(&scene, "Cancel");
    assert_eq!(together.get_join(), 0);
    // The relay's answer comes after the box closed: no question pops up.
    app::on_event(ask("Alex"));
    scene.settle();
    assert_eq!(together.get_join(), 0, "the cancelled join asked anyway");

    // The next look is answered as usual.
    look(&scene);
    app::on_event(ask("Alex"));
    scene.settle();
    assert_eq!(together.get_join(), 2, "no confirm");
}

#[test]
fn a_wrong_code_says_so_in_the_join_box() {
    let scene = playing();
    click(&scene, "Play on");
    click(&scene, "Join a room");
    app::on_event(UiEvent::TogetherNotice(TogetherNotice::NoRoom));
    scene.settle();
    let together = scene.ui.global::<Together>();
    assert_eq!(together.get_join(), 1);
    assert!(
        together
            .get_join_error()
            .starts_with("No room with that code"),
        "{}",
        together.get_join_error()
    );
}

#[test]
fn the_pill_opens_the_details_where_the_host_removes_and_locks() {
    let scene = playing();
    let members = vec![
        member("m1", "Tess", true),
        member("m2", "Sam", false),
        member("m3", "Guest 3", false),
    ];
    show(&scene, room(true, "m1", members.clone(), Control::Host));
    let together = scene.ui.global::<Together>();
    assert_eq!(together.get_pill_label().as_str(), "3 listening");
    click(&scene, "Listen together");
    assert!(together.get_details_open(), "no details");
    scene.take_actions();
    click(&scene, "Remove Sam");
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Remove(id)) if id == "m2")),
        "{sent:?}"
    );
    // The host can't remove themselves.
    assert!(centre(&scene, "Remove Tess").is_none());

    let mut view = room(true, "m1", members, Control::Host);
    view.suggest_lock = true;
    show(&scene, view);
    assert!(
        label::shows(&scene, "Lock the room to keep them out"),
        "no lock suggestion"
    );
    // The switch, right of its label.
    let switch = label::rects(&scene, "Lock the room")
        .into_iter()
        .max_by(|a, b| a.origin.x.total_cmp(&b.origin.x))
        .expect("no Lock the room");
    let c = switch.center();
    support::click(&scene, LogicalPosition::new(c.x, c.y));
    scene.settle();
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Settings(s)) if s.locked)),
        "{sent:?}"
    );
}

/// The bar's button named `name` shows (the window is 800 px tall, the bar at its foot).
/// The relay's wait for a host who dropped, counted down in the details from the moment the
/// controller kept (each `away-tick`, which their timer sends once a second while open).
#[test]
fn the_details_count_the_hosts_wait_down() {
    let scene = playing();
    let members = vec![member("m1", "Alex", true), member("m2", "Tess", false)];
    let mut view = room(false, "m2", members, Control::Host);
    view.host_away = true;
    view.host_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(1200));
    show(&scene, view);
    click(&scene, "Listen together");
    let together = scene.ui.global::<Together>();
    assert!(together.get_details_open() && together.get_host_away());
    assert_eq!(
        together.get_summary().as_str(),
        "Waiting for Alex to come back… 0:02"
    );
    std::thread::sleep(std::time::Duration::from_millis(1300));
    together.invoke_away_tick();
    assert_eq!(
        together.get_summary().as_str(),
        "Waiting for Alex to come back… 0:00"
    );
    assert!(!together.get_host_away(), "the timer runs on past 0:00");
}

fn in_bar(scene: &Scene, name: &str) -> bool {
    label::rects(scene, name).iter().any(|r| r.origin.y > 640.0)
}

#[test]
fn a_guest_of_a_host_only_room_has_no_previous_or_next() {
    let scene = playing();
    assert!(in_bar(&scene, "Previous"));
    let members = vec![member("m1", "Alex", true), member("m2", "Tess", false)];
    show(&scene, room(false, "m2", members.clone(), Control::Host));
    assert_eq!(
        scene.ui.global::<Together>().get_pill_label().as_str(),
        "With Alex"
    );
    assert!(!in_bar(&scene, "Previous"), "Previous shows");
    assert!(!in_bar(&scene, "Next"), "Next shows");
    // Everyone may skip: they're back.
    show(&scene, room(false, "m2", members, Control::Everyone));
    assert!(in_bar(&scene, "Next"), "Next is still hidden");

    // Leaving closes everything the room had open.
    scene.ui.global::<Together>().set_details_open(true);
    app::on_event(UiEvent::Together(None));
    scene.settle();
    let together = scene.ui.global::<Together>();
    assert!(!together.get_in_room() && !together.get_details_open());
    assert!(!scene.ui.global::<PlayOn>().get_open());
}

/// The share sheet closed, the host still picks who can pause and skip, in the details.
#[test]
fn the_host_picks_who_controls_in_the_details() {
    let scene = playing();
    let members = vec![member("m1", "Tess", true), member("m2", "Sam", false)];
    show(&scene, room(true, "m1", members, Control::Host));
    click(&scene, "Listen together");
    assert!(label::shows(&scene, "Who can pause and skip"), "no choice");
    scene.take_actions();
    click(&scene, "Everyone");
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(|a| matches!(
            a,
            Action::Together(TogetherAction::Settings(s)) if s.control == Control::Everyone
        )),
        "{sent:?}"
    );
}

#[test]
fn a_guest_in_a_lost_room_plays_alone_with_every_control() {
    let scene = playing();
    let members = vec![member("m1", "Alex", true), member("m2", "Tess", false)];
    let mut view = room(false, "m2", members, Control::Host);
    show(&scene, view.clone());
    assert!(!in_bar(&scene, "Next"), "Next shows in the room");
    view.phase = TogetherPhase::Lost;
    show(&scene, view);
    assert!(!scene.ui.global::<Together>().get_controls_hidden());
    // The details say the room is lost, not that only Alex controls it.
    let summary = scene.ui.global::<Together>().get_summary();
    assert_eq!(summary.as_str(), "Lost the room. Your music keeps playing.");
    assert!(in_bar(&scene, "Previous"), "Previous is still hidden");
    assert!(in_bar(&scene, "Next"), "Next is still hidden");
}

#[test]
fn a_guest_sitting_a_song_out_is_told_when_they_rejoin_and_why() {
    let scene = playing();
    scene.open("now-playing").expect("now playing");
    scene.settle();
    let members = vec![member("m1", "Alex", true), member("m2", "Tess", false)];
    let mut view = room(false, "m2", members, Control::Host);
    assert!(
        label::shows(&scene, "Clear"),
        "no Clear in Up next to begin with"
    );
    // The room's Up next, as a following guest has it: Save, but no Clear.
    show(&scene, view.clone());
    assert!(label::shows(&scene, "Save"), "no Save in Up next");
    assert!(
        !label::shows(&scene, "Clear"),
        "Clear shows for a following guest"
    );

    view.sitting_out = Some(SitOut::NoCopy);
    view.rejoin_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(150_600));
    show(&scene, view.clone());
    let together = scene.ui.global::<Together>();
    assert!(label::shows(&scene, "Sitting this one out"));
    assert_eq!(
        together.get_sit_out_line().as_str(),
        "You'll rejoin at the next song, in 2:31."
    );
    assert!(together.get_rejoin_counting(), "the countdown doesn't run");
    label::press(&scene, "Why?");
    assert_eq!(
        scene.ui.global::<Toast>().get_text().as_str(),
        "Not available in your country, and no other copy found."
    );
    // A second later the line has counted down.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    together.invoke_sit_out_tick();
    let line = together.get_sit_out_line();
    assert!(
        line.starts_with("You'll rejoin at the next song, in 2:") && !line.ends_with("2:31."),
        "{line}"
    );
    assert!(together.get_rejoin_counting());
    // The host's song end passed without word from it: the line stops at 0:00.
    view.rejoin_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(100));
    show(&scene, view.clone());
    assert!(together.get_rejoin_counting());
    std::thread::sleep(std::time::Duration::from_millis(150));
    together.invoke_sit_out_tick();
    assert!(
        together.get_sit_out_line().ends_with("in 0:00."),
        "{}",
        together.get_sit_out_line()
    );
    assert!(
        !together.get_rejoin_counting(),
        "the timer runs on past 0:00"
    );

    // The host paused: no countdown, the same promise.
    view.rejoin_due = None;
    show(&scene, view);
    assert_eq!(
        together.get_sit_out_line().as_str(),
        "You'll rejoin at the next song."
    );
    assert!(!together.get_rejoin_counting());
}

/// The room's pill in the row at the window's top.
fn pill(scene: &Scene) -> Option<label::LogicalRect> {
    label::shown_where(scene, |item, l| {
        l == "Listen together"
            && item.accessible_role() == i_slint_core::items::AccessibleRole::Button
            && label::rect(item).origin.y < 40.0
    })
    .first()
    .map(label::rect)
}

#[test]
fn the_pill_shows_left_of_the_window_buttons_in_every_layout() {
    let scene = playing();
    show(
        &scene,
        room(
            false,
            "m2",
            vec![member("m1", "Host", true), member("m2", "Guest 2", false)],
            Control::Host,
        ),
    );
    let frame = scene.ui.global::<featherplay::ui::Frame>();
    let caption = scene
        .ui
        .global::<featherplay::ui::Theme>()
        .get_caption_strip();
    // The window's own title bar where the system lets it draw one (Windows, Linux), and the
    // system's (macOS, or Settings › Window › Title bar on System). With the system's, Now
    // playing has no row at the window's top (its header row is the page's own) and so no
    // pill.
    let bars: &[bool] = if support::OWN_BAR {
        &[true, false]
    } else {
        &[false]
    };
    for &own in bars {
        featherplay::title_bar::show(&scene.ui, own);
        for (width, height) in [(800, 700), (1100, 800), (1568, 980), (2560, 1440)] {
            support::resize(scene.ui.window(), width, height);
            for page in ["home", "now-playing"] {
                if page == "now-playing" && !own {
                    continue;
                }
                scene.open(page).expect("page");
                for panel in [false, true] {
                    for folded in [false, true] {
                        frame.set_queue_open(panel);
                        frame.set_sidebar_collapsed(folded);
                        scene.settle();
                        let at = format!(
                            "{width} px, {page}, panel {panel}, folded {folded}, own bar {own}"
                        );
                        let r = pill(&scene).unwrap_or_else(|| panic!("no pill: {at}"));
                        let right = width as f32 - if own { caption } else { 0.0 };
                        assert!(r.max_x() <= right, "{at}: over the window buttons: {r:?}");
                        // Drawn, not covered: its fill near its right end against the row's
                        // ground just above it.
                        let shot = scene.ui.window().take_snapshot().expect("snapshot");
                        let px = |x: f32, y: f32| {
                            let p =
                                shot.as_slice()[y as usize * shot.width() as usize + x as usize];
                            [p.r, p.g, p.b, p.a]
                        };
                        let (x, y) = (r.max_x() - 4.0, r.origin.y + r.height() / 2.0);
                        let (fill, above) = (px(x, y), px(x, r.origin.y - 3.0));
                        assert!(
                            support::dist(fill, above) > 24,
                            "{at}: covered, {fill:?} on {above:?} at {r:?}"
                        );
                    }
                }
            }
        }
    }
    featherplay::title_bar::show(&scene.ui, support::OWN_BAR);
    frame.set_queue_open(false);
    frame.set_sidebar_collapsed(false);
}

/// In a room the tray menu has End the room (the host) or Leave the room, so a window closed
/// to the tray still says the room goes on; the entry leaves it, and goes with the room.
#[test]
fn the_tray_menu_offers_to_end_or_leave_the_room_while_in_one() {
    let scene = playing();
    assert_eq!(together::tray_room(), None);
    show(
        &scene,
        room(true, "m1", vec![member("m1", "Tess", true)], Control::Host),
    );
    assert_eq!(
        together::tray_room().map(RoomMenu::label),
        Some("End the room")
    );
    let guests = vec![member("m1", "Alex", true), member("m2", "Tess", false)];
    show(&scene, room(false, "m2", guests, Control::Host));
    assert_eq!(
        together::tray_room().map(RoomMenu::label),
        Some("Leave the room")
    );

    scene.take_actions();
    shell::tray_choice(TrayChoice::LeaveRoom);
    scene.settle();
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Leave))),
        "{sent:?}"
    );
    app::on_event(UiEvent::Together(None));
    scene.settle();
    assert_eq!(together::tray_room(), None);
}
