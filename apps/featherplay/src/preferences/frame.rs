//! What stands round the open section and stays where it is as another one
//! opens: the list of sections in the sidebar's place, and over the page its
//! name and the search. Where the list has no room, the name opens it.

use std::{cell::Cell, rc::Rc};

use featherplay_core::tr;
use rune::{
    Align, Cursor, El, FocusGroupAxis, HasPopup, Key, KeyEvent, ScrollSpec, SelectionStyle, Side,
    TextStyle, Tx, col, el, row, text, text_input,
};

use super::State;
use super::page::{arrows, enter_form, found_enough, jump, searched, stands, tab_key};
use super::table::{COUNT, SECTIONS, Section, section};
use crate::Page;
use crate::ui::parts::button::{On, Spot, round};
use crate::ui::parts::menu::{self, Row as Item};
use crate::ui::parts::{self, Glyph, Inks, Say, felt, target};
use crate::ui::tint::{self, Tint};
use crate::ui::tokens::Type;
use crate::ui::{font, motion};

const SEARCH: &str = "preferences-search";
const CLEAR: &str = "preferences-clear";
pub(super) const PICKER: &str = "preferences-picker";
/// The list the picker opens.
const PICK: &str = "preferences-picks";

/// The least a page has to have for the list to stand beside it.
pub(crate) const LISTED: f32 = 800.;
const HEAD: f32 = 78.;
/// The page's name, and the search on a line of its own.
const HEAD_TWO: f32 = HEAD_ONE + SEARCH_LINE;
const HEAD_ONE: f32 = 52.;
const SEARCH_LINE: f32 = 52.;
/// In a window lower than this the search scrolls away with the page.
const LOW: f32 = 560.;
const FIELD: f32 = 40.;

/// What the window leaves for Settings, as the shell laid it out last.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Room {
    /// The width of the list, and none where the page's name opens it.
    list: f32,
    /// What the window's own buttons take from the page's right end.
    pub(super) buttons: f32,
    free: f32,
    height: f32,
}

impl Room {
    /// `free` is what Up next leaves.
    pub(crate) fn new(s: &State, free: f32, height: f32, buttons: f32) -> Self {
        let list = match free {
            _ if free < LISTED || s.settings.sidebar_collapsed => 0.,
            _ if free < 1000. => 202.,
            _ if free < 1250. => 240.,
            _ => 292.,
        };
        Self {
            list,
            buttons,
            free,
            height,
        }
    }

    pub(crate) fn list(self) -> f32 {
        self.list
    }

    /// What the search keeps clear of at the page's right.
    pub(super) fn clear(self) -> f32 {
        if self.buttons > 0. {
            self.buttons + 16.
        } else {
            0.
        }
    }
}

/// Whether the sections stand beside the page.
pub(crate) fn beside(s: &State) -> bool {
    s.library() == Page::Settings && s.preferences.room.get().list > 0.
}

/// What stays over the page as it scrolls.
pub(crate) fn head_height(s: &State) -> f32 {
    if s.preferences.room.get().list > 0. {
        HEAD
    } else {
        HEAD_TWO - search_above(s)
    }
}

/// What the page leaves for the search at its top, where that scrolls along.
/// With the focus in it the search stays, and the rows stay where they are.
pub(super) fn search_above(s: &State) -> f32 {
    let room = s.preferences.room.get();
    if room.list == 0. && room.height < LOW && !s.preferences.finding {
        SEARCH_LINE
    } else {
        0.
    }
}

/// The search goes with the page there, or is in its place.
pub(super) fn along(s: &State) {
    let gone = s.preferences.position.offset[1].clamp(0., search_above(s));
    s.preferences.away.0.set([0., -gone]);
}

/// The colours here, worked out once for a theme and a cover.
pub(super) fn tint(s: &State) -> Tint {
    let (look, theme) = (&s.look, &s.theme);
    let own = s.settings.accent != featherplay_store::Accent::Cover
        || theme.themed && s.settings.theme_accent;
    let sleeve = crate::art::sleeve(s).filter(|_| !own && look.edge.is_none());
    let side = theme.sidebar();
    let of = ([side, look.ground], look.ink, theme.playback, sleeve);
    let mut last = s.preferences.tint.borrow_mut();
    if let Some((was, tint)) = &*last
        && *was == of
    {
        return *tint;
    }
    let accent = if own {
        theme.playback
    } else {
        let cells = crate::art::playing_cells(s);
        tint::of_cover(cells.as_ref(), theme.dark)
    };
    let tint = Tint::new(look, side, accent);
    *last = Some((of, tint));
    tint
}

/// The page's name and the search over it. The spans a press may land on come
/// with it, for the part of the window that is dragged by. `left` is where the
/// page begins in the window, `width` what it has there, and `start` what the
/// window's own buttons take from its left.
pub(crate) fn head(
    s: &State,
    (left, width): (f32, f32),
    gutter: f32,
    start: f32,
) -> (El, Vec<(f32, f32)>) {
    let (look, tint) = (&s.look, tint(s));
    let base = el()
        .key("preferences-head")
        .absolute(0., 0.)
        .size(width, head_height(s))
        .child(
            el().pin(Some(0.), None, Some(0.), Some(0.))
                .key("preferences-edge")
                .h(1.)
                .fill(look.hair)
                .live_opacity(&s.preferences.edge.0)
                .a11y_hidden(),
        );
    let searching = s.preferences.counts.get().is_some();
    let name = if searching {
        s.tr("Search results")
    } else {
        s.tr(section(s.preferences.tab).name)
    };
    let room = s.preferences.room.get();
    let title = |style| parts::say(&name, style, look.ink).shrink().min_w(0.);
    if room.list > 0. {
        let style = if room.list < 240. {
            Type::PlaceTitle
        } else {
            Type::PageTitle
        };
        let [at, frame] = stands(s, width - 2. * gutter, gutter);
        let x = gutter + at;
        let end = (x + frame).min(width - room.clear());
        let field = ((end - x) * 0.57).min(460.).floor();
        let title = title(style)
            .key("preferences-title")
            .role("heading")
            .label(&name);
        let title = row()
            .key("preferences-name")
            .absolute(x, 0.)
            .size((end - x - field - 20.).max(0.), HEAD)
            .center_y()
            .child(title);
        let hint = room.list >= 240.;
        let search = search(s, &tint, field, hint).absolute(end - field, (HEAD - FIELD) * 0.5);
        let spans = vec![(left + end - field, field)];
        return (base.child(title).child(search), spans);
    }
    let x = gutter.max(start + 12.);
    let label = s.tr("Back to music");
    let back = Say::new("back", &label).hint("Alt ←");
    let back = round(
        look,
        Inks::plain(look),
        Spot::Tool,
        back,
        Glyph::Back,
        On::Never,
    )
    .absolute(x - 8., 8.)
    .on_press(State::back);
    let open = s.preferences.dropdown == Some(PICK);
    let label = tr!("{}, choose a section", name);
    let room = (width - room.buttons - x - 44.).max(0.);
    let mut pick = target(look, Say::new(PICKER, &label), false)
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .h(40.)
        .max_w(room)
        .px(8.)
        .gap(8.)
        .radius(10.)
        .hover_fill(look.hover)
        .child(title(Type::PlaceTitle).key("preferences-title"))
        .child(motion::Arrow::new(20.).el(look.ink2, open, s.wheel.reduced.get()))
        .on_key(|s: &mut State, event, tx| {
            if !event.mods.is_empty() {
                return false;
            }
            match event.key {
                Key::Down => super::open_dropdown(s, PICK, tx),
                Key::Right => enter_form(s, tx),
                _ => return false,
            }
            true
        })
        .on_press(|s: &mut State, tx: &mut Tx| super::open_dropdown(s, PICK, tx));
    if open {
        pick = pick.fill(look.hover).portal("home-popup", picks(s));
    }
    let style = Type::PlaceTitle.style();
    let wide = crate::controls::measured(&name, style.size, style.weight) + 44.;
    let spans = vec![(left + x - 8., 40.), (left + x + 36., wide.min(room))];
    let pick = row()
        .key("preferences-pick")
        .absolute(x + 36., 8.)
        .child(pick);
    along(s);
    let find = search(s, &tint, width - 2. * gutter, true)
        .absolute(gutter, 4.)
        .live_offset(&s.preferences.away.0);
    let find = el()
        .key("preferences-find")
        .absolute(0., HEAD_ONE)
        .size(width, SEARCH_LINE)
        .clip_rounded(0.)
        .child(find);
    (base.child(back).child(pick).child(find), spans)
}

fn picks(s: &State) -> El {
    let look = &s.look;
    let label = s.tr("Settings");
    let mut list = menu::menu(look, PICK, &label, PICKER, 236.)
        .modal(true, |s: &mut State| s.post().send(super::close_dropdown))
        .modal_wheel_outside(true)
        .anchored_fit(PICKER, Side::Bottom, Align::Start, 4.);
    let mut rows = col()
        .key("preferences-picks-rows")
        .w_full()
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for section in &SECTIONS {
        if section.starts {
            rows = rows.child(menu::line(look));
        }
        let (tab, name) = (section.tab, s.tr(section.name));
        let key = format!("preferences-pick-{}", tab as usize);
        let chosen = s.preferences.tab == tab;
        if chosen {
            list = list.focus_group_active(&key);
        }
        let of = Item {
            glyph: Some(section.glyph),
            chosen: Some(chosen),
            ..Item::default()
        };
        rows = rows.child(menu::item(look, Say::new(&key, &name), of).on_press(
            move |s: &mut State| {
                super::close_dropdown(s);
                jump(s, tab);
            },
        ));
    }
    let still = s.wheel.reduced.get() || s.preferences.by_keys;
    let list = list.child(rows);
    motion::pop(crate::frosted::Surface::Menu.apply(s, list), still)
}

/// The field for a search in the settings.
fn search(s: &State, tint: &Tint, width: f32, hint: bool) -> El {
    let look = &s.look;
    let edit = &s.preferences.search;
    let label = s.tr("Search settings");
    let on = s.preferences.finding;
    let style = Type::Text.style();
    // Keep the full accessible name even when only the short hint fits.
    let length = if edit.text.is_empty() {
        rune::text::measure(&label, &[], style, None).0.ceil()
    } else {
        0.
    };
    let short = (length > width - 84.).then(|| s.tr("Search"));
    let input = text_input(edit, style)
        .key(SEARCH)
        .single_line()
        .max_len(2048)
        .label(&label)
        .absolute(0., 0.)
        .size(width, FIELD)
        .pl(42.)
        .pr(42.)
        .radius(FIELD * 0.5)
        .align_y(Align::Center)
        .color(look.ink)
        .cursor(Cursor::Text)
        .placeholder(short.as_deref().unwrap_or(&label), tint.hint)
        .selection_style(SelectionStyle::new(look.solid).ink(look.on_solid))
        .no_focus_ring()
        .on_edit(|s: &mut State| &mut s.preferences.search)
        .on_input_change(|s: &mut State, _| searched(s))
        .on_input_key(typed)
        .on_focus_change(|s: &mut State, on, _| {
            let p = &mut s.preferences;
            if on && !p.finding && p.search.text.is_empty() {
                p.before.clone_from(&p.last);
            }
            p.finding = on;
        });
    let ring = el()
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .radius(FIELD * 0.5)
        .border(2., tint.mark)
        .inert()
        .a11y_hidden();
    let mut field = row()
        .key("preferences-field")
        .role("search")
        .size(width, FIELD)
        .radius(FIELD * 0.5)
        .fill(if s.theme.named {
            look.field
        } else {
            tint.field
        })
        .border(1., tint.field_edge)
        .child(Glyph::Search.el(18., tint.hint).absolute(15., 11.))
        .child(input)
        .child(motion::lit(ring, on, s.wheel.reduced.get()));
    if !edit.text.is_empty() {
        let label = s.tr("Clear search");
        let say = Say::new(CLEAR, &label);
        let clear = round(
            look,
            Inks::plain(look),
            Spot::Head,
            say,
            Glyph::Close,
            On::Never,
        );
        field = field.child(
            clear
                .absolute(width - 35., 5.)
                .keyboard_focus_only()
                .preserve_focus_on_press(true)
                .on_press(|s: &mut State, tx: &mut Tx| {
                    found_enough(s);
                    tx.focus(SEARCH, false);
                }),
        );
    } else if hint
        && !on
        && short.is_none()
        && 42. + length + 8. + rune::text::measure("Ctrl F", &[], Type::Time.style(), None).0 + 16.
            <= width
    {
        let keys = parts::say("Ctrl F", Type::Time, tint.hint);
        field = field.child(
            row()
                .pin(None, Some(0.), Some(16.), Some(0.))
                .center_y()
                .inert()
                .a11y_hidden()
                .child(keys),
        );
    }
    field
}

fn typed(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.preferences.search.is_composing() || !event.mods.is_empty() {
        return false;
    }
    match event.key {
        Key::Escape => give_back(s, tx),
        Key::Down | Key::Enter => match s.preferences.first.get() {
            Some(name) if !s.preferences.search.text.is_empty() => {
                tx.focus(format!("pref-show-{name}"), true);
            }
            _ if event.key == Key::Down => to_ways(s, tx, true),
            _ => {}
        },
        _ => return false,
    }
    true
}

/// To the search from anywhere in Settings. It remembers where one was.
pub(crate) fn seek(s: &mut State, tx: &mut Tx) {
    let p = &mut s.preferences;
    p.dropdown = None;
    if !p.search.is_composing() {
        let all = p.search.text.len();
        p.search.set_selection(0, all);
    }
    tx.focus_when_shown(SEARCH, false);
}

/// Out of the search: the section, its place and the focus as they were.
fn give_back(s: &mut State, tx: &mut Tx) {
    if !s.preferences.search.text.is_empty() {
        found_enough(s);
    }
    match s.preferences.before.take() {
        Some(was) if !at_ways(&was) => tx.focus_when_shown(was, tx.focus_visible()),
        _ => to_ways(s, tx, tx.focus_visible()),
    }
}

/// At a section in the list, or at what opens the menu of them.
fn at_ways(key: &str) -> bool {
    key == PICKER || key.starts_with("preferences-tab-")
}

/// Remembers what has the focus, for the way back from the search. In a window of
/// another size that stays in sight. When the list of sections comes or goes, a
/// focus in it goes along to the title and back, and one at the search stays there.
pub(super) fn follow(s: &mut State, tx: &mut Tx) {
    let stands = (beside(s), s.preferences.room.get());
    let p = &mut s.preferences;
    let was = p.stood.replace(stands).unwrap_or(stands);
    let now = tx.focused();
    if was.0 != stands.0 && now != Some(SEARCH) {
        match p.last.as_deref() {
            Some(last) if at_ways(last) => return to_ways(s, tx, tx.focus_visible()),
            Some(CLEAR) => return tx.focus_when_shown(CLEAR, true),
            _ => {}
        }
    }
    if now != Some(SEARCH) && now != p.last.as_deref() {
        p.last = now.map(str::to_owned);
    }
    // Somebody with a mouse may have left it out of sight.
    if was != stands && (tx.focus_visible() || tx.text_focused()) {
        clear_of_bar(super::page::list_key(s), tx);
    }
}

/// Measure the fields and actions together, before the enclosing row has
/// finished unfolding. In a short window keep the first field at the top.
pub(super) fn show_fields(s: &mut State, tx: &mut Tx) {
    if !std::mem::take(&mut s.preferences.opening_fields) {
        return;
    }
    tx.read_layout("pref-fields", |s: &mut State, rect, tx| {
        tx.live_only();
        let Some([_, y, _, h]) = rect else { return };
        let top = head_height(s);
        let end = s.wheel.bar_top.get() - 12.;
        if y < top || y + h > end {
            let at = (end - top - h).max(0.);
            tx.scroll_key_to("pref-fields", if y < top { 0. } else { at });
        }
    });
}

/// What has the focus in this list goes right above the player bar, if it is under it.
pub(super) fn clear_of_bar(list: &'static str, tx: &mut Tx) {
    if !tx.focus_within(list) {
        return;
    }
    let Some(at) = tx.focused().map(str::to_owned) else {
        return;
    };
    let top = Rc::new(Cell::new(None));
    let found = top.clone();
    tx.read_layout(list, move |_: &mut State, rect, tx| {
        found.set(rect.map(|[_, y, ..]| y));
        tx.live_only();
    });
    tx.read_layout(at.clone(), move |s: &mut State, rect, tx| {
        tx.live_only();
        let end = s.wheel.bar_top.get() - 8.;
        if let (Some(top), Some([_, y, _, h])) = (top.get(), rect)
            && y + h > end
        {
            tx.scroll_key_to(at, (end - top - h).max(0.));
        }
    });
}

/// The keyboard goes to the open section in the list, or to what opens it.
fn to_ways(s: &State, tx: &mut Tx, ring: bool) {
    let to = if beside(s) {
        tab_key(s.preferences.tab)
    } else {
        PICKER.to_owned()
    };
    tx.focus_when_shown(to, ring);
}

/// Escape in Settings goes back one step at a time: out of a question or the
/// fields under a row, out of the search, out of the form, and then out of the page.
pub(crate) fn escape(s: &mut State, tx: &mut Tx) -> bool {
    if s.page != Page::Settings || !s.library_live() {
        return false;
    }
    let within = |open: super::Open| tx.focus_within(&super::page::row_key(open.of()));
    if let Some(open) = s.preferences.open
        && (open.asks() || (!open.fields().is_empty() && within(open)))
    {
        super::editor::shut(s, tx);
        return true;
    }
    if s.preferences.counts.get().is_some() {
        give_back(s, tx);
        return true;
    }
    let inside = tx.focus_within(super::page::LIST);
    if inside {
        to_ways(s, tx, true);
    }
    inside
}

/// Alt with a figure opens the section at that place, 0 the tenth one and the
/// key after it the last.
pub(crate) fn numbered(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = event.mods;
    let other = !mods.alt || mods.cmd || mods.shift || mods.ctrl || mods.logo;
    if s.page != Page::Settings || !s.library_live() || other {
        return false;
    }
    let Key::Text(typed) = &event.key else {
        return false;
    };
    // On AZERTY the number row types symbols, including '-' on the 6 key.
    // Also accept a separate minus key and numbers typed on the keypad.
    use rune::PhysicalKeyCode as Code;
    let row = [
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
        Code::Digit0,
        Code::Minus,
    ];
    let by_position = tx
        .physical_key()
        .and_then(|key| row.iter().position(|&k| k == key));
    let by_name = || {
        "1234567890-"
            .find(typed.as_str())
            .filter(|_| typed.len() == 1)
    };
    let Some(at) = by_position.or_else(by_name) else {
        return false;
    };
    super::close_dropdown(s);
    jump(s, SECTIONS[at].tab);
    to_ways(s, tx, true);
    true
}

/// The sections, one stop for Tab. During a search each says how much was
/// found in it. `above` is what the window's own buttons take
/// at the left, `foot` what the player bar takes.
pub(crate) fn sections(s: &State, height: f32, above: f32, foot: f32) -> El {
    let (look, tint) = (&s.look, tint(s));
    let room = s.preferences.room.get();
    let still = s.wheel.reduced.get();
    let label = s.tr("Back to music");
    let back = felt(
        target(look, Say::new("back", &label).hint("Alt ←"), true),
        1.,
    )
    .absolute(12., above + 17.)
    .size(room.list - 24., 44.)
    .justify_start()
    .radius(11.)
    .pl(12.)
    .gap(17.)
    .hover_fill(look.hover)
    .help(&label)
    .child(Glyph::Back.el(20., tint.name))
    .child(parts::say(&s.tr("Settings"), Type::PlaceTitle, tint.name))
    .on_press(State::back);

    let ways = Ways::new(s, room);
    let counts = s.preferences.counts.get();
    let one = |i: usize| {
        let (section, label) = (&SECTIONS[i], s.tr(SECTIONS[i].name));
        let (tab, key) = (section.tab, tab_key(section.tab));
        let chosen = counts.is_none() && s.preferences.tab == tab;
        let count = counts.map(|counts| counts[tab as usize]);
        let base = target(look, Say::new(&key, &label), false)
            .role("tab")
            .a11y_selected(chosen)
            .focus_ring(2., -1., tint.name);
        let mut one = ways.put(i, base).child(ways.face(s, i, &tint, None));
        if !chosen {
            one = one.hover_fill(look.hover);
        }
        let one = one
            .focus_selected(chosen)
            .on_press(move |s: &mut State| jump(s, tab));
        match count {
            Some(0) => one.label(tr!("{0}, {1} found", label, 0)),
            Some(n) => {
                let count = parts::say(&n.to_string(), Type::RowTitle, tint.name);
                let count = row()
                    .pin(None, Some(0.), Some(12.), Some(0.))
                    .center_y()
                    .child(count);
                one.child(count).label(tr!("{0}, {1} found", label, n))
            }
            None => one,
        }
    };
    let active = match counts {
        Some(_) => s
            .preferences
            .first
            .get()
            .and_then(super::table::find)
            .map_or(0, |(tab, _)| tab as usize),
        None => s.preferences.tab as usize,
    };
    // The chosen one's ground has every name on it once more in its own ink,
    // and shows as much of them as it covers on its way.
    let ground = counts.is_none().then(|| {
        let [y, high] = ways.at[active];
        let faces = (0..COUNT).map(|i| ways.put(i, ways.face(s, i, &tint, Some(tint.on_chosen))));
        let faces = el()
            .key("preferences-chosen-names")
            .absolute(0., -y)
            .size(ways.wide, ways.high)
            .children(faces);
        let ground = el()
            .key("preferences-chosen")
            .absolute(0., y)
            .size(ways.wide, high)
            .radius(11.)
            .fill(tint.chosen)
            .clip_rounded(11.)
            .inert()
            .a11y_hidden()
            .child(motion::mark(faces, still));
        let ground = if look.edge.is_none() {
            let mark = el()
                .absolute(1., (high - 22.) * 0.5)
                .size(3., 22.)
                .radius(2.)
                .fill(tint.mark);
            ground.child(mark)
        } else {
            ground
        };
        motion::mark(ground, still)
    });
    let under = crate::shell::under(s);
    // On the window's material it is as strong as on a ground.
    let rule = if under.a < 1. {
        look.ink.alpha(0.08)
    } else {
        tint.rule
    };
    let rules = ways.rules.iter().map(|y| {
        el().absolute(12., *y)
            .size(ways.wide - 24., 1.)
            .fill(rule)
            .a11y_hidden()
    });
    let list = el()
        .size(ways.wide, ways.high)
        .shrink_by(0.)
        .children(rules)
        .children((0..COUNT).map(one))
        .children(ground);
    let list = crate::ui::plain_scroll("preferences-sections")
        .role("tablist")
        .label(s.tr("Settings"))
        .absolute(0., above + HEAD)
        .size(room.list, (height - above - HEAD - foot).max(0.))
        .items_start()
        .px(12.)
        .pt(5.)
        .pb(10.)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_active(tab_key(SECTIONS[active].tab))
        .on_key_preview(move |s: &mut State, event, tx| arrows(s, event, counts, tx))
        .child(list);
    let mut side = el()
        .key("preferences-side")
        .absolute(0., 0.)
        .size(room.list, height)
        .child(back)
        .child(list);
    if let Some(edge) = look.edge {
        side = side.child(
            el().pin(None, Some(0.), Some(0.), Some(0.))
                .w(1.)
                .fill(edge)
                .a11y_hidden(),
        );
    }
    side
}

/// Where each section stands in the list, so that nothing has to be laid out
/// while the ground of the chosen one goes from one to another.
struct Ways {
    /// The top and the height of each.
    at: [[f32; 2]; COUNT],
    /// The lines between the groups.
    rules: Vec<f32>,
    wide: f32,
    high: f32,
    /// Whether each says under its name what is in it.
    hints: bool,
}

impl Ways {
    /// From the left of a row to its name.
    const NAME: f32 = 49.;

    fn new(s: &State, room: Room) -> Self {
        let wide = room.list - 24.;
        let fits = |section: &Section| {
            let hint = s.tr(section.hint);
            crate::controls::measured(&hint, 13., 400.) <= wide - Self::NAME - 12.
        };
        // All or none of them: a list with gaps would look broken.
        let hints = room.list >= 292. && room.height >= 957. && SECTIONS.iter().all(fits);
        let (each, gap) = match room.height {
            _ if hints => (62., 12.),
            h if h < 749. => (35., 6.),
            _ => (43., 12.),
        };
        let (mut y, mut rules) = (0., Vec::new());
        let at = std::array::from_fn(|i| {
            if SECTIONS[i].starts {
                rules.push(y + gap);
                y += 2. * gap + 1.;
            }
            let top = y;
            y += each;
            [top, each]
        });
        Self {
            at,
            rules,
            wide,
            high: y,
            hints,
        }
    }

    fn put(&self, i: usize, one: El) -> El {
        let [y, high] = self.at[i];
        one.absolute(0., y).size(self.wide, high).radius(11.)
    }

    /// The icon, the name and what is in it. On the ground of the chosen one
    /// all of it has the same ink.
    fn face(&self, s: &State, i: usize, tint: &Tint, on: Option<rune::Color>) -> El {
        let section = &SECTIONS[i];
        let weight = if on.is_some() { 700. } else { 600. };
        let line = |said: &str, style: TextStyle, ink| {
            text(said)
                .font(style)
                .color(ink)
                .truncate()
                .shrink()
                .min_w(0.)
        };
        let name = s.tr(section.name);
        let name = line(&name, font(15., weight).lh(20.), on.unwrap_or(tint.name));
        let mut words = rune::col()
            .absolute(Self::NAME, 0.)
            .size(self.wide - Self::NAME - 12., self.at[i][1])
            .justify_center()
            .gap(2.)
            .child(name);
        if self.hints {
            let hint = s.tr(section.hint);
            let style = Type::SecondLine.style();
            words = words.child(line(&hint, style, on.unwrap_or(tint.hint)));
        }
        let glyph = section.glyph.el(20., on.unwrap_or(tint.symbol));
        el().absolute(0., 0.)
            .size(self.wide, self.at[i][1])
            .a11y_hidden()
            .child(glyph.absolute(14., (self.at[i][1] - 20.) * 0.5))
            .child(words)
    }
}
