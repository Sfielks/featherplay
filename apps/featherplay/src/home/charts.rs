//! A chart response owns both the picker and its shelves. A country change
//! keeps the previous pair on screen until the service supplies the new one.

use featherplay_ytm::{Charts, HomeItem, HomeShelf};
use rune::{Align, El, FocusGroupAxis, Key, Side};
use tokio::task::JoinHandle;

use super::{State, Tab, clean_explore, origin, request};
use crate::ui::parts::pop::Aimed as _;
use crate::ui::{Icon, body, button, hit, motion, plain_scroll, transient_popup};

const ANCHOR: &str = "chart-country";

#[derive(Default)]
pub(super) struct ChartTab {
    pub data: Option<Charts>,
    pub task: Option<(u64, JoinHandle<()>)>,
    pub open: bool,
    // Remember the requested code on failure so Try again retries that country.
    pub requested: Option<String>,
}

impl ChartTab {
    pub fn shelves(&self) -> &[HomeShelf] {
        self.data.as_ref().map_or(&[], |c| &c.shelves)
    }

    pub fn accept(&mut self, mut charts: Charts) {
        clean_explore(&mut charts.shelves);
        if !charts.artists.is_empty() {
            charts.shelves.push(HomeShelf {
                title: "Top artists".into(),
                strapline: None,
                items: std::mem::take(&mut charts.artists)
                    .into_iter()
                    .map(|a| HomeItem::Artist(a.artist))
                    .collect(),
            });
        }
        self.requested.clone_from(&charts.country);
        self.data = Some(charts);
        self.open = false;
    }
}

fn selected(charts: &Charts) -> Option<usize> {
    let code = charts.country.as_deref()?;
    charts.countries.iter().position(|c| c.code == code)
}

fn close(s: &mut State) {
    s.home.charts.open = false;
}

fn pick(s: &mut State, generation: u64, index: usize) {
    if !s.home.charts.open || origin(s, generation).is_none() {
        return;
    }
    close(s);
    let Some(charts) = &s.home.charts.data else {
        return;
    };
    let Some(country) = charts.countries.get(index) else {
        return;
    };
    if charts.country.as_deref() != Some(country.code.as_str()) {
        s.home.charts.requested = Some(country.code.clone());
        request(s, false);
    }
}

pub(super) fn picker(s: &State, width: f32) -> Option<El> {
    let tab = &s.home.charts;
    let charts = tab.data.as_ref()?;
    let current = selected(charts)?;
    let name = &charts.countries[current].name;
    let generation = s.home.generation;
    let open = move |s: &mut State| {
        if s.home.tab == Tab::Charts && !s.home.loading() && origin(s, generation).is_some() {
            s.home.charts.open = true;
        }
    };
    let t = &s.theme;
    let mut field = button(t, ANCHOR, name, false)
        .role("combobox")
        .label(s.tr("Country, {}").replace("{}", name))
        .expanded(tab.open)
        .disabled(tab.task.is_some())
        .self_start()
        .min_w(width.min(160.))
        .max_w(width)
        .h(36.)
        .gap(8.)
        .child(motion::Arrow::plain(16.).el(t.text, tab.open, s.wheel.reduced.get()))
        .on_key(move |s: &mut State, e, _| {
            if e.key == Key::Down && e.mods.alt {
                open(s);
                return true;
            }
            false
        })
        .on_press(open);
    if tab.open {
        field = field.portal("home-popup", menu(s, charts, current));
    }
    Some(field)
}

fn menu(s: &State, charts: &Charts, current: usize) -> El {
    let t = &s.theme;
    let generation = s.home.generation;
    let mut list = plain_scroll("chart-countries")
        .role("listbox")
        .label(s.tr("Countries"))
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(true);
    for (i, country) in charts.countries.iter().enumerate() {
        let key = format!("chart-country-{i}");
        let mut row = hit(t, &key, &country.name)
            .role("option")
            .a11y_selected(i == current)
            .h(36.)
            .px(10.)
            .gap(8.)
            .child(
                body(t, &country.name)
                    .grow(1.)
                    .min_w(0.)
                    .help_when_truncated(&country.name),
            );
        if i == current {
            list = list.focus_group_active(&key);
            row = row
                .fill(t.selected())
                .child(Icon::Check.element(18., t.text));
        }
        let code = country.code.clone();
        list = list.child(row.on_aimed_press(
            move |_| code.clone(),
            move |s: &mut State, _| pick(s, generation, i),
        ));
    }
    let panel = transient_popup(close)
        .key("chart-country-menu")
        .w(240.)
        .h((charts.countries.len() as f32 * 36. + 12.).min(360.))
        .padding(6.)
        .fill(t.raised)
        .radius(12.)
        .border(1., t.border)
        .shadow(
            8.,
            20.,
            rune::Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }),
        )
        .anchored_fit(ANCHOR, Side::Bottom, Align::Start, 4.)
        .focus_return(ANCHOR)
        .hit()
        .child(list);
    let panel = crate::frosted::Surface::Menu.apply(s, panel);
    crate::ui::motion::pop(panel, s.wheel.reduced.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    use featherplay_controller::fixtures::{FixtureSet, Fixtures};

    #[test]
    fn country_and_playlist_authors_follow_the_response() {
        let mut charts = Fixtures::load_set(FixtureSet::Recorded)
            .unwrap()
            .charts()
            .unwrap();
        for (code, index) in [(Some("ZZ"), Some(1)), (Some("XX"), None), (None, None)] {
            charts.country = code.map(str::to_owned);
            assert_eq!(selected(&charts), index);
        }
        for (item, by) in charts.shelves[0]
            .items
            .iter_mut()
            .zip(["YouTube Charts", "Listener"])
        {
            let HomeItem::Playlist(p) = item else {
                panic!("expected a chart playlist")
            };
            p.author = Some(by.to_owned());
        }
        let mut tab = ChartTab::default();
        tab.accept(charts);
        let [HomeItem::Playlist(first), HomeItem::Playlist(second), ..] =
            &tab.shelves()[0].items[..]
        else {
            panic!("expected chart playlists");
        };
        assert_eq!(first.author, None);
        assert_eq!(second.author.as_deref(), Some("Listener"));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn picking_a_country_fetches_once_and_keeps_the_result_across_tabs() {
        use super::super::{reset, select};
        use rune::{Env, tooling::HeadlessScopeGuard};
        use std::time::{Duration, Instant};

        fn settle(rt: &mut rune::Runtime<State>) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while rt.state.home.loading() || rt.state.home.charts.task.is_some() {
                assert!(Instant::now() < deadline, "waiting for Explore");
                std::thread::park_timeout(Duration::from_millis(5));
                rt.frame(0.005);
            }
            assert!(rt.state.home.error.is_none());
        }

        // The list has to have opened.
        fn open(rt: &mut rune::Runtime<State>) {
            (0..30).for_each(|_| _ = rt.frame(1. / 60.));
        }

        let _scope = HeadlessScopeGuard::enter();
        let state = crate::probe::start("explore", true).unwrap();
        let fixtures = state.transport.catalog.fixtures().unwrap();
        let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.frame(0.);
        rt.click("tab-charts");
        settle(&mut rt);
        rt.click(ANCHOR);
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
        rt.frame(1. / 60.);
        assert!(!rt.state.home.charts.open);
        rt.click(ANCHOR);
        open(&mut rt);
        rt.click("chart-country-0");
        assert!(!rt.state.home.charts.open);
        assert_eq!(fixtures.reads("explore_charts"), 1);

        rt.click(ANCHOR);
        open(&mut rt);
        rt.click("chart-country-1");
        settle(&mut rt);
        assert_eq!(fixtures.reads("explore_charts"), 2);
        // Dispatch the same selection and change tabs before polling the
        // response, even if a fixture read completes inside the click frame.
        rt.click(ANCHOR);
        let generation = rt.state.home.generation;
        pick(&mut rt.state, generation, 1);
        assert_eq!(rt.state.home.charts.requested.as_deref(), Some("ZZ"));
        select(&mut rt.state, Tab::Moods);
        settle(&mut rt);
        assert!(rt.state.home.tab == Tab::Moods);
        rt.click("tab-charts");
        assert_eq!(fixtures.reads("explore_charts"), 3);
        // The only recording is Italy. The picker follows the reply even when
        // the service returned a different country from the one requested.
        assert_eq!(rt.state.home.charts.requested.as_deref(), Some("IT"));
        assert!(rt.find(ANCHOR).is_some());

        reset(&mut rt.state);
        assert!(rt.state.home.charts.data.is_none());
        assert!(rt.state.home.charts.requested.is_none());
    }
}
