//! Rows of text columns: CSV, and its kin with semicolons, tabs or bars.

/// More columns than any export has; a row's further ones are dropped.
const MAX_COLUMNS: usize = 100;

/// The rows of a text, each a list of trimmed columns. A line ends with LF, CRLF or CR alone.
/// A column in quotes can hold separators, line ends and doubled quotes. A quote that nothing
/// closes is a letter, and so are all after it. With tabs, a quoted column ends on its line:
/// those files often hold bare quotes.
pub(super) struct Rows<'a> {
    rest: &'a str,
    separator: char,
    quotes: bool,
}

impl<'a> Rows<'a> {
    pub(super) fn new(text: &'a str, separator: char) -> Self {
        Self {
            rest: text,
            separator,
            quotes: true,
        }
    }

    /// The text up to the next separator or line end, taken off the rest.
    fn take_plain(&mut self) -> &'a str {
        let separator = self.separator;
        let end = self
            .rest
            .find([separator, '\n', '\r'])
            .unwrap_or(self.rest.len());
        let (text, rest) = self.rest.split_at(end);
        self.rest = rest;
        text
    }

    fn column(&mut self) -> String {
        if self.quotes
            && let Some(inside) = self.rest.trim_start_matches(' ').strip_prefix('"')
        {
            match quoted(inside, self.separator == '\t') {
                Some((mut text, rest)) => {
                    self.rest = rest;
                    text.push_str(self.take_plain());
                    return text.trim().to_owned();
                }
                None => self.quotes = false,
            }
        }
        self.take_plain().trim().to_owned()
    }
}

/// What stands in front of the closing quote, and the text behind it.
fn quoted(inside: &str, one_line: bool) -> Option<(String, &str)> {
    let mut text = String::new();
    let mut rest = inside;
    loop {
        let at = rest.find(|c| c == '"' || (one_line && matches!(c, '\n' | '\r')))?;
        text.push_str(&rest[..at]);
        rest = rest[at..].strip_prefix('"')?;
        match rest.strip_prefix('"') {
            Some(after) => {
                text.push('"');
                rest = after;
            }
            None => return Some((text, rest)),
        }
    }
}

impl Iterator for Rows<'_> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        if self.rest.is_empty() {
            return None;
        }
        let mut row = Vec::new();
        loop {
            let column = self.column();
            if row.len() < MAX_COLUMNS {
                row.push(column);
            }
            match self.rest.strip_prefix(self.separator) {
                Some(rest) => self.rest = rest,
                None => break,
            }
        }
        self.rest = self
            .rest
            .strip_prefix("\r\n")
            .or_else(|| self.rest.strip_prefix(['\r', '\n']))
            .unwrap_or(self.rest);
        Some(row)
    }
}
