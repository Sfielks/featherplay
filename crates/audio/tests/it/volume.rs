use featherplay_audio::{loudness_gain, perceptual_gain};

#[test]
fn gain_curve() {
    for (slider, gain) in [
        (0.5, 0.125),
        (1.2, 1.0),
        (-1.0, 0.0),
        (0.0, 0.0),
        (1.0, 1.0),
        (f32::NAN, 0.0),
    ] {
        assert_eq!(perceptual_gain(slider), gain, "{slider}");
    }
}

#[test]
fn a_song_louder_than_the_reference_is_turned_down_by_its_loudness() {
    // Stats for Nerds shows 5.3 dB of content loudness as "Normalized 54%".
    for (db, gain, tolerance) in [(5.3, 0.543, 1e-3), (7.17, 0.438, 1e-3), (20.0, 0.1, 1e-6)] {
        assert!(
            (loudness_gain(Some(db)) - gain).abs() < tolerance,
            "{db} dB"
        );
    }
}

#[test]
fn a_quieter_song_or_one_without_a_value_plays_unchanged() {
    for db in [Some(-4.5), Some(0.0), None, Some(f32::NAN)] {
        assert_eq!(loudness_gain(db), 1.0, "{db:?}");
    }
}
