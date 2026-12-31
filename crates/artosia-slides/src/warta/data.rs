//! A slide's words as the typed data the poster layouts read, and the fixed Indonesian words.

use artosia_core::calendar::Date;
use artosia_core::deck::{NoticeKind, NoticeWords, Slide, notice_body};

use super::fit;

/// The fixed words of the templates, as the designer's copy has them.
pub const WARTA: &str = "Warta jemaat";
pub const WIB: &str = "Semua jam WIB";
pub const KAS: &str = "Kas jemaat";
pub const BIRTHDAYS: &str = "Ulang tahun";
pub const SPECIAL: &str = "Khusus";
pub const TOTAL: &str = "Jumlah";
pub const TOTAL_SUFFIX: &str = "persembahan";
pub const VERSE_KICKER: &str = "Ayat Pekan Ini";
pub const NOTICE_KICKER: &str = "Pengumuman";
pub const BANK_KICKER: &str = "Rekening gereja";
pub const HOLDER_LABEL: &str = "atas nama";
pub const QRIS_CAPTION: &str = "Pindai dengan QRIS";
pub const STICKER: &str = "Info";
pub const SEP: &str = " \u{b7} ";

const MONTHS: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
const DAYS: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];

/// The fixed words a style writes: the slide's own, in the window's language, else the design's Indonesian.
pub struct Words {
    pub warta: String,
    pub wib: String,
    pub special: String,
    pub offerings: String,
    pub birthdays: String,
    pub total: String,
    pub total_gifts: String,
    pub verse: String,
    pub notice: String,
    pub account: String,
    pub holder: String,
    pub scan: String,
    pub sticker: String,
    pub col_date: String,
    pub col_name: String,
    pub col_no: String,
    pub col_fund: String,
    pub col_share: String,
    pub col_sum: String,
    months: Vec<String>,
    weekdays: Vec<String>,
    months_short: Vec<String>,
    weekdays_short: Vec<String>,
    day_month: String,
    date_long: String,
}

impl Words {
    pub fn of(words: &NoticeWords) -> Words {
        let or = |given: &str, design: &str| if given.trim().is_empty() { design.to_string() } else { given.to_string() };
        let kind = |at: usize, design: &str| or(words.kinds.get(at).map_or("", String::as_str), design);
        let list = |given: &[String], design: &[&str]| if given.len() == design.len() { given.to_vec() } else { design.iter().map(|word| word.to_string()).collect() };
        // An operator from before the short names sends the full ones alone, which stand in whole:
        // cut to three letters, a Vietnamese month is every month.
        let short = |given: &[String], full: &[String], design: &[String]| [given, full].into_iter().find(|names| names.len() == design.len()).unwrap_or(design).to_vec();
        let design = artosia_core::cldr::short("id");
        Words {
            warta: or(&words.church_news, WARTA),
            wib: or(&words.local_time, WIB),
            special: or(&words.special, SPECIAL),
            offerings: kind(2, KAS),
            birthdays: kind(1, BIRTHDAYS),
            total: or(&words.total, TOTAL),
            total_gifts: or(&words.total_gifts, &format!("{TOTAL} {TOTAL_SUFFIX}")),
            verse: kind(4, VERSE_KICKER),
            notice: kind(3, NOTICE_KICKER),
            account: or(&words.account, BANK_KICKER),
            holder: or(&words.holder, HOLDER_LABEL),
            scan: or(&words.scan, QRIS_CAPTION),
            sticker: or(&words.sticker, STICKER),
            col_date: or(&words.col_date, "Tgl"),
            col_name: or(&words.col_name, "Nama"),
            col_no: or(&words.col_no, "No"),
            col_fund: or(&words.col_fund, "Dana"),
            col_share: or(&words.col_share, "Bagian"),
            col_sum: or(&words.col_sum, "Jumlah"),
            months: list(&words.months, &MONTHS),
            weekdays: list(&words.weekdays, &DAYS),
            months_short: short(&words.months_short, &words.months, &design.months),
            weekdays_short: short(&words.weekdays_short, &words.weekdays, &design.days),
            day_month: or(&words.day_month, "{day} {month}"),
            date_long: or(&words.date_long, "{day} {month} {year}"),
        }
    }

    pub fn month(&self, month: u8) -> &str {
        &self.months[usize::from(month.clamp(1, 12)) - 1]
    }

    /// A month's short name, as a day beside it writes it: "Okt".
    pub fn month_short(&self, month: u8) -> String {
        self.months_short[usize::from(month.clamp(1, 12)) - 1].clone()
    }

    /// A day, or days written "8\u{2013}14", of a month as the language writes one.
    fn in_month(&self, days: &str, month: &str) -> String {
        self.day_month.replace("{day}", days).replace("{month}", month)
    }

    fn in_year(&self, days: &str, month: u8, year: i32) -> String {
        self.date_long.replace("{day}", days).replace("{month}", self.month(month)).replace("{year}", &year.to_string())
    }

    /// Whether the language writes the year before the day, as Chinese, Japanese and Korean do.
    fn year_first(&self) -> bool {
        self.date_long.starts_with("{year}")
    }

    /// A day with its month's short name: "15 Nov".
    pub fn day_short(&self, date: Date) -> String {
        self.in_month(&date.day.to_string(), &self.month_short(date.month))
    }

    /// A whole date with its weekday: "Minggu, 15 November 2026", "2026年11月15日 日曜日".
    pub fn whole_date(&self, date: Date) -> String {
        let written = self.in_year(&date.day.to_string(), date.month, date.year);
        if self.year_first() { format!("{written} {}", self.day_name(date)) } else { format!("{}, {written}", self.day_name(date)) }
    }

    /// The short name of a month known by its full one, as a row carries it.
    pub fn shortened(&self, month: &str) -> String {
        (1..=12).find(|at| self.month(*at) == month).map_or_else(|| month.to_string(), |at| self.month_short(at))
    }

    pub fn day_name(&self, date: Date) -> &str {
        &self.weekdays[usize::from(date.weekday() % 7)]
    }

    /// A weekday's short name, as a week's strip heads its days.
    pub fn dow(&self, date: Date) -> String {
        self.weekdays_short[usize::from(date.weekday() % 7)].clone()
    }

    /// Two days as a range in words: "8\u{2013}14 November" in one month, "29 Nov \u{2013} 5 Des" across two.
    pub fn range(&self, from: Date, to: Date) -> String {
        if from.year == to.year && from.month == to.month { self.in_month(&days_of(from, to), self.month(to.month)) } else { format!("{} \u{2013} {}", self.day_short(from), self.day_short(to)) }
    }

    /// The same range with its year: "15\u{2013}21 November 2026", "2026年11月29日 \u{2013} 12月5日".
    pub fn range_year(&self, from: Date, to: Date) -> String {
        let (first, last) = (from.day.to_string(), to.day.to_string());
        if from.year == to.year && from.month == to.month {
            self.in_year(&days_of(from, to), to.month, to.year)
        } else if from.year != to.year {
            format!("{} \u{2013} {}", self.in_year(&first, from.month, from.year), self.in_year(&last, to.month, to.year))
        } else if self.year_first() {
            format!("{} \u{2013} {}", self.in_year(&first, from.month, from.year), self.in_month(&last, self.month(to.month)))
        } else {
            format!("{} \u{2013} {}", self.in_month(&first, self.month(from.month)), self.in_year(&last, to.month, to.year))
        }
    }
}

/// Two days of one month: "8\u{2013}14", or "8" when they are the same.
fn days_of(from: Date, to: Date) -> String {
    if from.day == to.day { from.day.to_string() } else { format!("{}\u{2013}{}", from.day, to.day) }
}

/// Which pictures the slide has to draw.
#[derive(Clone, Copy)]
pub struct Have {
    pub photo: bool,
    pub photo2: bool,
    pub qris: bool,
}

pub struct Row {
    pub day: String,
    pub dow: String,
    /// 0 when the slide has no date for the row.
    pub date: u8,
    pub month: String,
    /// The date beside the weekday, "15 Nov"; empty when the slide has none for the row.
    pub when: String,
    /// The day on one line, "Min 15 Nov", or its name alone when the slide has no date for the row.
    pub label: String,
    /// Whether it opens its day: the row before it is on another date, whatever its weekday is called.
    pub first: bool,
    pub time: String,
    pub event: String,
    pub special: bool,
}

pub struct Name {
    pub day: u8,
    /// The month's short name, written beside the day on a page whose names cross a month.
    pub month: String,
    pub name: String,
    pub hl: bool,
}

/// A row of a birthday column: a month heading, or the name at an index.
pub enum Slot {
    Head(String),
    Name(usize),
}

pub struct Fund {
    pub label: String,
    /// In the smallest unit of the currency, for a share of the total.
    pub amount: i64,
    /// The figure as the card writes it, without the symbol, which a style draws apart.
    pub figure: String,
}

#[derive(Default)]
pub struct Account {
    pub bank: String,
    pub number: String,
    pub holder: String,
    pub note: String,
}

pub struct Data {
    /// The fixed words, in the window's language.
    pub w: Words,
    pub kind: NoticeKind,
    pub title: String,
    pub church: String,
    pub rows: Vec<Row>,
    pub names: Vec<Name>,
    /// The week of each name, counted from the Sunday on or before the page's first date; 0 for a name with no date.
    pub weeks: Vec<usize>,
    pub funds: Vec<Fund>,
    /// The card's whole total, which a part of a long card keeps; None sums the funds shown.
    pub whole: Option<i64>,
    /// That total's figure as the card writes it.
    whole_figure: Option<String>,
    /// The currency's symbol, "Rp" on a card that names none.
    pub symbol: String,
    pub account: Account,
    pub verses: Vec<(u32, String)>,
    pub reference: String,
    pub paragraphs: Vec<String>,
    /// Seven days from the window's first, only when the window is one week: weekday abbreviation and day number.
    pub days: Vec<(String, u8)>,
    /// The month the names belong to, as a heading; "Oktober \u{2013} November" when they cross one.
    pub month: String,
    /// Whether the names of this page fall in more than one month, so each day carries its month.
    pub spans: bool,
    /// The highlighted days, else the window's, as words: "8\u{2013}14 November".
    pub week_label: String,
    /// Whether every name of this page falls inside those days.
    pub covers: bool,
    /// "15\u{2013}21 November 2026".
    pub week_short: String,
    /// "Minggu, 15 November 2026", when the slide has a date.
    pub date_long: Option<String>,
    /// Weekday, day and month of a notice's date.
    pub date_card: Option<(String, String, String)>,
}

fn leading_number(cell: &str) -> u8 {
    cell.split_whitespace().next().and_then(|word| word.parse().ok()).unwrap_or(0)
}

impl Data {
    pub fn of(slide: &Slide) -> Data {
        let body = notice_body(&slide.text);
        let words = Words::of(&slide.words);
        let first = slide.dates.first().copied();
        let month_of = |date: Option<Date>| date.map_or(String::new(), |date| words.month(date.month).to_string());
        let mut rows = Vec::new();
        let mut names = Vec::new();
        let mut funds = Vec::new();
        let mut before = String::new();
        let (mut month, mut week_short) = (String::new(), String::new());
        match slide.notice {
            NoticeKind::Schedule => {
                for (at, cells) in body.rows.iter().enumerate() {
                    let cell = |n: usize| cells.get(n).cloned().unwrap_or_default();
                    let date = slide.dates.get(at).copied();
                    // The cell of a window longer than a week carries its date too, which the style draws from `dates`.
                    let day = date.map_or_else(|| if cell(0).is_empty() { before.clone() } else { cell(0) }, |date| words.day_name(date).to_string());
                    let first = at == 0 || day != before || date != slide.dates.get(at - 1).copied();
                    before = day.clone();
                    let dow = date.map_or_else(|| words.weekdays.iter().position(|name| *name == day).map_or_else(|| day.clone(), |at| words.weekdays_short[at].clone()), |date| words.dow(date));
                    let when = date.map_or_else(String::new, |date| words.day_short(date));
                    let label = if when.is_empty() { day.clone() } else { format!("{dow} {when}") };
                    rows.push(Row { day, dow, label, date: date.map_or(0, |date| date.day), month: month_of(date), when, first, time: cell(1), event: cell(2), special: slide.marked.contains(&at) });
                }
            }
            NoticeKind::Birthdays => {
                for (at, cells) in body.rows.iter().enumerate() {
                    if month.is_empty() && slide.dates.is_empty() {
                        month = cells.get(1).and_then(|cell| cell.split_whitespace().nth(1)).unwrap_or("").to_string();
                    }
                    let date = slide.dates.get(at).copied();
                    names.push(Name {
                        day: date.map_or_else(|| cells.get(1).map_or(0, |cell| leading_number(cell)), |date| date.day),
                        month: date.map_or_else(String::new, |date| words.month_short(date.month)),
                        name: cells.first().cloned().unwrap_or_default(),
                        hl: slide.marked.contains(&at),
                    });
                }
                // The page's heading names its own months, never only its first row's.
                if let (Some(first), Some(last)) = (slide.dates.first(), slide.dates.last()) {
                    month = if (first.year, first.month) == (last.year, last.month) { words.month(first.month).to_string() } else { format!("{} \u{2013} {}", words.month(first.month), words.month(last.month)) };
                }
            }
            NoticeKind::Money => {
                for cells in &body.rows {
                    funds.push(Fund { label: cells.first().cloned().unwrap_or_default(), amount: cells.get(1).map_or(0, |cell| fit::amount(cell)), figure: cells.get(1).map_or_else(String::new, |cell| fit::figure(cell)) });
                }
            }
            _ => {}
        }
        if let Some((from, to)) = slide.week {
            week_short = words.range_year(from, to);
            if month.is_empty() {
                month = words.month(from.month).to_string();
            }
        }
        // A strip of seven days means one week, so a longer or shorter range has none.
        let days = slide.week.filter(|(from, to)| from.plus_days(6) == *to).map_or_else(Vec::new, |(from, _)| (0..7).map(|k| from.plus_days(k)).map(|date| (words.dow(date), date.day)).collect());
        let weeks = (0..names.len()).map(|at| slide.dates.first().zip(slide.dates.get(at)).map_or(0, |(first, date)| Data::week_of(*first, *date))).collect();
        let spans = slide.notice == NoticeKind::Birthdays && slide.dates.windows(2).any(|pair| (pair[0].year, pair[0].month) != (pair[1].year, pair[1].month));
        let week_label = slide.week.map_or_else(String::new, |(from, to)| words.range(from, to));
        let covers = slide.week.is_some_and(|(from, to)| slide.dates.iter().all(|date| *date >= from && *date <= to));
        // A birthday slide's dates are the members' birthdays, never the day the slide is about.
        let date_long = first.filter(|_| slide.notice != NoticeKind::Birthdays).map(|date| words.whole_date(date));
        let date_card = first.filter(|_| slide.notice == NoticeKind::Plain).map(|date| (words.day_name(date).to_string(), date.day.to_string(), words.month(date.month).to_string()));
        let account = |at: usize| body.rows.get(at).map(|cells| cells.join(" ")).unwrap_or_default();
        let paragraphs = body.rows.iter().map(|cells| cells.join(" ")).collect();
        Data {
            w: words,
            kind: slide.notice,
            title: slide.heading.clone(),
            church: slide.church.clone(),
            rows,
            weeks,
            names,
            funds,
            symbol: body.total.iter().chain(&body.rows).filter_map(|cells| cells.get(1)).map(|cell| fit::symbol(cell)).find(|symbol| !symbol.is_empty()).unwrap_or("Rp").to_string(),
            whole_figure: body.total.as_ref().and_then(|cells| cells.get(1)).map(|cell| fit::figure(cell)),
            whole: body.total.as_ref().and_then(|cells| cells.get(1)).map(|cell| fit::amount(cell)),
            account: Account { bank: account(0), number: account(1), holder: account(2), note: body.rows.iter().skip(3).map(|cells| cells.join(" ")).collect::<Vec<_>>().join("\n") },
            verses: slide.verses.clone(),
            reference: slide.label.clone(),
            paragraphs,
            days,
            month,
            spans,
            week_label,
            covers,
            week_short,
            date_long,
            date_card,
        }
    }

    /// "Warta jemaat . Church", or the first alone.
    pub fn kicker(&self, tail: &str) -> String {
        match (self.church.is_empty(), tail.is_empty()) {
            (true, true) => self.w.warta.clone(),
            (true, false) => format!("{}{SEP}{tail}", self.w.warta),
            (false, true) => format!("{}{SEP}{}", self.w.warta, self.church),
            (false, false) => format!("{}{SEP}{tail}", self.w.warta),
        }
    }

    /// The warta kicker with the church's name, or with `fallback` when it has none.
    pub fn church_kicker(&self, fallback: &str) -> String {
        if self.church.is_empty() { self.kicker(fallback) } else { self.kicker(&self.church) }
    }

    /// Whether this page has a highlighted name, so its range is worth a chip.
    pub fn highlighted(&self) -> bool {
        !self.week_label.is_empty() && self.names.iter().any(|name| name.hl)
    }

    /// A name's day as its row writes it: "08", or "08 Okt" on a page that crosses a month.
    pub fn day_of(&self, name: &Name) -> String {
        if self.spans && !name.month.is_empty() { self.w.in_month(&format!("{:02}", name.day), &name.month) } else { format!("{:02}", name.day) }
    }

    /// The week of `date` counted from the Sunday on or before `first`: 0 for that week, 1 for the next.
    pub fn week_of(first: Date, date: Date) -> usize {
        let sunday = first.days() - i64::from(first.weekday() % 7);
        ((date.days() - sunday).max(0) / 7) as usize
    }

    /// The names in `cols` columns of `per` each. On a page across months a column opens with its month's
    /// heading and writes another where the month turns, so a row writes its day only.
    pub fn month_runs(&self, per: usize, cols: usize) -> Vec<Vec<Slot>> {
        let long = |name: &Name| (1..=12u8).find(|m| !name.month.is_empty() && self.w.month_short(*m) == name.month).map_or_else(|| self.month.clone(), |m| self.w.month(m).to_string());
        (0..cols)
            .map(|c| {
                let (mut column, mut last) = (Vec::new(), String::new());
                for (i, name) in self.names.iter().enumerate().skip(c * per).take(per) {
                    let month = long(name);
                    if self.spans && month != last {
                        column.push(Slot::Head(month.clone()));
                        last = month;
                    }
                    column.push(Slot::Name(i));
                }
                column
            })
            .collect()
    }

    pub fn total(&self) -> i64 {
        self.whole.unwrap_or_else(|| self.funds.iter().map(|fund| fund.amount).sum())
    }

    /// The total as the card writes it, without the symbol.
    pub fn total_figure(&self) -> String {
        self.whole_figure.clone().unwrap_or_else(|| fit::sum_like(self.funds.first().map_or("", |fund| fund.figure.as_str()), self.total()))
    }

    /// How many rows of the schedule fall on each of the week's days, by day number.
    pub fn count_on(&self, day: u8) -> usize {
        self.rows.iter().filter(|row| row.date == day).count() + self.names.iter().filter(|name| name.day == day).count()
    }
}

/// The range a part of a long card holds, written at the foot of its slide.
pub fn range_of(slide: &Slide) -> String {
    let data = Data::of(slide);
    match slide.notice {
        NoticeKind::Schedule => match (data.rows.first(), data.rows.last()) {
            (Some(a), Some(b)) => format!("{} {} \u{2013} {} {}", a.dow, a.date, b.dow, b.date),
            _ => String::new(),
        },
        NoticeKind::Birthdays => match (data.names.first(), data.names.last()) {
            (Some(a), Some(b)) if data.spans => format!("{} \u{2013} {}", data.day_of(a), data.day_of(b)),
            (Some(a), Some(b)) => format!("{:02}\u{2013}{:02}", a.day, b.day),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_names_its_month_once_and_both_months_across_one() {
        let day = |month: u8, day: u8| Date { year: 2026, month, day };
        let design = Words::of(&NoticeWords::default());
        assert_eq!(design.range(day(11, 8), day(11, 14)), "8\u{2013}14 November");
        assert_eq!(design.range(day(11, 29), day(12, 5)), "29 Nov \u{2013} 5 Des");
        assert_eq!(design.range(day(11, 15), day(11, 15)), "15 November");
        // A window in English writes English months and the church news line in English.
        let english = Words::of(&NoticeWords {
            months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"].map(String::from).to_vec(),
            months_short: artosia_core::cldr::short("en").months.to_vec(),
            church_news: "Church news".into(),
            ..NoticeWords::default()
        });
        assert_eq!(english.range(day(11, 29), day(12, 5)), "29 Nov \u{2013} 5 Dec");
        assert_eq!(english.warta, "Church news");
        assert_eq!(english.holder, HOLDER_LABEL, "an empty word keeps the design's");
    }

    #[test]
    fn a_date_is_written_as_the_window_s_language_writes_one() {
        let day = |month: u8, day: u8| Date { year: 2026, month, day };
        let japanese = Words::of(&NoticeWords {
            months: (1..=12).map(|month| format!("{month}月")).collect(),
            months_short: (1..=12).map(|month| format!("{month}月")).collect(),
            weekdays: ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"].map(String::from).to_vec(),
            day_month: "{month}{day}日".into(),
            date_long: "{year}年{month}{day}日".into(),
            ..NoticeWords::default()
        });
        assert_eq!(japanese.range(day(11, 15), day(11, 21)), "11月15\u{2013}21日");
        assert_eq!(japanese.range_year(day(11, 15), day(11, 21)), "2026年11月15\u{2013}21日");
        assert_eq!(japanese.range_year(day(11, 29), day(12, 5)), "2026年11月29日 \u{2013} 12月5日");
        assert_eq!((japanese.whole_date(day(11, 15)), japanese.day_short(day(11, 15))), ("2026年11月15日 日曜日".to_string(), "11月15日".to_string()));
        let design = Words::of(&NoticeWords::default());
        assert_eq!(design.range_year(day(11, 15), day(11, 21)), "15\u{2013}21 November 2026");
        assert_eq!(design.range_year(day(11, 29), day(12, 5)), "29 November \u{2013} 5 Desember 2026");
        assert_eq!(design.range_year(day(12, 27), Date { year: 2027, month: 1, day: 2 }), "27 Desember 2026 \u{2013} 2 Januari 2027");
        assert_eq!(design.whole_date(day(11, 15)), "Minggu, 15 November 2026");
    }

    #[test]
    fn the_same_weekday_a_week_later_is_another_day() {
        let day = |day: u8| Date { year: 2026, month: 11, day };
        let slide = Slide { notice: NoticeKind::Schedule, text: "Minggu\t07.00\tA\n\t09.00\tB\nMinggu\t07.00\tC".into(), dates: vec![day(8), day(8), day(15)], ..Slide::default() };
        let rows = Data::of(&slide).rows;
        assert_eq!(rows.iter().map(|row| (row.first, row.when.as_str())).collect::<Vec<_>>(), [(true, "8 Nov"), (false, "8 Nov"), (true, "15 Nov")]);
        // With no dates the weekday's name is all there is to go by.
        let undated = Data::of(&Slide { dates: Vec::new(), ..slide }).rows;
        assert_eq!(undated.iter().map(|row| row.first).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn a_week_counts_from_the_sunday_on_or_before_the_first_date() {
        let day = |month: u8, day: u8| Date { year: 2026, month, day };
        // 22 November 2026 is a Sunday.
        assert_eq!(Data::week_of(day(11, 22), day(11, 22)), 0);
        assert_eq!(Data::week_of(day(11, 22), day(11, 28)), 0);
        assert_eq!(Data::week_of(day(11, 22), day(11, 29)), 1);
        assert_eq!(Data::week_of(day(11, 22), day(12, 6)), 2);
        // A first date mid-week leaves its Sunday behind: Wednesday the 18th is still in week 0 with the 21st.
        assert_eq!(Data::week_of(day(11, 18), day(11, 21)), 0);
        assert_eq!(Data::week_of(day(11, 18), day(11, 22)), 1);
    }

    #[test]
    fn a_column_heads_each_month_it_holds_once() {
        let day = |month: u8, day: u8| Date { year: 2026, month, day };
        let dates = vec![day(11, 29), day(11, 30), day(12, 1), day(12, 2)];
        let slide = Slide { notice: NoticeKind::Birthdays, text: "A\t1\nB\t1\nC\t1\nD\t1".into(), dates, ..Slide::default() };
        let data = Data::of(&slide);
        let shape = |runs: Vec<Vec<Slot>>| {
            runs.iter()
                .map(|c| {
                    c.iter()
                        .map(|s| match s {
                            Slot::Head(m) => m.clone(),
                            Slot::Name(i) => i.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect::<Vec<_>>()
        };
        // The heading opens each column and again where the month turns inside one.
        assert_eq!(shape(data.month_runs(3, 2)), ["November,0,1,Desember,2", "Desember,3"]);
        // A page inside one month has no headings.
        let one = Data::of(&Slide { notice: NoticeKind::Birthdays, text: "A\t1 November\nB\t2 November".into(), dates: vec![day(11, 1), day(11, 2)], ..Slide::default() });
        assert_eq!(shape(one.month_runs(2, 1)), ["0,1"]);
    }

    #[test]
    fn a_birthday_page_across_two_months_writes_each_day_with_its_month() {
        let day = |month: u8, day: u8| Date { year: 2026, month, day };
        let slide = Slide { notice: NoticeKind::Birthdays, text: "Ana\t31 Oktober\nBudi\t1 November".into(), dates: vec![day(10, 31), day(11, 1)], marked: vec![1], week: Some((day(11, 1), day(11, 7))), ..Slide::default() };
        let data = Data::of(&slide);
        assert!(data.spans && data.highlighted() && !data.covers);
        assert_eq!(data.month, "Oktober \u{2013} November");
        assert_eq!(data.day_of(&data.names[0]), "31 Okt");
        assert_eq!(range_of(&slide), "31 Okt \u{2013} 01 Nov");
    }
}
