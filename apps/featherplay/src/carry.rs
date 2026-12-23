//! What a drag carries, whether it began on a card or on a song. Each place
//! that takes one asks for the part it can use.
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_ytm::HomeItem;

pub(crate) struct Carry {
    pub items: Vec<HomeItem>,
    pub source: Arc<Source>,
    /// Where it was lifted from in an own playlist, which can move it.
    pub row: Option<Row>,
}

/// A row in one state of the list that is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Row {
    pub version: (u64, u64),
    pub from: usize,
}
