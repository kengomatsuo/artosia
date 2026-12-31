//! Decks: the slides of one thing that can be shown (a song, a passage, an announcement).

use serde::{Deserialize, Serialize};

use crate::bible::{Bible, Reference};
use crate::calendar::{Date, Event, occurrences};
use crate::giving::{Giving, offering_text, transfer_text};
use crate::song::{SectionKind, Song, Tag};
use crate::window::{Shown, Window};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlideKind {
    #[default]
    Lyrics,
    Scripture,
    Announcement,
}

/// What an announcement is about, which decides how its lines are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NoticeKind {
    #[default]
    Plain,
    Schedule,
    Birthdays,
    Money,
    Account,
    /// A Bible passage with its verse numbers raised, in a style that draws it.
    Verse,
}

/// Where the lines of a box sit across it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Start,
    Centre,
    End,
}

/// How one box of an announcement's slide is set: a ceiling size of its own (0 takes the style's),
/// bold, italic and where its lines sit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Face {
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
}

impl Face {
    /// The word stored in the library: "108:3" is size 108, bold and italic, aligned to the start.
    pub fn code(self) -> String {
        let flags = u8::from(self.bold)
            | u8::from(self.italic) << 1
            | match self.align {
                Align::Start => 0,
                Align::Centre => 4,
                Align::End => 8,
            };
        format!("{}:{flags}", self.size)
    }

    pub fn from_code(code: &str) -> Face {
        let (size, flags) = code.split_once(':').unwrap_or(("0", "0"));
        let flags: u8 = flags.parse().unwrap_or(0);
        Face {
            size: size.parse().unwrap_or(0),
            bold: flags & 1 != 0,
            italic: flags & 2 != 0,
            align: if flags & 8 != 0 {
                Align::End
            } else if flags & 4 != 0 {
                Align::Centre
            } else {
                Align::Start
            },
        }
    }
}

/// How an announcement slide is built: its structure, not only its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NoticeStyle {
    /// Dark scrim over the background, a rule under a small label, a heavy title, bare rows.
    #[default]
    Hairline,
    /// A side tab, and the rows on an opaque ruled table over the background.
    Ledger,
    /// A flat band for the title over a flat charcoal body.
    Band,
    /// A printed order of service: greige paper, a hairline frame, a didone and one terracotta accent.
    Greige,
    /// Rounded pills in near-black and white on warm grey, with a yellow and an orange sticker.
    Pill,
    /// Navy ground with neon outlines in pink, yellow and teal.
    Neon,
    /// A light text panel beside a navy panel that holds the thing itself.
    Split,
    /// A plain white ground, one sans, rows on hairlines: the default a church with no preference falls back on.
    Simple,
    /// Simple on a near-black ground.
    SimpleDark,
    /// A flush-left grid where the date numeral is the biggest thing, set in one dark column, with rows on hairlines and one red accent.
    SwissNumerals,
    /// One serif in roman and italic on warm paper, italic date numerals and a colour wash from the bottom edge.
    SerifItalic,
    /// A departure board: a black header band, mono figures, condensed words and an inverted row for the highlight.
    CivicBoard,
    /// One sans in two weights on a tinted ground, a hairline under the title and a solid pill under whatever is special.
    QuietTint,
    /// One warm hue in tone-on-tone steps: soft cards, a cream plate over the foot of the offering card and faint arches behind the header.
    Warm,
    /// An order of service: a vestment ground in a double gold frame, a small cross, parchment bands and Roman capitals over a book serif.
    Liturgy,
    /// A magazine page: a double rule under the masthead, a text-serif headline, corner lines in small caps and rows like a contents page.
    Magazine,
    /// Hard-edged flat blocks: a signal band with the title, a deep block, near-black rows and a signal foot for the total.
    Block,
    /// The church's photograph under one scrim, one frosted plate for every word and a script title.
    Glass,
    /// A ruled register: condensed numerals for dates, a colour bar per week, a hue per fund and a full-width signal foot for the total.
    Figures,
    /// A heavy caps headline cut by one diagonal into a deep colour block, white date tiles and a slanted total plate.
    Diagonal,
    /// A dark gradient field with one soft orb of light, light tracked caps and light figures, the data in plain white.
    Glow,
}

impl NoticeStyle {
    /// Every style, as the gallery lists them: the default first, then the other plain families, then the posters and the look's own.
    pub const ALL: &[NoticeStyle] = &[
        NoticeStyle::SerifItalic,
        NoticeStyle::SwissNumerals,
        NoticeStyle::QuietTint,
        NoticeStyle::Warm,
        NoticeStyle::CivicBoard,
        NoticeStyle::Liturgy,
        NoticeStyle::Magazine,
        NoticeStyle::Block,
        NoticeStyle::Glass,
        NoticeStyle::Figures,
        NoticeStyle::Diagonal,
        NoticeStyle::Glow,
        NoticeStyle::Greige,
        NoticeStyle::Pill,
        NoticeStyle::Neon,
        NoticeStyle::Split,
        NoticeStyle::Simple,
        NoticeStyle::SimpleDark,
        NoticeStyle::Hairline,
        NoticeStyle::Ledger,
        NoticeStyle::Band,
    ];

    /// The word stored in the library.
    pub fn code(self) -> &'static str {
        match self {
            NoticeStyle::Hairline => "hairline",
            NoticeStyle::Ledger => "ledger",
            NoticeStyle::Band => "band",
            NoticeStyle::Greige => "greige",
            NoticeStyle::Pill => "pill",
            NoticeStyle::Neon => "neon",
            NoticeStyle::Split => "split",
            NoticeStyle::Simple => "simple",
            NoticeStyle::SimpleDark => "simpledark",
            NoticeStyle::SwissNumerals => "swiss",
            NoticeStyle::SerifItalic => "serif",
            NoticeStyle::CivicBoard => "civic",
            NoticeStyle::QuietTint => "quiet",
            NoticeStyle::Warm => "warm",
            NoticeStyle::Liturgy => "liturgy",
            NoticeStyle::Magazine => "magazine",
            NoticeStyle::Block => "block",
            NoticeStyle::Glass => "glass",
            NoticeStyle::Figures => "figures",
            NoticeStyle::Diagonal => "diagonal",
            NoticeStyle::Glow => "glow",
        }
    }

    /// Whether the style brings its own ground, fonts and palette and ignores the look's.
    pub fn is_poster(self) -> bool {
        matches!(
            self,
            NoticeStyle::Greige
                | NoticeStyle::Pill
                | NoticeStyle::Neon
                | NoticeStyle::Split
                | NoticeStyle::Simple
                | NoticeStyle::SimpleDark
                | NoticeStyle::SwissNumerals
                | NoticeStyle::SerifItalic
                | NoticeStyle::CivicBoard
                | NoticeStyle::QuietTint
                | NoticeStyle::Warm
                | NoticeStyle::Liturgy
                | NoticeStyle::Magazine
                | NoticeStyle::Block
                | NoticeStyle::Glass
                | NoticeStyle::Figures
                | NoticeStyle::Diagonal
                | NoticeStyle::Glow
        )
    }

    /// None for a card that chose no style and follows the look.
    pub fn from_code(code: &str) -> Option<NoticeStyle> {
        NoticeStyle::ALL.iter().copied().find(|style| style.code() == code)
    }
}

/// The fixed words an announcement style writes on the screen, in the window's language. An empty
/// field falls back to the Indonesian the styles were designed in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeWords {
    /// Twelve month names, January first.
    pub months: Vec<String>,
    /// Seven weekday names, Sunday first.
    pub weekdays: Vec<String>,
    /// The same names short, as the language abbreviates them.
    #[serde(default)]
    pub months_short: Vec<String>,
    #[serde(default)]
    pub weekdays_short: Vec<String>,
    /// How the language writes a day of a month and a whole date, with `{day}`, `{month}` and `{year}`
    /// where they go: "{day} {month}", "{year}年{month}{day}日".
    #[serde(default)]
    pub day_month: String,
    #[serde(default)]
    pub date_long: String,
    /// What each kind of card is called: schedule, birthdays, offerings, announcement, verse.
    pub kinds: Vec<String>,
    pub church_news: String,
    pub local_time: String,
    pub special: String,
    pub total: String,
    pub total_gifts: String,
    pub account: String,
    pub holder: String,
    pub scan: String,
    pub sticker: String,
    /// The column heads of a ruled register: date, name, number, fund, share, amount.
    pub col_date: String,
    pub col_name: String,
    pub col_no: String,
    pub col_fund: String,
    pub col_share: String,
    pub col_sum: String,
}

impl NoticeWords {
    pub fn is_empty(&self) -> bool {
        *self == NoticeWords::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slide {
    pub kind: SlideKind,
    /// What the announcement is about; `Plain` draws the words as they are.
    #[serde(default)]
    pub notice: NoticeKind,
    /// The structure its card chose; None follows the look.
    #[serde(default)]
    pub style: Option<NoticeStyle>,
    /// The colourway of its style its card chose; empty is the style's first.
    #[serde(default)]
    pub colourway: String,
    /// The season the church year puts the card in today, set while the church follows the year; None
    /// takes the season tag of the card's colourway.
    #[serde(default)]
    pub season: Option<crate::church_year::Season>,
    /// The day the card is shown, which picks the candles of Advent's mark.
    #[serde(default)]
    pub today: Option<Date>,
    /// The title colour its card chose; None takes the style's own.
    #[serde(default)]
    pub title_colour: Option<[u8; 3]>,
    /// How the card set its title and its body, which a style draws within its own floor.
    #[serde(default)]
    pub title_face: Face,
    #[serde(default)]
    pub body_face: Face,
    /// "Verse 1", "Chorus", "John 3:16".
    pub label: String,
    /// "V1", "C", "16".
    pub short: String,
    /// The section colour; None for scripture and announcements.
    pub tag: Option<Tag>,
    /// What the slide is a piece of: a song's section, counted from 1 as it is sung, so a chorus
    /// sung twice in a row is two; an announcement's card, by its id. 0 where nothing is cut.
    #[serde(default)]
    pub section: i64,
    /// The heading drawn above the text on announcement slides.
    pub heading: String,
    pub text: String,
    /// The same lines in a second translation of a Bible passage, drawn small under the text;
    /// empty when there is none. A song's further languages are in `more`.
    pub second: String,
    /// Small print under the text: the reference and translation, or the song credit.
    pub caption: String,
    /// What the speaker reads on the stage view; the room never sees it.
    #[serde(default)]
    pub note: String,
    /// A picture shown with the words, or alone when there are none, as a path; empty for none.
    #[serde(default)]
    pub image: String,
    /// The words that are part of `image`, for the phone of whoever leads; never drawn.
    #[serde(default)]
    pub image_words: String,
    /// The language code of `text` on a song's slide; empty when unknown or not a song.
    #[serde(default)]
    pub lang: String,
    /// Where `text`'s language stands in the list of languages the slide was built for, which
    /// picks its colour so a language keeps its colour from song to song.
    #[serde(default)]
    pub slot: u8,
    /// The song's further languages on this slide, in the order of the list, each the same
    /// lines as `text` in step by line.
    #[serde(default)]
    pub more: Vec<Voice>,
    /// Which piece of a slide that had to be split to stay readable this is, (1, 2) for "1/2".
    #[serde(default)]
    pub part: Option<(u16, u16)>,
    /// The rows of a notice's table that stand out, by their place among its rows.
    #[serde(default)]
    pub marked: Vec<usize>,
    /// The passage's verses by number, for a style that raises the numbers; empty otherwise.
    #[serde(default)]
    pub verses: Vec<(u32, String)>,
    /// The date of each row of a schedule, in step with its rows; of a plain notice, its date.
    #[serde(default)]
    pub dates: Vec<Date>,
    /// The first and last day of the window the card reads, which a week strip draws.
    #[serde(default)]
    pub week: Option<(Date, Date)>,
    /// The QRIS picture of a transfer slide, as a path; empty for none.
    #[serde(default)]
    pub qris: String,
    /// A second picture of a card, as a path; a style that stacks two pictures uses `image` twice when empty.
    #[serde(default)]
    pub image2: String,
    /// The church's name, for the kicker.
    #[serde(default)]
    pub church: String,
    /// The fixed words an announcement style writes, in the window's language; empty on a song.
    #[serde(default, skip_serializing_if = "NoticeWords::is_empty")]
    pub words: NoticeWords,
}

/// One further language on a slide.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Voice {
    pub lang: String,
    pub slot: u8,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeckSource {
    Song(i64),
    Passage {
        reference: Reference,
        bible: String,
        second: Option<String>,
    },
    Announcement(i64),
    Announcements,
    /// A rundown video, sound or scene, by `PlanEntry::media_key`.
    Media(String),
    /// A PowerPoint of the plan, by the folder its pictures are in.
    Slides(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    pub title: String,
    /// Author, translation name or nothing.
    pub subtitle: String,
    pub source: DeckSource,
    pub slides: Vec<Slide>,
}

/// What an announcement writes into its own body each time it is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fill {
    #[default]
    Nothing,
    /// The people whose birthday falls in the card's window.
    Birthdays,
    /// The words of a Bible passage, read from the installed Bible each time the card is shown.
    Passage,
    /// The calendar's events in the card's window, one line each.
    Schedule,
    /// The funds and what each received on the newest date a gift was kept, with their total.
    Offerings,
    /// The church's transfer account: bank, number, holder and note.
    Transfer,
}

impl Fill {
    /// The word stored in the library.
    pub fn code(self) -> &'static str {
        match self {
            Fill::Nothing => "",
            Fill::Birthdays => "birthdays",
            Fill::Passage => "passage",
            Fill::Schedule => "schedule",
            Fill::Offerings => "offerings",
            Fill::Transfer => "transfer",
        }
    }

    pub fn from_code(code: &str) -> Fill {
        match code {
            // The two words a card had before it carried a window read as the card of the same name.
            "birthdays" | "birthdays-week" | "birthdays-month" => Fill::Birthdays,
            "passage" => Fill::Passage,
            "schedule" | "schedule-week" => Fill::Schedule,
            "offerings" => Fill::Offerings,
            "transfer" => Fill::Transfer,
            _ => Fill::Nothing,
        }
    }
}

/// What a card is: where its words come from. Only `Plain` holds words typed by a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Schedule,
    Birthdays,
    Offerings,
    Transfer,
    Passage,
    Plain,
}

impl Template {
    pub const ALL: [Template; 6] = [Template::Schedule, Template::Birthdays, Template::Offerings, Template::Transfer, Template::Passage, Template::Plain];

    /// The data source a new card of this template starts with.
    pub fn fill(self) -> Fill {
        match self {
            Template::Schedule => Fill::Schedule,
            Template::Birthdays => Fill::Birthdays,
            Template::Offerings => Fill::Offerings,
            Template::Transfer => Fill::Transfer,
            Template::Passage => Fill::Passage,
            Template::Plain => Fill::Nothing,
        }
    }
}

impl Fill {
    pub fn template(self) -> Template {
        match self {
            Fill::Nothing => Template::Plain,
            Fill::Birthdays => Template::Birthdays,
            Fill::Passage => Template::Passage,
            Fill::Schedule => Template::Schedule,
            Fill::Offerings => Template::Offerings,
            Fill::Transfer => Template::Transfer,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Announcement {
    pub id: i64,
    pub title: String,
    /// Lines of words. A tab inside a line splits it into columns, as a table row.
    pub body: String,
    /// Seconds each announcement stays up in the loop.
    pub seconds: u32,
    /// A picture shown with the words, as a path; empty when there is none.
    #[serde(default)]
    pub image: String,
    /// The QRIS picture of a transfer card, as a path; empty when there is none.
    #[serde(default)]
    pub qris: String,
    /// A second picture of the card, as a path; empty when there is none.
    #[serde(default)]
    pub image2: String,
    #[serde(default)]
    pub fill: Fill,
    /// The reference of a passage card as the volunteer typed it ("Mazmur 23:1-3"); read with
    /// the installed Bible's own parser. Empty on every other card.
    #[serde(default)]
    pub passage: String,
    /// The structure the card is drawn in; None reads as the look's, which is how cards made
    /// before styles existed keep their look.
    #[serde(default)]
    pub style: Option<NoticeStyle>,
    /// The colourway of the style, by id; empty is the style's first.
    #[serde(default)]
    pub colourway: String,
    /// The colour of the title; None takes the style's own.
    #[serde(default)]
    pub title_colour: Option<[u8; 3]>,
    /// How the title and the body are set: a ceiling size, bold, italic and alignment.
    #[serde(default)]
    pub title_face: Face,
    #[serde(default)]
    pub body_face: Face,
    /// The calendars a schedule card reads, by id; empty reads all of them.
    #[serde(default)]
    pub calendars: Vec<i64>,
    /// The days a schedule or birthday card reads, and the part of them that stands out.
    #[serde(default)]
    pub window: Window,
}

impl Announcement {
    /// A card nobody chose a style for: Serif italic. Cards read from the library keep the style they were saved with.
    pub fn new() -> Announcement {
        Announcement { style: Some(NoticeStyle::SerifItalic), ..Announcement::default() }
    }
}

/// Someone whose birthday the church keeps. The year, when known, is for the Members window's age
/// and group only; no slide ever carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
    /// 1 to 31.
    pub day: u8,
    /// 1 to 12.
    pub month: u8,
    /// The year of birth; 0 when it is not known.
    #[serde(default)]
    pub year: u16,
}

/// The day an announcement is built on, with the month names to write dates in.
#[derive(Clone, Copy, Debug)]
pub struct Today<'a> {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub months: &'a [&'a str; 12],
    /// The names of the weekdays, Monday first, as the window lists them.
    pub weekdays: &'a [&'a str; 7],
    /// How an hour and a minute read as a time of day in the window's language.
    pub clock: fn(u8, u8) -> String,
    /// How a day and a month's name read as a date in the window's language.
    pub date: fn(u8, &str) -> String,
    /// The word that names a card's total, as the window writes it.
    pub total: &'a str,
    /// The church's first weekday, 0 for Sunday: the week a card reads starts on it.
    pub first_weekday: u8,
    /// The church's name, written in the kicker of a style that has one.
    pub church: &'a str,
    /// The fixed words of the announcement styles in the window's language.
    pub words: fn() -> NoticeWords,
}

/// The most names on one birthday slide, three columns of ten; more go on a second slide.
pub const BIRTHDAYS_PER_SLIDE: usize = 30;

/// `items` in the fewest groups of at most `most`, as even as they come: 31 names give 16 and 15, never 30 and 1.
pub fn even_chunks<T>(items: &[T], most: usize) -> std::slice::Chunks<'_, T> {
    let groups = items.len().div_ceil(most.max(1)).max(1);
    items.chunks(items.len().div_ceil(groups).max(1))
}
/// The most lines of an announcement on one slide.
pub const LINES_PER_SLIDE: usize = 10;

/// What a passage card can show right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PassageState {
    /// The card is not a passage card.
    NotAPassage,
    /// No Bible is loaded to read the words from.
    NoBible,
    /// The Bible has nothing at the reference typed: empty, an unknown book or a missing verse.
    Unreadable,
    Ready(Reference),
}

/// Reads a passage card's reference with the Bible's own parser (`Bible::guess`, which knows
/// the book names of its language and English). A bare book name is not enough for a card.
pub fn passage_state(item: &Announcement, bible: Option<&Bible>) -> PassageState {
    if item.fill != Fill::Passage {
        return PassageState::NotAPassage;
    }
    let Some(bible) = bible else { return PassageState::NoBible };
    match bible.guess(&item.passage).into_iter().next() {
        Some(guess) if !guess.book_only && !bible.verses(&guess.reference).is_empty() => PassageState::Ready(guess.reference),
        _ => PassageState::Unreadable,
    }
}

impl Today<'_> {
    /// Today as a date; a day the month does not have is taken as its last.
    pub fn date_of(&self) -> Date {
        let month = self.month.clamp(1, 12);
        Date { year: self.year, month, day: self.day.clamp(1, Date::month_days(self.year, month)) }
    }

    /// The days a window covers today and the days that stand out in them.
    pub fn shown(&self, window: &Window) -> Shown {
        window.resolve(self.date_of(), self.first_weekday)
    }
}

/// The events a schedule card reads: those in its window, of the calendars it names (all when it
/// names none), in date and time order.
pub fn window_events(events: &[Event], today: &Today, window: &Window, calendars: &[i64]) -> Vec<(Date, u16, String)> {
    let shown = today.shown(window);
    let mut found: Vec<(Date, u16, String)> =
        events.iter().filter(|event| calendars.is_empty() || calendars.contains(&event.calendar)).flat_map(|event| occurrences(event, shown.from, shown.to).into_iter().map(|found| (found.date, found.start, found.name))).collect();
    found.sort();
    found
}

/// How many things a card reads from its source today: events, names, gifts of the newest date,
/// 1 or 0 for the account and for a passage; None for a card that holds typed words.
pub fn source_count(item: &Announcement, people: &[Person], events: &[Event], giving: &Giving, today: &Today, bible: Option<&Bible>) -> Option<usize> {
    match item.fill {
        Fill::Nothing => None,
        Fill::Passage => Some(usize::from(matches!(passage_state(item, bible), PassageState::Ready(_)))),
        Fill::Schedule => Some(window_events(events, today, &item.window, &item.calendars).len()),
        Fill::Birthdays => Some(birthdays(people, &item.window, today).len()),
        Fill::Offerings => Some(crate::giving::latest(giving.gifts).map_or(0, |day| giving.gifts.iter().filter(|gift| gift.date == day).count())),
        Fill::Transfer => Some(usize::from(giving.account.ready())),
    }
}

/// The lines of a schedule card: the weekday, the time and the name, with the weekday left empty
/// on a line of the same day as the line above, so it is written once. With `dated` the day carries
/// its date, for a window that holds a weekday more than once.
fn schedule_lines(found: &[(Date, u16, String)], today: &Today, dated: bool) -> Vec<String> {
    let mut before = None;
    found
        .iter()
        .map(|(date, start, name)| {
            let weekday = today.weekdays[usize::from((date.weekday() + 6) % 7)];
            let day = match before == Some(*date) {
                true => String::new(),
                false if dated => format!("{weekday}, {}", (today.date)(date.day, today.months[usize::from(date.month.clamp(1, 12)) - 1])),
                false => weekday.to_string(),
            };
            before = Some(*date);
            let (hour, minute) = crate::calendar::hour_minute(*start);
            format!("{day}	{}	{name}", (today.clock)(hour, minute))
        })
        .collect()
}

/// A birthday that falls in a window: who, on which date of the window, and whether it stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Birthday<'a> {
    pub person: &'a Person,
    pub date: Date,
    pub marked: bool,
}

/// The birthdays in a window, in date order and then by name. A birthday has no year, so each
/// person is placed in every year the window touches; 29 February is kept on 28 February in a
/// year that has no 29th.
pub fn birthdays<'a>(people: &'a [Person], window: &Window, today: &Today) -> Vec<Birthday<'a>> {
    let shown = today.shown(window);
    let mut found: Vec<Birthday<'a>> = Vec::new();
    for person in people {
        for year in shown.from.year..=shown.to.year {
            let date = Date::new(year, person.month, person.day).or_else(|| (person.month == 2 && person.day == 29).then_some(Date { year, month: 2, day: 28 }));
            if let Some(date) = date.filter(|date| *date >= shown.from && *date <= shown.to) {
                found.push(Birthday { person, date, marked: shown.highlight.is_some_and(|(from, to)| date >= from && date <= to) });
            }
        }
    }
    found.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.person.name.cmp(&b.person.name)));
    found
}

/// The credit line shown with a song's first slide.
pub fn song_credit(song: &Song, licence: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !song.author.trim().is_empty() {
        parts.push(song.author.trim().to_string());
    }
    if !song.copyright.trim().is_empty() {
        parts.push(song.copyright.trim().to_string());
    }
    if !licence.trim().is_empty() {
        parts.push(format!("CCLI {}", licence.trim()));
    }
    parts.join(", ")
}

/// Which of a song's languages its slides draw: a list of codes whose order is the order on
/// the slide, and a code that narrows the slide to one language without changing the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Languages {
    pub shown: Vec<String>,
    pub solo: Option<String>,
}

impl Languages {
    /// The song's languages to draw, as (place in the list, index into `Song::texts`), in the
    /// order of the list. A listed code fits a song's language by `artosia_locale::pick`
    /// (`en` fits `en-US`, `zh-Hant` fits `zh-TW`), and a transliteration (`ja-Latn`) fits no
    /// language but its own. A listed language the song lacks is left out; when none is left, the
    /// first language alone is drawn, so a slide is never empty for want of a match.
    ///
    /// A translation with no code (the second text of a library from 0.1.16 never had one) that
    /// the list does not name follows the others, as 0.1.16 drew `second`, in a place after the
    /// list's own. A solo code the song lacks changes nothing.
    ///
    /// A first language with no code is the song's own words, whichever language they are in, so
    /// it leads the slide, in a place after the list's own.
    pub fn pick(&self, song: &Song) -> Vec<(u8, usize)> {
        let texts: Vec<(&str, &str)> = song.texts().collect();
        let find = |code: &str| texts.iter().position(|(have, text)| fits(have, code) && !text.trim().is_empty());
        let mut picked: Vec<(u8, usize)> = Vec::new();
        for (slot, code) in self.shown.iter().enumerate() {
            if let Some(at) = find(code).filter(|at| picked.iter().all(|(_, have)| have != at)) {
                picked.push((u8::try_from(slot).unwrap_or(u8::MAX), at));
            }
        }
        if let Some(only) = self.solo.as_deref().and_then(find).and_then(|at| picked.iter().find(|(_, have)| *have == at)) {
            return vec![*only];
        }
        let mut next = self.shown.len();
        if picked.is_empty() {
            picked.push((0, 0));
            next = next.max(1);
        } else if texts[0].0.is_empty() && !texts[0].1.trim().is_empty() {
            picked.insert(0, (u8::try_from(next).unwrap_or(u8::MAX), 0));
            next += 1;
        }
        for (at, (code, text)) in texts.iter().enumerate().skip(1) {
            if code.is_empty() && !text.trim().is_empty() && picked.iter().all(|(_, have)| *have != at) {
                picked.push((u8::try_from(next).unwrap_or(u8::MAX), at));
                next += 1;
            }
        }
        picked
    }
}

/// Whether a song's language `have` is the listed language `listed`: the rule of
/// `artosia-locale`, with a script a tag names kept apart (`ja-Latn` is not `ja`).
pub fn fits(have: &str, listed: &str) -> bool {
    if have.is_empty() || listed.is_empty() {
        return false;
    }
    // The last script a tag names is the one its words are in: `zh-Hans-Latn` is pinyin.
    let script = |tag: &str| tag.split(['-', '_']).skip(1).filter(|part| part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic())).last().map(str::to_ascii_lowercase);
    let chinese = |tag: &str| tag.get(..2).is_some_and(|first| first.eq_ignore_ascii_case("zh"));
    let latin = |tag: &str| script(tag).as_deref() == Some("latn");
    if chinese(have) && chinese(listed) && script(listed).is_some() && !latin(have) && !latin(listed) {
        // Chinese is told apart by script: Taiwan's tag is Traditional and fits no Simplified entry.
        return artosia_locale::pick(have, &["zh-Hans", "zh-Hant"]).is_some_and(|got| script(got) == script(listed));
    }
    artosia_locale::pick(have, &[listed]).is_some() && (script(have) == script(listed) || (script(have).is_none() && !latin(listed)))
}

/// Cuts one slide's lines, a list of lines for each language, into the fewest pieces in which
/// every piece fits (`fits` is given each language's lines of the piece). Every language is cut
/// at the same place in its lines, in proportion when the languages differ in length, so the
/// languages stay in step. A piece holds nothing of a language that has run out of lines. When
/// nothing fits even one line to a piece, the slide is left whole: more slides would not help.
pub fn split_in_step(lines: &[Vec<String>], fits: &dyn Fn(&[&[String]]) -> bool) -> Vec<Vec<Vec<String>>> {
    let longest = lines.iter().map(Vec::len).max().unwrap_or(0).max(1);
    for pieces in 1..=longest {
        // The longest language is cut as `split_lines` cuts: even pieces, the first ones longer.
        let (base, extra) = (longest / pieces, longest % pieces);
        let mut cuts = vec![0usize];
        for piece in 0..pieces {
            cuts.push(cuts[piece] + base + usize::from(piece < extra));
        }
        let cut = |language: &Vec<String>, at: usize| (cuts[at] * language.len() + longest / 2) / longest;
        let cut_up: Vec<Vec<Vec<String>>> = (0..pieces).map(|piece| lines.iter().map(|language| language[cut(language, piece)..cut(language, piece + 1)].to_vec()).collect()).collect();
        let fit = cut_up.iter().all(|piece| {
            let present: Vec<&[String]> = piece.iter().map(Vec::as_slice).filter(|language| !language.is_empty()).collect();
            fits(&present)
        });
        if fit {
            return cut_up;
        }
    }
    vec![lines.to_vec()]
}

/// A song's slides in sung order; sections longer than `max_lines` are split evenly. Only the
/// first language is drawn.
pub fn song_deck(song: &Song, max_lines: usize, licence: &str) -> Deck {
    song_deck_in(song, max_lines, licence, &Languages::default(), &|_| true)
}

/// A song's slides in the languages `languages` picks. With one language the slides are
/// `song_deck`'s. With several, each section's lines are dealt into slides by the first picked
/// language that has the section, the others follow in step by line, and a slide whose blocks
/// `fits` rejects is split into the fewest slides that it accepts, each marked with its place
/// in `part`.
pub fn song_deck_in(song: &Song, max_lines: usize, licence: &str, languages: &Languages, fits: &dyn Fn(&[&[String]]) -> bool) -> Deck {
    let picked = languages.pick(song);
    let texts: Vec<(&str, &str)> = song.texts().collect();
    let all = song.parsed();
    let parsed: Vec<&Vec<crate::song::Section>> = picked.iter().map(|&(_, at)| &all[at]).collect();
    let credit = song_credit(song, licence);
    let mut slides = Vec::new();
    for (sung, section) in song.arranged().into_iter().enumerate() {
        let have: Vec<(usize, &crate::song::Section)> = parsed.iter().enumerate().filter_map(|(k, sections)| sections.iter().find(|other| other.tag == section.tag).map(|other| (k, other))).collect();
        let Some(&(lead_voice, reference)) = have.first() else { continue };
        let pieces = reference.slides(max_lines);
        // Another language keeps its own slide breaks when it has as many as the reference;
        // otherwise its lines are dealt evenly across the reference's slides.
        let others: Vec<(usize, Vec<Vec<String>>)> = have[1..]
            .iter()
            .map(|&(k, other)| {
                let own = other.slides(max_lines);
                let dealt = if own.len() == pieces.len() { own } else { crate::song::split_lines(&other.lines, other.lines.len().div_ceil(pieces.len()).max(1)) };
                (k, dealt)
            })
            .collect();
        for (i, lines) in pieces.iter().enumerate() {
            let mut voices: Vec<(usize, Vec<String>)> = vec![(lead_voice, lines.clone())];
            voices.extend(others.iter().filter_map(|(k, dealt)| dealt.get(i).map(|lines| (*k, lines.clone()))));
            let parts = if voices.len() > 1 {
                let aligned: Vec<Vec<String>> = voices.iter().map(|(_, lines)| lines.clone()).collect();
                split_in_step(&aligned, fits)
            } else {
                vec![vec![lines.clone()]]
            };
            let count = parts.len();
            for (at, part) in parts.into_iter().enumerate() {
                let mut shown = voices.iter().zip(part).filter(|(_, lines)| !lines.is_empty());
                let Some(((first, _), first_lines)) = shown.next() else { continue };
                let voice = |k: usize, lines: &[String]| Voice {
                    lang: texts[picked[k].1].0.to_string(),
                    slot: picked[k].0,
                    text: lines.join(
                        "
",
                    ),
                };
                let lead = voice(*first, &first_lines);
                slides.push(Slide {
                    kind: SlideKind::Lyrics,
                    label: section.tag.label(),
                    short: section.tag.short(),
                    tag: Some(section.tag),
                    section: sung as i64 + 1,
                    text: lead.text,
                    lang: lead.lang,
                    slot: lead.slot,
                    more: shown.map(|((k, _), lines)| voice(*k, &lines)).collect(),
                    caption: if slides.is_empty() { credit.clone() } else { String::new() },
                    part: (count > 1).then(|| (at as u16 + 1, count as u16)),
                    ..Slide::default()
                });
            }
        }
    }
    Deck { title: song.title.clone(), subtitle: song.author.clone(), source: DeckSource::Song(song.id), slides }
}

/// The words of the slide at `index` of a song's deck in every language the song has, whichever the
/// slide draws, as (code, words): the slide's own languages first, in its order. A language the slide
/// leaves out is cut at the same place in the section, in proportion when it has more or fewer lines.
pub fn words_in_every_language(deck: &Deck, index: usize, song: &Song) -> Vec<(String, String)> {
    let Some(slide) = deck.slides.get(index) else { return Vec::new() };
    let mut out: Vec<(String, String)> = std::iter::once((slide.lang.clone(), slide.text.clone())).chain(slide.more.iter().map(|voice| (voice.lang.clone(), voice.text.clone()))).collect();
    let texts: Vec<(&str, Vec<crate::song::Section>)> = song.texts().map(|(code, _)| code).zip(song.parsed()).collect();
    let section = |sections: &[crate::song::Section]| sections.iter().find(|section| Some(section.tag) == slide.tag).map(|section| section.lines.clone());
    let whole = texts.iter().find(|(code, _)| *code == slide.lang).and_then(|(_, sections)| section(sections)).map_or(0, |lines| lines.len());
    if whole == 0 {
        return out;
    }
    // Where the slide starts in its section: the lines on the slides of the section before it.
    let before: usize = deck.slides[..index].iter().rev().take_while(|other| other.tag == slide.tag).map(|other| other.text.lines().count()).sum();
    let from = before % whole;
    let to = (from + slide.text.lines().count()).min(whole);
    for (code, sections) in &texts {
        if out.iter().any(|(have, _)| have == code) {
            continue;
        }
        let Some(lines) = section(sections) else { continue };
        let cut = |at: usize| (at * lines.len() + whole / 2) / whole;
        let words = lines[cut(from)..cut(to)].join("\n");
        if !words.trim().is_empty() {
            out.push((code.to_string(), words));
        }
    }
    out
}

/// A passage's slides, `per_slide` verses on each. With a second translation the same verses
/// are shown under the first.
pub fn passage_deck(bible: &Bible, reference: &Reference, second: Option<&Bible>, per_slide: usize) -> Deck {
    let verses = bible.verses(reference);
    let per_slide = per_slide.max(1);
    let mut slides = Vec::new();
    for group in verses.chunks(per_slide) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else { continue };
        let end_verse = bible.last_of(last);
        let span = Reference { book: first.book, chapter: first.chapter, verse: first.verse, end_chapter: last.chapter, end_verse };
        let numbered = group.len() > 1;
        let join = |bible: &Bible, span: &Reference| -> String {
            bible
                .verses(span)
                .iter()
                .map(|verse| match (numbered, bible.last_of(verse)) {
                    (false, _) => verse.text.to_string(),
                    (true, last) if last > verse.verse => format!("{}-{last} {}", verse.verse, verse.text),
                    (true, _) => format!("{} {}", verse.verse, verse.text),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let label = span_label(bible, &span);
        let codes = match second {
            Some(other) => format!("{} / {}", bible.short, other.short),
            None => bible.short.clone(),
        };
        slides.push(Slide {
            kind: SlideKind::Scripture,
            label: label.clone(),
            short: if numbered || end_verse != first.verse { format!("{}-{end_verse}", first.verse) } else { first.verse.to_string() },
            tag: None,
            heading: String::new(),
            text: join(bible, &span),
            second: second.map(|other| join(other, &span)).unwrap_or_default(),
            caption: format!("{label} {codes}"),
            verses: bible.verses(&span).iter().map(|verse| (u32::from(verse.verse), verse.text.to_string())).collect(),
            ..Slide::default()
        });
    }
    Deck { title: bible.format(reference), subtitle: bible.name.clone(), source: DeckSource::Passage { reference: *reference, bible: bible.code.clone(), second: second.map(|b| b.code.clone()) }, slides }
}

/// A reference for a few verses, never collapsed to its chapter: a slide says "Psalms 117:1-2".
fn span_label(bible: &Bible, span: &Reference) -> String {
    let name = bible.book(span.book).map(|book| book.name.as_str()).unwrap_or_else(|| crate::bible::english_name(span.book));
    if span.end_chapter != span.chapter {
        format!("{name} {}:{}-{}:{}", span.chapter, span.verse, span.end_chapter, span.end_verse)
    } else if span.end_verse != span.verse {
        format!("{name} {}:{}-{}", span.chapter, span.verse, span.end_verse)
    } else {
        format!("{name} {}:{}", span.chapter, span.verse)
    }
}

/// The slides of every announcement in order, each with the place of its announcement in the
/// list. One that fills itself with the calendar's week gives a slide per ten events, and none when
/// the week is empty. One that fills itself with the offerings or the transfer account gives one slide,
/// and none while there is no gift or the account lacks its bank, number or holder. One that fills itself with birthdays gives a slide per eight names, and none at all
/// when nobody has one. A passage card gives its verses, `per_slide` to a slide, and none at all
/// while its reference cannot be read from `bible`.
pub fn announcement_pages(announcements: &[Announcement], people: &[Person], events: &[Event], giving: &Giving, today: &Today, bible: Option<&Bible>, per_slide: usize) -> Vec<(usize, Slide)> {
    let mut pages = Vec::new();
    for (at, item) in announcements.iter().enumerate() {
        if item.fill == Fill::Passage {
            if let (PassageState::Ready(reference), Some(bible)) = (passage_state(item, bible), bible) {
                for mut slide in passage_deck(bible, &reference, None, per_slide).slides {
                    slide.heading = item.title.clone();
                    slide.image = item.image.clone();
                    pages.push((at, slide));
                }
            }
            continue;
        }
        if item.fill == Fill::Schedule {
            // A week of services fits one slide; a longer one goes on, the weekday written again where a day is cut.
            let shown = today.shown(&item.window);
            let dated = shown.to.days() - shown.from.days() >= 7;
            for group in even_chunks(&window_events(events, today, &item.window, &item.calendars), LINES_PER_SLIDE) {
                let mut slide = announcement_slide(&Announcement {
                    body: schedule_lines(group, today, dated).join(
                        "
",
                    ),
                    ..item.clone()
                });
                slide.notice = NoticeKind::Schedule;
                slide.dates = group.iter().map(|(date, _, _)| *date).collect();
                slide.week = Some((shown.from, shown.to));
                // A highlighted day of the window marks its rows, which a style draws with a word.
                slide.marked = group.iter().enumerate().filter(|(_, (date, _, _))| shown.highlight.is_some_and(|(from, to)| *date >= from && *date <= to)).map(|(at, _)| at).collect();
                pages.push((at, slide));
            }
            continue;
        }
        if matches!(item.fill, Fill::Offerings | Fill::Transfer) {
            let (text, notice) = if item.fill == Fill::Offerings { (offering_text(giving, today.total), NoticeKind::Money) } else { (transfer_text(giving.account), NoticeKind::Account) };
            // A card with no gifts or no account gives no slide, as a birthday card with nobody does.
            if let Some(text) = text {
                let mut slide = announcement_slide(&Announcement { body: text, ..item.clone() });
                slide.notice = notice;
                pages.push((at, slide));
            }
            continue;
        }
        if item.fill == Fill::Nothing {
            // A long list, such as a table brought in from PowerPoint, goes over several slides
            // so the words stay large enough to read from the back.
            let lines: Vec<&str> = item.body.lines().collect();
            if lines.len() <= LINES_PER_SLIDE {
                pages.push((at, announcement_slide(item)));
            } else {
                for group in even_chunks(&lines, LINES_PER_SLIDE) {
                    pages.push((
                        at,
                        announcement_slide(&Announcement {
                            body: group.join(
                                "
",
                            ),
                            ..item.clone()
                        }),
                    ));
                }
            }
            continue;
        }
        let found = birthdays(people, &item.window, today);
        for group in even_chunks(&found, BIRTHDAYS_PER_SLIDE) {
            let lines: Vec<String> = group.iter().map(|found| format!("{}\t{}", found.person.name, (today.date)(found.date.day, today.months[usize::from(found.date.month.clamp(1, 12)) - 1]))).collect();
            let filled = Announcement {
                body: lines.join(
                    "
",
                ),
                ..item.clone()
            };
            let mut slide = announcement_slide(&filled);
            slide.notice = NoticeKind::Birthdays;
            slide.marked = group.iter().enumerate().filter(|(_, found)| found.marked).map(|(at, _)| at).collect();
            // The highlight's days, else the window's: a style writes them beside highlighted names or over a week's strip.
            let shown = today.shown(&item.window);
            slide.week = Some(shown.highlight.unwrap_or((shown.from, shown.to)));
            slide.dates = group.iter().map(|found| found.date).collect();
            pages.push((at, slide));
        }
    }
    // Every slide of a card is drawn in the card's own style and title colour, with the window's words.
    let words = (today.words)();
    for (at, slide) in &mut pages {
        slide.words = words.clone();
        slide.style = announcements[*at].style;
        slide.colourway = announcements[*at].colourway.clone();
        slide.title_colour = announcements[*at].title_colour;
        slide.title_face = announcements[*at].title_face;
        slide.body_face = announcements[*at].body_face;
        slide.church = today.church.to_string();
        slide.image2 = announcements[*at].image2.clone();
        if slide.notice == NoticeKind::Account {
            slide.qris = announcements[*at].qris.clone();
        }
        // A passage in a style that draws verses is a Verse notice; its numbers are raised there.
        if slide.kind == SlideKind::Scripture && slide.style.is_some_and(NoticeStyle::is_poster) {
            slide.notice = NoticeKind::Verse;
        }
    }
    pages
}

/// Every announcement as one deck, for the loop shown before a service.
pub fn announcements_deck(announcements: &[Announcement], people: &[Person], events: &[Event], giving: &Giving, today: &Today, bible: Option<&Bible>, per_slide: usize) -> Deck {
    Deck {
        title: "Announcements".to_string(),
        subtitle: String::new(),
        source: DeckSource::Announcements,
        slides: announcement_pages(announcements, people, events, giving, today, bible, per_slide).into_iter().map(|(_, slide)| slide).collect(),
    }
}

/// A notice's lines as rows of cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeBody {
    /// A tab splits a line into cells. In a schedule an empty first cell means "the same day as
    /// the row above", and stays empty so the day is drawn once.
    pub rows: Vec<Vec<String>>,
    /// The line that started with `== `, drawn apart as the total.
    pub total: Option<Vec<String>>,
}

pub fn notice_body(text: &str) -> NoticeBody {
    let cells = |line: &str| line.split('\t').map(|cell| cell.trim().to_string()).collect::<Vec<_>>();
    let mut body = NoticeBody::default();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match line.strip_prefix("== ") {
            Some(total) => body.total = Some(cells(total)),
            None => body.rows.push(cells(line)),
        }
    }
    body
}

pub fn announcement_slide(announcement: &Announcement) -> Slide {
    Slide {
        kind: SlideKind::Announcement,
        label: announcement.title.clone(),
        short: String::new(),
        tag: None,
        heading: announcement.title.clone(),
        text: announcement.body.clone(),
        second: String::new(),
        caption: String::new(),
        image: announcement.image.clone(),
        ..Slide::default()
    }
}

/// The colour family of a section, as an index a theme maps to a colour.
pub fn tag_group(tag: Tag) -> usize {
    match tag.kind {
        SectionKind::Verse => 0,
        SectionKind::Chorus => 1,
        SectionKind::Bridge => 2,
        SectionKind::PreChorus => 3,
        SectionKind::Intro | SectionKind::Ending => 4,
        SectionKind::Other => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::Verse;
    use crate::giving::Account;
    use crate::song::Translation;
    use crate::window::Range;

    fn nothing() -> Giving<'static> {
        static ACCOUNT: Account = Account { bank: String::new(), number: String::new(), holder: String::new(), note: String::new() };
        Giving { funds: &[], gifts: &[], account: &ACCOUNT, currency: crate::cldr::currency("IDR") }
    }

    #[test]
    fn the_money_cards_read_the_gifts_and_the_account_and_give_nothing_while_they_have_none() {
        use crate::giving::{Fund, Gift, Method};
        let funds = vec![Fund { id: 1, name: "Tithe".into(), colour: [0; 3] }, Fund { id: 2, name: "Missions".into(), colour: [0; 3] }];
        let gift = |day: u8, fund: i64, amount: i64| Gift { id: 0, date: Date { year: 2026, month: 11, day }, giver: String::new(), fund, method: Method::Cash, amount };
        let gifts = vec![gift(1, 1, 10), gift(8, 1, 1_000), gift(8, 2, 250_000)];
        let account = Account { bank: "Bank Contoh".into(), number: "0123".into(), holder: "Gereja Contoh".into(), note: "Write the fund".into() };
        let cards = vec![Announcement { title: "Offering".into(), fill: Fill::Offerings, ..Announcement::default() }, Announcement { title: "Transfer".into(), fill: Fill::Transfer, ..Announcement::default() }];
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let today = today_on(11, 13, &MONTHS);
        let pages = announcement_pages(&cards, &[], &[], &Giving { funds: &funds, gifts: &gifts, account: &account, currency: crate::cldr::currency("IDR") }, &today, None, 2);
        assert_eq!(pages.len(), 2);
        assert_eq!(
            (pages[0].1.notice, pages[0].1.text.as_str()),
            (
                NoticeKind::Money,
                "Tithe	Rp 1.000
Missions	Rp 250.000
== Total	Rp 251.000"
            )
        );
        assert_eq!(
            (pages[1].1.notice, pages[1].1.text.as_str()),
            (
                NoticeKind::Account,
                "Bank Contoh
0123
Gereja Contoh
Write the fund"
            )
        );
        assert_eq!(pages[1].1.heading, "Transfer");
        assert!(announcement_pages(&cards, &[], &[], &nothing(), &today, None, 2).is_empty());
        for fill in [Fill::Offerings, Fill::Transfer] {
            assert_eq!(Fill::from_code(fill.code()), fill);
        }
    }

    #[test]
    fn a_notice_body_splits_cells_and_sets_the_total_line_apart() {
        let body = notice_body("Minggu\t06.30\tIbadah\n\t09.00\tIbadah 2\n\n== Total\tRp 10");
        assert_eq!(body.rows, vec![vec!["Minggu", "06.30", "Ibadah"], vec!["", "09.00", "Ibadah 2"]]);
        assert_eq!(body.total, Some(vec!["Total".to_string(), "Rp 10".to_string()]));
        assert_eq!(notice_body("one line").rows, vec![vec!["one line"]]);
    }

    #[test]
    fn a_song_deck_follows_the_order_and_splits_long_sections() {
        let song = Song { id: 7, title: "Hill Song".into(), author: "A. Writer".into(), lyrics: "[1]\na\nb\nc\nd\ne\nf\n[chorus]\nx\ny\n".into(), order: "V1 C C".into(), ..Song::default() };
        let deck = song_deck(&song, 4, "12345");
        let labels: Vec<&str> = deck.slides.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["Verse 1", "Verse 1", "Chorus", "Chorus"]);
        assert_eq!(deck.slides[0].text, "a\nb\nc");
        assert_eq!(deck.slides[0].caption, "A. Writer, CCLI 12345");
        assert!(deck.slides[1].caption.is_empty());
    }

    const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

    fn clock_dotted(hour: u8, minute: u8) -> String {
        format!("{hour:02}.{minute:02}")
    }

    /// A day of 2026, with English names, for the cards that read the date.
    fn today_on<'a>(month: u8, day: u8, months: &'a [&'a str; 12]) -> Today<'a> {
        Today { year: 2026, month, day, months, weekdays: &WEEKDAYS, clock: clock_dotted, date: day_first, total: "Total", first_weekday: 0, church: "", words: NoticeWords::default }
    }

    /// The seven days from today, as the schedule card read them before it had windows.
    fn week_events(events: &[Event], today: &Today) -> Vec<(Date, u16, String)> {
        window_events(events, today, &Window::default(), &[])
    }

    fn day_first(day: u8, month: &str) -> String {
        format!("{day} {month}")
    }

    #[test]
    fn a_birthday_announcement_fills_itself_and_pages() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let person = |name: &str, month: u8, day: u8| Person { name: name.into(), day, month, ..Person::default() };
        let mut people = vec![person("Rina", 1, 2), person("Budi", 12, 30), person("Tom", 12, 20), person("Ana", 6, 1)];
        let today = today_on(12, 28, &MONTHS);
        let this_month = Window { range: Range::Month(0), highlight: None };
        // The week from 28 December runs into January, and 20 December is already past.
        let week: Vec<&str> = birthdays(&people, &Window::default(), &today).iter().map(|found| found.person.name.as_str()).collect();
        assert_eq!(week, ["Budi", "Rina"]);
        let month: Vec<&str> = birthdays(&people, &this_month, &today).iter().map(|found| found.person.name.as_str()).collect();
        assert_eq!(month, ["Tom", "Budi"]);
        let items = vec![Announcement { title: "Welcome".into(), body: "Hello".into(), ..Announcement::default() }, Announcement { title: "Birthdays".into(), fill: Fill::Birthdays, window: this_month, ..Announcement::default() }];
        let pages = announcement_pages(&items, &people, &[], &nothing(), &today, None, 2);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[1].1.text, "Tom\t20 December\nBudi\t30 December");
        // A language that names the month first writes its dates that way.
        let month_first = Today { date: |day, month| format!("{month} {day}"), ..today };
        assert_eq!(announcement_pages(&items, &people, &[], &nothing(), &month_first, None, 2)[1].1.text, "Tom\tDecember 20\nBudi\tDecember 30");
        // Thirty names fill one slide of three columns; thirty-one go on two slides as even as they come. An empty month gives none.
        people.extend((1..=28).map(|day| person(&format!("Person {day:02}"), 12, day)));
        let cards = |people: &[Person]| announcement_pages(&items, people, &[], &nothing(), &today, None, 2).into_iter().filter(|(at, _)| *at == 1).collect::<Vec<_>>();
        assert_eq!(people.iter().filter(|p| p.month == 12).count(), 30);
        let thirty = cards(&people);
        assert_eq!((thirty.len(), thirty[0].1.text.lines().count(), thirty[0].1.notice), (1, 30, NoticeKind::Birthdays));
        people.push(person("Person 29", 12, 29));
        assert_eq!(cards(&people).iter().map(|(_, slide)| slide.text.lines().count()).collect::<Vec<_>>(), [16, 15]);
        people.pop();
        let june = today_on(7, 1, &MONTHS);
        assert_eq!(announcement_pages(&items, &people, &[], &nothing(), &june, None, 2).len(), 1);
        // Twenty-five lines of a brought-in table become three even slides of the same announcement.
        let long = vec![Announcement {
            title: "List".into(),
            body: (1..=25).map(|n| format!("Row {n}	{n}")).collect::<Vec<_>>().join(
                "
",
            ),
            ..Announcement::default()
        }];
        let pages = announcement_pages(&long, &[], &[], &nothing(), &today, None, 2);
        assert_eq!(pages.iter().map(|(_, slide)| slide.text.lines().count()).collect::<Vec<_>>(), [9, 9, 7]);
    }

    fn made_up_bible() -> Bible {
        let verse = |v: u16, text: &str| Verse { book: 19, chapter: 23, verse: v, text: text.into() };
        let names = vec![(19, "Mazmur".to_string(), "Mzm".to_string())];
        Bible::from_parts("TST".into(), None, String::new(), names, vec![verse(1, "Made up one."), verse(2, "Made up two."), verse(3, "Made up three.")]).unwrap_or_else(|_| unreachable!())
    }

    #[test]
    fn a_passage_card_fills_from_the_bible() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let today = today_on(5, 1, &MONTHS);
        let bible = made_up_bible();
        let card = Announcement { title: "Verse of the week".into(), fill: Fill::Passage, passage: "mazmur 23:1-3".into(), ..Announcement::default() };
        assert_eq!(passage_state(&card, Some(&bible)), PassageState::Ready(Reference { book: 19, chapter: 23, verse: 1, end_chapter: 23, end_verse: 3 }));
        let pages = announcement_pages(std::slice::from_ref(&card), &[], &[], &nothing(), &today, Some(&bible), 2);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].1.heading, "Verse of the week");
        assert_eq!(pages[0].1.text, "1 Made up one. 2 Made up two.");
        assert_eq!(pages[1].1.caption, "Mazmur 23:3 TST");
        // The English name reads too, and the reference is re-read when the Bible changes.
        let english = Announcement { passage: "psalms 23:2".into(), ..card.clone() };
        assert_eq!(announcement_pages(&[english], &[], &[], &nothing(), &today, Some(&bible), 2)[0].1.text, "Made up two.");
    }

    #[test]
    fn a_passage_card_says_why_it_has_no_words() {
        let bible = made_up_bible();
        let card = Announcement { fill: Fill::Passage, passage: "mazmur 23:1".into(), ..Announcement::default() };
        assert_eq!(passage_state(&card, None), PassageState::NoBible);
        for typed in ["", "mazmur", "mazmur 23:99", "nonsense words", "mazmur 24:1"] {
            let card = Announcement { passage: typed.into(), ..card.clone() };
            assert_eq!(passage_state(&card, Some(&bible)), PassageState::Unreadable, "{typed:?}");
        }
        let plain = Announcement { title: "Plain".into(), ..Announcement::default() };
        assert_eq!(passage_state(&plain, Some(&bible)), PassageState::NotAPassage);
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let today = today_on(5, 1, &MONTHS);
        assert!(announcement_pages(&[card], &[], &[], &nothing(), &today, None, 2).is_empty());
    }

    fn member(name: &str, month: u8, day: u8) -> Person {
        Person { name: name.into(), day, month, ..Person::default() }
    }

    #[test]
    fn a_birthday_window_lists_its_days_in_date_order_across_a_year_end_and_marks_the_highlight() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let people = [member("Cici", 1, 2), member("Budi", 12, 30), member("Ana", 12, 30), member("Far", 6, 1), member("Dina", 12, 21)];
        let today = today_on(12, 28, &MONTHS);
        // The coming 7 days run 28 December to 3 January, so January's name follows December's.
        let week = birthdays(&people, &Window { range: Range::Coming(7), highlight: Some(Range::Coming(1)) }, &today);
        assert_eq!(week.iter().map(|found| (found.person.name.as_str(), found.date.month, found.date.day, found.marked)).collect::<Vec<_>>(), [("Ana", 12, 30, false), ("Budi", 12, 30, false), ("Cici", 1, 2, false)]);
        // The month with its past week marked: 21 to 27 December holds Dina alone.
        let month = birthdays(&people, &Window { range: Range::Month(0), highlight: Some(Range::Past(7)) }, &today);
        assert_eq!(month.iter().map(|found| (found.person.name.as_str(), found.marked)).collect::<Vec<_>>(), [("Dina", true), ("Ana", false), ("Budi", false)]);
        // A quarter and a custom range over two years list a person once for each year they touch.
        let next = birthdays(&people, &Window { range: Range::Custom(Date::new(2026, 12, 30).unwrap(), Date::new(2027, 12, 30).unwrap()), highlight: None }, &today);
        assert_eq!(next.iter().filter(|found| found.person.name == "Ana").map(|found| found.date.year).collect::<Vec<_>>(), [2026, 2027]);
        assert_eq!(birthdays(&people, &Window { range: Range::Quarter(0), highlight: None }, &today).len(), 3);
        // The card's slide carries the marked rows, counted inside the slide.
        let card = Announcement { title: "Birthdays".into(), fill: Fill::Birthdays, window: Window { range: Range::Month(0), highlight: Some(Range::Past(7)) }, ..Announcement::default() };
        let pages = announcement_pages(&[card], &people, &[], &nothing(), &today, None, 2);
        assert_eq!((pages[0].1.text.as_str(), pages[0].1.marked.as_slice()), ("Dina\t21 December\nAna\t30 December\nBudi\t30 December", &[0][..]));
    }

    #[test]
    fn a_leap_day_birthday_sits_on_the_28th_in_a_common_year_and_keeps_the_29th_in_a_leap_one() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let people = [member("Leap", 2, 29)];
        let february = Window { range: Range::Month(0), highlight: None };
        let common = birthdays(&people, &february, &today_on(2, 10, &MONTHS));
        assert_eq!(common.iter().map(|found| (found.date.month, found.date.day)).collect::<Vec<_>>(), [(2, 28)]);
        let leap = Today { year: 2028, ..today_on(2, 10, &MONTHS) };
        assert_eq!(birthdays(&people, &february, &leap).iter().map(|found| (found.date.month, found.date.day)).collect::<Vec<_>>(), [(2, 29)]);
        // A day that is no date at all (31 April) is never listed.
        assert!(birthdays(&[member("Bad", 4, 31)], &Window { range: Range::Quarter(0), highlight: None }, &today_on(5, 1, &MONTHS)).is_empty());
    }

    #[test]
    fn six_hundred_people_resolve_and_sort_well_inside_a_frame() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let people: Vec<Person> = (0..600).map(|n| member(&format!("Person {n:03}"), (n % 12 + 1) as u8, (n % 28 + 1) as u8)).collect();
        let today = today_on(6, 15, &MONTHS);
        let window = Window { range: Range::Quarter(0), highlight: Some(Range::Past(7)) };
        let started = std::time::Instant::now();
        let mut found = 0;
        for _ in 0..100 {
            found = birthdays(&people, &window, &today).len();
        }
        let each = started.elapsed().as_secs_f64() * 1000.0 / 100.0;
        println!("{found} names from 600 people: {each:.3} ms");
        assert!(each < 2.0, "{each} ms");
    }

    fn three_languages() -> Song {
        Song {
            lyrics: "[1]\none\ntwo\n[chorus]\nthree\nfour\n".into(),
            lang: "id".into(),
            translations: vec![Translation { lang: "en".into(), text: "[chorus]\nthree-en\nfour-en\n[1]\none-en\ntwo-en\n".into() }, Translation { lang: "zh-Hans".into(), text: "[1]\none-zh\ntwo-zh\n[chorus]\nthree-zh\nfour-zh\n".into() }],
            ..Song::default()
        }
    }

    fn languages(codes: &[&str]) -> Languages {
        Languages { shown: codes.iter().map(|code| code.to_string()).collect(), solo: None }
    }

    /// The same capacity test the real screen makes, by line count: `room` lines in all.
    fn room(lines: usize) -> impl Fn(&[&[String]]) -> bool {
        move |blocks: &[&[String]]| blocks.iter().map(|block| block.len()).sum::<usize>() <= lines
    }

    #[test]
    fn a_second_language_follows_its_section() {
        let song = three_languages();
        let deck = song_deck_in(&song, 4, "", &languages(&["id", "en"]), &room(99));
        assert_eq!(deck.slides[0].text, "one\ntwo");
        assert_eq!(deck.slides[0].more, [Voice { lang: "en".into(), slot: 1, text: "one-en\ntwo-en".into() }]);
        assert_eq!(deck.slides[1].more[0].text, "three-en\nfour-en");
        assert_eq!(deck.slides.len(), 2);
    }

    #[test]
    fn the_list_sets_the_order_and_what_the_song_lacks_is_left_out() {
        let song = three_languages();
        // The list's order is the slide's order; the first one listed leads the slide.
        let deck = song_deck_in(&song, 4, "", &languages(&["zh-Hans", "id"]), &room(99));
        assert_eq!((deck.slides[0].lang.as_str(), deck.slides[0].slot, deck.slides[0].text.as_str()), ("zh-Hans", 0, "one-zh\ntwo-zh"));
        assert_eq!((deck.slides[0].more[0].lang.as_str(), deck.slides[0].more[0].slot), ("id", 1));
        // A language the song does not have shows the others, and keeps the others' places in the list.
        let deck = song_deck_in(&song, 4, "", &languages(&["fr", "en", "zh-Hans"]), &room(99));
        assert_eq!((deck.slides[0].lang.as_str(), deck.slides[0].slot, deck.slides[0].more[0].slot), ("en", 1, 2));
        // A song's languages that are not listed are not drawn.
        assert!(deck.slides.iter().all(|slide| slide.more.len() == 1 && slide.lang != "id"));
        // Nothing listed matches: the first language alone, never an empty slide.
        let deck = song_deck_in(&song, 4, "", &languages(&["fr", "de"]), &room(99));
        assert_eq!((deck.slides[0].text.as_str(), deck.slides[0].more.len()), ("one\ntwo", 0));
    }

    #[test]
    fn an_empty_list_is_the_first_language_alone_exactly_as_before() {
        let song = three_languages();
        let alone = song_deck_in(&song, 4, "", &Languages::default(), &|_| false);
        let plain = song_deck(&Song { translations: Vec::new(), lang: String::new(), ..song.clone() }, 4, "");
        assert_eq!(alone.slides.len(), plain.slides.len());
        for (a, b) in alone.slides.iter().zip(&plain.slides) {
            assert_eq!((&a.label, &a.text, &a.second, &a.caption, a.more.len(), a.part), (&b.label, &b.text, &b.second, &b.caption, 0, None));
        }
    }

    /// A song as 0.1.16 stored it: no codes, the second text in the one extra box.
    fn old_song() -> Song {
        Song { lyrics: "[1]\none\ntwo\n".into(), translations: vec![Translation { lang: String::new(), text: "[1]\nuno\ndos\n".into() }], ..Song::default() }
    }

    #[test]
    fn a_translation_with_no_code_follows_the_first_language_whatever_the_list_says() {
        let song = old_song();
        // No list, a list that names other languages, and a list of one: the second text stays in view.
        for list in [Languages::default(), languages(&["en", "id"]), languages(&["zh-Hans"]), languages(&["id"])] {
            let deck = song_deck_in(&song, 4, "", &list, &room(99));
            assert_eq!((deck.slides[0].text.as_str(), deck.slides[0].more.len()), ("one\ntwo", 1), "{list:?}");
            assert_eq!(deck.slides[0].more[0].text, "uno\ndos");
        }
        // Its colour is a place after the list's own, so it never takes a listed language's colour.
        let deck = song_deck_in(&song, 4, "", &languages(&["en", "id"]), &room(99));
        assert_eq!(deck.slides[0].more[0].slot, 2);
        // A language the list does name is drawn once, in its listed place, not twice, and the
        // song's own words, which nobody named, stay in front of it.
        let mut named = song.clone();
        named.translations[0].lang = "es".into();
        let deck = song_deck_in(&named, 4, "", &languages(&["id", "es"]), &room(99));
        assert_eq!((deck.slides[0].text.as_str(), deck.slides[0].lang.as_str(), deck.slides[0].slot), ("one\ntwo", "", 2));
        assert_eq!(deck.slides[0].more, [Voice { lang: "es".into(), slot: 1, text: "uno\ndos".into() }]);
        // Shown alone, the named one is alone.
        let alone = Languages { shown: vec!["id".into(), "es".into()], solo: Some("es".into()) };
        assert_eq!(song_deck_in(&named, 4, "", &alone, &room(99)).slides[0].more.len(), 0);
        // A translation that has a code the list leaves out stays out.
        let deck = song_deck_in(&named, 4, "", &languages(&["id"]), &room(99));
        assert_eq!(deck.slides[0].more.len(), 0);
    }

    #[test]
    fn a_listed_code_fits_a_song_s_language_by_the_locale_rule() {
        assert!(fits("en-US", "en") && fits("en", "en-GB") && fits("zh-TW", "zh-Hant") && fits("zh-Hant", "zh-Hant"));
        assert!(!fits("zh-TW", "zh-Hans") && !fits("zh-CN", "zh-Hant") && fits("zh-CN", "zh-Hans"));
        assert!(!fits("id", "en") && !fits("", "en") && !fits("en", ""));
        // A transliteration is kept apart from the language it writes.
        assert!(!fits("ja-Latn", "ja") && fits("ja-Latn", "ja-Latn") && fits("ja", "ja"));
        // Pinyin too, whichever Chinese it writes, and Chinese characters are never taken for it.
        for pinyin in ["zh-Latn", "zh-Hans-Latn", "zh-Hant-Latn"] {
            assert!(fits(pinyin, "zh-Latn") && !fits(pinyin, "zh-Hans") && !fits(pinyin, "zh-Hant") && !fits(pinyin, "zh"), "{pinyin}");
        }
        assert!(!fits("zh-Hans", "zh-Latn") && !fits("zh", "zh-Latn") && !fits("ja", "ja-Latn"));
        let song = Song { lang: "en-US".into(), lyrics: "[1]\na\n".into(), translations: vec![Translation { lang: "zh-TW".into(), text: "[1]\nb\n".into() }], ..Song::default() };
        let deck = song_deck_in(&song, 4, "", &languages(&["zh-Hant", "en"]), &room(99));
        assert_eq!((deck.slides[0].lang.as_str(), deck.slides[0].slot, deck.slides[0].more[0].slot), ("zh-TW", 0, 1));
    }

    #[test]
    fn a_solo_code_narrows_the_slide_without_changing_the_list() {
        let song = three_languages();
        let mut shown = languages(&["id", "en", "zh-Hans"]);
        shown.solo = Some("en".into());
        let deck = song_deck_in(&song, 4, "", &shown, &room(99));
        assert!(deck.slides.iter().all(|slide| slide.more.is_empty() && slide.lang == "en"));
        assert_eq!(deck.slides[0].text, "one-en\ntwo-en");
        assert_eq!(shown.shown.len(), 3, "the list itself is untouched");
        // A solo language the song lacks narrows nothing.
        shown.solo = Some("fr".into());
        assert_eq!(song_deck_in(&song, 4, "", &shown, &room(99)).slides[0].more.len(), 2);
    }

    #[test]
    fn a_slide_that_does_not_fit_splits_at_the_same_line_in_every_language() {
        let song = Song { lyrics: "[1]\na1\na2\na3\na4\n".into(), lang: "id".into(), translations: vec![Translation { lang: "en".into(), text: "[1]\nb1\nb2\nb3\nb4\n".into() }], ..Song::default() };
        // Eight lines do not fit a room for four: two slides of two lines in each language.
        let deck = song_deck_in(&song, 4, "", &languages(&["id", "en"]), &room(4));
        let shown: Vec<_> = deck.slides.iter().map(|s| (s.text.as_str(), s.more[0].text.as_str(), s.part)).collect();
        assert_eq!(shown, [("a1\na2", "b1\nb2", Some((1, 2))), ("a3\na4", "b3\nb4", Some((2, 2)))]);
        // It fits: one slide and no marker. One language alone is never split by this rule.
        assert_eq!(song_deck_in(&song, 4, "", &languages(&["id", "en"]), &room(8)).slides[0].part, None);
        let alone = song_deck_in(&song, 4, "", &languages(&["id"]), &room(1));
        assert_eq!((alone.slides.len(), alone.slides[0].part), (1, None));
    }

    #[test]
    fn a_reader_finds_every_language_of_the_song_at_the_place_the_room_is() {
        let song = Song {
            lyrics: "[1]\nsatu\ndua\ntiga\nempat\n[chorus]\nref\n".into(),
            lang: "id".into(),
            order: String::new(),
            translations: vec![crate::song::Translation { lang: "en".into(), text: "[1]\none\ntwo\nthree\nfour\n[chorus]\nref en\n".into() }, crate::song::Translation { lang: "ja".into(), text: "[1]\nichi\nni\n".into() }],
            ..Song::default()
        };
        let words = |shown: &[&str], solo: Option<&str>, max: usize, index: usize| {
            let languages = Languages { shown: shown.iter().map(|code| code.to_string()).collect(), solo: solo.map(str::to_string) };
            let deck = song_deck_in(&song, max, "", &languages, &|_| true);
            words_in_every_language(&deck, index, &song)
        };
        let pair = |code: &str, text: &str| (code.to_string(), text.to_string());
        // The room sees Indonesian alone, two lines at a time; the others are cut where it is.
        assert_eq!(words(&["id"], None, 2, 1), [pair("id", "tiga\nempat"), pair("en", "three\nfour"), pair("ja", "ni")]);
        // One language alone for a while changes only which comes first.
        assert_eq!(words(&["id", "en"], Some("en"), 4, 0), [pair("en", "one\ntwo\nthree\nfour"), pair("id", "satu\ndua\ntiga\nempat"), pair("ja", "ichi\nni")]);
        // A language with no such section is left out, never filled with another part.
        assert_eq!(words(&["id"], None, 4, 1), [pair("id", "ref"), pair("en", "ref en")]);
        assert!(words(&["id"], None, 4, 9).is_empty());
    }

    #[test]
    fn two_differently_worded_parts_under_one_mark_are_both_shown_in_every_language() {
        let song = Song {
            lyrics: "[1]\nsatu\n[chorus]\nref a\n[chorus]\nref b\n".into(),
            lang: "id".into(),
            translations: vec![Translation { lang: "en".into(), text: "[1]\none\n[chorus]\nref a en\n[chorus]\nref b en\n".into() }],
            ..Song::default()
        };
        let deck = song_deck_in(&song, 4, "", &languages(&["id", "en"]), &room(99));
        let shown: Vec<_> = deck.slides.iter().map(|s| (s.short.as_str(), s.text.as_str(), s.more[0].text.as_str())).collect();
        assert_eq!(shown, [("V1", "satu", "one"), ("C", "ref a", "ref a en"), ("C2", "ref b", "ref b en")]);
        let alone = song_deck_in(&song, 4, "", &languages(&["id"]), &room(99));
        assert_eq!(words_in_every_language(&alone, 2, &song)[1], ("en".to_string(), "ref b en".to_string()));
    }

    #[test]
    fn splitting_picks_the_fewest_slides_and_keeps_languages_of_unequal_length_in_step() {
        let lines = |n: usize, tag: &str| (1..=n).map(|i| format!("{tag}{i}")).collect::<Vec<String>>();
        // Counts 6 and 3 with room for five lines: two pieces, 3+2 and 3+1 lines in proportion.
        let pieces = split_in_step(&[lines(6, "a"), lines(3, "b")], &room(5));
        assert_eq!(pieces.iter().map(|piece| piece.iter().map(Vec::len).collect::<Vec<_>>()).collect::<Vec<_>>(), [[3, 2], [3, 1]]);
        // Every piece of a language together is the language, once, in order.
        let joined: Vec<String> = pieces.iter().flat_map(|piece| piece[1].clone()).collect();
        assert_eq!(joined, lines(3, "b"));
        // A room for everything gives one piece; a room for two lines gives pieces of one line each.
        assert_eq!(split_in_step(&[lines(6, "a"), lines(3, "b")], &room(99)).len(), 1);
        assert_eq!(split_in_step(&[lines(4, "a"), lines(4, "b")], &room(2)).len(), 4);
        // Nothing fits even one line: the slide stays whole.
        assert_eq!(split_in_step(&[lines(4, "a"), lines(4, "b")], &room(1)).len(), 1);
    }

    #[test]
    fn a_language_lacking_a_section_leaves_it_out_of_that_slide() {
        let song = Song { lyrics: "[1]\none\n[chorus]\nthree\n".into(), lang: "id".into(), translations: vec![Translation { lang: "en".into(), text: "[chorus]\nthree-en\n".into() }], ..Song::default() };
        let deck = song_deck_in(&song, 4, "", &languages(&["id", "en"]), &room(99));
        assert_eq!((deck.slides[0].more.len(), deck.slides[1].more.len()), (0, 1));
        // The first language is not listed: the slides follow the first language's sections, and
        // a section the listed language lacks has no slide.
        let deck = song_deck_in(&song, 4, "", &languages(&["en"]), &room(99));
        assert_eq!(deck.slides.iter().map(|slide| slide.text.as_str()).collect::<Vec<_>>(), ["three-en"]);
    }

    #[test]
    fn a_passage_becomes_one_slide_per_verse() {
        let verse = |v: u16, text: &str| Verse { book: 43, chapter: 3, verse: v, text: text.into() };
        let bible = Bible::from_parts("TST".into(), None, String::new(), Vec::new(), vec![verse(16, "One."), verse(17, "Two."), verse(18, "Three.")]).unwrap_or_else(|_| unreachable!());
        let reference = Reference { book: 43, chapter: 3, verse: 16, end_chapter: 3, end_verse: 18 };
        let deck = passage_deck(&bible, &reference, None, 1);
        assert_eq!(deck.slides.len(), 3);
        assert_eq!(deck.slides[1].caption, "John 3:17 TST");
        let paired = passage_deck(&bible, &reference, Some(&bible), 2);
        assert_eq!(paired.slides.len(), 2);
        assert_eq!(paired.slides[0].text, "16 One. 17 Two.");
        assert_eq!(paired.slides[0].second, "16 One. 17 Two.");
        assert_eq!(paired.slides[0].label, "John 3:16-17");
    }

    fn service(name: &str, date: crate::calendar::Date, start: u16, repeat: crate::calendar::Repeat) -> Event {
        Event { id: 0, calendar: 1, name: name.into(), date, start, end: start + 60, repeat, until: None, overrides: Vec::new() }
    }

    #[test]
    fn a_schedule_card_lists_the_next_seven_days_and_writes_each_day_once() {
        use crate::calendar::Repeat;
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let first = Date::new(2026, 1, 4).unwrap();
        let events = vec![
            service("Second service", first, 9 * 60, Repeat::Weekly(1, 1)),
            service("First service", first, 6 * 60 + 30, Repeat::Weekly(1, 1)),
            service("Prayer", first, 18 * 60 + 30, Repeat::Weekly(1 << 3, 1)),
            // Eight days off: outside the week.
            service("Later", Date::new(2026, 11, 22).unwrap(), 10 * 60, Repeat::Once),
        ];
        let card = Announcement { title: "This week".into(), fill: Fill::Schedule, ..Announcement::default() };
        // Friday 13 November 2026: Sunday the 15th and Wednesday the 18th are in; the next Sunday, the 22nd, is a week and a day off.
        let today = today_on(11, 13, &MONTHS);
        let pages = announcement_pages(std::slice::from_ref(&card), &[], &events, &nothing(), &today, None, 2);
        assert_eq!(pages.len(), 1);
        assert_eq!(
            pages[0].1.text,
            "Sunday	06.30	First service
	09.00	Second service
Wednesday	18.30	Prayer"
        );
        assert_eq!(pages[0].1.notice, NoticeKind::Schedule);
        assert_eq!(pages[0].1.heading, "This week");
        // Saturday the 14th: the week now reaches Friday the 20th, and the 22nd is still out.
        let saturday = today_on(11, 14, &MONTHS);
        assert_eq!(week_events(&events, &saturday).len(), 3);
        // A week over New Year reads January's events too.
        let new_year = Today { year: 2026, ..today_on(12, 29, &MONTHS) };
        let found = week_events(&events, &new_year);
        assert_eq!(found.first().map(|f| f.0), Some(Date::new(2026, 12, 30).unwrap()), "Wednesday's prayer first");
        assert_eq!(found.last().map(|f| f.0), Some(Date::new(2027, 1, 3).unwrap()));
        // Nothing in the week: no slide at all.
        let none = vec![service("Once", Date::new(2027, 6, 1).unwrap(), 60, Repeat::Once)];
        assert!(announcement_pages(std::slice::from_ref(&card), &[], &none, &nothing(), &today, None, 2).is_empty());
        // More than ten lines go on two even slides, the second writing its first day again.
        let many: Vec<Event> = (0..12).map(|n| service(&format!("Event {n}"), Date::new(2026, 11, 15).unwrap(), 6 * 60 + n * 15, Repeat::Once)).collect();
        let pages = announcement_pages(&[card], &[], &many, &nothing(), &today, None, 2);
        assert_eq!(pages.len(), 2);
        assert!(pages[1].1.text.starts_with("Sunday	"));
        assert_eq!(pages[1].1.text.lines().count(), 6);
    }
    #[test]
    fn a_schedule_card_follows_cancelled_and_moved_dates() {
        use crate::calendar::{Change, Repeat};
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let day = |month, day| Date::new(2026, month, day).unwrap();
        let mut weekly = service("Sunday", day(1, 4), 9 * 60, Repeat::Weekly(1, 1));
        let today = today_on(11, 13, &MONTHS);
        assert_eq!(week_events(std::slice::from_ref(&weekly), &today), vec![(day(11, 15), 9 * 60, "Sunday".to_string())]);
        // Moved to Tuesday evening, under another name: the card says so.
        weekly.set_change(day(11, 15), Some(Change::Moved { date: day(11, 17), start: 19 * 60, end: 20 * 60, name: Some("Thanksgiving".into()) }));
        assert_eq!(week_events(std::slice::from_ref(&weekly), &today), vec![(day(11, 17), 19 * 60, "Thanksgiving".to_string())]);
        // A date moved out of the window into it from a week later.
        weekly.set_change(day(11, 22), Some(Change::Moved { date: day(11, 16), start: 600, end: 660, name: None }));
        assert_eq!(week_events(std::slice::from_ref(&weekly), &today).len(), 2);
        weekly.set_change(day(11, 15), Some(Change::Cancelled));
        weekly.set_change(day(11, 22), Some(Change::Cancelled));
        assert!(week_events(std::slice::from_ref(&weekly), &today).is_empty());
        let card = Announcement { fill: Fill::Schedule, ..Announcement::default() };
        assert_eq!(source_count(&card, &[], &[weekly], &nothing(), &today, None), Some(0));
    }

    #[test]
    fn a_schedule_longer_than_a_week_says_which_sunday() {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let today = today_on(11, 1, &MONTHS);
        let sundays = Event { id: 1, calendar: 1, name: "Service".into(), date: Date { year: 2026, month: 11, day: 1 }, start: 540, end: 600, repeat: crate::calendar::Repeat::Weekly(1, 1), until: None, overrides: Vec::new() };
        let text = |range: Range| {
            let card = Announcement { fill: Fill::Schedule, window: Window { range, highlight: None }, ..Announcement::default() };
            announcement_pages(&[card], &[], std::slice::from_ref(&sundays), &nothing(), &today, None, 2)[0].1.text.clone()
        };
        assert_eq!(text(Range::Coming(7)), "Sunday\t09.00\tService");
        assert_eq!(text(Range::Coming(8)), "Sunday, 1 November\t09.00\tService\nSunday, 8 November\t09.00\tService");
    }

    #[test]
    fn a_schedule_card_reads_its_calendars_and_its_window_and_counts_them() {
        use crate::calendar::Repeat;
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let mut youth = service("Youth", Date::new(2026, 11, 27).unwrap(), 19 * 60, Repeat::Once);
        youth.calendar = 2;
        let events = vec![service("Sunday", Date::new(2026, 11, 15).unwrap(), 9 * 60, Repeat::Once), youth, service("Early", Date::new(2026, 11, 2).unwrap(), 60, Repeat::Once)];
        let today = today_on(11, 13, &MONTHS);
        let count = |card: &Announcement| source_count(card, &[], &events, &nothing(), &today, None);
        let week = Announcement { fill: Fill::Schedule, ..Announcement::default() };
        let this_month = Window { range: Range::Month(0), highlight: None };
        assert_eq!(count(&week), Some(1));
        // The month is the whole of November, the days gone included.
        assert_eq!(count(&Announcement { window: this_month, ..week.clone() }), Some(3));
        assert_eq!(count(&Announcement { window: this_month, calendars: vec![2], ..week.clone() }), Some(1));
        assert_eq!(count(&Announcement { window: this_month, calendars: vec![9], ..week.clone() }), Some(0));
        // Typed words read nothing.
        assert_eq!(count(&Announcement::default()), None);
        assert_eq!(Fill::from_code(Template::Offerings.fill().code()).template(), Template::Offerings);
    }

    #[test]
    fn every_slide_of_a_card_is_drawn_in_its_style_and_title_colour() {
        let plain = Announcement { title: "Hello".into(), body: "Words".into(), style: Some(NoticeStyle::Ledger), title_colour: Some([9, 8, 7]), ..Announcement::default() };
        let old = Announcement { title: "Old".into(), ..Announcement::default() };
        let today = today_on(11, 13, &["January"; 12]);
        let pages = announcement_pages(&[plain, old], &[], &[], &nothing(), &today, None, 2);
        assert_eq!((pages[0].1.style, pages[0].1.title_colour), (Some(NoticeStyle::Ledger), Some([9, 8, 7])));
        assert_eq!((pages[1].1.style, pages[1].1.title_colour), (None, None));
        assert_eq!(NoticeStyle::from_code(NoticeStyle::Band.code()), Some(NoticeStyle::Band));
        assert_eq!(NoticeStyle::from_code(""), None);
    }

    #[test]
    fn how_a_card_sets_its_title_and_body_reaches_every_slide_of_it_and_survives_its_code() {
        let face = Face { size: 96, bold: true, italic: false, align: Align::Centre };
        let card = Announcement { title: "Hello".into(), body: "Words".into(), title_face: face, body_face: Face { italic: true, ..Face::default() }, ..Announcement::default() };
        let pages = announcement_pages(&[card], &[], &[], &nothing(), &today_on(11, 13, &["January"; 12]), None, 2);
        assert_eq!((pages[0].1.title_face, pages[0].1.body_face.italic), (face, true));
        for each in [face, Face::default(), Face { size: 40, bold: false, italic: true, align: Align::End }] {
            assert_eq!(Face::from_code(&each.code()), each);
        }
        assert_eq!(Face::from_code("nonsense"), Face::default());
    }
}
