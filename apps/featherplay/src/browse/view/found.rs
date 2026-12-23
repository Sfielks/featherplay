use super::{
    SearchFilter, State,
    collection::{Layout, pill},
    menus,
};
use crate::ui::{
    Icon,
    parts::{Glyph, Say, choice, list},
    target,
};
use featherplay_ytm::HomeItem;
use rune::{El, el, row};

const FILTERS: [(SearchFilter, &str, &str); 6] = [
    (SearchFilter::All, "All", "search-all"),
    (SearchFilter::Songs, "Songs", "search-songs"),
    (SearchFilter::Albums, "Albums", "search-albums"),
    (SearchFilter::Artists, "Artists", "search-artists"),
    (SearchFilter::Videos, "Videos", "search-videos"),
    (SearchFilter::Playlists, "Playlists", "search-playlists"),
];
fn slot(filter: SearchFilter) -> Option<usize> {
    FILTERS.iter().position(|f| f.0 == filter)
}
pub(in crate::browse) fn search_side(from: SearchFilter, to: SearchFilter) -> f32 {
    if slot(from) < slot(to) { 1. } else { -1. }
}

pub(super) fn tabs(s: &State, width: f32, filter: SearchFilter) -> El {
    let words = FILTERS.map(|(_, word, _)| s.tr(word));
    let names = words.each_ref().map(String::as_str);
    let still = s.wheel.reduced.get();
    let chips = choice::Chips {
        key: "search-kinds",
        names: &names,
        chosen: slot(filter),
        tab: true,
        room: width,
        still,
    };
    choice::chips(&s.look, row().role("tablist"), &chips, |i| {
        let (kind, _, key) = FILTERS[i];
        choice::chip_of(&s.look, Say::new(key, &words[i]), kind == filter, still)
            .on_press(move |s: &mut State| super::super::select_filter(s, kind))
    })
}

pub(super) fn head(s: &State, layout: Layout) -> El {
    let b = &s.browse;
    let Some(top) = &b.content.top else {
        return el();
    };
    let (name, by) = crate::home::captions(top);
    let generation = b.generation;
    let act = move |s: &mut State, action: super::Action| {
        let b = &s.browse;
        if b.generation != generation {
            return;
        }
        let (Some(item), Some(source)) = (b.content.top.clone(), b.source.clone()) else {
            return;
        };
        if !s.transport.catalog.accepts_write(&source) {
            return;
        }
        if matches!(action, super::Action::Menu) {
            menus::open_card(s, item, source);
        } else if matches!(action, super::Action::Cover) {
            crate::quick::play_item(s, &item);
        } else {
            s.open_item(item);
        }
    };
    let menu = move |s: &mut State| act(s, super::Action::Menu);
    let side = layout.side;
    let radius = if matches!(top, HomeItem::Artist(_)) {
        side / 2.
    } else {
        12.
    };
    let cover = target(&s.theme, "search-open", &name)
        .size(side, side)
        .radius(radius)
        .child(crate::home::artwork(s, top, side).radius(radius))
        .on_secondary_press(menus::opener::secondary(menu))
        .on_press(move |s: &mut State| act(s, super::Action::Play));
    let info = layout.info(s, &s.tr("Top result"), &name, &by);
    let mut actions = row().center_y().gap(8.).flex_wrap();
    if !s.following() {
        actions = actions.child(
            pill(&s.theme, "search-play", &s.tr("Play"), Icon::Play, true)
                .on_press(move |s: &mut State| act(s, super::Action::Cover)),
        );
    }
    let more = list::tool(
        &s.look,
        Say::new("search-more", &s.tr("More")),
        Glyph::More,
        None,
        false,
    )
    .on_press(menus::opener::button(menu));
    layout.head(cover, info, actions.child(more))
}
