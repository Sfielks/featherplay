//! The page: the way to its sections, the open one, and what a search finds.
//! Every section keeps the place it was scrolled to, and a search gives the
//! page back as it was.
//!
//! How somebody gets from section to section is all in `sections`. Any other
//! layout of it needs only `go`, or `Aim::Section` while searching.

use featherplay_core::tr;
use rune::{Cx, El, Key, KeyEvent, ScrollPos, Span, TextEdit, Tx, col, el, row, text};

use super::filter::Query;
use super::form::{End, Form, Row, stacked};
use super::services::{card, has_discord};
use super::table::{self, Entry, PROFILE, SECTIONS, Section, Tab, section};
use super::{State, about, rows};
use crate::Page;
use crate::ui::look::Look;
use crate::ui::parts::button::pill;
use crate::ui::parts::{self, Can, Glyph, Say, choice, setting};
use crate::ui::tokens::{Type, height, radius, space};

pub(super) const LIST: &str = "preferences-scroll";
pub(super) const FILTERED: &str = "preferences-scroll-search";

/// The widest a row gets. Longer ones part the words from their control.
const COLUMN: f32 = 564.;
/// The page reaches this far past its text, for the ground of a tab or a row.
const REACH: f32 = space::TAB_REACH;
/// What the shell leaves free below, which the list runs into.
const FREE: f32 = 10.;

/// Where the page is to be scrolled, once it is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Aim {
    Offset(f32),
    /// A row somebody was sent to.
    Row(&'static str),
    Section(Tab),
}

fn tab_key(tab: Tab) -> String {
    format!("preferences-tab-{}", tab as usize)
}

fn section_key(tab: Tab) -> String {
    format!("preferences-section-{}", tab as usize)
}

fn row_key(name: &str) -> String {
    format!("pref-row-{name}")
}

fn needle(s: &State) -> Query {
    Query::new(&s.preferences.search.text, 2)
}

/// What scrolls, which is another list while searching.
pub(crate) fn list_key(s: &State) -> &'static str {
    if needle(s).is_empty() { LIST } else { FILTERED }
}

/// Go to a section, where it was left.
fn go(s: &mut State, tab: Tab) {
    s.wheel.stop();
    let p = &mut s.preferences;
    if p.tab == tab {
        return;
    }
    p.reset_edits();
    p.landed = None;
    p.tab = tab;
    p.aim_at(Aim::Offset(p.places[tab as usize]));
}

/// To one setting: its section with the row in view, marked until the next
/// press. One that hangs under a switch that is off leads to that switch.
pub(super) fn land(s: &mut State, tab: Tab, entry: &'static Entry) {
    let name = entry.blocker(s).unwrap_or(entry.name);
    let tab = table::find(name).map_or(tab, |(tab, _)| tab);
    let p = &mut s.preferences;
    p.search = TextEdit::default();
    p.reset_edits();
    p.tab = tab;
    p.landed = Some(name);
    p.aim_at(Aim::Row(name));
}

/// Out of the search, back to where the section was.
pub(super) fn found_enough(s: &mut State) {
    let p = &mut s.preferences;
    let place = p.places[p.tab as usize];
    p.search = TextEdit::default();
    p.reset_edits();
    p.aim_at(Aim::Offset(place));
}

/// The query is another one: its results start at their top.
pub(super) fn searched(s: &mut State) {
    let place = s.preferences.places[s.preferences.tab as usize];
    s.preferences.reset_edits();
    s.preferences.landed = None;
    if needle(s).is_empty() {
        s.preferences.aim_at(Aim::Offset(place));
    } else {
        s.scene.at_top();
        s.preferences.aim_at(Aim::Offset(0.));
    }
}

pub(crate) fn interrupt(s: &mut State) {
    s.preferences.aim = None;
}

pub(crate) fn wheel(s: &mut State, key: &str) {
    if matches!(key, LIST | FILTERED) {
        interrupt(s);
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    if s.page != Page::Settings {
        return;
    }
    let list = list_key(s);
    let p = &mut s.preferences;
    let Some((aim, tries)) = &mut p.aim else {
        return;
    };
    *tries -= 1;
    let last = *tries == 0;
    let view = p.position.viewport[1];
    let done = match *aim {
        Aim::Offset(y) => {
            tx.scroll_to_instant(list, 0., y);
            (p.position.offset[1] - y).abs() < 0.5
        }
        Aim::Row(name) => {
            tx.scroll_key_to(row_key(name), view * 0.34);
            tx.focus_when_shown(row_key(name), true);
            // Focusing may scroll by itself, so the place is set once more.
            false
        }
        Aim::Section(tab) => {
            tx.scroll_key_to(section_key(tab), 0.);
            false
        }
    };
    if done || last {
        p.aim = None;
    } else {
        tx.request_poll();
    }
}

/// Home, End and the page keys belong to the page wherever the focus is.
pub(crate) fn page_key(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    if !e.mods.is_empty() || tx.text_focused() {
        return false;
    }
    let list = list_key(s);
    match e.key {
        Key::Home => tx.scroll_to_instant(list, 0., 0.),
        Key::End => tx.scroll_to_bottom_instant(list),
        Key::PageUp => tx.scroll_page(list, -1),
        Key::PageDown => tx.scroll_page(list, 1),
        _ => return false,
    }
    s.wheel.stop();
    interrupt(s);
    true
}

fn scrolled(s: &mut State, list: &'static str, tab: Tab, at: ScrollPos, tx: &mut Tx) {
    crate::scene::scrolled(s, list, at.offset[1]);
    let p = &mut s.preferences;
    p.position = at;
    if list == LIST && p.tab == tab {
        p.places[tab as usize] = at.offset[1];
    }
    tx.live_only();
}

/// Read the state of devices and services once a visit, as their section opens.
fn arrive(s: &mut State, tab: Option<Tab>, tx: &mut Tx) {
    let fresh =
        |s: &mut State, tab: Tab| !std::mem::replace(&mut s.preferences.seen[tab as usize], true);
    let mut quiet = true;
    let here = |at: Tab| tab.is_none_or(|tab| tab == at);
    if here(Tab::Sound) && fresh(s, Tab::Sound) {
        super::scan_devices(s);
        quiet = false;
    }
    if [Tab::Scrobbling, Tab::Discord, Tab::Network]
        .into_iter()
        .any(here)
        && fresh(s, Tab::Discord)
    {
        super::services::refresh(s);
        quiet = false;
    }
    if here(Tab::Window) && fresh(s, Tab::Window) {
        super::startup_apps::refresh(s);
        quiet = false;
    }
    if quiet {
        tx.live_only();
    }
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32) -> El {
    let look = &s.look;
    let prefs = &s.preferences;
    let needle = needle(s);
    let searching = !needle.is_empty();
    let list = list_key(s);
    let tab = prefs.tab;
    let wide = width.clamp(0., COLUMN);
    let f = Form {
        s,
        cx,
        look,
        col: wide,
        still: s.wheel.reduced.get(),
    };
    let title = parts::say(&s.tr("Settings"), Type::PageTitle, look.ink)
        .key("preferences-title")
        .role("heading");
    let (ways, body) = if searching {
        let found: Vec<_> = SECTIONS
            .iter()
            .map(|section| (section, find(&f, section, &needle)))
            .collect();
        let counts = std::array::from_fn(|i| found[i].1.len());
        (sections(&f, Some(counts)), results(&f, found))
    } else {
        (sections(&f, None), open_section(&f, section(tab)))
    };
    let list = crate::wheel::listen(crate::ui::plain_scroll(list), list)
        .mx(-REACH)
        .mb(-FREE)
        .px(REACH)
        .items_start()
        .child(body.w(wide).pb(36. + FREE))
        .on_scroll_offset_state(move |s: &mut State, at, tx| scrolled(s, list, tab, at, tx));
    let page = col()
        .grow(1.)
        .min_h(0.)
        .child(title.pt(FREE))
        .child(ways)
        .child(list);
    if prefs.landed.is_none() {
        return page;
    }
    page.on_any_press(|s: &mut State, _, _, _| s.preferences.landed = None)
        .on_key_preview(|s: &mut State, _, _| {
            s.preferences.landed = None;
            false
        })
}

/// The way to the ten sections: one stop for Tab, and the arrows open them.
/// During a search they lead to what it found in each.
fn sections(f: &Form<'_>, counts: Option<[usize; 10]>) -> El {
    let (s, look) = (f.s, f.look);
    let one = |section: &'static Section| {
        let (tab, name) = (section.tab, s.tr(section.name));
        let key = tab_key(tab);
        let say = Say::new(&key, &name);
        let Some(counts) = counts else {
            let chosen = s.preferences.tab == tab;
            return choice::chip(look, say, chosen, true)
                .focus_selected(chosen)
                .on_press(move |s: &mut State| go(s, tab));
        };
        let count = counts[tab as usize];
        if count == 0 {
            let none = s.tr("No matching settings");
            return choice::chip(look, say.can(Can::No(&none)), false, true);
        }
        choice::chip(look, say, false, true)
            .label(tr!("{0}, {1} found", name, count))
            .on_press(move |s: &mut State| s.preferences.aim_at(Aim::Section(tab)))
    };
    let active = match counts {
        Some(counts) => SECTIONS[counts.iter().position(|n| *n > 0).unwrap_or_default()].tab,
        None => s.preferences.tab,
    };
    row()
        .role("tablist")
        .label(s.tr("Settings"))
        .flex_wrap()
        .gap(2.)
        .mx(-REACH)
        .py(8.)
        .focus_group()
        .focus_group_active(tab_key(active))
        .on_key_preview(move |s: &mut State, event, tx| arrows(s, event, counts, tx))
        .children(SECTIONS.iter().map(one))
}

fn arrows(s: &mut State, event: &KeyEvent, counts: Option<[usize; 10]>, tx: &mut Tx) -> bool {
    if !event.mods.is_empty() {
        return false;
    }
    let Some(now) = SECTIONS
        .iter()
        .position(|section| tx.focused() == Some(tab_key(section.tab).as_str()))
    else {
        return false;
    };
    let (step, mut to) = match event.key {
        Key::Left | Key::Up => (9, now + 9),
        Key::Right | Key::Down => (1, now + 1),
        Key::Home => (1, 0),
        Key::End => (9, 9),
        _ => return false,
    };
    // A search passes over the sections without anything.
    while counts.is_some_and(|counts| counts[to % 10] == 0 && counts != [0; 10]) {
        to += step;
    }
    let tab = SECTIONS[to % 10].tab;
    if counts.is_none() {
        go(s, tab);
    }
    tx.focus(tab_key(tab), true);
    true
}

fn heading(look: &Look, name: &str) -> El {
    parts::words(name, Type::Section, look.ink).role("heading")
}

fn open_section(f: &Form<'_>, section: &'static Section) -> El {
    let (s, look, tab) = (f.s, f.look, section.tab);
    let mut body = col()
        .key(format!("preferences-body-{}", tab as usize))
        .role("tabpanel")
        .label(s.tr(section.name))
        .on_mount(move |s: &mut State, tx| arrive(s, Some(tab), tx));
    let mut first = true;
    for (name, group) in section.groups {
        let shown: Vec<_> = group
            .iter()
            .filter(|e| e.available(s) && e.blocker(s).is_none())
            .collect();
        if shown.is_empty() {
            continue;
        }
        let above = if first { 20. } else { space::GROUP };
        first = false;
        let mut rows = col()
            .w_full()
            .pt(above)
            .child(heading(look, &s.tr(name)).pb(if *name == "Licences" { 0. } else { 6. }));
        let mut lined = false;
        if *name == PROFILE && has_discord(s) {
            rows = rows.child(card::view(f));
        }
        for e in shown {
            if e.name == "Licences" {
                rows = rows.child(about::licences(f));
                continue;
            }
            let hangs = e.hangs(group);
            let line = lined && !hangs;
            rows = rows.child(setting_row(f, e, rows::row(f, e), line, hangs, None));
            lined = true;
        }
        body = body.child(rows);
    }
    body
}

/// The words at the left, the control at the right or under them.
fn setting_row(
    f: &Form<'_>,
    e: &Entry,
    of: Row,
    line: bool,
    hangs: bool,
    found: Option<&Found>,
) -> El {
    let (s, look) = (f.s, f.look);
    let label = e.label(s);
    let under = match of.end {
        End::Under => true,
        End::Beside | End::Chips => stacked(s.class()),
        _ => false,
    };
    let said = of.text.unwrap_or_else(|| s.tr(e.text));
    let mark = found.map(|found| &found.needle);
    let title = marked(&label, Type::SettingTitle, look, mark, true);
    let title = match found {
        // Its name leads to where it stands.
        Some(found) => {
            let (tab, name) = (found.tab, e.name);
            let key = format!("pref-show-{name}");
            let tip = tr!("Show it in {}", s.tr(section(tab).name));
            let base = row()
                .key(key)
                .role("button")
                .label(&label)
                .description(&tip)
                .focusable(true)
                .press_on_return()
                .hit()
                .radius(4.)
                .help(tip);
            row().w_full().child(
                crate::ui::tokens::ring(look, base, false)
                    .shrink()
                    .min_w(0.)
                    .child(title)
                    .on_press(move |s: &mut State| {
                        if let Some((tab, entry)) = table::find(name) {
                            land(s, tab, entry);
                        }
                    }),
            )
        }
        None => title,
    };
    let mut words = col().min_w(0.).gap(2.).child(title);
    if !said.is_empty() {
        words = words.child(marked(&said, Type::SecondLine, look, mark, false));
    }
    let reach = if of.end == End::Chips { -REACH } else { 0. };
    let bare = of.below.is_empty() && (of.controls.is_empty() || of.end == End::Word);
    let controls = (!of.controls.is_empty()).then(|| {
        let all = row().center_y().gap(8.).children(of.controls);
        if under {
            all.flex_wrap().w_full().ml(reach).mt(10.)
        } else {
            all.shrink().justify_end().mr(reach)
        }
    });
    let top = if under || controls.is_none() {
        col().w_full().child(words).children(controls)
    } else {
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(words.w(f.col - of.end.room()).shrink())
            .children(controls)
    };
    let mut whole = col()
        .key(row_key(e.name))
        .w_full()
        .justify_center()
        .min_h(if hangs {
            height::DEPENDENT
        } else {
            height::SETTING
        })
        .pt(if hangs { 6. } else { space::INSIDE })
        .pb(space::INSIDE);
    if s.preferences.landed == Some(e.name) {
        if bare {
            // Nothing in it takes the focus of somebody who was sent here.
            whole = crate::ui::tokens::ring(look, whole, false)
                .focusable(true)
                .role("group")
                .label(&label)
                .description(&said);
        }
        whole = whole.child(
            el().pin(Some(-REACH), Some(2.), Some(-REACH), Some(2.))
                .radius(radius::ROW)
                .fill(look.hover)
                .a11y_hidden(),
        );
    } else if line {
        whole = whole.child(
            el().pin(Some(0.), Some(0.), Some(0.), None)
                .h(1.)
                .fill(look.hair)
                .a11y_hidden(),
        );
    }
    let whole = whole
        .child(top)
        .children(of.below.into_iter().map(|part| part.mt(11.)));
    match of.part {
        Some(part) => whole.hover_group_shared(part),
        None => whole,
    }
}

/// Text with what was searched for in it.
fn marked(said: &str, style: Type, look: &Look, needle: Option<&Query>, title: bool) -> El {
    let ink = if title { look.ink } else { look.ink2 };
    let base = parts::words(said, style, ink);
    let ranges = needle.map(|n| n.ranges(said)).unwrap_or_default();
    if ranges.is_empty() {
        return base;
    }
    let spans = ranges
        .into_iter()
        .map(|range| {
            let span = Span::new(range.start, range.end);
            if title {
                span.bg(look.tone_hover, 1.)
            } else {
                span.weight(600.).color(look.ink)
            }
        })
        .collect::<Vec<_>>();
    text(said)
        .font(style.style())
        .color(ink)
        .spans(spans)
        .w_full()
        .wrap()
}

/// A setting that was found, and what stands where its control would be.
struct Found {
    tab: Tab,
    needle: Query,
}

/// The settings of a section that a search finds, each with what it holds. A
/// section whose own name fits is there with all of them.
fn find(f: &Form<'_>, section: &'static Section, needle: &Query) -> Vec<(&'static Entry, Row)> {
    let s = f.s;
    let whole = needle.matches(&[&s.tr(section.name)]);
    section
        .groups
        .iter()
        .flat_map(|(_, rows)| *rows)
        .filter(|e| e.available(s))
        .filter_map(|e| {
            let label = e.label(s);
            let said = s.tr(e.text);
            let named = whole || needle.matches(&[&label, e.name, e.words, e.under, &said]);
            let row = match e.blocker(s) {
                Some(first) => {
                    let (_, first) = table::find(first)?;
                    let first = tr!("Turn on “{}” to use this.", first.label(s));
                    let text = [first, said.clone()].join(" ");
                    f.quiet(&s.tr("Off")).text(text.trim_end().to_owned())
                }
                None if e.name == "Licences" => f.quiet("").text(String::new()),
                None => rows::row(f, e),
            };
            let found = named
                || needle.matches(&[
                    &label,
                    e.name,
                    e.words,
                    &said,
                    &row.answers,
                    row.text.as_deref().unwrap_or_default(),
                ]);
            found.then_some((e, row))
        })
        .collect()
}

fn results(f: &Form<'_>, found: Vec<(&'static Section, Vec<(&'static Entry, Row)>)>) -> El {
    let (s, look) = (f.s, f.look);
    let mut body = col()
        .key("preferences-results")
        .on_mount(|s: &mut State, tx| arrive(s, None, tx));
    let mut first = true;
    for (section, entries) in found {
        if entries.is_empty() {
            continue;
        }
        let head = row()
            .key(section_key(section.tab))
            .gap(10.)
            .items_center()
            .pt(if first { 20. } else { space::GROUP })
            .pb(6.)
            .child(parts::say(&s.tr(section.name), Type::Section, look.ink).role("heading"))
            .child(setting::quiet(look, &entries.len().to_string()));
        first = false;
        body = body.child(head);
        let of = Found {
            tab: section.tab,
            needle: needle(s),
        };
        for (i, (e, row)) in entries.into_iter().enumerate() {
            body = body.child(setting_row(f, e, row, i > 0, false, Some(&of)));
        }
    }
    if first {
        body =
            body.child(parts::words(&s.tr("No matching settings"), Type::Empty, look.ink).pt(20.));
    }
    let query = s.preferences.search.text.trim();
    let label = tr!("Search music for “{}”", query);
    let say = Say::new("preferences-search-music", &label);
    body.child(
        row().pt(26.).child(
            pill(look, say, false, Some(Glyph::Search))
                .shrink()
                .min_w(0.)
                .on_press(|s: &mut State| {
                    // This ends the search here, also for the way back.
                    let text = s.preferences.search.text.trim().to_owned();
                    found_enough(s);
                    s.scene.at_top();
                    crate::search::search(s, text);
                }),
        ),
    )
}
