//! Live desktop startup. Only the first instance of a home opens its log,
//! restores settings and starts the controller. Keep its guard through shutdown.

mod arguments;
mod registration;

use std::time::{Duration, Instant};

use featherplay_controller::{diagnostics, log};
use featherplay_platform::{instance, session_end::Ask};
use featherplay_store::Paths;

use crate::{State, desktop, transport::Transport};
use arguments::{Launch, Mode};

const USAGE: &str = "usage: featherplay [--autostart] [--play <videoId>] [--volume <0..1>] [--start-at <secs>] [--timing] [--quick-search]
       featherplay featherplay://join/<code>
       featherplay --unregister
       featherplay --version";

pub(crate) fn run() -> Result<(), String> {
    diagnostics::uptime();
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| "invalid startup argument"))
        .collect::<Result<_, _>>()?;
    match arguments::parse(args).map_err(|e| format!("featherplay: {e}\n{USAGE}"))? {
        Mode::Preprocess => {
            // This child uses stdio as its protocol. The resolver prints its
            // own error, so don't append the normal startup failure message.
            if !featherplay_streams::preprocess_stdio() {
                std::process::exit(1);
            }
            Ok(())
        }
        #[allow(clippy::print_stdout, reason = "package managers read --version")]
        Mode::Version => {
            println!("featherplay {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Mode::Unregister => {
            diagnostics::start(&Paths::resolve(), false);
            let result = registration::unregister();
            diagnostics::flush();
            result
        }
        Mode::Player(launch) => {
            let Start::Run(_guard) = claim(launch.ask) else {
                return Ok(());
            };
            diagnostics::start(&Paths::resolve(), true);
            let result = player(launch);
            diagnostics::flush();
            result
        }
    }
}

enum Start {
    Run(Option<instance::Guard>),
    Exit,
}

/// A second launch may find the first still starting or saving on exit.
/// Give it time to accept the request or hand over the guard.
fn claim(ask: Ask) -> Start {
    let key = instance::key(std::env::var_os("FEATHERPLAY_HOME").as_deref());
    let mut running = match instance::claim(&instance::mutex_name(&key)) {
        Ok(instance::Claim::First(guard)) => return Start::Run(Some(guard)),
        Ok(instance::Claim::Running(running)) => running,
        Err(e) => {
            log!("single instance: {e}; starting anyway");
            return Start::Run(None);
        }
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if instance::ask(&key, ask).unwrap_or_else(|e| {
            log!("single instance: {e}");
            false
        }) {
            let answer = match ask {
                Ask::Show => "it showed its window",
                Ask::QuickSearch => "it opened the quick search",
                Ask::Join(_) => "it looked up the room",
            };
            log!("featherplay is already running; {answer}");
            return Start::Exit;
        }
        running = match running.wait(Duration::from_millis(250)) {
            Ok(guard) => return Start::Run(Some(guard)),
            Err(running) => running,
        };
        if Instant::now() >= deadline {
            log!("featherplay is already running but didn't answer; not starting another");
            return Start::Exit;
        }
    }
}

fn player(launch: Launch) -> Result<(), String> {
    featherplay_platform::memory::tune_allocator();
    #[cfg(target_os = "linux")]
    {
        crate::linux_startup::check()?;
        rune::set_app_id(featherplay_platform::APP_ID);
        // Report missing scripts and the desktop's matching font packages.
        featherplay_platform::fonts::fallback_families();
    }
    let (wake, waker) = crate::state::bridge();
    let desktop = desktop::listen(wake.clone());
    registration::startup();

    let quiet = launch.autostart && launch.ask == Ask::Show && launch.options.play.is_none();
    let transport = Transport::start(launch.options, wake)?;
    let startup = transport.startup.clone();
    let mut state = State::new(transport, waker);
    state.desktop = desktop;
    #[cfg(feature = "perf-harness")]
    let perf_error = {
        // State drains posts after the controller's initial events, so the
        // script cannot issue actions against an uninitialized catalog.
        let (send, error) = std::sync::mpsc::channel();
        state.post().send(move |s| {
            if let Err(message) = crate::perf::start(s) {
                let _ = send.send(message);
                s.quit();
            }
        });
        error
    };

    let settings = state.settings.clone();
    let tray = quiet && settings.start_in_tray;
    // Never let Rune reparse process arguments, including external links.
    #[cfg(windows)]
    let install = crate::chrome::installer(&state);
    #[cfg(windows)]
    let release = desktop::release_window(&mut state);
    let mut app = crate::shell::app(state).args([]);
    app = app.on_focus(|s, focused, tx| {
        s.desktop.focused = focused;
        tx.live_only();
    });
    #[cfg(windows)]
    {
        app = app.on_window_released(release).on_window(move |w| {
            registration::window_icon(w);
            install(w);
            crate::renderer::opened(w);
        });
    }
    // AppKit may end the process as soon as its termination callback returns.
    // Save here as well as in State's normal shutdown path.
    #[cfg(target_os = "macos")]
    {
        app = app.on_quit(|s, _| {
            crate::placement::flush(s);
            desktop::stop(s);
            if let Err(e) = s.transport.stop() {
                log!("{e}");
            }
            diagnostics::flush();
        });
    }
    if quiet {
        app = app.open_inactive();
    }
    if tray {
        // Wayland defers creation of a hidden window. Keep it visible until
        // on_ready starts the tray, otherwise nothing can reopen it.
        app.window_options.visible = cfg!(target_os = "linux")
            && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
                .iter()
                .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()));
    }
    let handle = app.handle();
    app = app.on_ready(move |window| {
        let window = window.clone();
        let overlays = handle.clone();
        handle.update(move |s, _| {
            // Rune calls on_ready for each native creation, including
            // Wayland reveals and Windows transparency changes.
            if s.desktop.window.replace(window).is_some() {
                #[cfg(windows)]
                desktop::window_replaced(s);
                return;
            }
            desktop::setup(s);
            crate::lyrics::attach(s, overlays.clone());
            crate::mini::attach(s, overlays.clone());
            crate::quick::attach(s, overlays.clone());
            if tray {
                desktop::start_in_tray(s, overlays);
            } else if !quiet {
                desktop::request(s, launch.ask);
            }
        });
    });

    let mut timing = launch.timing;
    if timing || cfg!(feature = "perf-harness") {
        app = app.on_frame_drawn(move |_| {
            #[cfg(feature = "perf-harness")]
            crate::perf::painted();
            #[allow(
                clippy::print_stderr,
                reason = "--timing reports the first drawn frame"
            )]
            if std::mem::take(&mut timing) {
                eprintln!("first_frame_ms={}", diagnostics::uptime().as_millis());
            }
        });
    }
    let app = crate::placement::configure(app, &settings);
    crate::renderer::run(crate::appearance::configure(app, &settings))?;
    #[cfg(feature = "perf-harness")]
    if let Ok(error) = perf_error.try_recv() {
        return Err(error);
    }
    startup.check()
}
