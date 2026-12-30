//! Case-insensitive substring matching for contracts using OrdinalIgnoreCase.
//! This is separate from exact matching of identifiers and operation payloads.
use icu_casemap::CaseMapper;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrdinalQuery(String);

fn uppercase(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    // Keep ASCII and non-ASCII distinct, even for dotless i and long s.
    let mapped = CaseMapper::new().simple_uppercase(c);
    if mapped.is_ascii() { c } else { mapped }
}

impl OrdinalQuery {
    pub fn new(query: &str) -> Self {
        Self(query.chars().map(uppercase).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn matches(&self, value: &str) -> bool {
        self.is_empty()
            || value
                .chars()
                .map(uppercase)
                .collect::<String>()
                .contains(&self.0)
    }
}

pub fn ordinal_equal(left: &str, right: &str) -> bool {
    left.chars().map(uppercase).eq(right.chars().map(uppercase))
}
