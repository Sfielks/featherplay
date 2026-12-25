//! A minute after the window went out of sight, one line in the log says what
//! the app still holds, so that a reading on another PC can be told apart.

use std::time::{Duration, Instant};

use featherplay_controller::log;
use featherplay_platform::memory;

use crate::{State, art, lyrics, mini, quick, renderer};

/// By then the covers and the graphics are given back, and the heaps trimmed.
const AFTER: Duration = Duration::from_secs(60);
const WAKE: rune::WakeKey = rune::WakeKey::new(u64::from_be_bytes(*b"unseen-1"));

pub(crate) struct Unseen {
    since: Instant,
    said: bool,
}

/// With each poll. It wakes a hidden player once.
pub(crate) fn poll(s: &mut State, tx: &mut rune::Tx) {
    if !s.hidden {
        if s.unseen.take().is_some() {
            tx.cancel_wake(WAKE);
        }
        return;
    }
    let unseen = s.unseen.get_or_insert_with(|| {
        Box::new(Unseen {
            since: Instant::now(),
            said: false,
        })
    });
    if unseen.said {
        return;
    }
    let left = AFTER.saturating_sub(unseen.since.elapsed());
    if left.is_zero() {
        unseen.said = true;
        say(s);
    } else {
        tx.wake_after_key(WAKE, left);
    }
}

fn say(s: &State) {
    let mb = |bytes: u64| bytes / (1024 * 1024);
    // First, as the questions after it take a little themselves.
    let (resident, private) = (mb(memory::private_resident()), mb(memory::private_bytes()));
    let (covers, bytes) = art::holds(s);
    let drawn = renderer::drawn();
    let place = if s.desktop.hidden {
        "in the tray"
    } else {
        "minimised"
    };
    let playing = s.player.as_ref().is_some_and(|p| p.playing);
    let music = if playing { "playing" } else { "not playing" };
    let small = [
        (mini::is_open(s), "mini player"),
        (lyrics::desktop_visible(s), "desktop lyrics"),
        (quick::is_open(s), "Quick search"),
    ];
    let small: Vec<_> = small.iter().filter(|w| w.0).map(|w| w.1).collect();
    let graphics = match memory::graphics(&renderer::chip()) {
        Some([own, shared]) => format!("{} MB there and {} shared", mb(own), mb(shared)),
        None => "not known".to_owned(),
    };
    log!(
        "a minute out of sight: {}, {place}, {music}, {resident} MB in memory of {private} private, \
         heaps {}, {covers} covers {}, drawn by: {}, card: {}, its memory: {graphics}, \
         drivers {:?}, scale {:.2}, small windows {small:?}",
        env!("CARGO_PKG_VERSION"),
        mb(memory::heap_summary().1 as u64),
        mb(bytes as u64),
        drawn.by,
        drawn.card,
        memory::graphics_drivers(),
        s.art.scale.get(),
    );
}
