//! Birthdays out of a table's rows: a name, and a date that is a day plus a month, with the year
//! of birth when the file has one (0 when not). The year is for the Members window's own age and
//! group; no slide carries it.

use crate::docx::{Block, Docx};
use crate::pptx::Pptx;
use crate::Table;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Birthday {
    pub name: String,
    pub day: u8,
    pub month: u8,
    /// The year of birth, 0 when the file gives none.
    pub year: u16,
}

/// What a read found, and what it could not make sense of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub people: Vec<Birthday>,
    /// Rows with content that gave no name or no date.
    pub unread: usize,
    /// Header rows ("No | NAMA | TANGGAL LAHIR") skipped; empty rows and rows holding only a
    /// number are skipped silently.
    pub headers: usize,
}

/// Each month's names in the window's ten languages, a line a month (`tools/make-locale-data.py`).
const MONTHS: &str = include_str!("../assets/months.txt");
/// Spellings church lists use that no dictionary has.
const SPOKEN: &[(&str, u8)] = &[("pebruari", 2), ("agt", 8), ("agst", 8), ("nopember", 11), ("nop", 11)];

fn month_words() -> impl Iterator<Item = (&'static str, u8)> {
    MONTHS.lines().zip(1u8..).flat_map(|(names, month)| names.split(' ').map(move |name| (name, month))).chain(SPOKEN.iter().copied())
}

const DAYS_IN_MONTH: [u8; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// One edit apart: a letter added, dropped or changed ("Nopvember").
fn one_edit_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let skip = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[skip..], &b[skip..]);
    match ra.len().cmp(&rb.len()) {
        std::cmp::Ordering::Equal => ra[1..] == rb[1..],
        std::cmp::Ordering::Greater => ra[1..] == *rb,
        std::cmp::Ordering::Less => *ra == rb[1..],
    }
}

/// A month by name. The church's own files carry typos, so a long name one letter off still
/// counts when it can only mean one month.
pub(crate) fn month_name(token: &str) -> Option<u8> {
    if let Some((_, m)) = month_words().find(|(name, _)| *name == token) {
        return Some(m);
    }
    if token.chars().count() < 5 || !token.chars().all(char::is_alphabetic) {
        return None;
    }
    let mut near = month_words().filter(|(name, _)| name.chars().count() >= 5 && one_edit_apart(name, token)).map(|(_, m)| m);
    let first = near.next()?;
    near.all(|m| m == first).then_some(first)
}

pub(crate) fn number(token: &str, max_digits: usize) -> Option<u32> {
    (!token.is_empty() && token.len() <= max_digits && token.bytes().all(|b| b.is_ascii_digit())).then(|| token.parse().ok()).flatten()
}

pub(crate) fn valid(day: u32, month: u32) -> Option<(u8, u8)> {
    ((1..=12).contains(&month) && day >= 1 && day <= u32::from(DAYS_IN_MONTH[month as usize - 1])).then_some((day as u8, month as u8))
}

/// Two, four or (a typo) five digits.
fn year(token: &str) -> bool {
    number(token, 5).is_some() && matches!(token.len(), 2 | 4 | 5)
}

/// A four-digit year of birth between 1900 and 2100; anything else (two digits, a typo) is unknown, 0.
pub(crate) fn birth_year(token: &str) -> u16 {
    number(token, 4).filter(|year| token.len() == 4 && (1900..=2100).contains(year)).map_or(0, |year| year as u16)
}

/// Which number of `3/5` is the month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// 3 May, as most of the world writes it.
    #[default]
    DayFirst,
    /// March 5, as the United States and a few others do.
    MonthFirst,
}

/// The order a list's own dates show, for one that holds a number past 12: `25/3` can only be a day
/// first. None when every date could be read either way, and no date at all says nothing.
pub fn order_in<'a>(cells: impl IntoIterator<Item = &'a str>) -> Option<Order> {
    cells.into_iter().find_map(|cell| {
        let (_, date) = placed_date(cell);
        let parts = tokens(date);
        let (first, second) = (number(parts.first()?, 2)?, number(parts.get(1)?, 2)?);
        match (first > 12, second > 12) {
            (true, false) => Some(Order::DayFirst),
            (false, true) => Some(Order::MonthFirst),
            _ => None,
        }
    })
}

/// Whether a date is two bare numbers that could each be the month: `3/5/1990`, never `3/3` or `1990-05-03`.
pub fn either_way(cell: &str) -> bool {
    let (_, date) = placed_date(cell);
    let parts = tokens(date);
    let at = |at: usize| parts.get(at).and_then(|part| number(part, 2)).filter(|n| (1..=12).contains(n));
    matches!((at(0), at(1)), (Some(first), Some(second)) if first != second)
}

/// The words and numbers of a date in small letters. The marks that part them go, and so do the words
/// that only name a part ("5 de enero", "ng\u{e0}y 5 th\u{e1}ng 1", `1990\u{5e74}1\u{6708}5\u{65e5}`) and a time of day.
/// A dot parts only a whole date with its year (`05.01.1990`), so an amount such as `10.5` is no date.
fn tokens(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    for word in lower.split(|c: char| c.is_whitespace() || matches!(c, ',' | '/' | '-' | '\u{5e74}' | '\u{6708}' | '\u{65e5}' | '\u{b144}' | '\u{c6d4}' | '\u{c77c}')) {
        let word = word.trim_end_matches('.');
        // `1990-01-05T00:00:00` keeps its day.
        let word = word.split_once('t').filter(|(day, time)| number(day, 2).is_some() && time.contains(':')).map_or(word, |(day, _)| day);
        if word.is_empty() || word.contains(':') || matches!(word, "de" | "del" | "ng\u{e0}y" | "th\u{e1}ng" | "thg" | "n\u{103}m") {
            continue;
        }
        let dotted: Vec<&str> = word.split('.').collect();
        if dotted.len() == 3 && dotted.iter().all(|part| number(part, 4).is_some()) && [dotted[0], dotted[2]].iter().any(|part| part.len() == 4) {
            out.extend(dotted.iter().map(|part| part.to_string()));
        } else {
            out.push(word.to_string());
        }
    }
    out
}

/// A day with or without its ending: `5`, `3rd`, `1er`.
fn day_number(token: &str) -> Option<u32> {
    let bare = ["st", "nd", "rd", "th", "er"].iter().find_map(|ending| token.strip_suffix(ending)).unwrap_or(token);
    number(bare, 2)
}

/// Reads a whole string as a date: `05 Januari`, `5 Jan 1990`, `Jan 5`, `05/01`, `5-1`,
/// `05-01-1990`, `1990-01-05`, `5 de enero de 1990`. In numbers the day comes before the month, as in
/// Indonesia; [`parse_date_in`] takes the other order.
/// Returns `(day, month)`; use [`parse_date_year`] to keep the year too.
pub fn parse_date(text: &str) -> Option<(u8, u8)> {
    parse_date_year(text).map(|(day, month, _)| (day, month))
}

/// As [`parse_date`], with the year of birth when the text has a four-digit one, else 0.
pub fn parse_date_year(text: &str) -> Option<(u8, u8, u16)> {
    parse_date_in(text, Order::DayFirst)
}

/// As [`parse_date_year`], with bare numbers read in `order`.
pub fn parse_date_in(text: &str, order: Order) -> Option<(u8, u8, u16)> {
    let parts = tokens(text);
    // Year, month, day: the one order that begins with four digits.
    if let [first, month, day] = parts.as_slice()
        && first.len() == 4
        && year(first)
    {
        let month = month_name(month).map(u32::from).or_else(|| number(month, 2))?;
        return valid(day_number(day)?, month).map(|(day, month)| (day, month, birth_year(first)));
    }
    let (first, second, born) = match parts.as_slice() {
        [first, second] => (first, second, ""),
        [first, second, born] if year(born) => (first, second, born.as_str()),
        _ => return None,
    };
    let (day, month) = match (month_name(first), month_name(second)) {
        (None, Some(month)) => (day_number(first)?, u32::from(month)),
        (Some(month), None) => (day_number(second)?, u32::from(month)),
        _ => {
            let (first, second) = (number(first, 2)?, number(second, 2)?);
            if order == Order::MonthFirst { (second, first) } else { (first, second) }
        }
    };
    valid(day, month).map(|(day, month)| (day, month, birth_year(born)))
}

/// The words before a date and the date in a cell that ends with one: "Jakarta, 5 Januari 1990", a
/// place as Indonesian lists write it, or "Budi 5 Jan", a name. The words are empty in a cell that is
/// a date alone, and so is the date in one that holds none.
pub(crate) fn placed_date(cell: &str) -> (&str, &str) {
    if parse_either(cell) {
        return ("", cell);
    }
    let starts: Vec<usize> = cell.char_indices().filter(|(at, c)| !c.is_whitespace() && *c != ',' && (*at == 0 || cell[..*at].ends_with(|c: char| c.is_whitespace() || c == ','))).map(|(at, _)| at).collect();
    starts
        .iter()
        .map(|at| cell.split_at(*at))
        .find(|(words, date)| words.chars().any(char::is_alphabetic) && parse_either(date))
        .map_or((cell, ""), |(words, date)| (words.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '-' | ',' | ':' | '(' | '/')), date))
}

/// Whether a text is a date in either order.
fn parse_either(text: &str) -> bool {
    [Order::DayFirst, Order::MonthFirst].into_iter().any(|order| parse_date_in(text, order).is_some())
}

pub(crate) fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A cell that only numbers the row: `12`, `12.`, `#12`.
pub(crate) fn is_number_cell(cell: &str) -> bool {
    let c = cell.trim().trim_start_matches('#').trim_end_matches(['.', ')']);
    !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn is_header(cells: &[String]) -> bool {
    cells.iter().any(|c| {
        let c = c.to_lowercase();
        ["nama", "tanggal", "lahir", "name", "date", "birth", "nombre", "fecha", "naissance", "nascimento", "sinh", "\u{59d3}\u{540d}", "\u{6c0f}\u{540d}", "\u{540d}\u{524d}", "\u{c774}\u{b984}", "\u{c0dd}\u{c77c}", "\u{751f}\u{65e5}"].iter().any(|w| c.contains(w))
    })
}

enum Row {
    Person(Birthday),
    Header,
    Blank,
    Unread,
}

/// What the rows of a table are read by, besides their own cells.
struct Reading {
    /// The month a heading before the table named; a date cell that is only a day number takes it.
    heading_month: Option<u8>,
    order: Order,
}

/// The first cell beside `date_at` that holds words: the person's name.
fn name_beside(cells: &[String], date_at: usize) -> Option<String> {
    cells.iter().enumerate().find(|(at, cell)| *at != date_at && !cell.is_empty() && !is_number_cell(cell)).map(|(_, cell)| cell.clone())
}

fn read_row(cells: &[String], by: &Reading) -> Row {
    let cells: Vec<String> = cells.iter().map(|c| clean(c)).collect();
    // A row that only holds its number is an unfilled slot.
    if cells.iter().all(|c| c.is_empty() || is_number_cell(c)) {
        return Row::Blank;
    }
    let person = |name: Option<String>, date: Option<(u8, u8, u16)>| match (name, date) {
        (Some(name), Some((day, month, year))) => Row::Person(Birthday { name, day, month, year }),
        _ => Row::Unread,
    };
    if let Some(at) = cells.iter().position(|cell| parse_either(cell)) {
        return person(name_beside(&cells, at), parse_date_in(&cells[at], by.order));
    }
    if is_header(&cells) && cells.iter().all(|cell| placed_date(cell).1.is_empty()) {
        return Row::Header;
    }
    // A bare day under a month heading.
    if let Some(m) = by.heading_month
        && let Some(at) = cells.iter().rposition(|c| !c.is_empty()).filter(|at| *at > 0 && number(&cells[*at], 2).is_some())
        && let Some((day, month)) = valid(number(&cells[at], 2).unwrap_or(0), u32::from(m))
        && let Some(name) = name_beside(&cells, at)
    {
        return Row::Person(Birthday { name, day, month, year: 0 });
    }
    // Words and a date in one cell. With a cell of words before it the person is named there, and these
    // are the place of birth; on its own the cell names the person.
    let Some(at) = cells.iter().position(|cell| !placed_date(cell).1.is_empty()) else { return Row::Unread };
    let (words, date) = placed_date(&cells[at]);
    let name = name_beside(&cells[..at], at).unwrap_or_else(|| words.to_string());
    person(Some(name), parse_date_in(date, by.order))
}

fn add_table(found: &mut Found, table: &Table, by: &Reading) {
    for row in &table.rows {
        match read_row(row, by) {
            Row::Person(p) => found.people.push(p),
            Row::Header => found.headers += 1,
            Row::Blank => {}
            Row::Unread => found.unread += 1,
        }
    }
}

/// The order the tables' own dates show, else the one a list from here is likely in.
fn order_of<'a>(tables: impl IntoIterator<Item = &'a Table>, likely: Order) -> Order {
    order_in(tables.into_iter().flat_map(|table| table.rows.iter().flatten()).map(String::as_str)).unwrap_or(likely)
}

/// Reads every table given.
pub fn from_tables<'a>(tables: impl IntoIterator<Item = &'a Table>) -> Found {
    from_tables_in(tables, Order::DayFirst)
}

fn from_tables_in<'a>(tables: impl IntoIterator<Item = &'a Table>, likely: Order) -> Found {
    let tables: Vec<&Table> = tables.into_iter().collect();
    let by = Reading { heading_month: None, order: order_of(tables.iter().copied(), likely) };
    let mut found = Found::default();
    for table in tables {
        add_table(&mut found, table, &by);
    }
    found
}

/// Reads a birthday list. A paragraph that is only a month name ("Januari") before a table
/// gives that table's month to rows whose date cell is just a day. `likely` is the order of a date
/// that could be read either way.
pub fn from_docx(doc: &Docx, likely: Order) -> Found {
    let mut found = Found::default();
    let tables = doc.blocks.iter().filter_map(|block| if let Block::Table(table) = block { Some(table) } else { None });
    let mut by = Reading { heading_month: None, order: order_of(tables, likely) };
    for block in &doc.blocks {
        match block {
            Block::Paragraph(p) => {
                let text = clean(&p.text).to_lowercase();
                if let Some(m) = month_name(text.trim_end_matches([':', '.'])) {
                    by.heading_month = Some(m);
                }
            }
            Block::Table(t) => add_table(&mut found, t, &by),
        }
    }
    found
}

/// Reads the tables on every slide of a bulletin.
pub fn from_pptx(deck: &Pptx, likely: Order) -> Found {
    from_tables_in(deck.slides.iter().flat_map(|s| s.tables.iter()), likely)
}

/// Drops repeats of the same name (any letter case) on the same day and month, keeping the first.
/// Office lists often hold a person twice, once per list they were pasted into.
pub fn dedup(people: Vec<Birthday>) -> Vec<Birthday> {
    let mut seen = std::collections::HashSet::new();
    people.into_iter().filter(|p| seen.insert((p.name.to_lowercase(), p.day, p.month))).collect()
}

/// Birthdays from `from` to `to`, both `(month, day)` and inclusive. A range whose end is
/// before its start runs over New Year (Dec 28 to Jan 3). Sorted from `from` onwards by date,
/// then by name.
pub fn in_range(people: &[Birthday], from: (u8, u8), to: (u8, u8)) -> Vec<&Birthday> {
    let key = |m: u8, d: u8| u16::from(m) * 100 + u16::from(d);
    let (start, end) = (key(from.0, from.1), key(to.0, to.1));
    let mut hits: Vec<&Birthday> = people
        .iter()
        .filter(|p| {
            let k = key(p.month, p.day);
            if start <= end { (start..=end).contains(&k) } else { k >= start || k <= end }
        })
        .collect();
    // After New Year, in a wrapped range, counts as later than December.
    let order = |p: &Birthday| {
        let k = key(p.month, p.day);
        (u16::from(k < start), k)
    };
    hits.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| a.name.cmp(&b.name)));
    hits
}

/// Everyone born in `month` (1 to 12), by day then name.
pub fn in_month(people: &[Birthday], month: u8) -> Vec<&Birthday> {
    let mut hits: Vec<&Birthday> = people.iter().filter(|p| p.month == month).collect();
    hits.sort_by(|a, b| a.day.cmp(&b.day).then_with(|| a.name.cmp(&b.name)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(name: &str, month: u8, day: u8) -> Birthday {
        Birthday { name: name.into(), day, month, year: 0 }
    }

    fn born(name: &str, month: u8, day: u8, year: u16) -> Birthday {
        Birthday { year, ..b(name, month, day) }
    }

    fn table(rows: &[&[&str]]) -> Table {
        Table { rows: rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect() }
    }

    #[test]
    fn dates_in_both_languages_and_forms() {
        for (text, want) in [
            ("05 Januari", (5, 1)),
            ("5 Jan 1990", (5, 1)),
            ("31 Agustus", (31, 8)),
            ("2 Agu", (2, 8)),
            ("2 Agt", (2, 8)),
            ("9 Aug", (9, 8)),
            ("1 Mei", (1, 5)),
            ("14 okt", (14, 10)),
            ("3 Nop", (3, 11)),
            ("25 Des.", (25, 12)),
            ("05/01", (5, 1)),
            ("5-1", (5, 1)),
            ("05-01-1990", (5, 1)),
            ("1990-01-05", (5, 1)),
            ("Jan 5", (5, 1)),
            ("March 3rd", (3, 3)),
            ("  12   November ", (12, 11)),
            ("29 Februari", (29, 2)),
            ("12 Nopvember", (12, 11)),
            ("9 Mei 19900", (9, 5)),
        ] {
            assert_eq!(parse_date(text), Some(want), "{text}");
        }
    }

    #[test]
    fn a_four_digit_year_of_birth_is_kept_and_a_doubtful_one_is_not() {
        for (text, want) in [("5 Jan 1990", 1990), ("05-01-1990", 1990), ("1990-01-05", 1990), ("Jan 5 1990", 1990), ("5 Jan", 0), ("5 Jan 90", 0), ("9 Mei 19900", 0), ("5 Jan 1850", 0)] {
            assert_eq!(parse_date_year(text).map(|(_, _, year)| year), Some(want), "{text}");
        }
    }

    #[test]
    fn dates_in_the_ten_languages_and_as_exports_write_them() {
        for text in ["5 enero 1990", "5 de enero de 1990", "5 janvier 1990", "5 de janeiro de 1990", "ng\u{e0}y 5 th\u{e1}ng 1 n\u{103}m 1990", "1990\u{5e74}1\u{6708}5\u{65e5}", "1990\u{b144} 1\u{c6d4} 5\u{c77c}", "1990. 1. 5.", "05.01.1990", "1990-01-05 00:00:00", "1990-01-05T00:00:00"] {
            assert_eq!(parse_date_year(text), Some((5, 1, 1990)), "{text}");
        }
        assert_eq!(parse_date_year("1er ao\u{fb}t 1985"), Some((1, 8, 1985)));
    }

    #[test]
    fn a_list_shows_the_order_of_its_dates_or_leaves_it_open() {
        assert_eq!(parse_date_in("3/5/1990", Order::MonthFirst), Some((5, 3, 1990)));
        assert_eq!(parse_date_in("12/25/1985", Order::MonthFirst), Some((25, 12, 1985)));
        assert_eq!(parse_date_in("1990-05-03", Order::MonthFirst), Some((3, 5, 1990)), "a year first is always year, month, day");
        assert_eq!(parse_date_in("3 May", Order::MonthFirst), Some((3, 5, 0)));
        assert_eq!(order_in(["3/5/1990", "12/25/1985"]), Some(Order::MonthFirst));
        assert_eq!(order_in(["3/5/1990", "Jakarta, 25/12/1985"]), Some(Order::DayFirst));
        assert_eq!(order_in(["3/5/1990", "1990-01-25", "5 Mei"]), None);
        assert!(either_way("3/5/1990") && !either_way("3/3") && !either_way("1990-05-03") && !either_way("3 May"));
    }

    #[test]
    fn a_place_of_birth_is_never_the_persons_name() {
        let t = table(&[&["No", "NAMA", "TEMPAT, TANGGAL LAHIR"], &["1", "Contoh Satu", "Jakarta, 5 Januari 1990"], &["2", "Contoh Dua", "Medan, 17-08-1985"], &["3", "Contoh Tiga", "Kota Baru 9 Mei 2001", "Jl Contoh"]]);
        let found = from_tables([&t]);
        assert_eq!(found.people, vec![born("Contoh Satu", 1, 5, 1990), born("Contoh Dua", 8, 17, 1985), born("Contoh Tiga", 5, 9, 2001)]);
        assert_eq!((found.unread, found.headers), (0, 1));
        // A cell that names the person keeps the name, though an address follows it.
        let named = table(&[&["Dodi Uji 12 Nov", "Jl Contoh"]]);
        assert_eq!(from_tables([&named]).people, vec![b("Dodi Uji", 11, 12)]);
    }

    #[test]
    fn a_table_of_month_first_dates_is_read_so_throughout() {
        let t = table(&[&["Name", "Birthdate"], &["Ann Test", "3/5/1990"], &["Bob Test", "12/25/1985"]]);
        assert_eq!(from_tables([&t]).people, vec![born("Ann Test", 3, 5, 1990), born("Bob Test", 12, 25, 1985)]);
    }

    #[test]
    fn things_that_are_not_dates() {
        for text in ["", "1", "Maria", "No", "32 Januari", "30 Februari", "5 13", "0 Mei", "10.5", "1.500.000", "TANGGAL LAHIR", "Mei", "5 Jan 199", "12 Tuesday"] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }

    #[test]
    fn a_table_gives_people_and_counts_what_it_could_not_read() {
        let t = table(&[
            &["No", "NAMA", "TANGGAL LAHIR"],
            &["1", "Anna Test", "05 Januari"],
            &["2", "Budi Contoh", "7 Feb 1980"],
            &["3", "Cici Palsu", "sometime"],
            &["", "", ""],
            &["4", "", "9 Mei"],
        ]);
        let found = from_tables([&t]);
        assert_eq!(found.people, vec![b("Anna Test", 1, 5), born("Budi Contoh", 2, 7, 1980)]);
        assert_eq!((found.unread, found.headers), (2, 1));
    }

    #[test]
    fn name_and_date_in_one_cell_and_a_bare_day_under_a_month_heading() {
        let one = table(&[&["Dodi Uji 12 Nov"], &["Eka Fiktif - 3 Mar 1999"]]);
        assert_eq!(from_tables([&one]).people, vec![b("Dodi Uji", 11, 12), born("Eka Fiktif", 3, 3, 1999)]);

        let doc = Docx {
            blocks: vec![
                Block::Paragraph(crate::docx::DocxParagraph { text: "Maret".into(), style: None }),
                Block::Table(table(&[&["1", "Fani Karang", "08"]])),
            ],
        };
        assert_eq!(from_docx(&doc, Order::DayFirst).people, vec![b("Fani Karang", 3, 8)]);
    }

    #[test]
    fn a_row_number_is_never_taken_for_a_birthday_day() {
        let doc = Docx {
            blocks: vec![
                Block::Paragraph(crate::docx::DocxParagraph { text: "Maret".into(), style: None }),
                Block::Table(table(&[&["2", "Gina Rekaan", "sometime"], &["3", "", ""]])),
            ],
        };
        let found = from_docx(&doc, Order::DayFirst);
        assert!(found.people.is_empty());
        assert_eq!(found.unread, 1);
    }

    #[test]
    fn range_wraps_over_new_year_and_sorts_by_date_then_name() {
        let people = vec![b("Zed", 1, 2), b("Amy", 12, 30), b("Bob", 12, 30), b("Cat", 6, 1), b("Dan", 1, 4), b("Eve", 12, 28)];
        let names: Vec<&str> = in_range(&people, (12, 28), (1, 3)).iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Eve", "Amy", "Bob", "Zed"]);
        let names: Vec<&str> = in_range(&people, (1, 1), (6, 1)).iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Zed", "Dan", "Cat"]);
        assert!(in_range(&people, (2, 1), (2, 28)).is_empty());
    }

    #[test]
    fn dedup_drops_exact_repeats_only() {
        let people = vec![b("Amy Test", 3, 1), b("amy test", 3, 1), b("Amy Test", 3, 2), b("Bob", 3, 1)];
        assert_eq!(dedup(people), vec![b("Amy Test", 3, 1), b("Amy Test", 3, 2), b("Bob", 3, 1)]);
    }

    #[test]
    fn a_month_by_day_then_name() {
        let people = vec![b("Zed", 12, 2), b("Amy", 12, 30), b("Bob", 12, 2), b("Cat", 6, 1)];
        let names: Vec<&str> = in_month(&people, 12).iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Bob", "Zed", "Amy"]);
    }
}
