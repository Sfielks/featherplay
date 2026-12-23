use super::*;
use featherplay_controller::fixtures::{FixtureSet, Fixtures};
use featherplay_core::model::TrackId;

#[test]
fn home_art_requests_enough_pixels_on_scaled_displays() {
    assert_eq!(request_edge(224., 1.), 226);
    for (size, scale) in [(224., 1.5), (224., 2.), (168., 1.5), (300., 2.), (544., 2.)] {
        let edge = request_edge(size, scale);
        assert!(edge as f32 >= size * scale, "{size} at {scale}x got {edge}");
    }
    assert_eq!(request_edge(40., 2.), 120);
    assert_eq!(request_edge(544., 4.), 1200);
}

#[cfg(feature = "probe")]
#[test]
fn home_art_keeps_both_crops_visible_while_upgrading_scale() {
    use rune::{App, AppSpec, Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("still-queue", true).unwrap();
    let url = track_url(state.current().unwrap()).unwrap().into_owned();
    let size = (448., 224.);
    let spec = AppSpec::without_init("test", size, |s: &State, _| {
        let track = s.current().unwrap();
        rune::row()
            .child(s.cover(track, 224.))
            .child(s.video_cover(track, 224., 126.))
    });
    let mut rt = App::new(spec)
        .with_state(state)
        .headless_runtime(size, Env::new(true, 1.));
    rt.check_live_only(false);
    for scale in [1.5, 2.] {
        rt.update(|s, _| s.art.scale.set(scale));
        rt.frame(0.);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !perf_ready(&rt.state) {
            if scale == 2. {
                for crop in [Crop::Square, Crop::Video] {
                    assert!(rt.state.art.for_crop(crop)[url.as_str()].ready.is_some());
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::park_timeout(Duration::from_millis(2));
            rt.update(|s, _| {
                s.drain();
            });
            rt.frame(0.);
        }
        let pixels = |crop| {
            rt.state.art.for_crop(crop)[url.as_str()]
                .ready
                .as_ref()
                .unwrap()
                .pixels
                .size()
        };
        let (w, h) = pixels(Crop::Square);
        assert_eq!(w, h);
        assert!(w as f32 >= 224. * scale);
        assert_eq!(pixels(Crop::Video), (w, w * 9 / 16));
        assert!(rt.panic_report().is_none());
    }
}

#[cfg(feature = "probe")]
#[test]
fn the_bar_inherits_a_late_crossfade_request_and_releases_it_on_unmount() {
    let mut s = crate::probe::start("still-home", true).unwrap();
    let outgoing = s.current().unwrap().clone();
    prime_field(&mut s, &outgoing);
    let incoming = s.player.as_ref().unwrap().upcoming[0].clone();
    let url: Arc<str> = track_url(&incoming).unwrap().as_ref().into();
    let mid = 1.;
    begin_turn(&mut s, &incoming, mid, Duration::from_secs(2));
    end_turn(&mut s, None);
    assert!(!s.art.entries.contains_key(&url), "cancel before crossing");

    use featherplay_controller::controller::{Action, UiEvent};
    let mut next = s.player.clone().unwrap();
    next.current = Some(incoming.clone());
    next.playing = true;
    next.crossfade = Some(Duration::from_secs(2));
    #[derive(Debug, Clone, Copy)]
    enum Cut {
        Midpoint,
        LocalPause,
        RemotePause,
    }
    use Cut::*;
    let _commands = s.transport.capture_actions();
    for (up_next, cut) in [
        (false, Midpoint),
        (true, Midpoint),
        (false, LocalPause),
        (false, RemotePause),
    ] {
        s.player.as_mut().unwrap().current = Some(outgoing.clone());
        if !matches!(cut, Midpoint) {
            s.event(UiEvent::Player(next.clone()));
        } else {
            begin_turn(&mut s, &incoming, mid, Duration::from_secs(2));
        }
        let ticket = s.art.entries[&url].loading.as_ref().unwrap().ticket;
        if up_next {
            request(&mut s, &url, Crop::Square, 120);
        }
        // Keep the worker reply queued. Rune removes the departing Up next
        // row before it mounts the new sleeve, all in the same frame.
        match cut {
            Midpoint => {
                s.player.as_mut().unwrap().current = Some(incoming.clone());
                advance_turn(&mut s, mid);
            }
            LocalPause => assert!(s.send(Action::Toggle)),
            RemotePause => {
                let mut paused = next.clone();
                paused.playing = false;
                s.event(UiEvent::Player(paused));
            }
        }
        assert_eq!(s.current(), Some(&incoming));
        if up_next {
            s.art.unmount(&url, Crop::Square);
        }
        request(&mut s, &url, Crop::Square, 120);
        let job = s.art.entries[&url].loading.as_ref().unwrap();
        assert_eq!(
            job.ticket, ticket,
            "mount restarted the cover request with Up next {up_next} at {cut:?}"
        );
        assert_eq!(job.tiles, 1);
        request(&mut s, &url, Crop::Square, 226);
        s.art.unmount(&url, Crop::Square);
        assert_eq!(s.art.entries[&url].loading.as_ref().unwrap().tiles, 1);
        s.art.unmount(&url, Crop::Square);
        assert!(!s.art.entries.contains_key(&url));
    }
}

#[test]
fn supplied_cover_precedes_the_room_fallback_and_invalid_ids_never_become_paths() {
    let fixtures = Fixtures::load_set(FixtureSet::Demo).unwrap();
    let mut track = fixtures
        .track(&TrackId("demo-origami".into()))
        .unwrap()
        .unwrap();
    track.id.0 = "abCD123_4-5".into();
    assert_eq!(track_url(&track).as_deref(), Some("demo://origami"));
    track.thumbnail = None;
    assert_eq!(
        track_url(&track).as_deref(),
        Some("https://i.ytimg.com/vi/abCD123_4-5/hqdefault.jpg")
    );
    track.id.0 = "demo-origami".into();
    assert_eq!(track_url(&track).as_deref(), Some("demo://origami"));
    for id in ["demo-", "demo-../bad", "abCD123/4-5", "demo-C:\\file"] {
        track.id.0 = id.into();
        assert!(track_url(&track).is_none());
    }
}

#[tokio::test]
async fn last_unmount_cancels_and_a_late_result_cannot_replace_the_next_load() {
    let mut art = Artwork::default();
    let url = "demo://origami";
    let start = |art: &mut Artwork| {
        let task = tokio::spawn(std::future::pending::<()>());
        let ticket = art.tick();
        art.entries.entry(url.into()).or_default().loading = Some(Loading {
            ticket,
            tiles: 1,
            handoff: false,
            task: task.abort_handle(),
        });
        (ticket, task)
    };
    let (old, first) = start(&mut art);
    assert!(art.join(url, Crop::Square, 226));
    assert!(!art.join(url, Crop::Video, 226));
    art.unmount(url, Crop::Square);
    assert!(!first.is_finished());
    art.unmount(url, Crop::Square);
    assert!(first.await.unwrap_err().is_cancelled());
    let (new, _second) = start(&mut art);
    art.finish(url, Crop::Square, old, None);
    assert_eq!(art.entries[url].loading.as_ref().unwrap().ticket, new);
    assert!(art.entries[url].retry_at.is_none());
    let before = Instant::now();
    art.finish(url, Crop::Square, new, None);
    assert!(!art.entries[url].needs(226));
    let retry = art.entries[url].retry_at.unwrap();
    let delay = Duration::from_secs(30);
    assert!((before + delay..=Instant::now() + delay).contains(&retry));
    // Age the failure without sleeping. The next tile must start a fresh request.
    art.entries.get_mut(url).unwrap().retry_at = Some(retry - Duration::from_secs(31));
    assert!(!art.join(url, Crop::Square, 226));
}

#[test]
fn pressure_releases_the_oldest_pixels_before_the_recent_ones() {
    let mut art = Artwork::default();
    for (url, crop, bytes) in [("old", Crop::Video, 4), ("new", Crop::Square, PIXEL_BUDGET)] {
        let used = Cell::new(art.tick());
        art.for_crop_mut(crop).insert(
            url.into(),
            Entry {
                used,
                ready: Some(Cover {
                    edge: 120,
                    pixels: Pixels::new(),
                    smaller: Vec::new(),
                    bytes,
                    accent: None,
                    dominant: rune::Color::BLACK,
                    fields: None,
                }),
                ..Entry::default()
            },
        );
    }
    art.prune();
    assert!(art.videos["old"].ready.is_none());
    assert!(art.entries["new"].ready.is_some());
}

#[cfg(feature = "probe")]
#[test]
fn a_cover_fills_in_its_waiting_tile_and_the_playing_or_last_one_builds_a_view() {
    use rune::{App, AppSpec, Env, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let held = Held::new();
    let state = crate::probe::start("still-home", true).unwrap();
    let mut spec = AppSpec::without_init("test", (300., 100.), |s: &State, _| {
        let up = &s.player.as_ref().unwrap().upcoming;
        rune::row()
            .child(s.cover(&up[0], 96.))
            .child(s.cover(s.current().unwrap(), 96.))
            .child(s.cover(&up[1], 96.))
    });
    spec.poll = Some(|s: &mut State, _, _| s.drain());
    let mut rt = App::new(spec)
        .with_state(state)
        .headless_runtime((300., 100.), Env::new(true, 1.));
    rt.check_live_only(false);
    rt.frame(0.);
    let shown = |rt: &Runtime<State>| {
        let nodes = &rt.core().tree.nodes;
        let drawn = nodes.iter().filter_map(|n| n.vis.pixels.as_ref());
        // A waiting tile holds a clear dot; a cover is larger.
        drawn.filter(|p| p.size().0 > 1).count()
    };
    assert_eq!(shown(&rt), 0, "covers before they load");
    let up = &rt.state.player.as_ref().unwrap().upcoming;
    let urls: Vec<Arc<str>> = [&up[0], rt.state.current().unwrap(), &up[1]]
        .map(|track| track_url(track).unwrap().as_ref().into())
        .into();
    // The loader's own tasks must be gone before the permits are free.
    let tickets: Vec<u64> = urls
        .iter()
        .map(|url| {
            let job = rt.state.art.entries[url].loading.as_ref().unwrap();
            job.task.abort();
            job.ticket
        })
        .collect();
    drop(held);
    // Next song, playing song, last song.
    let mut landed = 0;
    for ((url, ticket), builds) in urls.iter().zip(tickets).zip([false, true, true]) {
        let s = &rt.state;
        let read = load::read(s.source(), url.clone(), Crop::Square, 120);
        let cover = s
            .transport
            .runtime
            .block_on(s.transport.runtime.spawn(read));
        let (key, cover) = (url.clone(), cover.unwrap());
        s.post()
            .send(move |s: &mut State| land(s, &key, Crop::Square, ticket, cover));
        let views = rt.stats.rebuilds;
        rt.frame(0.);
        assert_eq!(rt.stats.rebuilds > views, builds, "built a view for {url}");
        landed += 1;
        assert_eq!(shown(&rt), landed, "the tile shows its cover at once");
    }
    assert!(rt.state.art.waiting.iter().all(|w| w.borrow().is_empty()));
}
