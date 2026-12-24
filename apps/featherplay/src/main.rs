#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod album_actions;
mod appearance;
mod art;
mod browse;
mod carry;
mod chrome;
mod controls;
mod desktop;
mod frosted;
#[cfg(all(test, feature = "probe", target_os = "linux"))]
mod glyph_fallback;
mod home;
mod i18n;
mod keep_awake;
#[cfg(not(feature = "probe"))]
mod launch;
#[cfg(all(target_os = "linux", not(feature = "probe")))]
mod linux_startup;
mod lyrics;
mod menus;
mod messages;
mod mini;
#[cfg(all(feature = "perf-harness", not(feature = "probe")))]
mod perf;
#[cfg(not(feature = "probe"))]
mod placement;
mod playlists;
mod preferences;
mod prepare;
#[cfg(feature = "probe")]
mod probe;
mod queue;
mod quick;
mod renderer;
mod rooms;
mod scene;
mod search;
mod shell;
mod song;
mod stage;
mod state;
mod stats;
mod transport;
mod ui;
mod undo;
mod wheel;

#[cfg(not(feature = "probe"))]
use state::Post;
use state::{Page, State, Wake};

fn main() -> std::process::ExitCode {
    #[cfg(feature = "probe")]
    let result = probe::run();
    #[cfg(not(feature = "probe"))]
    let result = launch::run();
    if let Err(message) = result {
        log::error!("{message}");
        featherplay_controller::diagnostics::flush();
        #[allow(
            clippy::print_stderr,
            reason = "Report startup failures to the invoking shell"
        )]
        {
            eprintln!("{message}");
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
