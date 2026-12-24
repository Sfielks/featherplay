//! Account sign-in and identity selection. Probe builds have no sign-in workers.
use crate::State;
#[cfg(feature = "probe")]
use featherplay_controller::controller::UiEvent;
use featherplay_controller::controller::{AccountAction, Action};
use rune::{Cx, El};

#[cfg(not(feature = "probe"))]
use featherplay_core::session;
#[cfg(all(windows, not(feature = "probe")))]
mod address;
#[cfg(not(feature = "probe"))]
mod browser;
#[cfg(not(feature = "probe"))]
mod paste;
#[cfg(all(windows, not(feature = "probe")))]
mod webview;

#[cfg(not(feature = "probe"))]
mod live;
#[cfg(not(feature = "probe"))]
pub(crate) use live::{Account, active_identity, enter, event, hold, pending, use_default};

#[cfg(feature = "probe")]
pub(crate) fn hold(_: &mut State, _: &UiEvent) -> bool {
    false
}

#[cfg(feature = "probe")]
pub(crate) fn pending(_: &State) -> bool {
    false
}

#[cfg(feature = "probe")]
pub(crate) fn use_default(_: &mut State) {}

pub(crate) fn permit(s: &State, action: &Action) -> bool {
    !pending(s) || during_choice(action)
}

// Other windows and the tray can still send actions while the picker is up.
fn during_choice(action: &Action) -> bool {
    matches!(
        action,
        Action::Account(
            AccountAction::SwitchIdentity(_) | AccountAction::SignOut | AccountAction::Set(_)
        ) | Action::Toggle
            | Action::SeekTo(_)
            | Action::SetVolume { .. }
            | Action::TrimMemory
            | Action::Quit
    )
}

#[cfg(feature = "probe")]
pub(crate) fn enter(_: &mut State) {}

#[cfg(feature = "probe")]
pub(crate) fn event(_: &mut State, _: &UiEvent) {}

pub(crate) fn view(s: &State, _cx: &mut Cx<State>, width: f32) -> El {
    #[cfg(not(feature = "probe"))]
    if let Some(page) = live::page(s, width) {
        return page;
    }
    #[cfg(feature = "probe")]
    let _ = width;
    crate::ui::scroll("account-offline")
        .gap(12.)
        .child(crate::ui::title(&s.theme, &s.tr("Account"), 28.))
        .child(
            crate::ui::muted(
                &s.theme,
                &s.tr("Account changes are unavailable in this session."),
            )
            .max_lines(0),
        )
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn identity_changes_forget_private_navigation_and_signed_out_ratings_send_nothing() {
    use crate::{Page, browse};
    use featherplay_core::model::LikeStatus;
    use featherplay_ytm::Identity;

    let mut s = crate::probe::start("still-home", true).unwrap();
    let track = s.current().unwrap().clone();
    browse::search(&mut s, "private query".into());
    s.navigate(Page::Settings);
    s.back();
    assert_eq!(browse::query(&s), Some("private query"));
    assert!(s.can_forward());

    let brand = Identity::new(0, Some("123")).unwrap();
    s.event(UiEvent::Identity(brand.clone()));
    assert_eq!(s.settings.identity, Some(brand.key()));
    assert_eq!(s.page, Page::Home);
    assert!(browse::query(&s).is_none());
    assert!(!s.can_back() && !s.can_forward());

    s.event(UiEvent::Account { signed_in: false });
    assert_eq!(s.page, Page::Home);
    assert!(s.settings.identity.is_none());
    let mut actions = s.transport.capture_actions();
    assert!(!s.rate(&track, LikeStatus::Like, s.source()));
    s.transport.restore_actions();
    assert_eq!(s.page, Page::Account);
    assert!(s.said().is_some());
    while let Ok(action) = actions.try_recv() {
        assert!(!matches!(action, Action::Rate(..) | Action::RateFrom(..)));
    }
}
