use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// Literal, Unicode-aware search shared by the editor clients.
pub struct LiteralQuery(Regex);

impl LiteralQuery {
    pub fn new(query: &str) -> Option<Self> {
        if query.is_empty() {
            return None;
        }
        RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
            .ok()
            .map(Self)
    }

    pub fn find<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        self.0.find_iter(text).map(|hit| hit.range())
    }
}
