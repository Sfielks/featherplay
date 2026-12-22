//! A registered URL can start this executable. It may request a room preview
//! but cannot supply any other command-line options, including to Rune.

use std::time::Duration;

use featherplay_controller::controller::Options;
use featherplay_core::model::TrackId;
use featherplay_integrations::together::RoomCode;
use featherplay_platform::{autostart, session_end::Ask};

pub(super) enum Mode {
    Player(Launch),
    Preprocess,
    Unregister,
    Version,
}

pub(super) struct Launch {
    pub options: Options,
    pub ask: Ask,
    pub autostart: bool,
    pub timing: bool,
}

pub(super) fn parse(args: Vec<String>) -> Result<Mode, String> {
    if matches!(args.as_slice(), [arg] if arg == featherplay_streams::PREPROCESS_ARG) {
        return Ok(Mode::Preprocess);
    }

    let mut launch = Launch {
        options: Options::default(),
        ask: Ask::Show,
        autostart: false,
        timing: false,
    };
    // The Windows protocol registration quotes the URL but a quote in the
    // URL can end it. Discard surrounding flags even for a malformed link.
    const SCHEME: &str = "featherplay:";
    if let Some(link) = args.iter().find(|arg| {
        arg.get(..SCHEME.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(SCHEME))
    }) {
        if let Some(code) = RoomCode::from_app_link(link) {
            launch.ask = Ask::Join(code.to_number());
        }
        return Ok(Mode::Player(launch));
    }

    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--version" => return Ok(Mode::Version),
            "--unregister" => return Ok(Mode::Unregister),
            "--quick-search" => launch.ask = Ask::QuickSearch,
            autostart::FLAG => launch.autostart = true,
            "--timing" => launch.timing = true,
            "--play" => launch.options.play = Some(TrackId(value()?)),
            "--volume" => {
                let volume = value()?
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (0.0..=1.0).contains(v))
                    .ok_or("--volume takes a number from 0 to 1")?;
                launch.options.volume = Some(volume);
            }
            "--start-at" => {
                let at = value()?
                    .parse::<f64>()
                    .ok()
                    .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                    .ok_or("--start-at takes nonnegative seconds")?;
                launch.options.start_at = Some(at);
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    Ok(Mode::Player(launch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn playback_overrides_apply_to_the_first_launch() {
        let args = [
            "--play",
            "id",
            "--volume",
            "0",
            "--start-at",
            "1.25",
            "--quick-search",
        ];
        let Mode::Player(launch) = parse(args.map(String::from).into()).unwrap() else {
            panic!("expected the player");
        };
        assert_eq!(launch.options.play, Some(TrackId("id".into())));
        assert_eq!(launch.options.volume, Some(0.));
        assert_eq!(launch.options.start_at, Some(Duration::from_millis(1250)));
        assert_eq!(launch.ask, Ask::QuickSearch);
    }

    #[test]
    fn invalid_numbers_and_extra_child_arguments_are_rejected() {
        for value in ["-1", "NaN", "inf", "1e100"] {
            for flag in ["--volume", "--start-at"] {
                assert!(parse(vec![flag.into(), value.into()]).is_err());
            }
        }
        assert!(parse(vec!["--volume".into(), "1.01".into()]).is_err());
        assert!(
            parse(vec![
                featherplay_streams::PREPROCESS_ARG.into(),
                "--timing".into()
            ])
            .is_err()
        );
    }

    proptest! {
        #[test]
        fn a_url_always_suppresses_surrounding_flags(
            flags in prop::collection::vec(prop::sample::select(vec![
                "--unregister", "--play", "--timing", "--quick-search", "--version",
                "--autostart", "--preprocess-player", "--help",
            ]), 1..8),
            index in 0..8usize,
        ) {
            let code = RoomCode::parse("ABCD-2345").unwrap();
            for (url, expected) in [
                ("featherplay://join/abcd-2345", Ask::Join(code.to_number())),
                ("FeatherPlay:invalid", Ask::Show),
            ] {
                let mut args: Vec<_> = flags.iter().copied().map(String::from).collect();
                args.insert(index.min(args.len()), url.into());
                let Mode::Player(launch) = parse(args).unwrap() else {
                    panic!("URL triggered a different command");
                };
                prop_assert_eq!(launch.ask, expected);
                prop_assert!(!launch.autostart && !launch.timing);
                prop_assert!(launch.options.play.is_none());
            }
        }
    }
}
