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

#[test]
fn found_handles_expansions_holes_non_normalized_queries_and_ascii_boundaries() {
    use featherplay_core::text::{folded, found, holds};
    let q = |s: &str| -> Vec<char> { folded(s).collect() };

    // Lowercase expansion: U+0130 ('İ') lowers to ['i', '\u{0307}'].
    assert_eq!(found("İstanbul", &['i']), Some(0..2));
    assert_eq!(found("İstanbul", &['i', '\u{0307}']), Some(0..2));
    assert_eq!(found("İstanbul", &['i', '\u{0307}', 's']), Some(0..3));
    assert_eq!(found("İstanbul", &['i', 's']), None);
    assert_eq!(found("İstanbul", &['\u{0307}', 's']), None);
    assert_eq!(found("aİstanbul", &['a', 'i']), Some(0..3));
    assert_eq!(found("aİstanbul", &['a', 'i', 's']), None);
    assert_eq!(found("İİ", &['i', '\u{0307}', 'i']), Some(0..4));

    // Non-ASCII character folding to ASCII via Unicode case folding and Letterlike holes.
    assert_eq!(found("Kelvin", &q("ke")), Some(0..4));
    assert_eq!(found("𝑎ℎ𝑧", &q("hz")), Some(4..11));
    assert_eq!(found("𝔅𝔩𝔬𝔬𝔡𝔪𝔬𝔬𝔫", &q("moon")), Some(20..36));

    // Non-normalized queries (uppercase or un-folded chars never match folded output).
    assert_eq!(found("abc", &['A']), None);
    assert_eq!(found("ABC", &['A']), None);
    assert_eq!(found("abc", &['a', 'B']), None);
    assert_eq!(found("𝐀bc", &['𝐀']), None);
    assert_eq!(found("abc", &['𝐀']), None);
    assert_eq!(found("abc", &['é']), None);
    assert_eq!(found("abc", &['a', 'é']), None);
    assert!(!holds("abc", &['A']));
    assert!(holds("abc", &[]));

    // ASCII punctuation adjacent to A-Z / a-z must not alias under case folding.
    assert_eq!(found("@[{`", &['a']), None);
    assert_eq!(found("a@b", &['@']), Some(1..2));
    assert_eq!(found("a`b", &['@']), None);
    assert_eq!(found("a@b", &['`']), None);
    assert_eq!(found("a[b", &['{']), None);
    assert_eq!(found("a{b", &['[']), None);
}

fn reference_found(title: &str, query: &[char]) -> Option<std::ops::Range<usize>> {
    use featherplay_core::text::plain_char;
    let (&first, _) = query.split_first()?;
    title.char_indices().find_map(|(at, c)| {
        if plain_char(c).to_lowercase().next() != Some(first) {
            return None;
        }
        let mut want = query.iter();
        for (i, c) in title[at..].char_indices() {
            for f in plain_char(c).to_lowercase() {
                match want.as_slice().first() {
                    Some(&w) if w == f => {
                        want.next();
                    }
                    Some(_) => return None,
                    None => break,
                }
            }
            if want.as_slice().is_empty() {
                return Some(at..at + i + c.len_utf8());
            }
        }
        None
    })
}

fn tricky_char() -> impl proptest::strategy::Strategy<Value = char> {
    proptest::sample::select(vec![
        'a', 'b', 'c', 'A', 'B', 'C', 'z', 'Z', '0', '9', ' ', '-', '@', '`', '[', '{', 'é', 'É',
        'ß', 'İ', 'i', 'I', '\u{0307}', 'K', 'k', 'K', 'К', 'к', 'Α', 'α', '東', '京', '한', '𝐀',
        '𝐚', '𝑎', 'ℎ', 'ℬ', 'ℯ', 'ℭ', 'ℂ', '𝙡', '𝚤', '𝚥', '𝟎', '𝟿', '𝚨', '★',
    ])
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

    /// Oracle check against the reference scan across ASCII, styled math, Letterlike holes,
    /// lowercase expansions, multilingual scripts and both folded and non-normalized queries.
    #[test]
    fn matches_reference_and_preserves_invariants(
        title_chars in proptest::collection::vec(tricky_char(), 0..20),
        query_chars in proptest::collection::vec(tricky_char(), 0..6),
        fold_query in proptest::bool::ANY,
    ) {
        use featherplay_core::text::{folded, found, holds, plain, plain_char};
        let title: String = title_chars.into_iter().collect();
        let query: Vec<char> = if fold_query {
            let raw: String = query_chars.into_iter().collect();
            folded(&raw).collect()
        } else {
            query_chars
        };

        let expected = reference_found(&title, &query);
        proptest::prop_assert_eq!(found(&title, &query), expected.clone());
        proptest::prop_assert_eq!(holds(&title, &query), query.is_empty() || expected.is_some());

        let expected_folded: Vec<char> = title
            .chars()
            .map(plain_char)
            .flat_map(char::to_lowercase)
            .collect();
        let mut iter = folded(&title);
        let (lo, hi) = iter.size_hint();
        let actual_folded: Vec<char> = iter.by_ref().collect();
        proptest::prop_assert_eq!(&actual_folded, &expected_folded);
        proptest::prop_assert!(lo <= actual_folded.len());
        if let Some(h) = hi {
            proptest::prop_assert!(actual_folded.len() <= h);
        }
        proptest::prop_assert_eq!(iter.next(), None);

        // Idempotence and zero-allocation borrow parity of plain and plain_char.
        let p = plain(&title);
        let p2 = plain(&p);
        proptest::prop_assert!(matches!(p2, Cow::Borrowed(_)));
        proptest::prop_assert_eq!(p2.as_ref(), p.as_ref());
        for c in title.chars() {
            proptest::prop_assert_eq!(plain_char(plain_char(c)), plain_char(c));
        }
    }
}
