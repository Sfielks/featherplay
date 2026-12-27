//! The UI, controller and desktop integrations share a single built-in gettext catalogue.

use featherplay_core::i18n;
use featherplay_store::Settings;

mod labels;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
}
use generated::CATALOG;

const PSEUDO: &str = "qps-ploc";

/// Select the language on startup and after settings changes. Lookups use the same
/// atomic selection as tr! and trn! on the controller and desktop threads.
pub(crate) struct Language;

impl Language {
    pub fn new(settings: &Settings) -> Self {
        let forced = std::env::var("FEATHERPLAY_LANGUAGE").ok();
        Self::choose(
            &settings.language,
            forced.as_deref(),
            &featherplay_platform::system::languages(),
        )
    }

    fn choose(setting: &str, forced: Option<&str>, preferred: &[String]) -> Self {
        let code = resolve(setting, forced, preferred);
        i18n::install(&CATALOG);
        i18n::select(code);
        rune::labels::set_locale(code);
        rune::set_labels(labels::name);
        Self
    }

    /// Return the translated template intact. Use featherplay_core::tr! with arguments
    /// for indexed interpolation, and trn! for count-dependent messages.
    pub fn tr(&self, msg: &'static str) -> String {
        i18n::text("", msg).to_owned()
    }
}

/// Only an explicit choice can select the debug pseudolocale. An invalid override
/// is ignored and an old or unknown setting follows the system.
fn resolve(setting: &str, forced: Option<&str>, preferred: &[String]) -> &'static str {
    let explicit = |code: &str| {
        if code == "en" {
            return Some("en");
        }
        CATALOG
            .languages
            .iter()
            .find(|l| l.code == code)
            .map(|l| l.code)
    };
    if let Some(code) = forced
        .map(str::trim)
        .and_then(explicit)
        .or_else(|| explicit(setting))
    {
        return code;
    }
    let available: Vec<_> = std::iter::once("en")
        .chain(
            CATALOG
                .languages
                .iter()
                .map(|l| l.code)
                .filter(|c| *c != PSEUDO),
        )
        .collect();
    i18n::best_match(preferred, &available).unwrap_or("en")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_choices_override_system_preferences() {
        let preferred = [PSEUDO.into(), "pt_BR".into()];
        for setting in ["system", "", "no-longer-bundled"] {
            assert_eq!(resolve(setting, None, &preferred), "pt-BR");
        }
        assert_eq!(
            resolve("system", None, &["en-US".into(), "pt".into()]),
            "en"
        );
        assert_eq!(resolve("en", Some("missing"), &preferred), "en");
        assert_eq!(resolve("en", Some(" pt-BR "), &[]), "pt-BR");
        assert_eq!(resolve("pt-BR", Some("en"), &preferred), "en");
        assert_eq!(
            resolve("en", Some(PSEUDO), &[]),
            if cfg!(debug_assertions) { PSEUDO } else { "en" }
        );
    }

    #[test]
    fn switching_changes_both_window_and_controller_messages() {
        use rune::{Label, labels::label};
        let ui = Language::choose("pt-BR", None, &[]);
        assert_eq!(
            [Label::Cut, Label::Copy, Label::Paste, Label::SelectAll].map(label),
            ["Cortar", "Copiar", "Colar", "Selecionar tudo"]
        );
        assert_eq!(label(Label::MatchCount(2, 5)), "2 de 5");
        assert_eq!(label(Label::Menu("Edit")), "Editar");
        assert_eq!(label(Label::About("featherplay")), "Sobre featherplay");
        assert_eq!(label(Label::MoreNestedLines(2)), "Mais 2 linhas aninhadas");
        assert_eq!(label(Label::Key("Space")), "Espaço");
        assert_eq!(rune::labels::locale().as_deref(), Some("pt-BR"));
        assert_eq!(ui.tr("Settings"), "Configurações");
        assert_eq!(ui.tr("Now playing: {}"), "Tocando agora: {}");
        assert_eq!(
            featherplay_core::tr!("Now playing: {}", "Água"),
            "Tocando agora: Água"
        );
        assert_eq!(
            featherplay_core::trn!("{n} song" | "{n} songs" % 0),
            "0 música"
        );
        let missing = "Missing catalogue entry";
        assert_eq!(ui.tr(missing), missing);
        if cfg!(debug_assertions) {
            Language::choose(PSEUDO, None, &[]);
            assert_eq!(ui.tr("Settings"), "[Settings]");
            assert_eq!(label(Label::Cut), "[Cut]");
        }
        Language::choose("en", None, &[]);
        assert_eq!(label(Label::SelectAll), "Select All");
        assert_eq!(rune::labels::locale().as_deref(), Some("en"));
        assert_eq!(ui.tr("Settings"), "Settings");
        assert_eq!(
            featherplay_core::trn!("{n} song" | "{n} songs" % 0),
            "0 songs"
        );
    }
}
