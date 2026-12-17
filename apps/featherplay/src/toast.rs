//! Toasts (ui/toast.slint): one short line at a time above the bar, a confirmation
//! (neutral) or something gone wrong (error). A new toast replaces the one showing and
//! starts its time again; hovering the toast, or its button holding the keyboard focus,
//! holds it open, and one waiting behind a playlist's selection bar starts its time when it
//! shows. The timer is single-shot, so nothing runs once the toast has gone. A toast can say
//! when it goes without its button pressed (`show_until`: timed out, closed or replaced).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use crate::app::Ctx;
use crate::ui::{Toast, ToastTone};

/// How long a toast stays (unless `show_for` says): a plain confirmation, and one with an
/// action button or saying something went wrong, which takes longer to read and act on.
const PLAIN: Duration = Duration::from_secs(3);
const LONGER: Duration = Duration::from_secs(5);

type Action = Box<dyn Fn(&Rc<Ctx>)>;
type Gone = Box<dyn FnOnce(&Rc<Ctx>)>;

thread_local! {
    static TIMER: Timer = Timer::default();
    static SHOWN_FOR: Cell<Duration> = const { Cell::new(PLAIN) };
    static ACTION: RefCell<Option<Action>> = RefCell::new(None);
    static GONE: RefCell<Option<Gone>> = RefCell::new(None);
    // Hovered or its button focused; hidden behind the selection bar.
    static HELD: Cell<bool> = const { Cell::new(false) };
    static WAITING: Cell<bool> = const { Cell::new(false) };
}

pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let toast = ui.global::<Toast>();
    toast.on_hover_changed(|over| {
        HELD.set(over);
        rearm();
    });
    toast.on_waiting_changed(|waiting| {
        WAITING.set(waiting);
        rearm();
    });
    let c = ctx.clone();
    toast.on_action_clicked(move || {
        // Taken before `close`, which drops the action and runs `GONE`.
        let action = ACTION.with(|a| a.borrow_mut().take());
        GONE.with(|g| g.borrow_mut().take());
        close();
        if let Some(action) = action {
            action(&c);
        }
    });
}

/// Shows `text` ("Added to queue: Da Funk").
pub fn show(ctx: &Ctx, text: &str) {
    put(ctx, ToastTone::Neutral, text, "", None, PLAIN);
}

/// Shows `text` with a text button (`label`, "View") that runs `action`.
pub fn show_with(ctx: &Ctx, text: &str, label: &str, action: impl Fn(&Rc<Ctx>) + 'static) {
    put(
        ctx,
        ToastTone::Neutral,
        text,
        label,
        Some(Box::new(action)),
        LONGER,
    );
}

/// `show_with`, and `gone` runs when the toast goes without its button pressed: timed out,
/// closed, or replaced by another (Undo's toast: the removal it holds goes out then).
pub fn show_until(
    ctx: &Ctx,
    text: &str,
    label: &str,
    action: impl Fn(&Rc<Ctx>) + 'static,
    gone: impl FnOnce(&Rc<Ctx>) + 'static,
) {
    show_with(ctx, text, label, action);
    GONE.with(|g| *g.borrow_mut() = Some(Box::new(gone)));
}

/// Shows that something went wrong (`text`, "Couldn't copy the token. Try again.").
pub fn show_error(ctx: &Ctx, text: &str) {
    put(ctx, ToastTone::Error, text, "", None, LONGER);
}

/// `show_error` with a text button (`label`, "Get it") that runs `action`.
pub fn show_error_with(ctx: &Ctx, text: &str, label: &str, action: impl Fn(&Rc<Ctx>) + 'static) {
    put(
        ctx,
        ToastTone::Error,
        text,
        label,
        Some(Box::new(action)),
        LONGER,
    );
}

/// A toast with a button, for `shown_for` (news that comes once and unasked, as an
/// update's).
pub fn show_for(
    ctx: &Ctx,
    tone: ToastTone,
    text: &str,
    label: &str,
    action: impl Fn(&Rc<Ctx>) + 'static,
    shown_for: Duration,
) {
    put(ctx, tone, text, label, Some(Box::new(action)), shown_for);
}

fn put(
    ctx: &Ctx,
    tone: ToastTone,
    text: &str,
    label: &str,
    action: Option<Action>,
    shown_for: Duration,
) {
    let Some(ui) = ctx.window() else { return };
    let replaced = GONE.with(|g| g.borrow_mut().take());
    if let (Some(gone), Some(c)) = (replaced, Ctx::get()) {
        gone(&c);
    }
    let toast = ui.global::<Toast>();
    toast.set_tone(tone);
    toast.set_text(text.into());
    toast.set_action(label.into());
    // Counted, so a new toast while one shows is seen as new (its line comes up again).
    toast.set_shown(toast.get_shown().wrapping_add(1));
    toast.set_open(true);
    ACTION.with(|a| *a.borrow_mut() = action);
    SHOWN_FOR.with(|d| d.set(shown_for));
    rearm();
}

/// The toast's time starts again while it's open, shown and not held; else it stops.
fn rearm() {
    let open =
        (Ctx::get().and_then(|c| c.window())).is_some_and(|ui| ui.global::<Toast>().get_open());
    TIMER.with(|t| {
        if open && !HELD.get() && !WAITING.get() {
            t.start(TimerMode::SingleShot, SHOWN_FOR.get(), close);
        } else {
            t.stop();
        }
    });
}

fn close() {
    TIMER.with(|t| t.stop());
    ACTION.with(|a| a.borrow_mut().take());
    let gone = GONE.with(|g| g.borrow_mut().take());
    let ctx = Ctx::get();
    if let Some(ui) = ctx.as_ref().and_then(|c| c.window()) {
        ui.global::<Toast>().set_open(false);
    }
    if let (Some(gone), Some(c)) = (gone, ctx) {
        gone(&c);
    }
}
