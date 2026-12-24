//! Reading playlists from files, over the files in `tests/fixtures/playlist_import/`.

use std::path::Path;

use featherplay_controller::playlist_import::{
    Import, LeftOut, List, MAX_BYTES, MAX_LETTERS, MAX_SONGS, Song, Unreadable, read,
};
use proptest::prelude::*;

fn fixture(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/playlist_import");
    std::fs::read(dir.join(name)).expect(name)
}

/// "title | artist | album | seconds | isrc | id".
fn row(song: &Song) -> String {
    let seconds = song.seconds.map(|s| s.to_string()).unwrap_or_default();
    let isrc = song.isrc.as_deref().unwrap_or_default();
    let id = song.id.as_deref().unwrap_or_default();
    [&song.title, &song.artist, &song.album, &seconds, isrc, id].join(" | ")
}

/// A file, its lists with their number of songs, and one song: its list, its place, its row.
type Known = (
    &'static str,
    &'static [(&'static str, usize)],
    (usize, usize, &'static str),
);

#[test]
fn every_form_gives_the_songs_its_file_names() {
    #[rustfmt::skip]
    let files: &[Known] = &[
        ("tunemymusic-playlist.csv", &[("O Melhor da MPB", 6)],
            (0, 3, "Relicário - Ao Vivo | Cássia Eller | Acústico (Ao Vivo) |  | BRMCA0100113 | ")),
        ("tunemymusic-with-service-id.csv", &[("Favorite Songs", 4)],
            (0, 2, "怪獣 | Kry.exe & Nmy | 怪獣 - Single |  |  | ")),
        ("exportify-app.csv", &[("exportify-app", 4)],
            (0, 3, "Slow Jamz | Twista, Kanye West, Jamie Foxx | The College Dropout | 316 | USAT20303708 | ")),
        ("exportify-net.csv", &[("exportify-net", 7)],
            (0, 5, "I Don't Know Who You Are | Garfunkel and Oates | Slippery When Moist | 120 | USX9P1151461 | ")),
        ("spotify-own-data-Playlist1.json", &[("Slow evening", 3), ("From the radio", 4)],
            (1, 3, "Space Oddity - 2015 Remaster | David Bowie | David Bowie (aka Space Oddity) |  |  | ")),
        ("takeout-playlist-old-name-videos.csv", &[("takeout-playlist-old-name", 3)],
            (0, 2, " |  |  |  |  | M7lc1UVf-VE")),
        ("made-music-app-utf8-cr.txt", &[("made-music-app-utf8-cr", 3)],
            (0, 2, "Über den Dächern | Nordlicht | Über den Dächern | 274 |  | ")),
        ("made-music-app-utf16.txt", &[("made-music-app-utf16", 3)],
            (0, 2, "Über den Dächern | Nordlicht | Über den Dächern | 274 |  | ")),
        ("made-freeyourmusic.csv", &[("Slow evening", 3)],
            (0, 2, "Undertow | Night Freight |  | 3727 |  | ")),
    ];
    for (file, lists, (list, at, song)) in files {
        let got = read(&fixture(file), file).expect(file);
        let names: Vec<_> = got
            .lists
            .iter()
            .map(|l| (l.name.as_str(), l.songs.len()))
            .collect();
        assert_eq!(names, *lists, "{file}");
        assert_eq!(row(&got.lists[*list].songs[*at]), *song, "{file}");
        assert_eq!(got.left_out, LeftOut::default(), "{file}");
        assert!(!got.sides_guessed, "{file}");
    }
}

#[test]
fn forms_without_a_sample_and_files_that_are_no_list() {
    let one = |text: &[u8]| {
        let got = read(text, "Road trip.txt").expect("a list");
        assert_eq!(got.lists.len(), 1);
        assert_eq!(got.lists[0].name, "Road trip");
        let rows: Vec<String> = got.lists[0].songs.iter().map(row).collect();
        (rows.join("\n"), got.left_out, got.sides_guessed)
    };
    // Lines: Windows-1252, a numbered list, a dash inside the title, one line that is neither.
    let (rows, left_out, guessed) =
        one(b"Beyonc\xE9 - Halo\r\n2. Mira Sol \x96 Glasshouse - Live\r\nmy favourites\r\n");
    assert_eq!(
        rows,
        "Halo | Beyoncé |  |  |  | \nGlasshouse - Live | Mira Sol |  |  |  | "
    );
    assert_eq!((left_out.no_title, guessed), (1, true));
    // A Music app in another language: by its places. Bare quotes are letters there.
    let mut header = vec!["Spalte"; 31].join("\t");
    header.replace_range(..6, "Name");
    let song = [
        "\"Heroes", "Bowie", "", "Album", "", "", "", "", "", "", "", "371",
    ]
    .join("\t");
    let (rows, ..) = one(format!("{header}\n{song}\nHalo\tBeyoncé\t\t\"I am\n").as_bytes());
    assert_eq!(
        rows,
        "\"Heroes | Bowie | Album | 371 |  | \nHalo | Beyoncé | \"I am |  |  | "
    );
    // M3U, and its paths unread.
    let m3u =
        "#EXTM3U\n#EXTINF:215 tvg-id=\"x\",Kaito - Moss\nC:\\a - b.mp3\n#EXTINF:-1,Undertow\n";
    let (rows, _, guessed) = one(m3u.as_bytes());
    assert_eq!(rows, "Moss | Kaito |  | 215 |  | \nUndertow |  |  |  |  | ");
    assert!(!guessed);
    // A quoted column over two lines; an album among the songs; an endless name.
    let csv = format!(
        "Title;Artist;Type\n\"Halo \"\"live\"\"\nin Rome\";B;Song\nLemonade;B;Album\n{};B;Song\n",
        "x".repeat(MAX_LETTERS + 1)
    );
    let (rows, left_out, _) = one(csv.as_bytes());
    assert_eq!(rows, "Halo \"live\" in Rome | B |  |  |  | ");
    assert_eq!((left_out.not_songs, left_out.too_long), (1, 1));

    let mut many = "title,artist\n".to_owned();
    many.push_str(&"a,b\n".repeat(MAX_SONGS));
    assert!(read(many.as_bytes(), "x.csv").is_ok());
    many.push_str("a,b\n");
    for (bytes, why) in [
        (many.as_bytes(), Unreadable::TooManySongs),
        (&vec![b'a'; MAX_BYTES + 1], Unreadable::TooLarge),
        (b"PK\x03\x04rest", Unreadable::Packed),
        (b"title,artist\n", Unreadable::NoSongs),
        (b"{\"playlists\": 3}", Unreadable::NotAList),
        (
            b"Dear all,\nthe party is on Friday.\n",
            Unreadable::NotAList,
        ),
        (b"\x89PNG\r\n\x1A\n\0\0\0", Unreadable::NotAList),
    ] {
        assert_eq!(read(bytes, "x"), Err(why));
    }
}

/// Any name a file can hold: signs that CSV uses among them, no space at the ends.
fn name() -> impl Strategy<Value = String> {
    "[ -~äé夜\u{1F3B5}]{0,12}".prop_map(|s| s.trim().to_owned())
}

fn song() -> impl Strategy<Value = Song> {
    (
        name().prop_filter("a title", |t| !t.is_empty()),
        name(),
        name(),
        prop::option::of(1u32..5000),
    )
        .prop_map(|(title, artist, album, seconds)| Song {
            title,
            artist,
            album,
            seconds,
            ..Song::default()
        })
}

proptest! {
    #[test]
    fn any_bytes_end_in_songs_within_the_bounds_or_a_reason(
        start in prop::sample::select(vec![
            "", "{", "#EXTM3U\n#EXTINF:", "title,artist\n", "Name\tArtist\tTime\n", "\u{FEFF}",
            "aaaaaaaaaaa,2024-\n", "{\"tracks\":[{\"track\":\"",
        ]),
        middle in prop::collection::vec(any::<u8>(), 0..300),
        text in prop_oneof![
            "[a-z0-9 ,;|\t\"\r\n:.{}-]{0,300}",
            "[a-zé]{490,520}",
        ],
        end in prop::sample::select(vec!["", "\"}]}", "\""]),
    ) {
        for body in [&middle[..], text.as_bytes()] {
            let bytes = [start.as_bytes(), body, end.as_bytes()].concat();
            let Ok(got) = read(&bytes, "a/b\\c.csv") else { continue };
            prop_assert!(!got.lists.is_empty());
            for song in got.lists.iter().flat_map(|l| {
                assert!(!l.songs.is_empty() && l.name.chars().count() <= MAX_LETTERS);
                &l.songs
            }) {
                prop_assert!(!song.title.is_empty() || song.id.is_some());
                for text in [&song.title, &song.artist, &song.album] {
                    prop_assert!(text.chars().count() <= MAX_LETTERS);
                    prop_assert!(!text.contains(char::is_control) && text.trim() == text);
                }
            }
        }
    }

    #[test]
    fn a_list_written_as_a_table_is_read_the_same(
        songs in prop::collection::vec(song(), 1..12),
        separator in prop::sample::select(vec![',', ';', '\t', '|']),
        line_end in prop::sample::select(vec!["\n", "\r\n", "\r"]),
        always_quoted in any::<bool>(),
    ) {
        let write = |text: &str| {
            if always_quoted || text.contains([separator, '"']) {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text.to_owned()
            }
        };
        let mut file = ["Track name", "Artist name", "Album", "Duration"].join(&separator.to_string());
        for song in &songs {
            let seconds = song.seconds.map(|s| s.to_string()).unwrap_or_default();
            let columns = [&song.title, &song.artist, &song.album, &seconds].map(|c| write(c));
            file.push_str(line_end);
            file.push_str(&columns.join(&separator.to_string()));
        }
        let want = Import {
            lists: vec![List { name: "Mine".to_owned(), songs }],
            left_out: LeftOut::default(),
            sides_guessed: false,
        };
        prop_assert_eq!(read(file.as_bytes(), "Mine.csv"), Ok(want));
    }
}
