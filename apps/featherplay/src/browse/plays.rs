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
                let (short, number) = format_count(n, i18n::selected());
                let full = if standout {
                    tr!(
                        "{} public plays on YouTube Music, among the most played on this album",
                        number
                    )
                } else if n == 1 {
                    tr!("1 public play on YouTube Music").to_owned()
                } else {
                    tr!("{} public plays on YouTube Music", number)
                };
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
    let (point, separator) = if brazil { (',', '.') } else { ('.', ',') };
    let digits = n.to_string();
    let mut full = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            full.push(separator);
        }
        full.push(c);
    }
    let units = if brazil {
        [(1000, " mil"), (1_000_000, " mi"), (1_000_000_000, " bi")]
    } else {
        [(1000, "K"), (1_000_000, "M"), (1_000_000_000, "B")]
    };
    let Some((unit, suffix)) = units.into_iter().rev().find(|&(unit, _)| n >= unit) else {
        return (digits, full);
    };
    let tenth = (n % unit) * 10 / unit;
    let whole = n / unit;
    let short = if tenth == 0 || whole >= 100 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}{point}{tenth}{suffix}")
    };
    (short, full)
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
        ("4,6 mi".into(), "4.600.000".into())
    );
}
