//! Skip silence's marks, remembered per song: `{cache}/silences.json`.

use featherplay_store::silence_cache::{CAP, SilenceCache, SongSilences};

use crate::home::TestHome;

fn silences(n: u64) -> SongSilences {
    SongSilences {
        rate: 48_000,
        frames: 11_520_000 + n,
        runs: vec![(0, 48_000), (4_800_000, 144_000 + n)],
    }
}

#[test]
fn the_oldest_song_goes_past_the_cap() {
    let home = TestHome::new("silences-cap");
    let mut cache = SilenceCache::load(&home.paths());
    for i in 0..CAP as u64 {
        cache.insert(&format!("vid-{i}"), silences(i));
    }
    // Scanned again (another stream of it): the newest now, so it stays.
    cache.insert("vid-0", silences(0));
    cache.insert("one-more", silences(9));
    cache.save().expect("save");
    // An older or externally edited file can also exceed today's limit.
    let mut saved: serde_json::Value = serde_json::from_slice(&cache.to_bytes().unwrap()).unwrap();
    let songs = saved["songs"].as_array_mut().unwrap();
    assert_eq!(songs.len(), CAP);
    songs.insert(
        0,
        serde_json::json!({"id":"too-old", "rate":48000, "frames":1, "runs":[]}),
    );
    std::fs::write(cache.path(), saved.to_string()).unwrap();
    let back = SilenceCache::load(&home.paths());
    assert_eq!(back.get("too-old"), None);
    assert_eq!(back.get("vid-1"), None, "the oldest went");
    assert_eq!(back.get("vid-0"), Some(&silences(0)));
    assert_eq!(back.get("vid-2"), Some(&silences(2)));
    assert_eq!(back.get("one-more"), Some(&silences(9)));
}

#[test]
fn a_damaged_file_reads_as_empty() {
    let home = TestHome::new("silences-damaged");
    let paths = home.paths();
    std::fs::create_dir_all(&paths.cache).expect("cache dir");
    // Cut short, or zeroed or empty after a power cut.
    for damaged in [&b"{\"songs\": [1, 2"[..], &[0; 64], b""] {
        std::fs::write(paths.cache.join("silences.json"), damaged).expect("write");
        assert_eq!(SilenceCache::load(&paths).get("vid-a"), None);
    }
    let mut cache = SilenceCache::load(&paths);
    cache.insert("vid-a", silences(1));
    cache.save().expect("save over it");
    assert_eq!(SilenceCache::load(&paths).get("vid-a"), Some(&silences(1)));
}
