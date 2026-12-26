use featherplay_controller::stats::{Period, Unit, View};
use featherplay_core::tr;
use featherplay_platform::system::clock_format;
use featherplay_store::stats::civil;
use rune::{El, col, el, row};

use super::format::{
    hours_line, listened, month, month_initial, month_short, weekday, weekday_initial, weekday_of,
    weekday_short,
};
use crate::ui::{Theme, body, muted, section};

struct Bar {
    name: String,
    tick: String,
    heard: u64,
    future: bool,
}

fn strip(t: &Theme, bars: &[Bar], width: f32, height: f32) -> El {
    // A few seconds of a skipped song should not fill the whole chart.
    let peak = bars.iter().map(|b| b.heard).max().unwrap_or(0).max(60);
    let slot = width / bars.len().max(1) as f32;
    let mut chart = row().h(height);
    let mut ticks = row().h(22.);
    let mut next = 0.;
    for (i, bar) in bars.iter().enumerate() {
        let mut cell = col().grow(1.).min_w(0.).justify_end().items_center();
        if bar.future {
            cell = cell.child(el().size(3., 3.).radius(1.5).fill(t.border));
        } else {
            let label = format!("{} · {}", bar.name, listened(bar.heard));
            cell = cell.role("img").label(&label).help(label).hit();
            if bar.heard > 0 {
                let h = height * (bar.heard as f32 / peak as f32);
                cell = cell.child(
                    el().w((slot * 0.6).clamp(1., 12.))
                        .h(h.max(2.))
                        .radius(2.)
                        .fill(t.accent),
                );
            }
        }
        chart = chart.child(cell);

        // A clock label can span several narrow hour slots. Keep its anchor
        // inside the strip and drop adjacent ticks before they overlap.
        if !bar.tick.is_empty() {
            let w = 9. * bar.tick.chars().count() as f32 + 4.;
            let x = ((i as f32 + 0.5) * slot - w / 2.).clamp(0., (width - w).max(0.));
            if x >= next {
                ticks = ticks.child(row().ml(x - next).w(w).center().child(muted(t, &bar.tick)));
                next = x + w;
            }
        }
    }
    col()
        .gap(4.)
        .child(chart)
        .child(el().h(1.).fill(t.border))
        .child(ticks)
}

pub(super) fn time(t: &Theme, v: &View, width: f32) -> El {
    let bars: Vec<_> = v
        .slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let (y, m, d) = civil(slot.day);
            let (name, tick) = match slot.unit {
                Unit::Day => {
                    let day = weekday_of(slot.day);
                    let tick = if v.ask.period == Period::Week {
                        weekday_initial(day).to_owned()
                    } else if i.is_multiple_of(7) {
                        d.to_string()
                    } else {
                        String::new()
                    };
                    (
                        format!("{} {d} {}", weekday_short(day), month_short(m)),
                        tick,
                    )
                }
                Unit::Month => {
                    let tick = if v.ask.period == Period::Year {
                        month_initial(m).to_owned()
                    } else if m == 1 || i == 0 {
                        y.to_string()
                    } else {
                        String::new()
                    };
                    (format!("{} {y}", month(m)), tick)
                }
                Unit::Year => (y.to_string(), y.to_string()),
            };
            Bar {
                name,
                tick,
                heard: slot.heard,
                future: slot.future,
            }
        })
        .collect();
    let days = v.days_so_far.max(1) as u64;
    let average = if (1..days).contains(&v.total.heard) {
        format!("<{}", listened(1))
    } else {
        listened(v.total.heard / days)
    };
    col()
        .gap(10.)
        .child(
            row()
                .justify_between()
                .center_y()
                .gap(8.)
                .flex_wrap()
                .child(section(t, tr!("Listening time")))
                .child(muted(t, &tr!("{} a day on average", average))),
        )
        .child(strip(t, &bars, width, 116.))
}

pub(super) fn when(t: &Theme, v: &View, width: f32) -> El {
    let clock = clock_format();
    let hours: Vec<_> = v
        .by_hour
        .iter()
        .enumerate()
        .map(|(i, &heard)| {
            let h = i as u64;
            Bar {
                name: format!("{}–{}", clock.time(h * 60), clock.time((h + 1) * 60)),
                tick: if matches!(h, 0 | 6 | 12 | 18 | 23) {
                    clock.tick(h)
                } else {
                    String::new()
                },
                heard,
                future: false,
            }
        })
        .collect();
    let days: Vec<_> = v
        .by_weekday
        .iter()
        .enumerate()
        .map(|(i, &heard)| Bar {
            name: weekday(i).into(),
            tick: weekday_initial(i).into(),
            heard,
            future: false,
        })
        .collect();
    let wide = width >= 660.;
    let axis_width = if wide { (width - 24.) / 2. } else { width };
    let mut hourly = col()
        .gap(6.)
        .child(body(t, tr!("By hour")))
        .child(strip(t, &hours, axis_width, 88.));
    if let Some(h) = v.peak_hour {
        hourly = hourly.child(muted(t, &hours_line(h, clock)).max_lines(0).wrap_anywhere());
    }
    let mut daily = col()
        .gap(6.)
        .child(body(t, tr!("By day")))
        .child(strip(t, &days, axis_width, 88.));
    if let Some(d) = v.peak_weekday {
        daily = daily.child(
            muted(t, &tr!("Most on {}", weekday(d.into())))
                .max_lines(0)
                .wrap_anywhere(),
        );
    }
    let charts = if wide {
        row()
            .gap(24.)
            .child(hourly.grow(1.).min_w(0.))
            .child(daily.grow(1.).min_w(0.))
    } else {
        col().gap(14.).child(hourly).child(daily)
    };
    col()
        .gap(12.)
        .child(section(t, tr!("When you listen")))
        .child(charts)
}
