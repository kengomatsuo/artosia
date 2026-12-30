//! What the program needs of Unicode CLDR besides the names of languages: the short names of months
//! and weekdays in the window's languages, how a currency is written, and what a country uses. One
//! generated asset (`assets/locale.json`, written by `tools/make-locale-data.py`).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// The short names of one language, as CLDR abbreviates them.
#[derive(Debug, Deserialize)]
pub struct Short {
    /// January first.
    pub months: [String; 12],
    /// Sunday first.
    pub days: [String; 7],
}

/// A currency, written as the country it belongs to writes it. An amount is a whole number of its
/// smallest unit: cents for the dollar, whole rupiah for the rupiah.
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct Currency {
    pub code: String,
    pub symbol: String,
    pub decimals: u8,
    /// The symbol stands behind the figure.
    after: bool,
    space: bool,
    group: char,
    decimal: char,
    /// Groups of two above the thousands, as India writes them.
    lakh: bool,
}

#[derive(Deserialize)]
struct Country {
    currency: String,
    month_first: bool,
}

#[derive(Deserialize)]
struct Asset {
    short: HashMap<String, Short>,
    currencies: Vec<Currency>,
    countries: HashMap<String, Country>,
}

fn asset() -> &'static Asset {
    static ASSET: OnceLock<Asset> = OnceLock::new();
    ASSET.get_or_init(|| match serde_json::from_str(include_str!("../assets/locale.json")) {
        Ok(asset) => asset,
        Err(error) => unreachable!("assets/locale.json is built into the program: {error}"),
    })
}

/// The short names in a window language; English for a language the asset does not hold.
pub fn short(window: &str) -> &'static Short {
    let short = &asset().short;
    short.get(window).unwrap_or_else(|| &short["en"])
}

/// The currencies churches use, by code.
pub fn currencies() -> &'static [Currency] {
    &asset().currencies
}

/// The currency with this code; the rupiah for one nobody chose, which is what every library held
/// before there was a choice.
pub fn currency(code: &str) -> &'static Currency {
    let find = |code: &str| currencies().iter().find(|currency| currency.code == code);
    match find(code).or_else(|| find("IDR")) {
        Some(currency) => currency,
        None => &currencies()[0],
    }
}

/// The currency a country (two capital letters) pays with, when CLDR knows one.
pub fn currency_of(country: &str) -> Option<&'static Currency> {
    asset().countries.get(country).map(|found| currency(&found.currency))
}

/// Whether a country writes 5 March as 3/5.
pub fn month_first(country: &str) -> bool {
    asset().countries.get(country).is_some_and(|found| found.month_first)
}

/// Digits with `mark` between the groups.
fn grouped(digits: &str, mark: char, lakh: bool) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 2);
    for (at, digit) in digits.chars().enumerate() {
        let left = digits.len() - at;
        let breaks = if lakh { left == 3 || (left > 3 && left % 2 == 1) } else { left.is_multiple_of(3) };
        if at > 0 && breaks {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

impl Currency {
    /// How many of the smallest unit make one: 100 for the dollar, 1 for the rupiah.
    pub fn unit(&self) -> i64 {
        10i64.pow(u32::from(self.decimals))
    }

    /// The figure alone, with its marks: "1,234.50".
    fn figure(&self, amount: i64, group: bool) -> String {
        let (whole, part) = (amount.unsigned_abs() / self.unit().unsigned_abs(), amount.unsigned_abs() % self.unit().unsigned_abs());
        let whole = if group { grouped(&whole.to_string(), self.group, self.lakh) } else { whole.to_string() };
        if self.decimals == 0 { whole } else { format!("{whole}{}{part:0width$}", self.decimal, width = usize::from(self.decimals)) }
    }

    /// An amount as the church writes it: "Rp 1.500.000", "$1,234.50", "1.234,50 €".
    pub fn format(&self, amount: i64) -> String {
        let figure = self.figure(amount, true);
        let gap = if self.space { " " } else { "" };
        let sign = if amount < 0 { "-" } else { "" };
        if self.after { format!("{sign}{figure}{gap}{}", self.symbol) } else { format!("{sign}{}{gap}{figure}", self.symbol) }
    }

    /// An amount as it stands in a field to be changed: no symbol and no groups.
    pub fn editable(&self, amount: i64) -> String {
        if amount == 0 { String::new() } else { self.figure(amount, false) }
    }

    /// The amount typed or pasted in a field. A mark is the decimal one when fewer than three digits
    /// follow it, or as many as the currency has; any other mark only groups. So "1.500.000,00" is a
    /// million and a half and "12.50" is twelve and a half. What the currency has no unit for is dropped,
    /// and too many digits stop at the largest amount.
    pub fn parse(&self, text: &str) -> i64 {
        let marks: Vec<(usize, char)> = text.char_indices().filter(|(_, c)| matches!(c, '.' | ',')).collect();
        let digits_in = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
        let decimal = marks.last().copied().filter(|(at, mark)| {
            let after = digits_in(&text[at + 1..]).len();
            let alone = marks.iter().filter(|(_, other)| other == mark).count() == 1;
            alone && (after < 3 || (after == usize::from(self.decimals) && *mark == self.decimal))
        });
        let (whole, part) = decimal.map_or((text, ""), |(at, _)| (&text[..at], &text[at + 1..]));
        let part: String = digits_in(part).chars().chain(std::iter::repeat('0')).take(usize::from(self.decimals)).collect();
        digits_in(whole).chars().chain(part.chars()).filter_map(|c| c.to_digit(10)).fold(0i64, |sum, digit| sum.saturating_mul(10).saturating_add(i64::from(digit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_written_as_its_country_writes_it() {
        for (code, amount, written) in [
            ("IDR", 0, "Rp 0"),
            ("IDR", 999, "Rp 999"),
            ("IDR", 2_500_000, "Rp 2.500.000"),
            ("IDR", i64::MAX, "Rp 9.223.372.036.854.775.807"),
            ("IDR", -1_500, "-Rp 1.500"),
            ("IDR", i64::MIN, "-Rp 9.223.372.036.854.775.808"),
            ("USD", 123_450, "$1,234.50"),
            ("USD", 5, "$0.05"),
            ("USD", -5, "-$0.05"),
            ("EUR", 123_450, "1.234,50 \u{20ac}"),
            ("BRL", 123_450, "R$ 1.234,50"),
            ("KRW", 1_500_000, "\u{20a9}1,500,000"),
            ("VND", 1_500_000, "1.500.000 \u{20ab}"),
            ("INR", 1_234_567_890, "\u{20b9}1,23,45,678.90"),
            ("KWD", 1_234_500, "1,234.500 KWD"),
        ] {
            assert_eq!(currency(code).format(amount), written, "{code}");
        }
    }

    #[test]
    fn a_typed_amount_reads_its_decimals_and_never_takes_them_for_more_money() {
        for (code, text, amount) in [
            ("IDR", "1500000", 1_500_000),
            ("IDR", "1.500.000", 1_500_000),
            ("IDR", "Rp 1.500.000,00", 1_500_000),
            ("IDR", "1,500,000.00", 1_500_000),
            ("IDR", "2.500.000,-", 2_500_000),
            ("IDR", "2.500", 2_500),
            ("IDR", "12.50", 12),
            ("IDR", "", 0),
            ("IDR", "Rp", 0),
            ("IDR", "99999999999999999999999", i64::MAX),
            ("USD", "12", 1_200),
            ("USD", "12.5", 1_250),
            ("USD", "12.50", 1_250),
            ("USD", "12,50", 1_250),
            ("USD", "1,234.50", 123_450),
            ("USD", "1,234", 123_400),
            ("USD", "0.05", 5),
            ("USD", "12.", 1_200),
            ("EUR", "1.234,50 \u{20ac}", 123_450),
            ("KWD", "1.250", 1_250),
            ("KWD", "1,250", 1_250_000),
        ] {
            assert_eq!(currency(code).parse(text), amount, "{code} {text:?}");
        }
        // Whatever is shown reads back as itself, in every currency.
        for each in currencies() {
            for amount in [1, 99, 1_000, 123_456, 100_000_000] {
                assert_eq!(each.parse(&each.editable(amount)), amount, "{} {}", each.code, each.editable(amount));
            }
        }
    }

    #[test]
    fn a_country_has_its_currency_and_the_order_of_its_dates() {
        let code = |country: &str| currency_of(country).map(|found| found.code.as_str());
        assert_eq!([code("ID"), code("US"), code("BR"), code("DE"), code("KR")], [Some("IDR"), Some("USD"), Some("BRL"), Some("EUR"), Some("KRW")]);
        assert_eq!(code("ZZ"), None);
        assert_eq!(currency("nonsense").code, "IDR", "a library from before the choice is in rupiah");
        assert!(month_first("US") && !month_first("ID") && !month_first("KR") && !month_first(""));
    }

    #[test]
    fn no_two_months_or_weekdays_share_a_short_name() {
        for (language, short) in &asset().short {
            let months: std::collections::HashSet<&String> = short.months.iter().collect();
            let days: std::collections::HashSet<&String> = short.days.iter().collect();
            assert_eq!((months.len(), days.len()), (12, 7), "{language}");
        }
        assert_eq!((short("vi").months[11].as_str(), short("fr").months[6].as_str(), short("id").days[0].as_str()), ("thg 12", "juil.", "Min"));
        assert_eq!(short("xx").months[0], "Jan");
    }
}
