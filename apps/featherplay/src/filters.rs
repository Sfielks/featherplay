//! The listening filters as the window shows them (`UiEvent::Filters`): song rows they skip
//! show dimmed, saying why on hover (`Filtered` in `ui/parts/items.slint`); the song menu
//! offers Block artist (or Unblock artist) for the song's main artist, with an Undo toast;
//! Settings › Playback lists the blocked artists to unblock. The controller keeps the list
//! (`{config}/filters.json`) and the player passes over the songs.

use std::cell::RefCell;
use std::rc::Rc;

use featherplay_core::filters::{ListenFilters, same_artist};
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
    let filtered = ui.global::<Filtered>();
    filtered.set_active(FILTERS.with_borrow(|f| !f.is_empty()));
    filtered.on_why(|artist_id, artist, explicit| {
        FILTERS.with_borrow(|f| {
            if !f.artists.is_empty() {
                let (id, name) = row_artist_parts(&artist_id, &artist);
                // The first name, or the whole line: a name with a comma ("Tyler, The Creator").
                if (id.is_some() || !name.is_empty())
                    && (f.blocks_parts(id, name) || f.blocks_parts(id, artist.trim()))
                {
                    return tr!("Skipped: you blocked this artist").into();
                }
            }
            if f.skip_explicit && explicit {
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
                menu_row_artist(&row)
            });
        if let Some(artist) = artist {
            block(&c, artist, on);
        }
    });
}

/// The filters are now `f`.
pub fn show(ctx: &Ctx, f: ListenFilters) {
    let (changed, artists_changed, active) = FILTERS.with_borrow_mut(|old| {
        if *old == f {
            return (false, false, !old.is_empty());
        }
        let artists_changed = old.artists != f.artists;
        let active = !f.is_empty();
        *old = f;
        (true, artists_changed, active)
    });
    if !changed {
        return;
    }
    let Some(ui) = ctx.window() else { return };
    let filtered = ui.global::<Filtered>();
    filtered.set_active(active);
    filtered.set_changes(filtered.get_changes().wrapping_add(1));
    if artists_changed {
        let names: Vec<SharedString> =
            FILTERS.with_borrow(|f| f.artists.iter().map(|a| a.name.as_str().into()).collect());
        ui.global::<SettingsData>()
            .set_blocked_artists(ModelRc::new(VecModel::from(names)));
    }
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
    let artist = track.and_then(main_artist).or_else(|| menu_row_artist(row));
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

/// A row's main artist as borrowed `(channel id, first artist name)` without allocating.
fn row_artist_parts<'a>(artist_id: &'a str, artist: &'a str) -> (Option<&'a str>, &'a str) {
    let name = artist.split(", ").next().unwrap_or_default().trim();
    let id = (!artist_id.is_empty()).then_some(artist_id);
    (id, name)
}

/// The song menu's row's main artist, its channel's name looked for in the songs remembered.
fn menu_row_artist(row: &TrackRow) -> Option<ArtistRef> {
    FILTERS.with_borrow(|f| {
        row_artist(
            f,
            &row.artist_id,
            &row.artist,
            crate::song_menu::artist_name,
        )
    })
}

/// A row's main artist from its artists' channel (`artist-id`) and names (`artist`, "A, B"):
/// a blocked artist it is (by the channel, or without one on either side by the whole line,
/// so a name with a comma, "Tyler, The Creator", isn't cut), else the channel named as
/// `named` finds it, else the line's first name ("A, B": A).
fn row_artist(
    f: &ListenFilters,
    artist_id: &str,
    artist: &str,
    named: impl FnOnce(&ArtistId) -> Option<String>,
) -> Option<ArtistRef> {
    let id = (!artist_id.is_empty()).then(|| ArtistId(artist_id.to_string()));
    let whole = ArtistRef {
        id: id.clone(),
        name: artist.trim().to_string(),
    };
    if let Some(b) = f.artists.iter().find(|b| same_artist(b, &whole)) {
        return Some(b.clone());
    }
    let name = id.as_ref().and_then(named).unwrap_or_else(|| {
        artist
            .split(", ")
            .next()
            .unwrap_or_default()
            .trim()
            .to_string()
    });
    (id.is_some() || !name.is_empty()).then_some(ArtistRef { id, name })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artist(id: Option<&str>, name: &str) -> ArtistRef {
        ArtistRef {
            id: id.map(|i| ArtistId(i.into())),
            name: name.into(),
        }
    }

    #[test]
    fn a_row_artist_with_a_comma_in_the_name_is_found_whole() {
        let mut f = ListenFilters::default();
        // No channel known anywhere: "A, B" is two artists, the first the main one.
        assert_eq!(
            row_artist(&f, "", "A, B", |_| None),
            Some(artist(None, "A"))
        );
        // A channel: named as the songs remembered name it, not split.
        let named = |_: &ArtistId| Some("Tyler, The Creator".to_string());
        assert_eq!(
            row_artist(&f, "UCt", "Tyler, The Creator", named),
            Some(artist(Some("UCt"), "Tyler, The Creator"))
        );
        // Blocked by channel: a row with it is, named as blocked.
        f.block(artist(Some("UCt"), "Tyler, The Creator"));
        let row = row_artist(&f, "UCt", "Tyler, The Creator, Kali Uchis", |_| None);
        assert_eq!(row, Some(artist(Some("UCt"), "Tyler, The Creator")));
        assert!(f.blocks(&row.expect("an artist")));
        // A row without a channel whose whole line names a blocked artist: that one.
        let row = row_artist(&f, "", "Tyler, The Creator", |_| None);
        assert!(f.blocks(&row.expect("an artist")));
    }
}
