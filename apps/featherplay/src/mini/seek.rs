//! Seek feedback stays in the overlay. Only a completed drag reaches playback.
use rune::{El, Phase, col, el, row};

use super::{Command, Frame, Seek, Target, view::tr};
use crate::ui::{Theme, line, motion, title};

fn stripe(t: &Theme, width: f32, fill: f32, height: f32) -> El {
    let radius = height / 2.;
    let mut rail = el()
        .absolute(0., 8. - radius)
        .size(width, height)
        .radius(radius)
        .fill(t.panel)
        .child(
            el().size(width, height)
                .radius(radius)
                .fill(t.overlay(0.149, 0.122)),
        );
    if fill > 0. {
        rail = rail.child(
            el().absolute(0., 0.)
                .size(fill.max(height), height)
                .radius(radius)
                .fill(t.accent),
        );
    }
    rail.a11y_hidden()
}

impl Frame {
    pub(super) fn seek<T: Target>(&self, width: f32, seek: &Seek) -> El {
        let t = &self.theme;
        let end = self
            .track
            .as_ref()
            .and_then(|track| track.duration)
            .and_then(|d| u64::try_from(d.as_millis()).ok())
            .unwrap_or_default();
        let preview = seek.drag.as_ref().filter(|(id, _)| Some(id) == self.id());
        let position = preview.map_or(self.position, |(_, ms)| *ms);
        let position = if end > 0 { position.min(end) } else { position };
        let elapsed = if self.track.is_some() {
            clock(position)
        } else {
            String::new()
        };
        let total = if end > 0 { clock(end) } else { String::new() };
        let clock_width = if end >= 3_600_000 { 58. } else { 32. };
        let expanded = self.stage.is_some();
        let available = (width - if expanded { 32. } else { 24. }).max(1.);
        let inset = if expanded { 2. * clock_width + 8. } else { 0. };
        let width = (available - inset).max(1.);
        let fill = if end > 0 {
            width * position as f32 / end as f32
        } else {
            0.
        };
        let mut rail = el().size(width, 16.).child(stripe(t, width, fill, 4.));
        if end > 0
            && !self.restricted
            && let Some(id) = self.id().cloned()
        {
            let active = f32::from(preview.is_some() || seek.hovered);
            let pointer = if preview.is_some() {
                fill
            } else {
                width * seek.pointer
            };
            let tip_width = clock_width + 12.;
            let tip_x = (pointer - tip_width / 2.).clamp(0., (width - tip_width).max(0.));
            let tip = clock(seek_time(pointer, width, end));
            let hover = motion::moves(
                "seek",
                stripe(t, width, fill, 6.)
                    .opacity(active)
                    .opacity_motion(motion::HOVER),
            );
            rail = rail
                .key("mini-seek")
                .role("slider")
                .label(tr("Seek"))
                .focusable(true)
                .focus_ring(2., 2., t.accent)
                .range_value(position as f64 / 1000., 0., end as f64 / 1000.)
                .range_step(1.)
                .a11y_value(elapsed.as_str())
                .child(hover)
                .child(motion::moves(
                    "seek",
                    el().absolute(fill - 7., 1.)
                        .size(14., 14.)
                        .radius(7.)
                        .fill(t.accent)
                        .opacity(active)
                        .opacity_motion(motion::FAST)
                        .scale(0.5 + 0.5 * active)
                        .scale_motion(motion::FAST)
                        .a11y_hidden(),
                ))
                .child(motion::moves(
                    "seek",
                    el().absolute(tip_x, -27.)
                        .size(tip_width, 24.)
                        .center()
                        .radius(6.)
                        .fill(t.raised)
                        .border(1., t.border)
                        .opacity(active)
                        .opacity_motion(motion::FAST)
                        .child(title(t, &tip, 12.))
                        .a11y_hidden(),
                ))
                .on_pointer_move_local(|model: &mut T, event, tx| {
                    if event.pressing {
                        return;
                    }
                    let at = (event.x / event.w.max(1.)).clamp(0., 1.);
                    let seek = model.seek_preview();
                    if seek.hovered && seek.pointer == at {
                        tx.live_only();
                    } else {
                        seek.hovered = true;
                        seek.pointer = at;
                    }
                })
                .on_hover_change(|model: &mut T, inside, _| {
                    if !inside {
                        model.seek_preview().hovered = false;
                    }
                })
                .on_drag(move |model: &mut T, drag, _| {
                    let at = seek_time(drag.x, drag.w, end);
                    let seek = model.seek_preview();
                    seek.pointer = (drag.x / drag.w.max(1.)).clamp(0., 1.);
                    match drag.phase {
                        Phase::Down => seek.drag = Some((id.clone(), at)),
                        Phase::Move => {
                            if let Some((_, ms)) = &mut seek.drag {
                                *ms = at;
                            }
                        }
                        Phase::Up => {
                            if let Some((started, _)) = seek.drag.take()
                                && started == id
                                && !drag.cancelled()
                            {
                                model.issue(Command::Seek(at));
                            }
                        }
                    }
                })
                .on_step(|m: &mut T, steps, _| m.issue(Command::SeekBy(i64::from(steps) * 1000)))
                .on_step_limit(move |m: &mut T, max, _| {
                    m.issue(Command::Seek(if max { end } else { 0 }))
                })
                .on_set_value(move |m: &mut T, seconds, _| {
                    m.issue(Command::Seek(((seconds * 1000.).round() as u64).min(end)))
                });
        }
        let (left, right) = (
            line(&elapsed, 12., 400., t.dim),
            line(&total, 12., 400., t.dim),
        );
        if expanded {
            row()
                .size(available, 16.)
                .gap(4.)
                .center_y()
                .child(left.w(clock_width))
                .child(rail)
                .child(row().w(clock_width).justify_end().child(right))
        } else {
            col().size(available, 30.).child(rail).child(
                row()
                    .w_full()
                    .h(14.)
                    .center_y()
                    .child(left)
                    .child(el().grow(1.))
                    .child(right),
            )
        }
    }
}

fn seek_time(x: f32, width: f32, end: u64) -> u64 {
    let fraction = (x / width.max(1.)).clamp(0., 1.);
    ((f64::from(fraction) * end as f64).round() as u64).min(end)
}

fn clock(ms: u64) -> String {
    let sec = ms / 1_000;
    if sec >= 3_600 {
        format!("{}:{:02}:{:02}", sec / 3_600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbing_clamps_to_the_track_and_rounds_once() {
        assert_eq!(seek_time(-1., 40., 999), 0);
        assert_eq!(seek_time(20., 40., 999), 500);
        assert_eq!(seek_time(42., 40., 999), 999);
        assert_eq!(seek_time(0., 0., 999), 0);
    }

    #[test]
    fn long_tracks_keep_hours_in_the_clock() {
        assert_eq!(clock(3_599_999), "59:59");
        assert_eq!(clock(3_600_000), "1:00:00");
    }
}
