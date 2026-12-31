//! Finding a Christian song's words on the web when the church's library lacks it.
//!
//! Four sources that hold only Christian songs (see `README.md` for why these). Their titles are
//! read into one index kept on disk ([`read_titles`]), so a search ([`browse`]) asks nobody and
//! sends nothing; only the page of the song a person picks is read ([`words`]). The two that use
//! the network block, so run them on a worker thread.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod blogs;
mod books;
mod http;
mod index;
mod lines;
mod lists;
mod page;
mod parts;
mod songbase;
mod text;
mod titles;

use std::path::Path;

pub use index::{Index, PASTED, browse};
pub use titles::{Reading, read_titles};

/// One song in the list of results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub title: String,
    /// Human name of the source, for the credit line ("Gema SABDA").
    pub source: String,
    /// The song's page, where it can be checked.
    pub url: String,
    /// The song's language code when the source names it, else empty.
    pub lang: String,
    /// The same title at other sources, or again at this one, best first.
    pub others: Vec<Found>,
}

impl Found {
    /// The same song with the copy at `at` of `others` in front, and this one among the others.
    pub fn turned_to(mut self, at: usize) -> Found {
        if at >= self.others.len() {
            return self;
        }
        let mut front = self.others.remove(at);
        let others = std::mem::take(&mut self.others);
        front.others = std::iter::once(self).chain(others).collect();
        front
    }
}

/// A song's words, ready for `song_from_paste`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub title: String,
    pub artist: String,
    /// Stanzas separated by blank lines, as the source gave them.
    pub text: String,
    pub source: String,
    pub url: String,
}

/// Why a lookup failed. The window words it; the text inside is for a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsError {
    /// No connection, a refused connection or a call that took longer than the limit.
    Network(String),
    /// The page is gone, or holds nothing shaped like a song.
    NotFound,
    /// The site asked us to slow down; the number is the wait it named, in seconds.
    RateLimited(Option<u64>),
    /// The site answered with something unreadable or unexpected.
    BadAnswer(String),
}

/// The words of one pick. Songbase's come from its file in `dir`, where [`read_titles`] keeps it;
/// any other song's page is read, five seconds at most. A page that names no part takes the
/// names from the same song at another source.
pub fn words(dir: &Path, found: &Found) -> Result<Fetched, LyricsError> {
    let read = |copy: &Found| {
        if page::site_of(&copy.url) == songbase::HOST { songbase::words(dir, &copy.url) } else { page::from_page(&copy.url) }
    };
    let mut copies = found.others.iter().filter(|copy| copy.lang == found.lang || copy.lang.is_empty() || found.lang.is_empty());
    let mut fetched = read(found);
    // A page that lost its words says nothing about the same song at another source.
    while matches!(fetched, Err(LyricsError::NotFound | LyricsError::BadAnswer(_) | LyricsError::RateLimited(_))) {
        let Some(copy) = copies.next() else { break };
        fetched = read(copy).or(fetched);
    }
    let mut fetched = fetched?;
    let own = page::site_of(&fetched.url);
    if !parts::named(&fetched.text)
        && let Some(copy) = copies.find(|copy| page::site_of(&copy.url) != own)
        && let Ok(other) = read(copy)
        && let Some(text) = parts::named_as(&fetched.text, &other.text)
    {
        fetched.text = text;
    }
    if found.source != PASTED {
        // The list names the song alone; a page's heading may add the book or the site.
        fetched.title = found.title.clone();
    }
    Ok(fetched)
}

/// The name of the source a song's address belongs to, else the address's site.
pub fn source_name(url: &str) -> String {
    let site = page::site_of(url);
    if site == songbase::HOST {
        return songbase::NAME.to_string();
    }
    lists::LISTS.iter().find(|list| page::site_of(list.base) == site).map(|list| list.name.to_string()).unwrap_or(site)
}
