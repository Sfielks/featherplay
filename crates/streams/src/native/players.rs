//! The preprocessed players kept in `{home}/resolver/players`, and the preprocessing that
//! makes them, in this process or in a child.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use tokio::io::AsyncWriteExt;

use super::{Inner, KEEP_PLAYERS, NativeError, PREPROCESS_TIMEOUT, Player, STRAY_AFTER, failed};
use crate::Preprocessor;
use crate::js::{self, EJS_VERSION};

/// The player JS variants featherplay requests, with yt-dlp's names and paths
/// (`_PLAYER_JS_VARIANT_MAP_BY_STS_SUFFIX`, 2026.12.12). One version's variants have
/// different challenge functions and timestamps: `main` has the 5-digit
/// `signatureTimestamp`, the `tcl` ones the 8-digit form that ends in `001`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Variant {
    Main,
    Tcl,
    TvTcl,
}

impl Variant {
    const ALL: [Self; 3] = [Self::Main, Self::Tcl, Self::TvTcl];

    fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Tcl => "tcl",
            Self::TvTcl => "tv_tcl",
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Main => "player_ias.vflset/en_US/base.js",
            Self::Tcl => "player_ias_tcl.vflset/en_US/base.js",
            Self::TvTcl => "tv-player-ias-tcl.vflset/tv-player-ias-tcl.js",
        }
    }

    /// Whether `sts` is this variant's kind of timestamp. A `tcl` player's is the 8-digit
    /// form with the `001` suffix; a request never adds the suffix to another player's.
    pub(super) fn accepts(self, sts: u64) -> bool {
        match self {
            Self::Tcl | Self::TvTcl => (10_000_000..100_000_000).contains(&sts) && sts % 1000 == 1,
            Self::Main => true,
        }
    }
}

/// A player version and the variant of it to use: the name of its download, its saved
/// JS and bytecode (`{id}-{variant}`, as yt-dlp keys its cache), and its install.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct PlayerKey {
    id: String,
    pub(super) variant: Variant,
}

impl PlayerKey {
    pub(super) fn new(id: &str, variant: Variant) -> Option<Self> {
        if !(4..=16).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        Some(Self {
            id: id.into(),
            variant,
        })
    }

    /// The player a page's script `path` (under `/s/player/{id}/`) stands for, as yt-dlp
    /// picks it by default: the `main` variant for a 5-digit-timestamp script, the `tcl`
    /// one (`with_sts_001`) for any `tcl` script (embed, es6, phone, ...). yt-dlp's
    /// `tcl` paths all carry a `tcl` word in their folder name; the others don't.
    pub(super) fn for_page(id: &str, path: &str) -> Option<Self> {
        let main = Self::new(id, Variant::Main)?;
        let folder = path.split('/').next().unwrap_or_default();
        let tcl = folder.split(['_', '-', '.']).any(|word| word == "tcl");
        Some(if tcl { main.with_sts_001() } else { main })
    }

    /// The same version's player for a request that sends the 8-digit timestamp (yt-dlp's
    /// per-client `FORCE_STS_SUFFIX: '001'`): the `tcl` variant, or `tv_tcl` for the one
    /// version yt-dlp overrides (`_DEFAULT_PLAYER_JS_VARIANT_OVERRIDES`).
    pub(super) fn with_sts_001(&self) -> Self {
        let variant = match self.id.as_str() {
            "75013312" => Variant::TvTcl,
            _ => Variant::Tcl,
        };
        Self {
            id: self.id.clone(),
            variant,
        }
    }

    /// A key as `Display` writes it (a saved file's name, `state.json`).
    pub(super) fn parse(key: &str) -> Option<Self> {
        let (id, name) = key.split_once('-')?;
        let variant = Variant::ALL.into_iter().find(|v| v.name() == name)?;
        Self::new(id, variant)
    }

    pub(super) fn url(&self, base: &str) -> String {
        format!("{base}/s/player/{}/{}", self.id, self.variant.path())
    }
}

impl std::fmt::Display for PlayerKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.id, self.variant.name())
    }
}

/// The player's `signatureTimestamp`, as yt-dlp finds it.
pub(crate) fn player_sts(js: &str) -> Option<u64> {
    ["signatureTimestamp", "sts"].iter().find_map(|key| {
        js.match_indices(key).find_map(|(i, _)| {
            let rest = js[i + key.len()..]
                .trim_start()
                .strip_prefix(':')?
                .trim_start();
            let len = rest.bytes().take(9).take_while(u8::is_ascii_digit).count();
            (5..=8)
                .contains(&len)
                .then(|| rest[..len].parse().ok())
                .flatten()
        })
    })
}

/// The installed player, if it was preprocessed by these EJS scripts.
pub(super) fn installed(players: &Path, key: &PlayerKey) -> Option<Player> {
    let path = players.join(format!("{key}.js"));
    let mut head = [0u8; 128];
    let n = std::io::Read::read(&mut std::fs::File::open(&path).ok()?, &mut head).ok()?;
    let line = std::str::from_utf8(&head[..n]).ok()?.lines().next()?;
    // `// featherplay player {id}-{variant} sts {sts} ejs {version}`
    let mut w = line.strip_prefix("// featherplay player ")?.split(' ');
    let (pid, _, sts, _, ejs) = (w.next()?, w.next()?, w.next()?, w.next()?, w.next()?);
    let sts = sts
        .parse()
        .ok()
        .filter(|&sts| pid == key.to_string() && ejs == EJS_VERSION && key.variant.accepts(sts))?;
    Some(Player {
        key: key.clone(),
        sts,
        path,
    })
}

/// The files in `players` with this extension, oldest first.
fn files(players: &Path, extension: &str) -> Vec<(SystemTime, PathBuf)> {
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(players)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let p = e.ok()?.path();
            let ok = p.extension().is_some_and(|x| x == extension);
            ok.then(|| Some((p.metadata().ok()?.modified().ok()?, p)))?
        })
        .collect();
    files.sort();
    files
}

/// The newest installed player that `good` takes: what answers while a page's own player
/// is being installed.
pub(super) fn newest(players: &Path, good: impl Fn(&PlayerKey) -> bool) -> Option<Player> {
    files(players, "js")
        .into_iter()
        .rev()
        .filter_map(|(_, p)| PlayerKey::parse(p.file_stem()?.to_str()?))
        .filter(good)
        .find_map(|key| installed(players, &key))
}

/// Saves a preprocessed player and drops all but the newest `KEEP_PLAYERS`, each with its
/// bytecode (`js`).
pub(super) fn install(
    players: &Path,
    key: &PlayerKey,
    sts: u64,
    pre: &str,
) -> std::io::Result<Player> {
    if !key.variant.accepts(sts) {
        return Err(std::io::Error::other("wrong timestamp for player variant"));
    }
    std::fs::create_dir_all(players)?;
    let path = players.join(format!("{key}.js"));
    let body = format!("// featherplay player {key} sts {sts} ejs {EJS_VERSION}\n{pre}");
    write_atomic(&path, body.as_bytes())?;
    // An earlier file's bytecode isn't this one's.
    let _ = std::fs::remove_file(js::bytecode_path(&path));
    // A legacy {id}.js never answers again. Drop it and its bytecode even if
    // there is room left, and don't let it displace a usable variant.
    let mut kept = 1;
    for (_, p) in files(players, "js")
        .into_iter()
        .rev()
        .filter(|(_, p)| *p != path)
    {
        let key = p
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(PlayerKey::parse);
        if kept < KEEP_PLAYERS && key.is_some() {
            kept += 1;
        } else {
            let _ = std::fs::remove_file(js::bytecode_path(&p));
            let _ = std::fs::remove_file(p);
        }
    }
    // A save cut short (a crash, the power) left its temporary file.
    for (written, part) in files(players, "part") {
        if written.elapsed().is_ok_and(|age| age > STRAY_AFTER) {
            let _ = std::fs::remove_file(part);
        }
    }
    Ok(Player {
        key: key.clone(),
        sts,
        path,
    })
}

/// Numbers the temporary files of `write_atomic`, so two writes of one file at once (two
/// installs of a player, or two saves of the state) each rename their own.
static WRITES: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension(format!(
        "{}-{}.part",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    let written = std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// Loads `player` once, which saves its bytecode: the first song it answers then loads it
/// in ~15 ms instead of compiling 4 MB of JS (~190 ms).
pub(super) async fn warm(player: &Player) {
    let path = player.path.clone();
    let warmed = crate::task::blocking(move || js::warm(&path)).await;
    if let Err(e) = warmed.map_err(|e| e.to_string()).and_then(|w| w) {
        log::warn!("player {} didn't answer once loaded: {e}", player.key);
    }
}

/// Why a player couldn't be preprocessed.
pub(super) enum PreprocessError {
    /// The work didn't start, so nothing is known about the player.
    NotStarted(NativeError),
    /// EJS ran on the player and failed, or ran past its own time limit, and said so.
    Unsolved(NativeError),
    /// The child preprocessing it ended before it said how it went (killed, crashed, hung
    /// past its own limit): nothing is known about the player, and it's tried again later.
    Interrupted(NativeError),
}

/// `work` on the blocking pool: it waits for a QuickJS thread, which an async thread
/// never does.
async fn blocking(
    work: impl FnOnce() -> Result<String, String> + Send + 'static,
) -> Result<String, PreprocessError> {
    crate::task::blocking(work)
        .await
        .map_err(|e| PreprocessError::NotStarted(failed(e)))?
        .map_err(|e| PreprocessError::Unsolved(failed(e)))
}

/// Runs the process that preprocesses a player (`crate::preprocess_stdio`): the player's
/// JS goes to its stdin, the preprocessed player comes from its stdout. Killed at
/// `timeout`, or when the future is dropped.
async fn run_with_stdin(
    cmd: tokio::process::Command,
    stdin: &[u8],
    timeout: Duration,
) -> Result<String, PreprocessError> {
    let not_started =
        |e: String| PreprocessError::NotStarted(failed(format!("starting the preprocessor: {e}")));
    // Starting a process blocks for as long as an antivirus checks the exe, and a 30 MB one
    // can take a few hundred ms: not on an async thread, where resolves run.
    let mut child = crate::task::blocking(move || crate::sidecars::spawn(cmd))
        .await
        .map_err(|e| not_started(e.to_string()))?
        .map_err(|e| not_started(e.to_string()))?;
    // Held for the run: if the app exits or crashes, the job's handle closes and the child
    // (~205 MB) ends with it instead of running out its own time limit.
    #[cfg(windows)]
    let process = child.raw_handle();
    #[cfg(not(windows))]
    let process = child.id();
    let _job = match process {
        Some(process) => featherplay_platform::process::kill_on_close(process)
            .inspect_err(|e| log::warn!("the preprocessor isn't tied to the app: {e}"))
            .ok(),
        None => None,
    };
    let unsolved = |m: String| PreprocessError::Unsolved(failed(m));
    let mut pipe = child
        .stdin
        .take()
        .expect("the caller's command pipes stdin");
    let run = async {
        // The child reads all of it before it writes, so nothing waits on a full pipe.
        pipe.write_all(stdin).await?;
        drop(pipe);
        child.wait_with_output().await
    };
    // A child that hangs past its own limit, or whose pipes broke, says nothing of the
    // player either.
    let interrupted = |m: String| PreprocessError::Interrupted(failed(m));
    let out = tokio::time::timeout(timeout, run)
        .await
        .map_err(|_| interrupted("the preprocessor timed out".into()))?
        .map_err(|e| interrupted(format!("the preprocessor: {e}")))?;
    if !out.status.success() {
        return Err(child_failed(
            out.status.code(),
            &String::from_utf8_lossy(&out.stderr),
        ));
    }
    String::from_utf8(out.stdout)
        .ok()
        .filter(|player| !player.is_empty())
        .ok_or_else(|| unsolved("the preprocessor gave no player".into()))
}

/// Why a preprocessing child that exited with `code` and `stderr` failed: EJS failed when
/// it exits with 1 and says why (`preprocess_stdio`); one that ended without a reason was
/// killed or crashed, which says nothing of the player.
fn child_failed(code: Option<i32>, stderr: &str) -> PreprocessError {
    let e = failed(format!(
        "the preprocessor exited with {}: {}",
        code.unwrap_or(-1),
        crate::sidecars::tail(stderr, 300)
    ));
    if code == Some(1) && !stderr.trim().is_empty() {
        PreprocessError::Unsolved(e)
    } else {
        PreprocessError::Interrupted(e)
    }
}

impl Inner {
    /// Runs EJS on a player's JS, as `self.preprocessor` says. A child that can't be
    /// started (an antivirus may refuse it) leaves the work to this process.
    pub(super) async fn preprocess(&self, js: String) -> Result<String, PreprocessError> {
        match &self.preprocessor {
            Preprocessor::Child(program) => {
                let mut cmd = crate::sidecars::hidden_command(program);
                cmd.arg(crate::PREPROCESS_ARG)
                    .stdin(std::process::Stdio::piped());
                match run_with_stdin(cmd, js.as_bytes(), PREPROCESS_TIMEOUT).await {
                    Err(PreprocessError::NotStarted(e)) => {
                        log::warn!("{e}; preprocessing the player in this process instead");
                        blocking(move || js::preprocess(&js)).await
                    }
                    result => result,
                }
            }
            Preprocessor::InProcess => blocking(move || js::preprocess(&js)).await,
            #[cfg(test)]
            Preprocessor::Stub(stub) => {
                let stub = stub.clone();
                blocking(move || stub(&js)).await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::tests::{FAKE_PLAYER, home};
    use proptest::prelude::*;

    #[test]
    fn the_sts_comes_from_the_player() {
        assert_eq!(
            player_sts("var a={signatureTimestamp:20752,b:1}"),
            Some(20752)
        );
        assert_eq!(player_sts("x.sts : 20391;"), Some(20391));
        assert_eq!(player_sts("signatureTimestamp:20800001,"), Some(20800001));
        assert_eq!(player_sts("sts:1; signatureTimestamp:123"), None);
        assert_eq!(player_sts("sts:123456789"), None);
    }

    proptest! {
        #[test]
        fn the_timestamp_round_trips_without_losing_its_suffix(
            name in prop::sample::select(vec!["sts", "signatureTimestamp"]),
            digits in "[1-9][0-9]{4,7}",
            space in "[ \\t\\n]{0,3}",
        ) {
            let js = format!("var x={{{name}{space}:{space}{digits}}};");
            let sts = player_sts(&js).unwrap();
            prop_assert_eq!(sts.to_string(), digits.as_str());
            prop_assert_eq!(Variant::Tcl.accepts(sts), digits.len() == 8 && digits.ends_with("001"));
        }
    }

    #[test]
    fn a_request_for_suffix_001_selects_the_matching_script() {
        let main = PlayerKey::new("1bc42161", Variant::Main).unwrap();
        let tcl = main.with_sts_001();
        assert_eq!(
            main.url("https://example.org"),
            "https://example.org/s/player/1bc42161/player_ias.vflset/en_US/base.js"
        );
        assert_eq!(
            tcl.url("https://example.org"),
            "https://example.org/s/player/1bc42161/player_ias_tcl.vflset/en_US/base.js"
        );
        assert!(main.variant.accepts(20800));
        assert!(!tcl.variant.accepts(20800));
        assert!(!tcl.variant.accepts(20800002));
        assert!(tcl.variant.accepts(20800001));
        assert_eq!(
            PlayerKey::new("75013312", Variant::Main)
                .unwrap()
                .with_sts_001()
                .url(""),
            "/s/player/75013312/tv-player-ias-tcl.vflset/tv-player-ias-tcl.js",
            "yt-dlp's override for this version"
        );
        assert_eq!(PlayerKey::parse(&tcl.to_string()), Some(tcl));
        assert_eq!(PlayerKey::parse("../aaaa0002-main"), None);
        assert_eq!(PlayerKey::parse("aaaa0002-../bad"), None);
    }

    #[test]
    fn a_page_script_names_its_variant() {
        let variant = |path| PlayerKey::for_page("6a2b8527", path).unwrap().variant;
        // What embed pages named on 2026-12-14, and before.
        assert_eq!(
            variant("player_embed_es6_tcl.vflset/it_IT/base.js"),
            Variant::Tcl
        );
        assert_eq!(
            variant("player_embed_es6.vflset/it_IT/base.js"),
            Variant::Main
        );
        assert_eq!(
            variant("player-plasma-ias-phone-tcl-en_US.vflset/base.js"),
            Variant::Tcl
        );
        assert_eq!(
            variant("tv-player-ias.vflset/tv-player-ias.js"),
            Variant::Main
        );
        assert_eq!(variant("player_tclx.vflset/en_US/base.js"), Variant::Main);
        assert_eq!(PlayerKey::for_page("../x", "base.js"), None);
    }

    #[test]
    fn variants_of_one_player_have_separate_caches() {
        let dir = home("variants");
        let main = PlayerKey::new("aaaa0001", Variant::Main).unwrap();
        let tcl = main.with_sts_001();
        let legacy = dir.join("aaaa0001.js");
        std::fs::write(&legacy, FAKE_PLAYER).unwrap();
        std::fs::write(js::bytecode_path(&legacy), b"old bytecode").unwrap();
        let first = install(&dir, &main, 20800, FAKE_PLAYER).unwrap();
        assert!(!legacy.exists() && !js::bytecode_path(&legacy).exists());
        std::fs::write(js::bytecode_path(&first.path), b"main bytecode").unwrap();
        assert_eq!(installed(&dir, &tcl), None);
        assert!(install(&dir, &tcl, 20800, FAKE_PLAYER).is_err());
        let second = install(&dir, &tcl, 20800001, FAKE_PLAYER).unwrap();
        assert_eq!(second.path, dir.join("aaaa0001-tcl.js"));
        assert!(js::bytecode_path(&first.path).is_file());
        assert_eq!(installed(&dir, &main), Some(first));
        assert_eq!(installed(&dir, &tcl), Some(second));
    }

    #[test]
    fn the_transform_cache_keeps_the_newest_players() {
        let root = home("cache");
        let dir = root.join("players");
        let main = |id| PlayerKey::new(id, Variant::Main).unwrap();
        let first = main("aaaa0001");
        assert_eq!(installed(&dir, &first), None);
        let p = install(&dir, &first, 20000, FAKE_PLAYER).unwrap();
        assert_eq!(installed(&dir, &first), Some(p.clone()));
        assert_eq!(p.sts, 20000);
        let text = std::fs::read_to_string(&p.path).unwrap();
        assert!(text.ends_with(FAKE_PLAYER), "the player follows the header");
        let bytecode = js::bytecode_path(&p.path);
        std::fs::write(&bytecode, b"its bytecode").unwrap();
        for (i, id) in ["aaaa0002", "aaaa0003", "aaaa0004"].iter().enumerate() {
            std::thread::sleep(Duration::from_millis(20));
            install(&dir, &main(id), 20001 + i as u64, FAKE_PLAYER).unwrap();
        }
        assert_eq!(installed(&dir, &first), None, "the oldest went");
        assert!(!bytecode.exists(), "and its bytecode with it");
        assert_eq!(newest(&dir, |_| true).unwrap().key, main("aaaa0004"));
        for id in ["aaaa0002", "aaaa0003", "aaaa0004"] {
            assert!(installed(&dir, &main(id)).is_some(), "{id}");
        }
        // Made by other EJS scripts: made again.
        let other =
            format!("// featherplay player bbbb0001-main sts 20752 ejs 0.8.0+ejs81\n{FAKE_PLAYER}");
        std::fs::write(dir.join("bbbb0001-main.js"), other).unwrap();
        assert_eq!(installed(&dir, &main("bbbb0001")), None);
    }

    /// A preprocessing child that ended without a reason (killed, crashed) says nothing of
    /// the player; one that failed says why on stderr.
    #[test]
    fn a_preprocessor_that_ends_without_a_reason_leaves_the_player_good() {
        let unsolved =
            |code, err: &str| matches!(child_failed(code, err), PreprocessError::Unsolved(_));
        assert!(unsolved(Some(1), "EJS: no n function"));
        assert!(!unsolved(Some(1), ""), "killed (TerminateProcess's code 1)");
        assert!(!unsolved(Some(-1_073_741_819), ""), "crashed");
        assert!(!unsolved(None, ""));
    }
}
