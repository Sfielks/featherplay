use super::{Account, AccountAction, AccountIdentity, Action, Gate, Identity, Step, UiEvent};

fn item(identity: Identity, active: bool) -> AccountIdentity {
    AccountIdentity {
        identity,
        active,
        name: "Listener".into(),
        handle: None,
        has_channel: true,
        byline: None,
        account: None,
        photo: None,
    }
}

#[test]
fn confirmation_is_required_and_only_works_once() {
    let mut account = Account::default();
    assert!(account.confirm_out().is_none());
    account.transition(Step::ConfirmOut);
    account.transition(Step::Manage);
    assert!(account.confirm_out().is_none());
    account.transition(Step::ConfirmOut);
    assert!(matches!(
        account.confirm_out(),
        Some(Action::Account(AccountAction::SignOut))
    ));
    assert!(account.confirm_out().is_none());
}

#[test]
fn cancelling_and_reopening_the_same_method_invalidates_its_reply() {
    let mut account = Account::default();
    for method in [|| Step::Browser("Test"), || Step::Paste] {
        account.transition(method());
        let revision = account.revision;
        account.transition(Step::Methods);
        account.transition(method());
        assert_ne!(revision, account.revision);
    }
}

#[tokio::test]
async fn a_suggested_brand_channel_remains_selectable_until_the_switch_succeeds() {
    let current = Identity::default();
    let brand = Identity::new(0, Some("123")).unwrap();
    let mut account = Account::default();
    assert_eq!(account.gate(&UiEvent::AskIdentity), Gate::Start);
    assert_eq!(account.gate(&UiEvent::SignInNotSaved), Gate::Pass);
    let signed_in = UiEvent::Account { signed_in: true };
    assert_eq!(account.gate(&signed_in), Gate::Read);
    assert!(account.ask && account.unsaved);
    assert!(!account.show_unsaved_notice());
    assert_eq!(account.gate(&signed_in), Gate::Wait);
    assert_eq!(
        account.gate(&UiEvent::Identity(current.clone())),
        Gate::Wait
    );
    let list = vec![item(current.clone(), false), item(brand.clone(), true)];
    let lookup = tokio::spawn(async move { list });
    account.loading = Some(lookup.abort_handle());
    assert!(account.default_choice().is_none());
    assert!(!account.listed(lookup.await.unwrap(), &current));
    assert_eq!(account.default_choice(), Some(brand.clone()));
    assert_eq!(account.gate(&signed_in), Gate::Wait);
    account.transition(Step::Switching(brand.clone()));
    assert!(account.default_choice().is_none());
    assert_eq!(account.gate(&UiEvent::Identity(current)), Gate::Wait);
    assert!(account.message.is_some() && account.ask);
    assert_eq!(account.default_choice(), Some(brand.clone()));
    account.transition(Step::Switching(brand.clone()));
    assert_eq!(account.gate(&signed_in), Gate::Wait);
    assert_eq!(account.gate(&UiEvent::Identity(brand)), Gate::Release);
    assert!(!account.ask && account.identities[1].active && account.message.is_none());
    assert_eq!(account.gate(&signed_in), Gate::Pass);
    assert!(account.show_unsaved_notice());
    account.transition(Step::Manage);
    assert_eq!(account.gate(&signed_in), Gate::Pass);
    assert!(
        !account.show_unsaved_notice(),
        "reconnect repeated the toast"
    );
    assert!(account.unsaved);
}

#[test]
fn a_stored_session_or_a_single_identity_skips_the_picker() {
    let mut account = Account::default();
    let signed_in = UiEvent::Account { signed_in: true };
    assert_eq!(account.gate(&signed_in), Gate::Pass);
    assert_eq!(account.gate(&UiEvent::AskIdentity), Gate::Start);
    assert_eq!(account.gate(&signed_in), Gate::Read);
    assert!(account.listed(vec![item(Identity::default(), true)], &Identity::default()));
    assert_eq!(account.gate(&signed_in), Gate::Pass);
    assert!(!account.ask);
}

#[test]
fn failed_read_waits_for_retry_or_explicit_default() {
    let mut account = Account::default();
    account.gate(&UiEvent::AskIdentity);
    account.gate(&UiEvent::Account { signed_in: true });
    assert!(!account.listed(Vec::new(), &Identity::default()));
    assert!(account.message.is_some() && account.ask);
    assert_eq!(account.default_choice(), Some(Identity::default()));
    account.transition(Step::Switching(Identity::default()));
    assert_eq!(
        account.gate(&UiEvent::Identity(Identity::default())),
        Gate::Release
    );
    assert!(!account.ask);
}

#[test]
fn replacement_and_sign_out_discard_old_choices() {
    let mut account = Account::default();
    let signed_in = UiEvent::Account { signed_in: true };
    account.gate(&UiEvent::AskIdentity);
    account.gate(&UiEvent::SignInNotSaved);
    account.gate(&signed_in);
    account.transition(Step::Switching(Identity::default()));
    let revision = account.revision;
    assert_eq!(account.gate(&UiEvent::AskIdentity), Gate::Start);
    assert_ne!(account.revision, revision);
    assert!(!account.unsaved && account.default_choice().is_none());
    assert_eq!(
        account.gate(&UiEvent::Identity(Identity::default())),
        Gate::Wait
    );
    assert_eq!(account.gate(&signed_in), Gate::Read);
    let reading = account.revision;
    assert_eq!(
        account.gate(&UiEvent::Account { signed_in: false }),
        Gate::Pass
    );
    assert_ne!(account.revision, reading);
    assert!(!account.ask && account.default_choice().is_none());
    assert_eq!(account.gate(&signed_in), Gate::Pass);
}

#[test]
fn account_writes_are_blocked_while_choosing() {
    use crate::account::during_choice;
    use featherplay_core::model::{LikeStatus, TrackId};
    assert!(!during_choice(&Action::Rate(
        TrackId("song".into()),
        LikeStatus::Like
    )));
    assert!(during_choice(&Action::Account(
        AccountAction::SwitchIdentity(Identity::default())
    )));
    assert!(during_choice(&Action::Account(AccountAction::SignOut)));
}

/// The list is read again under a press, at once or by way of its loading.
#[test]
fn a_press_never_picks_an_account_that_came_under_it() {
    use crate::{Page, State, browse::tests::nth, transport::Transport};
    use featherplay_controller::catalog::Source;
    use rune::{Env, Runtime};
    use std::sync::Arc;

    let [a, b] = [Some("1"), Some("2")].map(|id| Identity::new(0, id).unwrap());
    let live =
        featherplay_ytm::YtMusic::resume("SAPISID=test;", &Identity::default(), "1.20261101.01.00");
    let live = Source::Live(live.unwrap());
    let mut wrong = Vec::new();
    // A release where the press was, without a move, is still that of the row it
    // began on, wherever that is by now. After a move it is nobody's.
    for (loads, moves) in [(false, 0.), (false, 1.), (true, 0.), (true, 1.)] {
        let mut s = State::new(Transport::stalled(), crate::state::bridge().1).started();
        let mut sent = s.transport.capture_actions();
        s.transport.catalog.set(live.clone());
        s.page = Page::Account;
        s.account.source = Some(Arc::new(live.clone()));
        s.account.ask = true;
        s.account.identities = vec![item(a.clone(), true), item(b.clone(), false)];
        fn view(s: &State, _: &mut rune::Cx<State>) -> rune::El {
            super::page(s, 800., 0.).unwrap()
        }
        let mut rt = Runtime::new(s, view, (800., 700.), Env::new(true, 1.));
        rt.frame(0.);
        let first = |rt: &Runtime<State>| nth(rt, "account-pick-", 0);
        let (x, y) = rt.find(&first(&rt).unwrap()).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.02);
        if loads {
            let never = std::future::pending::<()>();
            let task = rt.state.transport.runtime.spawn(never);
            rt.update(|s, _| s.account.loading = Some(task.abort_handle()));
            rt.frame(0.02);
            assert!(first(&rt).is_none());
        }
        rt.update(|s, _| {
            s.account.loading = None;
            s.account.identities.reverse();
        });
        rt.frame(0.02);
        assert_eq!(
            rt.find(&first(&rt).unwrap()),
            Some((x, y)),
            "it has b there"
        );
        rt.pointer_up(x, y + moves);
        rt.frame(0.005);
        rt.frame(0.1);
        let own = match sent.try_recv() {
            Err(_) => true,
            Ok(Action::Account(AccountAction::SwitchIdentity(to))) => moves == 0. && to == a,
            Ok(_) => false,
        };
        if !own {
            wrong.push(("press", loads));
        }
        rt.update(|s, _| s.account.transition(Step::Manage));
        rt.frame(1.);
        // A press of its own does pick it.
        let (x, y) = rt.find(&first(&rt).unwrap()).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.005);
        rt.frame(0.1);
        let own = sent.try_recv();
        assert!(
            matches!(&own, Ok(Action::Account(AccountAction::SwitchIdentity(to))) if *to == b),
            "{own:?} after {wrong:?}"
        );
        // Nor does a key that is held until the switch has failed.
        rt.update(|s, _| s.account.transition(Step::Manage));
        rt.frame(0.02);
        let row = first(&rt).unwrap();
        rt.update(|_, tx| tx.focus(row, true));
        rt.frame(0.02);
        rt.key(rune::Key::Enter.into());
        rt.frame(0.02);
        assert!(sent.try_recv().is_ok());
        rt.update(|s, _| {
            s.account.transition(Step::Manage);
            s.account.identities.reverse();
        });
        rt.frame(0.02);
        rt.repeat_key(rune::Key::Enter.into());
        rt.frame(0.02);
        if sent.try_recv().is_ok() {
            wrong.push(("held key", loads));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
