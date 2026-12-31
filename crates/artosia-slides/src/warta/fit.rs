//! The pure rules the poster styles fit text by: balanced wrapping, the name ladder, money.

/// A token of a verse line: a word, or a verse number set raised in the same line.
#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Word(String),
    /// A word that follows the one before it with no space, as every one does in Chinese and Japanese.
    Tight(String),
    Num(String),
}

/// The pieces a run of letters with no space in it may be cut into at a line's end: Chinese and
/// Japanese break between characters, except before a full stop or after an opening quote. Any other
/// writing is one piece, and Korean, whose readers take a cut word for a mistake.
pub fn pieces(word: &str) -> Vec<&str> {
    let within = |c: char, ranges: &[(char, char)]| ranges.iter().any(|(low, high)| (*low..=*high).contains(&c));
    let breaks = |c| within(c, &[('\u{3041}', '\u{30ff}'), ('\u{3400}', '\u{9fff}'), ('\u{f900}', '\u{faff}')]);
    if !word.chars().any(breaks) || word.chars().any(|c| within(c, &[('\u{ac00}', '\u{d7a3}')])) {
        return vec![word];
    }
    let ends: Vec<usize> = icu_segmenter::LineSegmenter::new_for_non_complex_scripts(Default::default()).segment_str(word).collect();
    ends.windows(2).map(|pair| &word[pair[0]..pair[1]]).collect()
}

/// Greedy wrap of `toks` to `width`; `word` measures a word, `num` a raised number with its gap.
pub fn wrap(toks: &[Tok], width: f32, space: f32, word: &dyn Fn(&str) -> f32, num: &dyn Fn(&str) -> f32) -> Vec<Vec<Tok>> {
    let mut lines: Vec<Vec<Tok>> = Vec::new();
    let (mut line, mut used) = (Vec::new(), 0.0_f32);
    for tok in toks {
        let (w, glue) = match tok {
            Tok::Word(text) => (word(text), if line.is_empty() { 0.0 } else { space }),
            Tok::Tight(text) => (word(text), 0.0),
            Tok::Num(text) => (num(text), 0.0),
        };
        if !line.is_empty() && used + w + glue > width {
            lines.push(std::mem::take(&mut line));
            used = 0.0;
            line.push(tok.clone());
            used += w;
        } else {
            line.push(tok.clone());
            used += w + glue;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The greedy wrap narrowed to the least width that keeps its line count: lines of near-equal length.
pub fn balanced(toks: &[Tok], width: f32, space: f32, word: &dyn Fn(&str) -> f32, num: &dyn Fn(&str) -> f32) -> (Vec<Vec<Tok>>, f32) {
    let count = wrap(toks, width, space, word, num).len();
    let (mut lo, mut hi) = (width * 0.5, width);
    for _ in 0..18 {
        let mid = (lo + hi) / 2.0;
        if wrap(toks, mid, space, word, num).len() <= count {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (wrap(toks, hi, space, word, num), hi)
}

/// Plain words as tokens.
pub fn words(text: &str) -> Vec<Tok> {
    text.split(' ').filter(|word| !word.is_empty()).flat_map(|word| pieces(word).into_iter().enumerate().map(|(at, piece)| if at == 0 { Tok::Word(piece.to_string()) } else { Tok::Tight(piece.to_string()) })).collect()
}

/// A line of tokens as one string, the numbers dropped.
pub fn join(line: &[Tok]) -> String {
    let mut out = String::new();
    for tok in line {
        match tok {
            Tok::Word(word) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(word);
            }
            Tok::Tight(word) => out.push_str(word),
            Tok::Num(_) => {}
        }
    }
    out
}

const HONORIFICS: [&str; 6] = ["Bpk.", "Ibu", "Sdr.", "Sdri.", "Ny.", "Adk."];

/// Middle names to their initial: "Ny. Debora Anastasia Nainggolan" is "Ny. Debora A. Nainggolan".
pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let head = usize::from(parts.first().is_some_and(|first| HONORIFICS.contains(first)));
    let rest = &parts[head..];
    if rest.len() <= 2 {
        return name.to_string();
    }
    let mut out: Vec<String> = parts[..head].iter().map(|part| part.to_string()).collect();
    out.push(rest[0].to_string());
    out.extend(rest[1..rest.len() - 1].iter().map(|part| format!("{}.", part.chars().next().unwrap_or(' '))));
    out.push(rest[rest.len() - 1].to_string());
    out.join(" ")
}

/// Every given name as its initial ("Bpk. Y. B. Tampubolon"), or with `first_only` just the first ("Bpk. Y. Tampubolon").
fn surname_only(name: &str, first_only: bool) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let head = usize::from(parts.first().is_some_and(|first| HONORIFICS.contains(first)));
    let rest = &parts[head..];
    if rest.len() < 2 {
        return name.to_string();
    }
    let given = if first_only { &rest[..1] } else { &rest[..rest.len() - 1] };
    let mut out: Vec<String> = parts[..head].iter().map(|part| part.to_string()).collect();
    out.extend(given.iter().map(|part| format!("{}.", part.chars().next().unwrap_or(' '))));
    out.push(rest[rest.len() - 1].to_string());
    out.join(" ")
}

/// The name as it fits `width`: whole, middle names as initials, every given name as an initial, then the first only; None when none fits.
pub fn ladder(name: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Option<String> {
    [name.to_string(), initials(name), surname_only(name, false), surname_only(name, true)].into_iter().find(|candidate| measure(candidate) <= width)
}

/// `12345678` as `12.345.678`, the church's one style of digits.
pub fn digits(value: i64) -> String {
    let plain = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (at, ch) in plain.chars().enumerate() {
        if at > 0 && (plain.len() - at).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// The figure of a cell such as "$1,234.50", as the church's currency writes it: from its first digit
/// to its last. One typed with no marks gets the design's dots.
pub fn figure(cell: &str) -> String {
    let figure = cell.trim_matches(|c: char| !c.is_ascii_digit());
    if figure.chars().all(|c| c.is_ascii_digit()) { digits(amount(figure)) } else { figure.to_string() }
}

/// The currency's symbol in such a cell, whichever side of the figure it stands on.
pub fn symbol(cell: &str) -> &str {
    let end = cell.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let before = cell[..end].trim_matches(|c: char| c == '-' || c.is_whitespace());
    let after = cell.rfind(|c: char| c.is_ascii_digit()).map_or("", |at| cell[at + 1..].trim());
    // "2.500.000,-" ends in a flourish, not in a symbol.
    if !before.is_empty() || after.chars().all(|c| matches!(c, ',' | '-' | '.')) { before } else { after }
}

/// A sum written with the marks of `like`, one of the figures it adds up.
pub fn sum_like(like: &str, sum: i64) -> String {
    let marks: Vec<(usize, char)> = like.char_indices().filter(|(_, c)| !c.is_ascii_digit()).collect();
    let part = marks.last().map(|(at, mark)| (*mark, like.len() - at - mark.len_utf8())).filter(|(_, after)| *after < 3);
    let group = marks.first().map(|(_, mark)| *mark).filter(|mark| part.is_none_or(|(decimal, _)| decimal != *mark)).unwrap_or(if part.is_some_and(|(decimal, _)| decimal == '.') { ',' } else { '.' });
    let Some((decimal, places)) = part else { return digits(sum).replace('.', &group.to_string()) };
    let unit = 10i64.pow(places as u32);
    format!("{}{decimal}{:0places$}", digits(sum / unit).replace('.', &group.to_string()), sum % unit)
}

/// The amount of a cell such as "Rp 1.500.000": its digits as a number, 0 when it has none.
pub fn amount(cell: &str) -> i64 {
    cell.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str) -> f32 {
        text.chars().count() as f32 * 10.0
    }

    fn num(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    #[test]
    fn balanced_lines_keep_the_greedy_count_and_even_out() {
        let toks = words("aaaa bbbb cccc dddd eeee ffff");
        let greedy = wrap(&toks, 140.0, 10.0, &word, &num);
        assert_eq!(greedy.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3]);
        let (even, width) = balanced(&words("aaaaaaaaaa b cc ddddddd e"), 200.0, 10.0, &word, &num);
        let longest = even.iter().map(|line| join(line).len()).max().unwrap_or(0);
        assert!(even.len() == wrap(&words("aaaaaaaaaa b cc ddddddd e"), 200.0, 10.0, &word, &num).len() && width <= 200.0 && longest <= 18);
    }

    #[test]
    fn chinese_and_japanese_wrap_between_characters_and_korean_between_words() {
        let zh = "本周六上午十点在教会门口集合，请大家自备饮水。";
        let lines = wrap(&words(zh), 80.0, 10.0, &word, &num);
        assert!(lines.len() >= 3 && lines.iter().all(|line| join(line).chars().count() <= 8), "{lines:?}");
        assert_eq!(lines.iter().map(|line| join(line)).collect::<String>(), zh, "no space is put in and no letter lost");
        assert!(lines.iter().all(|line| !join(line).starts_with(['，', '。'])), "a line never starts with a full stop");
        assert_eq!(join(&words("朝の光 今日 Artosia")), "朝の光 今日 Artosia");
        assert_eq!((pieces("아침빛이"), pieces("ke-50")), (vec!["아침빛이"], vec!["ke-50"]));
    }

    #[test]
    fn a_verse_number_stays_with_the_words_that_follow_it_on_a_line() {
        let toks = vec![Tok::Num("1".into()), Tok::Word("Aku".into()), Tok::Word("datang".into()), Tok::Num("2".into()), Tok::Word("pergi".into())];
        let lines = wrap(&toks, 100.0, 10.0, &word, &num);
        assert_eq!(lines.concat(), toks);
        assert!(lines.iter().all(|line| {
            line.iter()
                .map(|tok| match tok {
                    Tok::Word(w) | Tok::Tight(w) => word(w),
                    Tok::Num(n) => num(n),
                })
                .sum::<f32>()
                <= 120.0
        }));
    }

    #[test]
    fn the_ladder_shortens_middle_names_and_keeps_the_honorific() {
        assert_eq!(initials("Ny. Debora Anastasia Nainggolan"), "Ny. Debora A. Nainggolan");
        assert_eq!(initials("Bpk. Paulus Setiabudi Wibowo"), "Bpk. Paulus S. Wibowo");
        assert_eq!(initials("Ibu Susi Handayani"), "Ibu Susi Handayani");
        assert_eq!(initials("Adk. Keren"), "Adk. Keren");
        assert_eq!(ladder("Bpk. Paulus Setiabudi Wibowo", 250.0, &word).as_deref(), Some("Bpk. Paulus S. Wibowo"));
        assert_eq!(ladder("Bpk. Paulus Setiabudi Wibowo", 10.0, &word), None);
        assert_eq!(ladder("Ibu Hana", 100.0, &word).as_deref(), Some("Ibu Hana"));
    }

    #[test]
    fn money_has_dot_thousands_and_a_total_never_loses_a_digit() {
        assert_eq!(digits(1_234_567_890), "1.234.567.890");
        assert_eq!(digits(999), "999");
        assert_eq!(digits(1000), "1.000");
        assert_eq!(digits(281_598_609_247), "281.598.609.247");
        for (cell, sign, shown) in [("Rp 1.500.000", "Rp", "1.500.000"), ("$1,234.50", "$", "1,234.50"), ("1.234,50 \u{20ac}", "\u{20ac}", "1.234,50"), ("Rp 2.500.000,-", "Rp", "2.500.000"), ("1500000", "", "1.500.000"), ("", "", "0")] {
            assert_eq!((symbol(cell), figure(cell).as_str()), (sign, shown), "{cell}");
        }
        assert_eq!(
            [sum_like("1,234.50", 246_905), sum_like("0.50", 5), sum_like("1.234,50", 123_456_789), sum_like("1.500.000", 3_000_000), sum_like("1,500,000", 3_000_000), sum_like("900", 1_800)],
            ["2,469.05", "0.05", "1.234.567,89", "3.000.000", "3,000,000", "1.800"]
        );
        assert_eq!(amount("Rp 1.500.000"), 1_500_000);
        assert_eq!(amount("none"), 0);
    }
}
