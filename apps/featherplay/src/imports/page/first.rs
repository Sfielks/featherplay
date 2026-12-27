//! Offer the checks together once the search has finished or stopped.
use featherplay_controller::playlist_import::First;

use super::*;

const SOME: &str = "import-first-careful";
const ALL: &str = "import-first-all";
const UNDO: &str = "import-first-undo";

#[derive(Clone, Copy, Default, Hash, PartialEq, Eq)]
pub(super) struct Summary {
    total: usize,
    careful: usize,
    live: usize,
    videos: usize,
}

impl Summary {
    pub(super) fn of(wish: &Wish) -> (Self, HashSet<usize>) {
        let mut summary = Self::default();
        let mut uncertain = HashSet::new();
        for (at, first) in wish.first_matches_by_row() {
            summary.total += 1;
            match first {
                First::NoLength => summary.careful += 1,
                First::Live => summary.live += 1,
                First::Video => summary.videos += 1,
                First::Other => {
                    uncertain.insert(at);
                }
            }
        }
        (summary, uncertain)
    }

    fn detail(self) -> String {
        let Self {
            total,
            careful,
            live,
            videos,
        } = self;
        let other = total - careful - live - videos;
        let mut parts = Vec::new();
        if careful > 0 {
            parts.push(tr!("Only length missing for {}", count(careful as u64)));
        }
        if live > 0 {
            parts.push(trn!(
                "{} live recording" | "{} live recordings" % live,
                count(live as u64)
            ));
        }
        if videos > 0 {
            parts.push(trn!(
                "{} video" | "{} videos" % videos,
                count(videos as u64)
            ));
        }
        if other > 0 {
            parts.push(trn!(
                "{} uncertain match" | "{} uncertain matches" % other,
                count(other as u64)
            ));
        }
        parts.join(" · ")
    }
}

fn target(s: &State) -> Option<(u64, usize, Tab, Summary, usize)> {
    let (job, list) = s.imports.shown()?;
    let page = &s.imports.page;
    let undo = page.undo.places().len();
    if !matches!(page.tab, Tab::All | Tab::Check)
        || page.first.total < 2 && undo == 0
        || matches!(
            stand(s, job, list),
            Stand::Other | Stand::Writes(..) | Stand::Checks(_)
        )
    {
        return None;
    }
    Some((job.id, list, page.tab, page.first, undo))
}

fn chosen(n: usize) -> String {
    trn!(
        "{} first match chosen" | "{} first matches chosen" % n,
        count(n as u64)
    )
}

fn press(s: &mut State, tx: &mut Tx, key: &str) {
    let Some((id, list, _, _, _)) = target(s) else {
        return;
    };
    let (message, focus) = if key == UNDO {
        let undo = std::mem::take(&mut s.imports.page.undo);
        let Some(wish) = s.imports.wish_mut() else {
            return;
        };
        let n = undo.undo(wish);
        let message = trn!(
            "{} song back to check" | "{} songs back to check" % n,
            count(n as u64)
        );
        (message, None)
    } else {
        let Some(wish) = s.imports.wish_mut() else {
            return;
        };
        let choice = wish.choose_first(key == SOME);
        let n = choice.places().len();
        if n == 0 {
            return;
        }
        let page = &mut s.imports.page;
        if page.tab == Tab::Check {
            page.seen.extend(choice.places());
        }
        page.undo = choice;
        (chosen(n), Some(UNDO))
    };
    let page = &mut s.imports.page;
    page.beat = None;
    page.focus = None;
    for card in &mut page.cards {
        card.hand.number = None;
        card.open = false;
    }
    listen::ends(s);
    // One playlist record, so even an interrupted append can't split this edit.
    save_edit(s, id, Unkept::List(list));
    changed(s);
    let next = s.imports.page.first;
    let focus = focus.unwrap_or(if next.total < 2 {
        "import-tab-1"
    } else if next.careful > 0 {
        SOME
    } else {
        ALL
    });
    tx.focus_when_shown(focus, tx.focus_visible());
    tx.announce(message, rune::LiveRegion::Polite);
    tx.animated();
}

pub(super) fn line(s: &State, width: f32) -> El {
    let still = s.wheel.reduced.get();
    let base = col().key("import-first").w_full();
    let Some(aim @ (_, _, _, summary, undo)) = target(s) else {
        return motion::opens(base, false, still);
    };
    let ask = summary.total >= 2;
    let look = &s.look;
    let title = if ask {
        s.tr("Use the first match for each song?")
    } else {
        chosen(undo)
    };
    let detail = summary.detail();
    let pill = |key: &'static str, name: String| {
        let main = key == SOME;
        let mut pill = button::pill(look, Say::new(key, &name), main, None).px(12.);
        if main && !s.theme.high_contrast {
            pill = pill.fill(look.solid.alpha(0.82));
        }
        let label = if key == UNDO {
            name.clone()
        } else {
            format!("{title} {detail}. {name}")
        };
        pill.label(label).on_aimed_press(target, move |s, tx| {
            if target(s) == Some(aim) {
                press(s, tx, key)
            }
        })
    };
    let mut buttons = row().gap(6.).center_y();
    if undo > 0 {
        buttons = buttons.child(pill(UNDO, tr!("Undo {}", count(undo as u64))));
    }
    if ask && summary.careful > 0 {
        let n = count(summary.careful as u64);
        let name = if summary.careful == summary.total {
            all(s, summary.total)
        } else {
            tr!("{} with no length", n)
        };
        buttons = buttons.child(pill(SOME, name));
    }
    if ask && summary.total > summary.careful {
        buttons = buttons.child(pill(ALL, all(s, summary.total)));
    }
    let stacked = width < 550.;
    let copy = col()
        .gap(2.)
        .child(text(&title, Type::RowTitle, look.ink))
        .children((!detail.is_empty()).then(|| text(&detail, Type::SecondLine, look.ink2)));
    let line = if stacked {
        col()
            .gap(8.)
            .min_h(80.)
            .child(copy.w_full())
            .child(buttons.w_full().flex_wrap())
    } else {
        row()
            .gap(12.)
            .center_y()
            .min_h(40.)
            .child(copy.grow(1.).min_w(0.))
            .child(buttons)
    };
    let key = if undo > 0 {
        "import-first-chosen"
    } else {
        "import-first-ask"
    };
    let line = motion::answers(line.w_full().key(key), still);
    // Let long warnings wrap. Ease the height when a later answer adds a line.
    let high = rune::memo::window_layout(key).map_or(if stacked { 80. } else { 40. }, |r| r[3]);
    let frame = col().key("import-first-size").w_full().clip_y().child(line);
    motion::opens(
        base.py(8.).child(motion::fits(frame, high, still)),
        true,
        still,
    )
}

fn all(s: &State, n: usize) -> String {
    if n == 2 {
        s.tr("Use both")
    } else {
        tr!("Use all {}", count(n as u64))
    }
}
