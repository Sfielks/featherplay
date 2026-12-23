//! The public count travels with the original album occurrence. Choose the
//! few standouts once, when the recording is read, before any filtering.
use featherplay_core::{i18n, tr};

#[derive(Default)]
pub(super) struct Plays {
    rows: Vec<Option<Count>>,
}

pub(super) struct Count {
    pub short: String,
    pub full: String,
    pub standout: bool,
}

impl Plays {
    pub(super) fn read(values: &[Option<u64>], tracks: usize) -> Self {
        let mut known: Vec<_> = values.iter().take(tracks).flatten().copied().collect();
        if known.is_empty() {
            return Self::default();
        }
        known.sort_unstable();
        let mid = known.len() / 2;
        let twice = u128::from(known[mid]) + u128::from(known[(known.len() - 1) / 2]);
        let rows = values
            .iter()
            .take(tracks)
            .map(|value| {
                let n = (*value)?;
                let standout = known.len() >= 5
                    && n > known[known.len() - 3]
                    && 2 * u128::from(n) >= 3 * twice;
                let (short, mut full) = format_count(n, i18n::selected());
                if standout {
                    full = tr!("{}, among the most played on this album", full);
                }
                Some(Count {
                    short,
                    full,
                    standout,
                })
            })
            .collect();
        Self { rows }
    }
    pub(super) fn any(&self) -> bool {
        !self.rows.is_empty()
    }
    pub(super) fn at(&self, index: usize) -> Option<&Count> {
        self.rows.get(index)?.as_ref()
    }
}

fn format_count(n: u64, code: &str) -> (String, String) {
    let brazil = code == "pt-BR";
    let point = if brazil { ',' } else { '.' };
    if n < 1000 {
        return (
            n.to_string(),
            featherplay_core::trn!(
                "{n} public play on YouTube Music" | "{n} public plays on YouTube Music" % n
            ),
        );
    }
    let (unit, suffix, word) = if n >= 1_000_000_000 {
        (
            1_000_000_000,
            if brazil { " bi" } else { "B" },
            tr!("billion"),
        )
    } else if n >= 1_000_000 {
        (1_000_000, if brazil { " mi" } else { "M" }, tr!("million"))
    } else {
        (1000, if brazil { " mil" } else { "K" }, tr!("thousand"))
    };
    let whole = n / unit;
    let tenth = (n % unit) * 10 / unit;
    let amount = if tenth == 0 {
        whole.to_string()
    } else {
        format!("{whole}{point}{tenth}")
    };
    (
        format!("{amount}{suffix}"),
        tr!("About {} {} public plays on YouTube Music", amount, word),
    )
}

#[test]
fn the_cutoff_needs_a_clear_lead_and_a_representative_album() {
    let marks = |counts: &[u64]| {
        let plays = Plays::read(
            &counts.iter().copied().map(Some).collect::<Vec<_>>(),
            counts.len(),
        );
        plays
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.as_ref()?.standout.then_some(i))
            .collect::<Vec<_>>()
    };
    assert_eq!(marks(&[36, 26, 12, 8, 2, 1]), [0]);
    assert_eq!(marks(&[32, 12, 36, 8, 2, 1]), [0, 2]);
    assert_eq!(marks(&[20, 18, 18, 5, 4, 3, 1]), [0]);
    assert!(marks(&[36, 32, 12, 8]).is_empty());
    assert!(marks(&[u64::MAX; 6]).is_empty());
    assert_eq!(
        format_count(4_600_000, "pt-BR"),
        (
            "4,6 mi".into(),
            tr!(
                "About {} {} public plays on YouTube Music",
                "4,6",
                tr!("million")
            )
        )
    );
    assert!(!format_count(4_600_000, "en").1.contains("000"));
    assert_eq!(format_count(999, "en").0, "999");
}
