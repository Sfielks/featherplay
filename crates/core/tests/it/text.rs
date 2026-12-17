//! `text::plain`: titles in Unicode's styled maths letters, shown as plain letters.

use std::borrow::Cow;

use featherplay_core::text::plain;

#[test]
fn styled_letters_fold_to_plain_ones() {
    let table = [
        // Bold, bold italic, italic (its h lives in Letterlike Symbols).
        ("𝐀𝐳", "Az"),
        ("𝑨𝒛", "Az"),
        ("𝑎ℎ𝑧", "ahz"),
        // Script, with its holes.
        ("ℬℰℱℋℐℒℳℛℯℊℴ", "BEFHILMRego"),
        ("𝒜𝓏", "Az"),
        ("𝓐𝔃", "Az"),
        // Fraktur, with its holes: "Bloodmoon".
        ("𝔅𝔩𝔬𝔬𝔡𝔪𝔬𝔬𝔫", "Bloodmoon"),
        ("ℭℌℑℜℨ", "CHIRZ"),
        ("𝕬𝖟", "Az"),
        // Double-struck, with its holes.
        ("𝔸𝕫", "Az"),
        ("ℂℍℕℙℚℝℤ", "CHNPQRZ"),
        // Sans-serif, its bold, italic and bold italic: "luu".
        ("𝖠𝗓", "Az"),
        ("𝗔𝘇", "Az"),
        ("𝘈𝘻", "Az"),
        ("𝙡𝙪𝙪", "luu"),
        // Monospace, the last of the letters.
        ("𝙰𝚣", "Az"),
        // Dotless i and j.
        ("𝚤𝚥", "ij"),
        // Digits: bold, double-struck, sans, sans bold, monospace.
        ("𝟎𝟗𝟘𝟡𝟢𝟫𝟬𝟵𝟶𝟿", "0909090909"),
        // Mixed with plain text, spaces and punctuation kept.
        ("𝙡𝙪𝙪 - 𝓗𝓮𝓵𝓵𝓸 (Remix) 𝟐𝟎𝟐𝟒", "luu - Hello (Remix) 2024"),
        // Left alone: the maths Greek, other scripts, emoji, ordinary letterlike signs.
        ("𝚨𝛂", "𝚨𝛂"),
        ("Beyoncé · 東京 · ★ · ℓ · ™", "Beyoncé · 東京 · ★ · ℓ · ™"),
        ("", ""),
    ];
    for (styled, shown) in table {
        assert_eq!(plain(styled), shown, "{styled:?}");
    }
}

#[test]
fn plain_text_is_borrowed() {
    assert!(matches!(plain("Around the World"), Cow::Borrowed(_)));
    assert!(matches!(plain("Beyoncé"), Cow::Borrowed(_)));
}

#[test]
fn found_is_where_the_title_first_holds_the_words_as_shown() {
    use featherplay_core::text::found;
    let q = |s: &str| -> Vec<char> { featherplay_core::text::folded(s).collect() };
    assert_eq!(found("One More Time", &q("more")), Some(4..8));
    assert_eq!(found("Discovery, Discovery", &q("disc")), Some(0..4));
    // Styled letters and capitals match as they show.
    assert_eq!(found("𝐃𝐚 Funk", &q("da")), Some(0..8));
    assert_eq!(found("Café", &q("CAFÉ")), Some(0..5));
    assert_eq!(found("Aerodynamic", &q("xyz")), None);
    assert_eq!(found("Anything", &[]), None);
}

proptest::proptest! {
    /// `found` agrees with `holds`, and its span lies on the title's char boundaries and
    /// holds the words itself.
    #[test]
    fn found_agrees_with_holds(title in "\\PC{0,24}", word in "\\PC{1,4}") {
        use featherplay_core::text::{folded, found, holds};
        let query: Vec<char> = folded(&word).collect();
        let span = found(&title, &query);
        proptest::prop_assert_eq!(span.is_some(), holds(&title, &query));
        if let Some(r) = span {
            proptest::prop_assert!(title.is_char_boundary(r.start) && title.is_char_boundary(r.end));
            proptest::prop_assert!(holds(&title[r], &query));
        }
    }
}
