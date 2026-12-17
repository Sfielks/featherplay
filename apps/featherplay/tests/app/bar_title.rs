//! The bottom bar's title, on the offscreen platform (no window is shown): on a narrow bar
//! its line runs on to 16 px before the transport (Shuffle), past where the time row starts
//! below it, so "Nothing playing" isn't cut off early (61b's real-window check at 150 % zoom,
//! the window 863 px wide there).

use featherplay::offscreen;
use featherplay::ui::{AppWindow, Theme};
use i_slint_core::items::AccessibleRole;
use slint::ComponentHandle;

use crate::support::{self, label};

#[test]
fn the_title_runs_to_the_transport_on_a_narrow_bar() {
    let _pump = offscreen::install().expect("platform");
    let ui = AppWindow::new().expect("window");
    featherplay::language::apply("");
    ui.global::<Theme>().set_still(true);
    offscreen::resize(ui.window(), 863, 485);
    ui.show().expect("show");
    let w = ui.window();
    support::run_for(w, 100);
    let title = label::shown_where(w, |item, l| {
        l == "Nothing playing" && item.accessible_role() == AccessibleRole::Text
    })
    .first()
    .map(label::rect)
    .expect("the bar's title");
    let shuffle = label::rect(&label::find(w, "Shuffle off").expect("Shuffle"));
    let seek = label::rect(&label::find(w, "Seek").expect("the seek line"));
    assert!(
        (shuffle.min_x() - 16.0 - title.max_x()).abs() < 0.5,
        "the title ends at {}, Shuffle starts at {}",
        title.max_x(),
        shuffle.min_x()
    );
    // The time row (its 44 px time and 12 px gap before the line) starts left of Shuffle:
    // the title used to stop 16 px before it.
    assert!(title.max_x() > seek.min_x() - 56.0 - 16.0 + 8.0);
    // "Nothing playing" in the bar's 14 px semibold is 102 px in Segoe UI Variable.
    assert!(title.width() >= 102.0, "{title:?}");
}
