//! A brought-in table (a spreadsheet or a csv file) has no fixed columns. `guess` says which one
//! is the name, the date, the day, the month and the year, from the heading and from the values,
//! and `read` takes the people out under whatever mapping a person settles on.

use crate::birthdays::{Birthday, Found, Order, birth_year, clean, either_way, is_header, is_number_cell, month_name, number, order_in, parse_date_in, placed_date, valid};

/// What a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Ignore,
    Name,
    /// The family name, in a table that keeps it apart from the given one.
    Surname,
    /// A whole date of birth in one cell, after the place of birth or without it.
    Date,
    Day,
    Month,
    Year,
}

impl Column {
    pub const ALL: [Column; 7] = [Column::Name, Column::Surname, Column::Date, Column::Day, Column::Month, Column::Year, Column::Ignore];
}

/// A role for each column, and whether the first row is a heading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapping {
    pub header: bool,
    pub columns: Vec<Column>,
    /// The family name is written before the given one, as Vietnam, China, Korea and Japan do.
    pub family_first: bool,
    /// How `3/5/1990` is read.
    pub order: Order,
}

impl Mapping {
    /// Whether the dates of this table could be read in either order and nothing in it says which, so
    /// a person has to.
    pub fn order_open(&self, rows: &[Vec<String>]) -> bool {
        let Some(at) = self.columns.iter().position(|role| *role == Column::Date) else { return false };
        let dates = || rows.iter().skip(usize::from(self.header)).filter_map(|row| row.get(at)).map(String::as_str);
        order_in(dates()).is_none() && dates().any(either_way)
    }
}

/// The rows a guess looks at.
const SAMPLE: usize = 200;

fn has_letters(cell: &str) -> bool {
    cell.chars().any(char::is_alphabetic)
}

/// Whether a cell ends in a date, after a place of birth or alone.
fn holds_date(cell: &str) -> bool {
    !placed_date(cell).1.is_empty()
}

/// A row of words only: no number, no date.
fn all_words(row: &[String]) -> bool {
    let cells: Vec<&String> = row.iter().filter(|cell| !cell.trim().is_empty()).collect();
    !cells.is_empty() && cells.iter().all(|cell| has_letters(cell) && !holds_date(cell))
}

fn has_header(rows: &[Vec<String>]) -> bool {
    match rows {
        [first, second, ..] => all_words(first) && (is_header(first) || !all_words(second)),
        _ => false,
    }
}

/// What a heading says its column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heading {
    /// The whole name: "Nama", "Full name".
    Name,
    /// The given name of two columns.
    Given,
    /// The family name of two; true where it is written first.
    Family(bool),
    /// A date of birth.
    Birth,
    /// A date of something the heading does not say, or a day of the month.
    Date,
    Day,
    Month,
    Year,
    /// Something this list has no use for, which its values must not talk into a role: a wedding, a
    /// baptism, a parent's name.
    Other,
}

/// What a heading says, in the window's ten languages; None for one that says nothing here.
fn heading_of(heading: &str) -> Option<Heading> {
    let heading = clean(&heading.to_lowercase().replace(['_', '-', '/', '.', ',', '(', ')'], " "));
    let has = |words: &[&str]| words.iter().any(|word| heading.contains(word));
    let is = |words: &[&str]| words.contains(&heading.as_str());
    let word = |words: &[&str]| heading.split(' ').any(|each| words.contains(&each));
    let born = has(&[
        "lahir",
        "birth",
        "born",
        "ulang tahun",
        "ultah",
        "nacimiento",
        "cumplea",
        "nascimento",
        "anivers",
        "naissance",
        "anniversaire",
        "ng\u{e0}y sinh",
        "sinh nh\u{1ead}t",
        "n\u{1a1}i sinh",
        "n\u{103}m sinh",
        "\u{751f}\u{65e5}",
        "\u{51fa}\u{751f}",
        "\u{8a95}\u{751f}",
        "\u{751f}\u{5e74}\u{6708}\u{65e5}",
        "\u{c0dd}\u{c77c}",
        "\u{c0dd}\u{b144}",
    ]) || word(&["dob", "ttl"]);
    let dated = has(&["tanggal", "date", "fecha", "\u{65e5}\u{671f}", "\u{65e5}\u{4ed8}", "\u{b0a0}\u{c9dc}"]) || word(&["tgl", "data", "ng\u{e0}y"]);
    let named = has(&["nama", "name"]);
    Some(
        if has(&[
            "baptis",
            "bapt",
            "nikah",
            "wedding",
            "married",
            "gabung",
            "join",
            "member since",
            "sidi",
            "meninggal",
            "death",
            "created",
            "updated",
            "boda",
            "casamento",
            "mariage",
            "ayah",
            "ibu",
            "father",
            "mother",
            "orang tua",
            "parent",
            "pasangan",
            "spouse",
            "panggilan",
            "nickname",
            "username",
            "user name",
            "kelompok",
            "group name",
        ]) {
            Heading::Other
        } else if has(&["last name", "surname", "family name", "nama belakang", "nama keluarga", "apellido", "sobrenome", "nom de famille"]) || is(&["last", "marga"]) {
            Heading::Family(false)
        } else if is(&["h\u{1ecd}", "\u{59d3}", "\u{6c0f}", "\u{c131}"]) {
            Heading::Family(true)
        } else if has(&["first name", "given name", "nama depan", "pr\u{e9}nom"]) || is(&["first", "\u{540d}", "t\u{ea}n"]) {
            Heading::Given
        } else if named || word(&["nombre", "nombres", "nome", "nom"]) || has(&["h\u{1ecd} t\u{ea}n", "h\u{1ecd} v\u{e0} t\u{ea}n", "\u{59d3}\u{540d}", "\u{6c0f}\u{540d}", "\u{540d}\u{524d}", "\u{c774}\u{b984}", "\u{c131}\u{ba85}"]) {
            Heading::Name
        } else if born && has(&["tempat", "place", "lugar", "local", "lieu", "n\u{1a1}i", "\u{51fa}\u{751f}\u{5730}"]) && !dated && !word(&["ttl"]) {
            Heading::Other
        } else if !has(&["ulang tahun"]) && has(&["tahun", "year", "thn", "a\u{f1}o", "ann\u{e9}e", "n\u{103}m sinh"]) || is(&["ano", "n\u{103}m", "\u{5e74}", "\u{b144}"]) {
            Heading::Year
        } else if has(&["bulan", "month"]) || is(&["mes", "m\u{ea}s", "mois", "th\u{e1}ng", "\u{6708}", "\u{c6d4}"]) {
            Heading::Month
        } else if !born && word(&["day", "hari", "d\u{ed}a", "dia", "jour"]) || is(&["\u{65e5}", "\u{c77c}"]) {
            Heading::Day
        } else if born {
            Heading::Birth
        } else if dated {
            Heading::Date
        } else {
            return None;
        },
    )
}

/// The role the values of a column show; `day_taken` tells a month from a day when both fit.
fn by_values(values: &[String], day_taken: bool) -> Column {
    let mostly = |holds: &dyn Fn(&str) -> bool| values.iter().filter(|value| holds(value)).count() * 10 >= values.len() * 6;
    let numbers: Vec<u32> = values.iter().filter_map(|value| number(value, 4)).collect();
    let all_numbers = numbers.len() == values.len();
    if all_numbers && values.len() >= 3 && numbers.windows(2).all(|pair| pair[1] == pair[0] + 1) {
        // 1, 2, 3 ... numbers the rows.
        Column::Ignore
    } else if mostly(&holds_date) {
        Column::Date
    } else if all_numbers && values.iter().all(|value| birth_year(value) != 0) {
        Column::Year
    } else if all_numbers && numbers.iter().all(|n| (1..=31).contains(n)) {
        if numbers.iter().any(|n| *n > 12) || !day_taken { Column::Day } else { Column::Month }
    } else if mostly(&|value| month_name(&value.to_lowercase()).is_some()) {
        Column::Month
    } else if mostly(&|value| has_letters(value)) {
        Column::Name
    } else {
        Column::Ignore
    }
}

/// Guesses the roles of every column of `rows`, from the heading when there is one and from the
/// values otherwise. A role is given to one column only; the others are ignored. A heading that names
/// a birth is taken before one that names only a date, and neither when the values are no dates.
/// `likely` is the order of a date that could be read either way.
pub fn guess(rows: &[Vec<String>], likely: Order) -> Mapping {
    let rows = &rows[..rows.len().min(SAMPLE)];
    let header = has_header(rows);
    let body = &rows[usize::from(header)..];
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let values: Vec<Vec<String>> = (0..width).map(|at| body.iter().filter_map(|row| row.get(at)).map(|cell| clean(cell)).filter(|cell| !cell.is_empty()).collect()).collect();
    let headings: Vec<Option<Heading>> = (0..width).map(|at| header.then(|| rows[0].get(at)).flatten().and_then(|heading| heading_of(heading))).collect();
    let mut columns = vec![Column::Ignore; width];
    let first = |columns: &[Column], fits: &dyn Fn(usize) -> bool| (0..width).find(|at| columns[*at] == Column::Ignore && !values[*at].is_empty() && fits(*at));
    let said = |at: usize, heading: Heading| headings[at] == Some(heading);
    let days = |at: usize| values[at].iter().all(|value| number(value, 2).is_some_and(|n| (1..=31).contains(&n)));
    let dates = |at: usize| values[at].iter().filter(|value| holds_date(value)).count() * 2 > values[at].len();

    // The name: a whole one, else the given one; a family name beside it only when there is no other whole name.
    let family = first(&columns, &|at| matches!(headings[at], Some(Heading::Family(_))));
    let given = first(&columns, &|at| said(at, Heading::Given));
    let whole = first(&columns, &|at| said(at, Heading::Name));
    let (name, family) = match (whole, given, family) {
        (Some(whole), Some(_), _) => (Some(whole), None),
        (whole, given, family) => (whole.or(given), family),
    };
    if let Some(at) = name {
        columns[at] = Column::Name;
    }
    if let Some(at) = family {
        columns[at] = if name.is_some() { Column::Surname } else { Column::Name };
    }
    let family_first = family.is_some_and(|at| headings[at] == Some(Heading::Family(true)));
    // The date, the birth's before any other. A column headed "Tgl" that only holds 1 to 31 is the day.
    for heading in [Heading::Birth, Heading::Date] {
        if !columns.contains(&Column::Date)
            && let Some(at) = first(&columns, &|at| said(at, heading) && dates(at))
        {
            columns[at] = Column::Date;
        }
    }
    for (role, heading) in [(Column::Day, Heading::Day), (Column::Day, Heading::Birth), (Column::Day, Heading::Date), (Column::Month, Heading::Month), (Column::Year, Heading::Year)] {
        if !columns.contains(&role)
            && let Some(at) = first(&columns, &|at| said(at, heading) && (role != Column::Day || days(at)))
        {
            columns[at] = role;
        }
    }
    // What no heading speaks for shows itself by its values.
    for at in 0..width {
        if headings[at].is_none() && columns[at] == Column::Ignore && !values[at].is_empty() {
            let role = by_values(&values[at], columns.contains(&Column::Day));
            let spoken_for = role == Column::Day && columns.contains(&Column::Date);
            if !columns.contains(&role) && !spoken_for {
                columns[at] = role;
            }
        }
    }
    let order = columns.iter().position(|role| *role == Column::Date).and_then(|at| order_in(values[at].iter().map(String::as_str))).unwrap_or(likely);
    Mapping { header, columns, family_first, order }
}

/// Whether a name is written with no space between its two parts.
fn unspaced(name: &str) -> bool {
    name.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'))
}

/// The people in `rows` under `mapping`. A row that holds no name or no date, or whose date is not
/// one, is counted in `unread`; empty rows and rows holding only a row number are left out silently.
pub fn read(rows: &[Vec<String>], mapping: &Mapping) -> Found {
    let at = |column: Column| mapping.columns.iter().position(|role| *role == column);
    let (name, surname, date, day, month, year) = (at(Column::Name), at(Column::Surname), at(Column::Date), at(Column::Day), at(Column::Month), at(Column::Year));
    let mut found = Found { headers: usize::from(mapping.header && !rows.is_empty()), ..Found::default() };
    for row in rows.iter().skip(usize::from(mapping.header)) {
        let cells: Vec<String> = row.iter().map(|cell| clean(cell)).collect();
        if cells.iter().all(|cell| cell.is_empty() || is_number_cell(cell)) {
            continue;
        }
        let get = |column: Option<usize>| column.and_then(|at| cells.get(at)).map_or("", String::as_str);
        let parts = || {
            let day = number(get(day), 2)?;
            let month = month_name(&get(month).to_lowercase()).map(u32::from).or_else(|| number(get(month), 2))?;
            valid(day, month).map(|(day, month)| (day, month, 0))
        };
        let (given, family) = (get(name), get(surname));
        let names = if mapping.family_first { [family, given] } else { [given, family] };
        let whole = names.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(if names.iter().all(|part| unspaced(part)) { "" } else { " " });
        match (whole.as_str(), parse_date_in(placed_date(get(date)).1, mapping.order).or_else(parts)) {
            ("", _) | (_, None) => found.unread += 1,
            (name, Some((day, month, from_date))) => {
                let typed = birth_year(get(year));
                found.people.push(Birthday { name: name.to_string(), day, month, year: if typed != 0 { typed } else { from_date } });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use Column::*;

    fn rows(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter().map(|row| row.iter().map(|cell| cell.to_string()).collect()).collect()
    }

    #[test]
    fn a_heading_names_the_columns_and_a_row_number_is_ignored() {
        let table = rows(&[&["No", "NAMA", "TANGGAL LAHIR"], &["1", "Anna Test", "05 Januari 1990"], &["2", "Budi Contoh", "7 Feb"], &["3", "Cici Palsu", "9 Mei"]]);
        let found = guess(&table, Order::DayFirst);
        assert_eq!((found.header, found.columns), (true, vec![Ignore, Name, Date]));
    }

    #[test]
    fn with_no_heading_the_values_decide() {
        let table = rows(&[&["Anna Test", "5 Jan 1990"], &["Budi Contoh", "07/02"], &["Cici Palsu", "9 Mei"]]);
        let found = guess(&table, Order::DayFirst);
        assert_eq!((found.header, found.columns), (false, vec![Name, Date]));
        let apart = rows(&[&["Anna Test", "5", "1", "1990"], &["Budi Contoh", "17", "2", "1985"], &["Cici Palsu", "9", "5", "2001"]]);
        assert_eq!(guess(&apart, Order::DayFirst).columns, [Name, Day, Month, Year]);
        let named = rows(&[&["Anna Test", "5", "Januari"], &["Budi Contoh", "17", "Februari"], &["Cici Palsu", "9", "Mei"]]);
        assert_eq!(guess(&named, Order::DayFirst).columns, [Name, Day, Month]);
    }

    #[test]
    fn a_column_headed_date_that_holds_only_days_is_the_day() {
        let table = rows(&[&["Nama", "Tgl", "Bulan", "Tahun"], &["Anna Test", "5", "1", "1990"], &["Budi Contoh", "17", "2", "1985"]]);
        let found = guess(&table, Order::DayFirst);
        assert_eq!((found.header, found.columns), (true, vec![Name, Day, Month, Year]));
    }

    #[test]
    fn a_second_column_of_words_and_an_empty_column_are_ignored() {
        let table = rows(&[&["Anna Test", "Ani", "", "5 Jan"], &["Budi Contoh", "Bud", "", "7 Feb"], &["Cici Palsu", "Ci", "", "9 Mei"]]);
        assert_eq!(guess(&table, Order::DayFirst).columns, [Name, Ignore, Ignore, Date]);
    }

    #[test]
    fn people_are_read_under_the_mapping_a_person_settled_on() {
        let table = rows(&[&["Nama", "Tgl", "Bulan", "Tahun"], &["Anna Test", "5", "Januari", "1990"], &["Budi Contoh", "17", "2", ""], &["Cici Palsu", "31", "2", "1980"], &["", "", "", ""], &["4", "", "", ""], &["", "9", "5", ""]]);
        let found = read(&table, &guess(&table, Order::DayFirst));
        let people: Vec<(&str, u8, u8, u16)> = found.people.iter().map(|p| (p.name.as_str(), p.day, p.month, p.year)).collect();
        assert_eq!(people, [("Anna Test", 5, 1, 1990), ("Budi Contoh", 17, 2, 0)]);
        assert_eq!((found.unread, found.headers), (1, 1), "31 February is unread; a row of numbers only is an unfilled slot");
        // The same table read with the date taken as one column and the year typed apart.
        let one = rows(&[&["Anna", "5 Jan 1990", "2001"]]);
        let mapping = Mapping { columns: vec![Name, Date, Year], ..Mapping::default() };
        assert_eq!(read(&one, &mapping).people[0].year, 2001, "a typed year wins over the date's");
    }

    fn people(table: &[Vec<String>], likely: Order) -> Vec<(String, u8, u8, u16)> {
        read(table, &guess(table, likely)).people.into_iter().map(|p| (p.name, p.day, p.month, p.year)).collect()
    }

    fn born(name: &str, day: u8, month: u8, year: u16) -> (String, u8, u8, u16) {
        (name.to_string(), day, month, year)
    }

    #[test]
    fn the_place_of_birth_stands_beside_the_date_and_is_not_one() {
        let apart = rows(&[&["No", "Nama", "Alamat", "Tempat Lahir", "Tanggal Lahir"], &["1", "Contoh Satu", "Jl Contoh", "Jakarta", "05-01-1990"], &["2", "Contoh Dua", "Jl Contoh", "Medan", "17/08/1985"]]);
        assert_eq!(guess(&apart, Order::DayFirst).columns, [Ignore, Name, Ignore, Ignore, Date]);
        let one = rows(&[&["Nama", "Tempat/Tgl Lahir"], &["Contoh Satu", "Jakarta, 05-01-1990"], &["Contoh Dua", "Medan, 17 Agustus 1985"]]);
        for table in [apart, one] {
            assert_eq!(people(&table, Order::DayFirst), [born("Contoh Satu", 5, 1, 1990), born("Contoh Dua", 17, 8, 1985)]);
        }
    }

    #[test]
    fn a_birth_date_is_taken_before_any_other_date() {
        let table = rows(&[&["Nama", "Tanggal Baptis", "Tgl", "Tanggal Lahir"], &["Contoh Satu", "12-04-2005", "01-01-2020", "05-01-1990"], &["Contoh Dua", "24-12-2001", "02-01-2020", "17-08-1985"]]);
        assert_eq!(guess(&table, Order::DayFirst).columns, [Name, Ignore, Ignore, Date]);
        // With no birth date at all, a baptism does not become one.
        let table = rows(&[&["Nama", "Tanggal Baptis"], &["Contoh Satu", "12-04-2005"], &["Contoh Dua", "24-12-2001"]]);
        assert_eq!(guess(&table, Order::DayFirst).columns, [Name, Ignore]);
    }

    #[test]
    fn a_name_in_two_columns_is_joined_as_its_language_writes_it() {
        let table = rows(&[&["Last Name", "First Name", "Birthdate"], &["Sample", "John", "3/5/1990"], &["Example", "John", "3/5/1990"], &["Test", "Mary", "12/25/1985"]]);
        assert_eq!(people(&table, Order::DayFirst), [born("John Sample", 5, 3, 1990), born("John Example", 5, 3, 1990), born("Mary Test", 25, 12, 1985)]);
        let table = rows(&[&["\u{59d3}", "\u{540d}", "\u{751f}\u{65e5}"], &["\u{4f8b}", "\u{4e00}", "1990\u{5e74}1\u{6708}5\u{65e5}"], &["\u{4f8b}", "\u{4e8c}", "1985\u{5e74}8\u{6708}17\u{65e5}"]]);
        assert_eq!(people(&table, Order::DayFirst), [born("\u{4f8b}\u{4e00}", 5, 1, 1990), born("\u{4f8b}\u{4e8c}", 17, 8, 1985)]);
    }

    #[test]
    fn dates_that_go_either_way_follow_the_country_and_are_said_to() {
        let table = rows(&[&["Name", "Birthdate"], &["Ann Test", "3/5/1990"], &["Bob Test", "4/6/1985"]]);
        assert_eq!(people(&table, Order::MonthFirst), [born("Ann Test", 5, 3, 1990), born("Bob Test", 6, 4, 1985)]);
        assert_eq!(people(&table, Order::DayFirst)[0], born("Ann Test", 3, 5, 1990));
        assert!(guess(&table, Order::DayFirst).order_open(&table));
        let shown = rows(&[&["Name", "Birthdate"], &["Ann Test", "3/5/1990"], &["Bob Test", "4/16/1985"]]);
        assert!(!guess(&shown, Order::DayFirst).order_open(&shown));
    }

    #[test]
    fn headings_and_months_are_read_in_the_windows_languages() {
        let table = rows(&[&["Nombre", "Apellidos", "Fecha de nacimiento"], &["Ejemplo", "Uno", "5 enero 1990"], &["Ejemplo", "Dos", "17 de agosto de 1985"]]);
        assert_eq!(people(&table, Order::DayFirst), [born("Ejemplo Uno", 5, 1, 1990), born("Ejemplo Dos", 17, 8, 1985)]);
    }
}
