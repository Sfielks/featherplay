//! The blocked artists: `{config}/filters.json`.

use featherplay_core::model::{ArtistId, ArtistRef};
use featherplay_store::filters::{BlockedArtists, CAP, read, write};
use proptest::prelude::*;

use crate::home::TestHome;

fn artist(id: Option<&str>, name: &str) -> ArtistRef {
    ArtistRef {
        id: id.map(|i| ArtistId(i.into())),
        name: name.into(),
    }
}

#[test]
fn blocked_artists_load_back_and_an_empty_list_removes_the_file() {
    let home = TestHome::new("filters-round-trip");
    let paths = home.paths();
    let mut blocked = BlockedArtists::load(&paths);
    assert!(blocked.artists.is_empty());
    blocked.artists = vec![artist(Some("UC1"), "Lanterns"), artist(None, "Unlinked")];
    blocked.save().expect("save");
    assert_eq!(BlockedArtists::load(&paths).artists, blocked.artists);
    blocked.artists.clear();
    blocked.save().expect("save");
    assert!(!paths.config.join("filters.json").exists());
}

#[test]
fn a_damaged_file_reads_leniently() {
    assert!(read(b"not json").is_empty());
    assert!(read(b"[1, 2]").is_empty());
    let got = read(
        br#"{"artists":[{"id":"UC1","name":"A"},7,{"name":"  "},{"id":"","name":"B"},{"id":"UC2"}],"later":true}"#,
    );
    assert_eq!(
        got,
        [
            artist(Some("UC1"), "A"),
            artist(None, "B"),
            artist(Some("UC2"), "")
        ]
    );
}

#[test]
fn past_the_cap_the_oldest_go() {
    let many: Vec<ArtistRef> = (0..CAP + 3)
        .map(|i| artist(None, &format!("A{i}")))
        .collect();
    let back = read(&write(&many));
    assert_eq!(back.len(), CAP);
    assert_eq!(back[0].name, "A3");
}

fn an_artist() -> impl Strategy<Value = ArtistRef> {
    (proptest::option::of("[A-Za-z0-9_-]{1,24}"), "\\PC{0,30}").prop_map(|(id, name)| ArtistRef {
        id: id.map(ArtistId),
        name,
    })
}

proptest! {
    /// What's written reads back as it was, but for entries with neither an id nor a name.
    #[test]
    fn written_artists_read_back(artists in proptest::collection::vec(an_artist(), 0..20)) {
        let kept: Vec<ArtistRef> = artists
            .iter()
            .filter(|a| a.id.is_some() || !a.name.trim().is_empty())
            .cloned()
            .collect();
        prop_assert_eq!(read(&write(&artists)), kept);
    }

    /// Any bytes read without a panic.
    #[test]
    fn any_bytes_read(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = read(&bytes);
    }
}

#[test]
fn a_file_that_isnt_json_is_kept_aside_before_the_next_block() {
    let home = TestHome::new("filters-broken");
    let paths = home.paths();
    std::fs::create_dir_all(&paths.config).unwrap();
    std::fs::write(paths.config.join("filters.json"), b"\xff\xfe garbage").unwrap();

    let mut blocked = BlockedArtists::load(&paths);
    assert!(blocked.artists.is_empty());
    blocked.artists.push(artist(Some("UC1"), "One"));
    blocked.save().unwrap();
    let kept = crate::home::named(&paths.config, "filters.json.broken-");
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0]).unwrap(), b"\xff\xfe garbage");
}
