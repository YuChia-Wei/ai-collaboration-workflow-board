//! A search is scoped by the caller's access, and only needs directory fields.
//! Filtering precedes pagination. Identifiers and external links are never
//! normalized in the returned entries.
use super::*;
use board_wire::OrdinalQuery;

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Search {
    pub query: String,
    pub status: String,
    pub external_link: String,
    pub offset: i32,
    pub limit: Option<i32>,
}

#[derive(Debug)]
pub struct Listing {
    pub id: String,
    pub title: String,
    pub status: String,
    pub revision: i64,
}

#[derive(Debug)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: usize,
    pub offset: usize,
}

impl Search {
    pub fn window<'a>(&'a self, human: bool, anchor: Option<&'a str>) -> Result<Window<'a>> {
        if self.offset < 0 || self.limit.is_some_and(|v| !(1..=100).contains(&v)) {
            return Err(Fault::invalid("invalid_page"));
        }
        Ok(Window {
            query: OrdinalQuery::new(&self.query),
            status: &self.status,
            external_link: &self.external_link,
            anchor,
            page: Page {
                items: vec![],
                total: 0,
                offset: self.offset as usize,
            },
            size: self.limit.unwrap_or(if human { 30 } else { i32::MAX }) as usize,
        })
    }
}

pub struct Window<'a> {
    query: OrdinalQuery,
    status: &'a str,
    external_link: &'a str,
    anchor: Option<&'a str>,
    page: Page<Listing>,
    size: usize,
}

impl Window<'_> {
    fn includes(&self, entry: &Listing, links: Option<&Value>) -> bool {
        (self.status.is_empty() || self.status == entry.status)
            && (self.query.matches(&entry.title) || self.query.matches(&entry.id))
            && (self.external_link.is_empty()
                || links.is_some_and(|items| {
                    rows(items)
                        .iter()
                        .any(|link| link == self.external_link || link["url"] == self.external_link)
                }))
    }

    /// Count every match, retaining at most one page. A desktop refresh follows
    /// the selected identifier even if new rows were inserted ahead of it. If
    /// the anchor disappears we keep the last nonempty page. HTTP uses offsets.
    pub fn include(&mut self, entry: Listing, links: Option<&Value>) {
        if !self.includes(&entry, links) {
            return;
        }
        let index = self.page.total;
        self.page.total += 1;
        if let Some(id) = self.anchor {
            if index.is_multiple_of(self.size) {
                self.page.offset = index;
                self.page.items.clear();
            }
            if entry.id == id {
                self.anchor = None;
            }
        }
        if index >= self.page.offset && self.page.items.len() < self.size {
            self.page.items.push(entry);
        }
    }

    pub fn finish(mut self) -> Page<Listing> {
        if self.page.total == 0 && self.anchor.is_some() {
            self.page.offset = 0;
        }
        self.page
    }
}
