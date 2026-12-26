use super::*;
use crate::{Lyrics, lrc, lrclib::Record};
use proptest::prelude::*;

fn edition(text: &str) -> (Vec<Line>, Option<Companion>) {
    let record = Record {
        synced_lyrics: Some(text.into()),
        ..Record::default()
    };
    let (Lyrics::Synced(lines), companion) = record.with_companion().unwrap() else {
        panic!("lost the clock");
    };
    assert_eq!(
        record.first_line().as_deref(),
        lines
            .iter()
            .map(|l| l.text.as_str())
            .find(|t| !t.is_empty())
    );
    (lines, companion)
}

#[test]
fn ordinary_readings_leave_unproven_answers_on_their_own_lines() {
    let pairs = [
        ("ちょっと歩く", "Chotto aruku"),
        ("コーヒーを飲む", "Koohii wo nomu"),
        ("Coffee を飲む", "Coffee wo nomu"),
        ("ピンクのファイル", "Pinku no fairu"),
        ("しんぶんを読む", "Shimbun wo yomu"),
        ("きょうのきっぷ", "Kyō no kippu"),
        ("時々かく", "Tokidoki kaku"),
        ("中から出る", "Naka kara deru"),
        ("箱の中か", "Hako no naka ka"),
        ("3つのケース", "3 tsu no keesu"),
        ("밥을 먹어요", "Babeul meogeoyo"),
        ("책을 읽어요", "Chaegeul ilgeoyo"),
        ("집에 있어요", "Jibe isseoyo"),
        ("물을 마셔요", "Mureul masyeoyo"),
        ("문을 닫아요", "Muneul dadayo"),
        ("길을 걸어요", "Gireul georeoyo"),
        ("먹어", "Meogeo"),
        ("수업이 끝나요", "Sueobi kkeunnayo"),
        ("사과를 잘라요", "Sagwareul jallayo"),
    ];
    let mut text = String::new();
    for (a, b) in pairs {
        text.push_str(&format!("{a}\n{b}\n"));
    }
    let extra = "Coffee を飲む\nTea wo nomu\n3つのケース\n4 tsu no keesu\n蓝色包裹\nLan se bao guo\nおう\nOh\nあ\nA\n今の紙\nI no go";
    let (words, other) = plain(&(text + extra)).unwrap();
    assert!(words.ends_with(extra));
    for (i, (a, b)) in pairs.iter().enumerate() {
        assert_eq!(words.lines().nth(i), Some(*a));
        assert_eq!(other.rows[i].as_deref(), Some(*b));
    }
    assert_eq!(other.rows.len(), pairs.len() + extra.lines().count());
    assert!(other.rows[pairs.len()..].iter().all(Option::is_none));
    for spelling in ["kyou", "kyoo", "kyo", "kyō", "kyoh"] {
        let text = format!("きょうは晴れ\n{spelling} wa hare\n").repeat(4);
        let timed = text
            .lines()
            .enumerate()
            .map(|(i, s)| format!("[0:{}]{s}\n", i / 2))
            .collect::<String>();
        assert_eq!(edition(&timed).0.len(), 4, "{spelling}");
    }
}

#[test]
fn keep_english_interludes_and_gaps_in_a_song_with_paired_stamps() {
    let text = "[00:01]青い小包\n[00:01]Aoi kozutsumi\n\
                [00:05]黄色い小包\n[00:05]Kiiroi kozutsumi\n\
                [00:09]Parcel number eight\n[00:10]\n\
                [00:13]赤い小包\n[00:13]Akai kozutsumi\n\
                [00:17]黒い小包\n[00:17]Kuroi kozutsumi";
    let (lines, other) = edition(text);
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[2].text, "Parcel number eight");
    assert_eq!(lines[3].text, "");
    let other = other.unwrap();
    assert_eq!(other.language, None);
    assert_eq!(&other.rows[2..4], &[None, None]);
    assert_eq!(other.rows[4].as_deref(), Some("Akai kozutsumi"));

    let mut word_provider = lines.clone();
    word_provider.remove(3);
    let aligned = other.for_lines(&lines, &word_provider).unwrap();
    assert_eq!(aligned.rows[3], other.rows[4]);
    word_provider[2].text.push('!');
    assert!(other.for_lines(&lines, &word_provider).is_none());
}

#[test]
fn translations_have_a_language_and_uncertain_readings_stay_out() {
    let spanish = [
        "Para mi casa",
        "No sé qué pasa",
        "Para los dos",
        "Un día más",
        "Que llueva",
        "Para mis amigos",
    ];
    let text: String = spanish
        .iter()
        .enumerate()
        .map(|(i, reply)| format!("[0:{i}]紙の機関車\n[0:{i}]{reply}\n"))
        .collect();
    let (lines, other) = edition(&text);
    assert_eq!(other.map(|o| o.language), None);
    assert_eq!(lines.len(), 12);
    for (extra, expected) in [
        ("My paper engine", Some(Some("en"))),
        ("Minha caixa de papel", Some(Some("pt-BR"))),
        ("?? xpr", None),
    ] {
        let text: String = (1..=6)
            .map(|i| format!("[0:{i}]紙の機関車\n[0:{i}]{extra}\n"))
            .collect();
        let (lines, other) = edition(&text);
        assert_eq!(lines.len(), if expected.is_some() { 6 } else { 12 });
        assert_eq!(other.map(|o| o.language), expected);
    }
}

#[test]
fn unstamped_lines_are_annotations_only_as_a_complete_set() {
    for (original, reading, lang) in [
        ("白い自転車", "Shiroi jitensha", None),
        ("파란 소포", "Paran sopo", None),
        ("蓝色包裹", "Lán sè bāo guǒ", None),
        ("Синий пакет", "Siniy paket", None),
        ("طرد أزرق", "Tard azraq", None),
        ("白い自転車", "My white bicycle", Some("en")),
    ] {
        let text: String = (1..=6)
            .map(|i| format!("[0:{i}]{original}\n{reading}\n"))
            .collect();
        let (lines, other) = edition(&text);
        assert_eq!(lines.len(), 6);
        let other = other.unwrap();
        assert_eq!(other.language, lang);
        assert!(other.rows.iter().all(|l| l.as_deref() == Some(reading)));
        for replacement in ["", "Two\nlines"] {
            let (same, other) = edition(&text.replacen(reading, replacement, 1));
            assert_eq!(same, lines);
            assert_eq!(other, None);
        }
    }
}

#[test]
fn ambiguous_neighbours_keep_their_own_places() {
    for (first, second, ms) in [
        ("My paper parcel", "紙の小包", 0),
        ("紙の小包", "♪", 0),
        ("紙の小包", "XYZ", 100),
        ("紙の小包", "파란 소포", 0),
    ] {
        let text: String = (1..=6)
            .map(|i| format!("[0:{i}]{first}\n[0:{i}.{ms:03}]{second}\n"))
            .collect();
        let (lines, companion) = edition(&text);
        assert_eq!(lines.len(), 12);
        assert!(companion.is_none());
    }
}

#[test]
fn unmatched_breaks_even_on_identical_clocks_never_supply_readings() {
    let mut text: String = (1..=10).map(|i| format!("[0:{i}]白い自転車\n")).collect();
    let original = lrc::parse(&text);
    for i in 1..=10 {
        let line = if i == 5 { "" } else { "Shiroi jitensha" };
        text.push_str(&format!("[0:{i}]{line}\n"));
    }
    let (lines, other) = edition(&text);
    assert_eq!(Some(lines), original);
    assert_eq!(other, None);
}

#[test]
fn plain_text_needs_more_than_alternating_scripts() {
    let words = "青い小包\n黄色い小包\n赤い小包\n黒い小包";
    let text = "青い小包\nAoi kozutsumi\n黄色い小包\nKiiroi kozutsumi\n赤い小包\nAkai kozutsumi\n黒い小包\nKuroi kozutsumi";
    let (original, other) = plain(text).unwrap();
    assert_eq!(original, words);
    assert_eq!(other.rows.len(), 4);
    assert!(plain(&"赤い小包\nAn evening delivery\n".repeat(12)).is_none());
    let chorus: String = words
        .lines()
        .map(|line| format!("{line}\nNo no\n"))
        .collect();
    assert!(plain(&chorus).is_none());
    assert!(
        plain("青い空\nCome on\n赤い月\nDance on\n遠い星\nRide on\n白い雲\nShine on").is_none()
    );
}

#[test]
fn never_pair_one_verse_a_triplet_or_two_unrelated_halves() {
    let mut text = String::new();
    for i in 1..=8 {
        text.push_str(&format!("[0:{i}]かばん\n[0:{i}]Kaban\n[0:{i}]가방\n"));
    }
    assert_eq!(edition(&text).0.len(), 24);
    let text: String = (1..=8).map(|i| format!("[0:{i}]かばん\n")).collect();
    let changed = format!("{text}[0:9]A bag\n[0:10]가방\n");
    assert_eq!(edition(&changed).0.len(), 10);
    let other: String = (20..28).map(|i| format!("[0:{i}]Kaban\n")).collect();
    assert_eq!(edition(&(text + &other)).0.len(), 16);
    assert_eq!(edition("[0:1]黄色い\n[0:1]Yellow\n[0:3]黒い").0.len(), 3);
}

// A pair of parts can even be written one after the other on the same clock.
const RESPONSES: &[([&str; 4], [&str; 4])] = &[
    (
        ["青い空", "赤い月", "遠い星", "白い雲"],
        ["Come on", "Dance on", "Ride on", "Shine on"],
    ),
    (
        ["파란 소포", "파란 우산", "파란 나무", "파란 책상"],
        ["Pass me by", "Pick it up", "Please go", "Play on"],
    ),
    (
        ["小鸟", "小山", "小船", "小雨"],
        ["Go on", "See me", "No go", "One more"],
    ),
    (
        ["青い空", "赤い月", "遠い星", "白い雲"],
        ["Mon amie", "Une amie", "On aime", "Une rose"],
    ),
    (
        ["青い切手", "赤い切手", "青い切手", "赤い切手"],
        ["You go", "I go", "You go", "I go"],
    ),
    (
        ["扉を開けて", "箱を開けて", "扉を開けて", "箱を開けて"],
        [
            "You knock twice",
            "You call back",
            "You knock twice",
            "You call back",
        ],
    ),
    (
        ["青い切手", "赤い切手", "白い切手", "黒い切手"],
        ["Aoi kitte", "Akai kitte", "oh", "Kuroi kitte"],
    ),
    (
        ["青い切手", "赤い切手", "白い切手", "黒い切手"],
        ["la la"; 4],
    ),
    (["たまご", "たまご", "たまご", "たまご"], ["Kumori"; 4]),
    (["空を見"; 4], ["O O O"; 4]),
    (["星空"; 4], ["You fly high"; 4]),
    (["青い Sky"; 4], ["You fly high"; 4]),
    (
        ["青い空", "赤い月", "遠い星", "白い雲"],
        ["Here I go", "Here I ride", "Here I hide", "Here I run"],
    ),
    (
        ["青い首輪", "赤い首輪", "白い首輪", "黒い首輪"],
        ["Aoi kubiwa"; 4],
    ),
    (
        ["红猫纸", "蓝狗船", "绿河水", "黑火牛"],
        [
            "Día más allá",
            "Está aquí tú",
            "Verás café así",
            "Jardín césped salí",
        ],
    ),
];

proptest! {
    #[test]
    fn one_changed_break_never_shifts_subsequent_readings(
        length in 10usize..70,
        missing in 0usize..70,
        keep_stamp in any::<bool>(),
    ) {
        let mut original = String::new();
        let mut added = String::new();
        let gap = missing % length;
        for i in 0..length {
            original.push_str(&format!("[0:{i}]白い自転車 {i}\n"));
            if i != gap {
                added.push_str(&format!("[0:{i}]Shiroi jitensha {i}\n"));
            } else if keep_stamp {
                added.push_str(&format!("[0:{i}]\n"));
            }
        }
        let sung = lrc::parse(&original);
        let (lines, other) = edition(&(original + &added));
        prop_assert_eq!(Some(lines), sung);
        prop_assert_eq!(other, None);
    }

    /// Only known spellings move into the reading. An unproven reply keeps
    /// its own words and time even across a reset or a clamping offset.
    #[test]
    fn adding_an_edition_preserves_every_original(
        drift in prop::collection::vec(0u32..=200, 5..40),
        offset in -7000i32..12000,
        blocks in any::<bool>(),
        reverse in any::<bool>(),
        reply in prop::option::of(0usize..40),
    ) {
        let reply = reply.map(|i| i % drift.len());
        let mut combined = format!("[offset:{offset}]\n");
        let mut second = String::new();
        let mut expected = Vec::new();
        for (i, ms) in drift.iter().enumerate() {
            let at = i * 3 + 1;
            let a = format!("[00:{at}]青い小包 {i}\n");
            let answer = if reply == Some(i) { "Oh" } else { "Aoi kozutsumi" };
            let b = format!("[00:{at}.{ms:03}]{answer} {i}\n");
            let start = at * 1000;
            let order = usize::from(reverse && !blocks);
            let reading = (reply != Some(i)).then(|| format!("Aoi kozutsumi {i}"));
            expected.push((start, order, format!("青い小包 {i}"), reading));
            if reply == Some(i) {
                expected.push((start + *ms as usize, 1 - order, format!("Oh {i}"), None));
            }
            if blocks {
                combined.push_str(&a);
                second.push_str(&b);
            } else if reverse {
                combined.push_str(&b);
                combined.push_str(&a);
            } else {
                combined.push_str(&a);
                combined.push_str(&b);
            }
        }
        let (lines, other) = edition(&(combined + &second));
        expected.sort_by_key(|r| (r.0, r.1));
        let other = other.unwrap();
        prop_assert_eq!(other.language, None);
        prop_assert_eq!(lines.len(), expected.len());
        prop_assert_eq!(other.rows.len(), expected.len());
        for (i, (ms, _, text, reading)) in expected.into_iter().enumerate() {
            let start = Duration::from_millis((ms as i64 - offset as i64).max(0) as u64);
            prop_assert_eq!(&lines[i], &Line { start, text });
            prop_assert_eq!(&other.rows[i], &reading);
        }
    }

    /// Real changes of language, no matter how regular, do not imply a
    /// second clock. Even a large offset can't turn these into pairs.
    #[test]
    fn mixed_songs_are_unchanged(
        picks in prop::collection::vec(0usize..6, 8..80),
        offset in 0u64..90_000,
        drift in prop_oneof![Just(0u64), Just(140), Just(250), Just(251), 0u64..=500],
        which in 0..RESPONSES.len(),
        blocks in any::<bool>(),
        repeats in 1usize..=4,
    ) {
        let choices = ["青い小包", "Parcel number eight", "파란 소포", "蓝色包裹", "Синий пакет", "طرد أزرق"];
        let mut text = format!("[offset:{offset}]\n");
        let mut original = Vec::new();
        for (i, pick) in picks.into_iter().enumerate() {
            let word = choices[pick];
            text.push_str(&format!("[0:{i}]{word}\n"));
            let ms = (i as u64 * 1000).saturating_sub(offset);
            original.push(Line { start: Duration::from_millis(ms), text: word.into() });
        }
        prop_assert_eq!(edition(&text), (original, None));

        // A whole song of replies, with close starts or even a shared stamp.
        // Construct the expected lines independently, before the offset clamps them.
        let (calls, replies) = RESPONSES[which];
        let mut timed = format!("[offset:{offset}]\n");
        let mut second = String::new();
        let mut untimed = String::new();
        let mut expected = Vec::new();
        for (i, (call, reply)) in calls.into_iter().zip(replies).cycle().take(calls.len() * repeats).enumerate() {
            for (ms, word, later) in [(0, call, false), (drift, reply, blocks)] {
                let at = i as u64 * 3_000 + ms;
                let part = if later { &mut second } else { &mut timed };
                part.push_str(&format!("[0:{}.{:03}]{word}\n", at / 1000, at % 1000));
                untimed.push_str(&format!("{word}\n"));
                expected.push(Line { start: Duration::from_millis(at.saturating_sub(offset)), text: word.into() });
            }
        }
        prop_assert_eq!(edition(&(timed + &second)), (expected, None));
        prop_assert!(plain(&untimed).is_none());
    }
}
