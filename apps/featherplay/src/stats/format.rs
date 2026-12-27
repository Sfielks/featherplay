//! Local calendar labels and listening durations shared by the page and settings.
use featherplay_controller::stats::Period;
use featherplay_core::{tr, trn};
use featherplay_platform::system::ClockFormat;
use featherplay_store::stats::civil;

/// "Mostly in the evening, 20:00 to 23:00": the busiest three hours from `h`.
pub(super) fn hours_line(h: u8, clock: ClockFormat) -> String {
    let start = u64::from(h) * 60;
    let (from, to) = (clock.time(start), clock.time(start + 180));
    match (h + 1) % 24 {
        5..=11 => tr!("Mostly in the morning, {} to {}", from, to),
        12..=16 => tr!("Mostly in the afternoon, {} to {}", from, to),
        17..=21 => tr!("Mostly in the evening, {} to {}", from, to),
        _ => tr!("Mostly at night, {} to {}", from, to),
    }
}

/// "November 2026", "2026", "23–29 November"; all time has none.
pub(super) fn step_label(period: Period, from: i64, to: i64) -> String {
    let (y, m, d) = civil(from);
    match period {
        Period::Week => {
            let (y2, m2, d2) = civil(to - 1);
            if m == m2 {
                format!("{d}–{d2} {}", month(m))
            } else if y == y2 {
                format!("{d} {} – {d2} {}", month(m), month(m2))
            } else {
                format!("{d} {} {y} – {d2} {} {y2}", month(m), month(m2))
            }
        }
        Period::Month => format!("{} {y}", month(m)),
        Period::Year => y.to_string(),
        Period::All => String::new(),
    }
}

/// Time listened: "1,204 h 05 min", "38 h 20 min", "45 min".
pub(super) fn listened(secs: u64) -> String {
    if (1..60).contains(&secs) {
        return tr!("{} s", secs);
    }
    let minutes = secs / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => tr!("{} min", m),
        (h, m) => tr!("{} h {} min", count(h), format!("{m:02}")),
    }
}

/// A song row has room for minutes only, even for a short play.
pub(super) fn song_time(secs: u64) -> String {
    listened(if secs == 0 { 0 } else { secs.max(60) })
}

/// `n` with its thousands grouped by the language's separator: "3,456".
pub(crate) fn count(n: impl Into<u64>) -> String {
    let digits = n.into().to_string();
    let sep = tr!("thousands separator" => ",");
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * sep.len());
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

pub(super) fn plays(n: u32) -> String {
    trn!("{} play" | "{} plays" % n, count(n))
}

/// "16 November".
pub(crate) fn date(day: i64) -> String {
    let (_, m, d) = civil(day);
    format!("{d} {}", month(m))
}

/// Monday 0.
pub(super) fn weekday_of(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

pub(super) fn month(m: u32) -> &'static str {
    match m {
        1 => tr!("January"),
        2 => tr!("February"),
        3 => tr!("March"),
        4 => tr!("April"),
        5 => tr!("May"),
        6 => tr!("June"),
        7 => tr!("July"),
        8 => tr!("August"),
        9 => tr!("September"),
        10 => tr!("October"),
        11 => tr!("November"),
        _ => tr!("December"),
    }
}

pub(super) fn month_short(m: u32) -> &'static str {
    match m {
        1 => tr!("month" => "Jan"),
        2 => tr!("month" => "Feb"),
        3 => tr!("month" => "Mar"),
        4 => tr!("month" => "Apr"),
        5 => tr!("month" => "May"),
        6 => tr!("month" => "Jun"),
        7 => tr!("month" => "Jul"),
        8 => tr!("month" => "Aug"),
        9 => tr!("month" => "Sep"),
        10 => tr!("month" => "Oct"),
        11 => tr!("month" => "Nov"),
        _ => tr!("month" => "Dec"),
    }
}

pub(super) fn month_initial(m: u32) -> &'static str {
    match m {
        1 => tr!("month initial" => "J"),
        2 => tr!("month initial" => "F"),
        3 => tr!("month initial" => "M"),
        4 => tr!("month initial" => "A"),
        5 => tr!("month initial" => "M"),
        6 => tr!("month initial" => "J"),
        7 => tr!("month initial" => "J"),
        8 => tr!("month initial" => "A"),
        9 => tr!("month initial" => "S"),
        10 => tr!("month initial" => "O"),
        11 => tr!("month initial" => "N"),
        _ => tr!("month initial" => "D"),
    }
}

pub(super) fn weekday(d: usize) -> &'static str {
    match d {
        0 => tr!("Monday"),
        1 => tr!("Tuesday"),
        2 => tr!("Wednesday"),
        3 => tr!("Thursday"),
        4 => tr!("Friday"),
        5 => tr!("Saturday"),
        _ => tr!("Sunday"),
    }
}

pub(super) fn weekday_short(d: usize) -> &'static str {
    match d {
        0 => tr!("weekday" => "Mon"),
        1 => tr!("weekday" => "Tue"),
        2 => tr!("weekday" => "Wed"),
        3 => tr!("weekday" => "Thu"),
        4 => tr!("weekday" => "Fri"),
        5 => tr!("weekday" => "Sat"),
        _ => tr!("weekday" => "Sun"),
    }
}

pub(super) fn weekday_initial(d: usize) -> &'static str {
    match d {
        0 => tr!("weekday initial" => "M"),
        1 => tr!("Tuesday initial" => "T"),
        2 => tr!("weekday initial" => "W"),
        3 => tr!("Thursday initial" => "T"),
        4 => tr!("weekday initial" => "F"),
        5 => tr!("Saturday initial" => "S"),
        _ => tr!("Sunday initial" => "S"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use featherplay_store::stats::days_from_civil;

    #[test]
    fn song_minutes_agree_with_the_total_after_the_first_minute() {
        assert_eq!(song_time(0), listened(0));
        assert_eq!(song_time(30), listened(60));
        for seconds in [60, 355, 3599, 3600, 3601, u64::MAX] {
            assert_eq!(song_time(seconds), listened(seconds));
        }
    }

    #[test]
    fn a_short_listen_is_distinct_from_silence() {
        for seconds in [1, 13, 59] {
            assert_ne!(listened(seconds), listened(0));
            assert_ne!(listened(seconds), listened(60));
        }
    }

    #[test]
    fn a_week_crossing_new_year_labels_both_years_and_ends_on_sunday() {
        let from = days_from_civil(2026, 12, 28);
        assert_eq!(
            step_label(Period::Week, from, from + 7),
            format!("28 {} 2026 – 3 {} 2027", month(12), month(1))
        );
    }
}
