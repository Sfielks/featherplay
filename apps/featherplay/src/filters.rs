//! The listening filters as the window shows them (`UiEvent::Filters`): song rows they skip
//! show dimmed, saying why on hover (`Filtered` in `ui/parts/items.slint`); the song menu
//! offers Block artist (or Unblock artist) for the song's main artist, with an Undo toast;
//! Settings › Playback lists the blocked artists to unblock. The controller keeps the list
//! (`{config}/filters.json`) and the player passes over the songs.

use std::cell::RefCell;
use std::rc::Rc;

use featherplay_core::filters::ListenFilters;
use featherplay_core::model::{ArtistId, ArtistRef, Track};
use featherplay_core::tr;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::Ctx;
use crate::controller::Action;
use crate::toast;
use crate::ui::{Filtered, SettingsData, SongMenu, TrackRow};

thread_local! {
    static FILTERS: RefCell<ListenFilters> = RefCell::new(ListenFilters::default());
}

pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    ui.global::<Filtered>()
        .on_why(|artist_id, artist, explicit| {
            FILTERS.with_borrow(|f| {
                if f.is_empty() {
                    return SharedString::new();
                }
                let main = row_artist(&artist_id, &artist);
                if main.as_ref().is_some_and(|a| f.blocks(a)) {
                    tr!("Skipped: you blocked this artist").into()
                } else if f.skip_explicit && explicit {
                    tr!("Skipped: explicit").into()
                } else {
                    SharedString::new()
                }
            })
        });
    let c = ctx.clone();
    ui.global::<SongMenu>().on_block_artist(move |id, on| {
        let artist = crate::song_menu::find(&id)
            .and_then(|t| main_artist(&t))
            .or_else(|| {
                let row = c.window()?.global::<SongMenu>().get_track();
                row_artist(&row.artist_id, &row.artist)
            });
        if let Some(artist) = artist {
            block(&c, artist, on);
        }
    });
}

/// The filters are now `f`.
pub fn show(ctx: &Ctx, f: ListenFilters) {
    let names: Vec<SharedString> = f.artists.iter().map(|a| a.name.as_str().into()).collect();
    FILTERS.with_borrow_mut(|old| *old = f);
    let Some(ui) = ctx.window() else { return };
    let filtered = ui.global::<Filtered>();
    filtered.set_changes(filtered.get_changes().wrapping_add(1));
    ui.global::<SettingsData>()
        .set_blocked_artists(ModelRc::new(VecModel::from(names)));
}

/// Blocks `artist` (`on`) or unblocks it, saying so in a toast with Undo.
pub fn block(ctx: &Rc<Ctx>, artist: ArtistRef, on: bool) {
    ctx.send(Action::BlockArtist(artist.clone(), on));
    let text = if on {
        tr!("Blocked {}. Their songs are skipped.", artist.name)
    } else {
        tr!("Unblocked {}.", artist.name)
    };
    toast::show_with(ctx, &text, tr!("Undo"), move |c| {
        c.send(Action::BlockArtist(artist.clone(), !on));
    });
}

/// Settings' Unblock on the `i`th blocked artist.
pub fn unblock_at(ctx: &Rc<Ctx>, i: i32) {
    let artist = FILTERS.with_borrow(|f| {
        usize::try_from(i)
            .ok()
            .and_then(|i| f.artists.get(i).cloned())
    });
    if let Some(artist) = artist {
        block(ctx, artist, false);
    }
}

/// The song menu opens on `row` (`track` when remembered): Block artist names its main
/// artist, or Unblock artist when they're blocked.
pub fn menu_opened(menu: &SongMenu, row: &TrackRow, track: Option<&Track>) {
    let artist = track
        .and_then(main_artist)
        .or_else(|| row_artist(&row.artist_id, &row.artist));
    let blocked = artist
        .as_ref()
        .is_some_and(|a| FILTERS.with_borrow(|f| f.blocks(a)));
    menu.set_block_name(artist.map(|a| a.name.into()).unwrap_or_default());
    menu.set_artist_blocked(blocked);
}

/// Whether `artist` is blocked.
pub fn is_blocked(artist: &ArtistRef) -> bool {
    FILTERS.with_borrow(|f| f.blocks(artist))
}

/// `t`'s main artist: its first, with a name or a channel.
fn main_artist(t: &Track) -> Option<ArtistRef> {
    t.artists
        .first()
        .filter(|a| a.id.is_some() || !a.name.trim().is_empty())
        .cloned()
}

/// A row's main artist from its first artist's channel (`artist-id`) and its artists'
/// names ("A, B": the first of them).
fn row_artist(artist_id: &str, artist: &str) -> Option<ArtistRef> {
    let name = artist.split(", ").next().unwrap_or_default().trim();
    let id = (!artist_id.is_empty()).then(|| ArtistId(artist_id.to_string()));
    (id.is_some() || !name.is_empty()).then(|| ArtistRef {
        id,
        name: name.to_string(),
    })
}
