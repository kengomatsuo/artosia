//! Small text helpers: query cleaning and lyric tidying.

/// Collapses whitespace and cuts to `max` characters.
pub(crate) fn clean_query(query: &str, max: usize) -> String {
    let joined = query.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(max).collect()
}

/// Unix newlines, no trailing spaces, at most one blank line between stanzas, no blank edges.
pub(crate) fn tidy(raw: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let unix = raw.replace("\r\n", "\n").replace('\r', "\n");
    for line in unix.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            if out.last().is_some_and(|last| !last.is_empty()) {
                out.push("");
            }
        } else {
            out.push(line);
        }
    }
    while out.last().is_some_and(|last| last.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_is_collapsed_and_cut() {
        assert_eq!(clean_query("  a \n b\t c ", 10), "a b c");
        assert_eq!(clean_query("abcdef", 3), "abc");
    }

    #[test]
    fn tidy_collapses_blank_runs() {
        assert_eq!(tidy("\n\nA  \nB\n\n\n\nC\n\n"), "A\nB\n\nC");
    }
}
