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
