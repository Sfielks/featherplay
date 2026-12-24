//! The account of the pictures and the tests, which writes down what it is
//! asked, and for which press.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;

#[derive(Default)]
pub(crate) struct Book {
    pub press: usize,
    /// The press, what was asked, and of which card or for which target.
    pub calls: Vec<(usize, &'static str, String)>,
    /// How long an answer takes.
    pub takes: Duration,
    /// None is given for now.
    pub held: bool,
    /// None is given for this card.
    pub slow: Option<String>,
    /// What it says to this instead, once.
    pub fails: HashMap<(&'static str, String), ApiError>,
    /// Which write it says no to.
    pub refuses: Option<usize>,
    /// What its lists no longer have.
    pub lacks: HashSet<String>,
}

impl Book {
    pub(super) fn lists(&self, mut lists: Vec<(Tab, Rows, bool)>) -> Vec<(Tab, Rows, bool)> {
        for (_, rows, _) in &mut lists {
            if let Rows::Cards(items) = rows {
                items.retain(|item| !self.lacks.contains(card_id(item)));
            }
        }
        lists
    }
}

pub(super) struct Pretend {
    book: Arc<Mutex<Book>>,
    press: usize,
}

impl Pretend {
    pub fn new(book: Arc<Mutex<Book>>) -> Self {
        let press = book.lock().unwrap().press;
        Self { book, press }
    }

    async fn answer(&self, what: &'static str, id: &str, says: String) -> Result<(), ApiError> {
        let (takes, refused) = {
            let mut book = self.book.lock().unwrap();
            book.calls.push((self.press, what, says));
            let writes = book.calls.iter().filter(|call| call.1 != "look").count();
            (book.takes, what != "look" && book.refuses == Some(writes))
        };
        tokio::time::sleep(takes).await;
        let waits = |book: &Book| book.held || book.slow.as_deref() == Some(id);
        while waits(&self.book.lock().unwrap()) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let error = self.book.lock().unwrap().fails.remove(&(what, id.into()));
        match error.or(refused.then_some(ApiError::NotFound)) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl Account for Pretend {
    async fn look_up(&self, item: &HomeItem) -> Result<Option<String>, ApiError> {
        let id = card_id(item);
        self.answer("look", id, id.into()).await?;
        Ok(Some(format!("target of {id}")))
    }

    async fn write(&self, item: &HomeItem, target: &str, on: bool) -> Result<(), ApiError> {
        let what = if on { "on" } else { "off" };
        self.answer(what, card_id(item), target.into()).await
    }
}
