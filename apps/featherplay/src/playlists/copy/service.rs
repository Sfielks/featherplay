//! Where a copy is written: the account, or for pictures and tests one that only pretends.
use std::time::Duration;

use featherplay_controller::catalog::Catalog;
use featherplay_controller::playlist_write::Account;

use super::*;

pub(crate) struct Service {
    source: Arc<Source>,
    catalog: Catalog,
    #[cfg(feature = "probe")]
    book: Option<Arc<std::sync::Mutex<Book>>>,
}

/// What the pretended account has, and how it answers.
#[cfg(feature = "probe")]
#[derive(Default)]
pub(crate) struct Book {
    /// How long each answer takes, and each wait.
    pub takes: Duration,
    /// What was made: the name, who sees it, and its songs.
    pub made: Vec<(String, PlaylistPrivacy, Vec<TrackId>)>,
    /// So many of the songs lead nowhere.
    pub lacks: usize,
    /// The write with this number, from 1, gets no answer.
    pub loses: Option<usize>,
    pub writes: usize,
}

impl Service {
    pub(crate) fn new(s: &State, source: &Arc<Source>) -> Self {
        Self {
            source: source.clone(),
            catalog: s.transport.catalog.clone(),
            #[cfg(feature = "probe")]
            book: s.playlists.pretend.clone(),
        }
    }

    #[cfg(feature = "probe")]
    async fn pretend<T>(&self, act: impl FnOnce(&mut Book) -> T) -> Option<T> {
        let book = self.book.as_ref()?;
        let takes = book.lock().unwrap().takes;
        tokio::time::sleep(takes).await;
        Some(act(&mut book.lock().unwrap()))
    }
}

#[cfg(feature = "probe")]
impl Book {
    fn write(&mut self) -> Result<(), ApiError> {
        self.writes += 1;
        if self.loses == Some(self.writes) {
            return Err(ApiError::Network("no answer".into()));
        }
        Ok(())
    }
}

impl Account for Service {
    fn may(&self) -> bool {
        self.catalog.accepts_write(&self.source)
    }

    async fn named(&self, name: &str) -> Result<Option<Vec<PlaylistId>>, ApiError> {
        #[cfg(feature = "probe")]
        if self.book.is_some() {
            return Ok(Some(Vec::new()));
        }
        let LibraryRead { rows, complete, .. } = self.source.library_playlists().await?;
        let mine = rows.into_iter().filter(|p| p.owned && p.title == name);
        Ok(complete.then(|| mine.map(|p| p.id).collect()))
    }

    async fn create(&self, new: &New, songs: &[TrackId]) -> Result<PlaylistId, ApiError> {
        #[cfg(feature = "probe")]
        if let Some(answer) = self
            .pretend(|book| {
                book.write()?;
                book.made
                    .push((new.name.clone(), new.privacy, songs.to_vec()));
                Ok(PlaylistId(format!("PLcopy{}", book.made.len())))
            })
            .await
        {
            return answer;
        }
        let made = self.source.create_playlist(&new.name, songs, new.privacy);
        made.await
    }

    async fn append(&self, list: &PlaylistId, songs: &[TrackId]) -> Result<usize, ApiError> {
        #[cfg(feature = "probe")]
        if let Some(answer) = self
            .pretend(|book| {
                book.write()?;
                if let Some(last) = book.made.last_mut() {
                    last.2.extend_from_slice(songs);
                }
                Ok(songs.len())
            })
            .await
        {
            return answer;
        }
        self.source.append_to_playlist(list, songs).await
    }

    async fn count(&self, list: &PlaylistId) -> Result<usize, ApiError> {
        #[cfg(feature = "probe")]
        if let Some(n) = self
            .pretend(|book| Some(book.made.last()?.2.len().saturating_sub(book.lacks)))
            .await
        {
            return n.ok_or(ApiError::NotFound);
        }
        let list = self.source.playlist(list).await?;
        Ok(list.tracks.len() + list.gone)
    }

    async fn pause(&self, time: Duration) {
        #[cfg(feature = "probe")]
        if self.pretend(|_| ()).await.is_some() {
            return;
        }
        tokio::time::sleep(time).await;
    }
}
