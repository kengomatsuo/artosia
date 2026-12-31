//! The "Songs from the internet" dialog (WEBDLG1): one field, the results of one index of titles
//! from sources that hold only Christian songs, and the picked song's words parsed into Artosia's
//! own preview. A song comes in only when the person presses Import; the page is never shown, only
//! what was parsed from it. The index is kept on disk and read again weekly in the background, so
//! a search asks nobody; the song editor's title offers songs from the same index.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use artosia_core::marks;
use artosia_core::song::{Section, Song, song_from_paste};
use artosia_core::spelling::{Fix, mend, mend_title};
use artosia_lyrics::{Fetched, Found, Index, PASTED, Reading};
use rune::TextEdit;

use crate::state::{App, Arrived, Tab};
use crate::strings as t;

/// The pause after the last key before the search: the song editor's. A search that finds one song
/// opens its page, which half a word must not do.
const PAUSE: f64 = 0.4;
/// Where the titles are kept, in the library folder.
const TITLES_FOLDER: &str = "web-songs";
/// Seconds until the titles are looked at again: the sources that are a week old by then are read.
const LOOK_AGAIN: f64 = 86_400.0;
/// The same after a reading that went wrong.
const TRY_AGAIN: f64 = 60.0;
/// Longest word list sent to the person's browser, in characters.
const MOST_BROWSER_CHARS: usize = 200;

/// The number of the latest call, so an answer for a dialog or a pick that has gone is known.
static ROUNDS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next_round() -> u64 {
    ROUNDS.fetch_add(1, Ordering::Relaxed) + 1
}

/// The picked song's words.
pub enum Words {
    Nothing,
    Loading,
    Ready(Box<Ready>),
    Failed(String),
}

/// A page or record parsed, with the song it would make.
pub struct Ready {
    pub fetched: Fetched,
    pub song: Song,
    /// The song's sections, read once when the words arrive and never again per frame.
    pub sections: Vec<Section>,
    /// What was spelt anew, or would be when the page's own spelling is shown.
    pub fixes: Vec<Fix>,
    /// The words stand as the page has them.
    pub as_written: bool,
    /// No page says which part is the chorus, so the person may.
    pub guessed: bool,
    /// The parts the person turned from verse to chorus or back.
    turned: Vec<usize>,
}

impl Ready {
    fn of(fetched: Fetched) -> Box<Ready> {
        Ready::spelt(fetched, false, Vec::new())
    }

    fn spelt(fetched: Fetched, as_written: bool, turned: Vec<usize>) -> Box<Ready> {
        let (text, fixes) = mend(&fetched.text);
        let page = if as_written { fetched.clone() } else { Fetched { title: mend_title(&fetched.title, &text), text, ..fetched.clone() } };
        let (song, guessed) = made_of(&page, &turned);
        Box::new(Ready { sections: song.sections(), song, fetched, fixes, as_written, guessed, turned })
    }
}

/// The dialog's state; nothing in it is saved.
pub struct WebSongs {
    pub query: TextEdit,
    pub found: Vec<Found>,
    pub picked: Option<usize>,
    pub words: Words,
    /// Typed words are waiting for their answer.
    pub searching: bool,
    /// When the pause ends and the search starts.
    pub ask_at: Option<f64>,
    /// The pick whose words wait for the lane to be free.
    want: Option<Found>,
    /// The number of the call out now; only one is.
    inflight: Option<u64>,
    /// The words of the practice results, which are made up: a picture or a clip of this dialog must never
    /// read a real song from the internet.
    made_up: Vec<Fetched>,
}

/// The index of titles, shared by every opening of the dialog and by the song editor.
#[derive(Default)]
pub struct Titles {
    pub index: Option<Arc<Index>>,
    pub reading: bool,
    /// What went wrong in the last reading, in the window's language.
    pub problem: Option<String>,
    /// The languages it was last read for; none before the first reading.
    languages: Option<Vec<String>>,
    /// The app clock then.
    asked: f64,
}

impl WebSongs {
    pub fn new() -> WebSongs {
        let mut query = TextEdit::new("");
        query.focused = true;
        WebSongs { query, found: Vec::new(), picked: None, words: Words::Nothing, searching: false, ask_at: None, want: None, inflight: None, made_up: Vec::new() }
    }

    /// The text typed, trimmed.
    pub fn typed(&self) -> &str {
        self.query.text.trim()
    }

    /// Whether Import can be pressed now.
    pub fn ready(&self) -> bool {
        matches!(self.words, Words::Ready(_))
    }

    /// The picked result, if any.
    pub fn pick(&self) -> Option<&Found> {
        self.picked.and_then(|at| self.found.get(at))
    }
}

/// The song a page or record makes: the first line is its title, as in a pasted song, and the
/// artist is its author. The preview and Import both read this, so what is shown is what is made.
pub fn song_of(fetched: &Fetched) -> Song {
    made_of(fetched, &[]).0
}

/// The song with some parts turned from verse to chorus or back, and whether its parts are a guess.
fn made_of(fetched: &Fetched, turned: &[usize]) -> (Song, bool) {
    let title = fetched.title.trim();
    let text = if title.is_empty() { fetched.text.clone() } else { format!("{title}\n\n{}", fetched.text) };
    let mut song = song_from_paste(&text);
    // A page seldom names its parts: they get their marks here, where the preview shows them.
    let mut proposal = marks::propose(&song.lyrics, &song.title);
    let guessed = proposal.is_guess();
    if guessed {
        turned.iter().for_each(|at| proposal.turn(*at));
    }
    song.lyrics = marks::apply(&song.lyrics, &proposal.changes());
    song.author = fetched.artist.trim().to_string();
    // The page it came from is what the song is known by, and what its credit is read from.
    song.source = fetched.url.clone();
    (song, guessed)
}

/// A Google search for the typed words and "lirik", as an address for the person's browser.
pub fn browser_search(words: &str) -> String {
    let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_BROWSER_CHARS).collect();
    let mut encoded = String::new();
    for byte in format!("{words} lirik").bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(byte as char),
            b' ' => encoded.push('+'),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    format!("https://www.google.com/search?q={encoded}")
}

/// Where a song of the library came from, when that is a web page: the source's name and the page.
pub fn credit_of(song: &Song) -> Option<(String, String)> {
    is_address(&song.source).then(|| (artosia_lyrics::source_name(&song.source), song.source.clone()))
}

fn is_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

impl App {
    fn wake_app(inbox: &Arc<std::sync::Mutex<Vec<Arrived>>>, waker: &Option<rune::Waker>, item: Arrived) {
        if let Ok(mut inbox) = inbox.lock() {
            inbox.push(item);
        }
        if let Some(wake) = waker {
            wake();
        }
    }

    /// Where the titles are kept, beside the library's media.
    pub(crate) fn web_folder(&self) -> PathBuf {
        let base = self.folder.clone().unwrap_or_else(|| std::env::temp_dir().join("artosia-practice"));
        base.join(TITLES_FOLDER)
    }

    /// The window's language, then those the church sings in: the order of results, and what is
    /// read of a source that answers with whole songs.
    pub(crate) fn web_languages(&self) -> Vec<String> {
        std::iter::once(t::language_code().to_string()).chain(self.song_languages().shown).collect()
    }

    /// Opens the dialog from the Add menu, the Start screen, the search or the song editor.
    pub fn open_web_songs(&mut self) {
        self.close_palette();
        self.sheet = crate::state::Sheet::None;
        self.web = Some(WebSongs::new());
        if self.titles.problem.is_some() && !self.titles.reading {
            // The person may have come back because the internet did.
            self.titles.languages = None;
        }
        self.web_titles();
    }

    pub fn close_web_songs(&mut self) {
        self.web = None;
    }

    /// Whether the titles were never read, are not of these languages, or were last looked at long ago.
    fn titles_due(&self) -> bool {
        let wait = if self.titles.problem.is_some() { TRY_AGAIN } else { LOOK_AGAIN };
        !self.titles.reading && (self.titles.languages.as_ref() != Some(&self.web_languages()) || self.clock - self.titles.asked >= wait)
    }

    /// The titles there are, reading them on a worker first when that is due.
    pub(crate) fn web_titles(&mut self) -> Option<Arc<Index>> {
        if self.titles_due() {
            let languages = self.web_languages();
            (self.titles.reading, self.titles.asked, self.titles.languages) = (true, self.clock, Some(languages.clone()));
            let (inbox, waker, folder) = (self.inbox.clone(), self.waker.clone(), self.web_folder());
            std::thread::spawn(move || {
                // The list an older Artosia kept, which nothing reads any more.
                let _ = std::fs::remove_file(folder.with_file_name("gema-index.json"));
                artosia_lyrics::read_titles(&folder, &languages, &mut |reading| App::wake_app(&inbox, &waker, Arrived::WebTitles(reading)));
            });
        }
        self.titles.index.clone()
    }

    pub fn web_titles_arrived(&mut self, reading: Reading) {
        let (first, fresh) = (self.titles.index.is_none(), reading.index.is_some());
        if let Some(index) = reading.index {
            self.titles.index = Some(Arc::new(index));
        }
        if reading.done {
            self.titles.reading = false;
            self.titles.problem = reading.problem.as_ref().map(crate::why::lyrics);
        }
        // Titles that were not there when the person typed may match now.
        let clock = self.clock;
        if let Some(web) = self.web.as_mut().filter(|web| fresh && !web.typed().is_empty() && !is_address(web.typed())) {
            web.searching = true;
            web.ask_at = Some(clock);
        }
        if let Some(editor) = self.editor.as_mut().filter(|editor| first && fresh && editor.id == 0 && !editor.asked.is_empty() && editor.asked == editor.title.text.trim() && editor.lyrics.text.trim().is_empty() && editor.fetching.is_none()) {
            editor.ask_at = Some(clock);
        }
    }

    /// The field changed: the search runs after a pause in typing, and at once for an empty field.
    pub fn web_typed(&mut self) {
        let clock = self.clock;
        let Some(web) = self.web.as_mut() else { return };
        web.searching = !web.typed().is_empty();
        web.ask_at = Some(if web.typed().is_empty() { clock } else { clock + PAUSE });
    }

    /// Enter in the field: no more waiting for the pause.
    pub fn web_ask_now(&mut self) {
        let clock = self.clock;
        if let Some(web) = self.web.as_mut().filter(|web| !web.typed().is_empty()) {
            web.searching = true;
            web.ask_at = Some(clock);
        }
    }

    /// Starts the next call when none is out: the words of a pick first, then the search.
    /// Lowers `wake` to the time the pause ends.
    pub fn pump_web(&mut self, wake: &mut f64) {
        if self.web.as_ref().is_none_or(|web| web.inflight.is_some()) {
            return;
        }
        let (clock, folder, languages) = (self.clock, self.web_folder(), self.web_languages());
        let Some(web) = self.web.as_mut() else { return };
        if let Some(found) = web.want.take() {
            let round = next_round();
            web.inflight = Some(round);
            let (inbox, waker) = (self.inbox.clone(), self.waker.clone());
            std::thread::spawn(move || {
                let fetched = artosia_lyrics::words(&folder, &found).map_err(|error| crate::why::lyrics(&error));
                App::wake_app(&inbox, &waker, Arrived::WebWords(round, found.url, fetched));
            });
            return;
        }
        let Some(at) = web.ask_at else { return };
        if clock < at {
            *wake = wake.min((at - clock).max(0.05));
            return;
        }
        web.ask_at = None;
        let query = web.typed().to_string();
        if query.is_empty() {
            (web.found, web.picked, web.words, web.searching, web.want) = (Vec::new(), None, Words::Nothing, false, None);
            return;
        }
        let round = next_round();
        web.inflight = Some(round);
        let (inbox, waker, index) = (self.inbox.clone(), self.waker.clone(), self.titles.index.clone());
        std::thread::spawn(move || {
            let found = artosia_lyrics::browse(&query, index.as_deref(), &languages);
            App::wake_app(&inbox, &waker, Arrived::WebFound(round, query, found));
        });
    }

    /// The results for what was typed. An answer for words that have since changed is dropped.
    pub fn web_found_arrived(&mut self, round: u64, query: String, found: Vec<Found>) {
        let Some(web) = self.web.as_mut().filter(|web| web.inflight == Some(round)) else { return };
        web.inflight = None;
        if web.typed() != query {
            return;
        }
        web.searching = web.ask_at.is_some();
        let kept = web.pick().map(|found| found.url.clone());
        web.found = found;
        web.picked = kept.and_then(|url| {
            // The copy the person turned to stays in front.
            let turned = web.found.iter().enumerate().find_map(|(at, found)| found.others.iter().position(|other| other.url == url).map(|copy| (at, copy)));
            if let Some((at, copy)) = turned {
                web.found[at] = web.found[at].clone().turned_to(copy);
            }
            web.found.iter().position(|found| found.url == url)
        });
        if web.picked.is_none() {
            web.words = Words::Nothing;
            // A pasted address, or the one song there is, is read at once: nothing else could be meant.
            if web.found.len() == 1 || web.found.first().is_some_and(|found| found.source == PASTED) {
                self.web_choose(0);
            }
        }
    }

    /// The words of the pick. A pick that is no longer the one in the list is dropped.
    pub fn web_words_arrived(&mut self, round: u64, url: String, fetched: Result<Fetched, String>) {
        let Some(web) = self.web.as_mut().filter(|web| web.inflight == Some(round)) else { return };
        web.inflight = None;
        if web.pick().is_none_or(|found| found.url != url) {
            return;
        }
        web.words = match fetched {
            Ok(fetched) => {
                // The page may have lost its words, and another source's copy had them.
                if let Some(at) = web.picked
                    && let Some(copy) = web.found[at].others.iter().position(|other| other.url == fetched.url && web.found[at].url != fetched.url)
                {
                    web.found[at] = web.found[at].clone().turned_to(copy);
                }
                Words::Ready(Ready::of(fetched))
            }
            Err(why) => Words::Failed(why),
        };
    }

    /// Picks a result and asks for its words.
    pub fn web_choose(&mut self, at: usize) {
        let Some(web) = self.web.as_mut() else { return };
        let Some(found) = web.found.get(at).cloned() else { return };
        if web.picked == Some(at) && !matches!(web.words, Words::Failed(_)) {
            return;
        }
        web.picked = Some(at);
        web.words = Words::Loading;
        if let Some(made_up) = web.made_up.iter().find(|page| page.url == found.url) {
            web.words = Words::Ready(Ready::of(made_up.clone()));
            return;
        }
        web.want = Some(found);
    }

    /// Shows another source's copy of the picked song in place of this one.
    pub fn web_turn(&mut self, copy: usize) {
        let Some(web) = self.web.as_mut() else { return };
        let Some(at) = web.picked.take() else { return };
        web.found[at] = web.found[at].clone().turned_to(copy);
        self.web_choose(at);
    }

    /// Turns between the mended spelling and the page's own.
    pub fn web_spelling(&mut self) {
        let Some(web) = self.web.as_mut() else { return };
        if let Words::Ready(ready) = &web.words {
            web.words = Words::Ready(Ready::spelt(ready.fetched.clone(), !ready.as_written, ready.turned.clone()));
        }
    }

    /// Makes a guessed part the chorus, or a verse again.
    pub fn web_part(&mut self, at: usize) {
        let Some(web) = self.web.as_mut() else { return };
        if let Words::Ready(ready) = &web.words {
            let mut turned = ready.turned.clone();
            match turned.iter().position(|one| *one == at) {
                Some(place) => drop(turned.remove(place)),
                None => turned.push(at),
            }
            web.words = Words::Ready(Ready::spelt(ready.fetched.clone(), ready.as_written, turned));
        }
    }

    /// Down and Up in the field walk the results.
    pub fn web_step(&mut self, by: isize) {
        let Some(web) = self.web.as_ref().filter(|web| !web.found.is_empty()) else { return };
        let count = web.found.len() as isize;
        let at = match web.picked {
            Some(at) => (at as isize + by).rem_euclid(count),
            None if by < 0 => count - 1,
            None => 0,
        };
        self.web_choose(at as usize);
    }

    /// Import: the parsed song becomes a song of the library, opens in Preview, and the dialog closes.
    pub fn web_import(&mut self) {
        let Some(mut song) = self.web.as_ref().and_then(|web| match &web.words {
            Words::Ready(ready) => Some(ready.song.clone()),
            _ => None,
        }) else {
            return;
        };
        if let Err(error) = self.store.save_song(&mut song) {
            self.say(t::could_not_save(&error.to_string()), None);
            return;
        }
        self.web = None;
        // A new song nobody has typed into is not worth keeping over Preview.
        if self.editor.as_ref().is_some_and(|editor| editor.id == 0 && editor.title.text.trim().is_empty() && editor.lyrics.text.trim().is_empty()) {
            self.editor = None;
        }
        self.reload_songs();
        self.tab = Tab::Plan;
        if let Some(at) = self.song_position(song.id) {
            self.open_song(at, None);
        }
        self.say(t::SONG_SAVED(), None);
    }

    /// Fills the dialog for a headless render, with no network: "results" (titles of several sources
    /// and one parsed song), "pasted" (an address that was parsed) or "offline" (no titles were ever
    /// read and there is no internet). The titles and words are all made up.
    pub fn demo_web_songs(&mut self, kind: &str) {
        let song = |title: &str, source: &str, url: &str| Found { title: title.into(), source: source.into(), url: url.into(), lang: String::new(), others: Vec::new() };
        let (lirik, gema, songbase) = ("LirikLaguKristen.ID", "Gema SABDA", "Songbase");
        let sample = Fetched {
            title: "Lantern Song".into(),
            artist: "Sample Author".into(),
            text: "Carry the lantern through the night\nKeep the small flame burning bright\n\nShine, shine on the road ahead\nShine till the morning comes\n\nWalk beside me down the hill\nHold my hand and hold me still\n\nShine, shine on the road ahead\nShine till the morning comes\n".into(),
            source: lirik.into(),
            url: "https://lirik.example.test/lantern-song/".into(),
        };
        let mut web = WebSongs::new();
        let mut titles = Titles { index: Some(Arc::new(Index::default())), languages: Some(self.web_languages()), asked: self.clock, ..Titles::default() };
        let ready = |fetched: Fetched| Words::Ready(Ready::of(fetched));
        match kind {
            "pasted" => {
                web.query.replace_text("https://lyrics.example.test/lantern-song");
                web.found = vec![song("https://lyrics.example.test/lantern-song", PASTED, "https://lyrics.example.test/lantern-song")];
                web.picked = Some(0);
                // A page that prints the chorus once and names no part.
                let text = sample.text.trim_end().rsplit_once("\n\n").map(|(before, _)| before.to_string()).unwrap_or_default();
                web.words = ready(Fetched { source: "Lyrics Example".into(), url: "https://lyrics.example.test/lantern-song".into(), text, ..sample });
            }
            "offline" => {
                web.query.replace_text("lantern");
                titles.index = None;
                titles.problem = Some(crate::why::lyrics(&artosia_lyrics::LyricsError::Network("down".into())));
            }
            _ => {
                web.query.replace_text("lantern");
                let copy = song("Lantern Song", gema, "https://gema.example.test/lantern_song");
                web.found = vec![
                    Found { others: vec![copy.clone()], ..song("Lantern Song", lirik, &sample.url) },
                    song("Lantern in the Valley", gema, "https://gema.example.test/lantern_valley"),
                    Found { lang: "en".into(), ..song("Lantern Road", songbase, "https://songbase.example.test/3") },
                    Found { lang: "en".into(), ..song("Hold the Lantern High", songbase, "https://songbase.example.test/4") },
                ];
                web.picked = Some(0);
                let page = |found: &Found, text: &str| Fetched { title: found.title.clone(), artist: String::new(), text: text.into(), source: found.source.clone(), url: found.url.clone() };
                web.made_up = vec![
                    page(&copy, "Carry the lantern through the night\nKeep the little flame alight\n\nShine, shine on the road ahead\nShine till the morning comes\n"),
                    page(&web.found[1], "Down in the valley a light is burning\nSomeone is waiting for our returning\n\nLift up the lantern, lead us along\nFill up the evening with a new song\n"),
                    page(&web.found[2], "Hang the lantern on the gate\nWe are walking and it is late\n\nOne more hill and then the door\nOne more friend to sing one more\n"),
                    page(&web.found[3], "Hold the lantern high tonight\nLet the smallest have the light\n\nHand to hand and near to near\nNo one walks in darkness here\n"),
                    sample.clone(),
                ];
                web.words = ready(sample);
            }
        }
        self.titles = titles;
        self.web = Some(web);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetched(title: &str, text: &str) -> Fetched {
        Fetched { title: title.into(), artist: " Sample Author ".into(), text: text.into(), source: "Gema SABDA".into(), url: "https://gema.example.test/a".into() }
    }

    #[test]
    fn a_page_makes_the_song_the_preview_shows() {
        let song = song_of(&fetched("Lantern Song", "One\nTwo\n\nThree\nFour\n"));
        assert_eq!(song.title, "Lantern Song");
        assert_eq!(song.author, "Sample Author");
        assert_eq!(song.sections().len(), 2);
    }

    #[test]
    fn a_one_line_first_stanza_is_not_taken_for_the_title() {
        let song = song_of(&fetched("Lantern Song", "Alone\n\nThree\nFour\n"));
        assert_eq!(song.title, "Lantern Song");
        assert_eq!(song.sections().len(), 2);
        assert_eq!(song_of(&fetched("", "One\nTwo\n\nThree")).title, "One");
    }

    #[test]
    fn a_guessed_part_is_turned_and_a_named_one_is_not() {
        let labels = |ready: &Ready| ready.sections.iter().map(|part| part.tag.label()).collect::<Vec<_>>();
        let page = fetched("Lantern Song", "Only the second\nof two\n\nOnly the other\nof two\n");
        assert_eq!(labels(&Ready::of(page.clone())), ["Verse 1", "Verse 2"]);
        let turned = Ready::spelt(page, false, vec![1]);
        assert!(turned.guessed);
        assert_eq!(labels(&turned), ["Verse 1", "Chorus"]);
        assert!(!Ready::of(fetched("Lantern Song", "[Verse 1]\nOne\nTwo\n\n[Chorus]\nThree\nFour\n")).guessed);
    }

    #[test]
    fn the_browser_is_sent_the_words_and_lirik_as_one_encoded_query() {
        assert_eq!(browser_search("  kasih  setia "), "https://www.google.com/search?q=kasih+setia+lirik");
        assert_eq!(browser_search("Rindu & Doa"), "https://www.google.com/search?q=Rindu+%26+Doa+lirik");
        assert_eq!(browser_search("é"), "https://www.google.com/search?q=%C3%A9+lirik");
        assert!(browser_search(&"a".repeat(1000)).len() < 300);
    }

    #[test]
    fn an_imported_song_keeps_its_source_s_name_and_link_through_the_editor() {
        let mut app = App::practice();
        app.demo_web_songs("results");
        app.web_import();
        let song = app.songs.iter().find(|song| song.title == "Lantern Song").cloned().unwrap_or_default();
        assert_eq!(credit_of(&song), Some(("lirik.example.test".to_string(), "https://lirik.example.test/lantern-song/".to_string())));
        assert!(artosia_core::openlyrics::file_name(&song).starts_with("Lantern-Song"), "an exported song is named by its title");
        app.edit_open_song();
        assert_eq!(app.editor.as_ref().and_then(|editor| editor.credit.clone()), credit_of(&song));
        assert_eq!(app.editor_song().map(|edited| edited.source), Some(song.source));
        // A song from an EasiSlides folder has an id there, which is no web page.
        assert_eq!(credit_of(&Song { source: "s0001-old".into(), ..Song::default() }), None);
    }

    #[test]
    fn the_other_copy_of_a_song_comes_to_the_front_with_its_own_words() {
        let mut app = App::practice();
        app.demo_web_songs("results");
        let words = |app: &App| app.web.as_ref().and_then(|web| if let Words::Ready(ready) = &web.words { Some(ready.fetched.source.clone()) } else { None });
        assert_eq!(words(&app).as_deref(), Some("LirikLaguKristen.ID"));
        app.web_turn(0);
        assert_eq!(words(&app).as_deref(), Some("Gema SABDA"));
        assert_eq!(app.web.as_ref().and_then(|web| web.pick()).map(|found| found.others.len()), Some(1));
        app.web_turn(0);
        assert_eq!(words(&app).as_deref(), Some("LirikLaguKristen.ID"));
    }

    #[test]
    fn a_first_reading_that_fails_says_why_and_the_next_opening_tries_again() {
        let mut app = App::practice();
        app.demo_web_songs("offline");
        app.titles.problem = None;
        app.titles.reading = true;
        app.web_titles_arrived(Reading { index: None, problem: Some(artosia_lyrics::LyricsError::Network("dns error".into())), done: true });
        assert!(!app.titles.reading);
        assert_eq!(app.titles.problem.as_deref(), Some(t::LYRICS_OFFLINE()));
        assert!(!app.titles_due(), "not at every key");
        app.clock += TRY_AGAIN;
        assert!(app.titles_due());
    }

    #[test]
    fn only_http_and_https_are_addresses() {
        assert!(is_address("HTTPS://example.test/a"));
        assert!(!is_address("ftp://example.test"));
        assert!(!is_address("kj 4"));
    }

    #[test]
    fn a_long_song_is_parsed_in_well_under_a_frame() {
        let stanza = "A line of made-up words for timing
Another line of made-up words
A third line of made-up words
A fourth line of made-up words

";
        // The fastest of ten: other tests share the cores, and their load is not this work's cost.
        let (took, ready) = (0..10)
            .map(|_| {
                let page = fetched("Long Song", &stanza.repeat(15));
                let start = std::time::Instant::now();
                let ready = Ready::of(page);
                (start.elapsed(), ready)
            })
            .min_by_key(|(took, _)| *took)
            .expect("ten runs");
        eprintln!("web song of 60 lines parsed in {took:?}");
        assert_eq!(ready.sections.len(), 15);
        // The build without optimising gets more than the program people run.
        assert!(took < std::time::Duration::from_millis(if cfg!(debug_assertions) { 25 } else { 5 }), "{took:?}");
    }
}
