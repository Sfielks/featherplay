//! What Settings asks the system about itself. It is asked off this thread, so no
//! page waits for the registry, a file or another program as it opens.

use featherplay_controller::task;
use featherplay_platform::{Feature, supports, system};

use super::State;

/// Until the system has answered, the rows stand as on most PCs.
pub(super) struct Answers {
    /// It has a proxy of its own for YouTube.
    pub(super) routed: bool,
    /// Something there shows notifications.
    pub(super) notifies: bool,
    /// What the processor calls itself. A preview does not name this PC's.
    pub(super) processor: String,
}

impl Default for Answers {
    fn default() -> Self {
        Self {
            routed: false,
            notifies: true,
            processor: String::new(),
        }
    }
}

/// Each time a page that shows any of it opens: a proxy comes and goes with the
/// app that sets it.
pub(super) fn ask(s: &State) {
    if cfg!(feature = "probe") {
        return;
    }
    let post = s.post();
    task::blocking_detached(&s.transport.runtime, move || {
        let answers = Answers {
            routed: featherplay_proxy::system_for_url(featherplay_proxy::YOUTUBE).is_some(),
            notifies: supports(Feature::Notifications),
            processor: system::processor_name()
                .map(|name| super::window::plain(&name))
                .unwrap_or_default(),
        };
        post.send(move |s: &mut State| s.preferences.system = answers);
    });
}
