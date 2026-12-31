//! The names of a song's parts, taken from another copy of the same song.

use artosia_core::song::{Section, SectionKind, parse_lyrics};
use artosia_core::text::{edit_distance, normalize};

/// The page itself says which part is the chorus.
pub(crate) fn named(text: &str) -> bool {
    parse_lyrics(text).iter().any(|part| part.tag.kind == SectionKind::Chorus)
}

/// `text` with every part named as `other` names the part with the same words, when `other` knows
/// a chorus that `text` holds. The rest are verses in the order they come.
pub(crate) fn named_as(text: &str, other: &str) -> Option<String> {
    let theirs = parse_lyrics(other);
    let stanzas: Vec<&str> = text.split("\n\n").map(str::trim).filter(|stanza| !stanza.is_empty()).collect();
    let bodies: Vec<String> = stanzas.iter().map(|stanza| stanza.lines().filter(|line| !line.starts_with('[')).collect::<Vec<_>>().join("\n")).collect();
    let tags: Vec<_> = bodies.iter().map(|body| theirs.iter().find(|part| same_words(body, part)).map(|part| part.tag).filter(|tag| tag.kind != SectionKind::Verse)).collect();
    let choruses = tags.iter().flatten().filter(|tag| tag.kind == SectionKind::Chorus).count();
    // A page that is one chorus and nothing else needs no name.
    if choruses == 0 || choruses == bodies.len() {
        return None;
    }
    let mut verse = 0;
    let mut out = Vec::new();
    for (body, tag) in bodies.iter().zip(tags) {
        let label = tag.map(|tag| tag.label()).unwrap_or_else(|| {
            verse += 1;
            format!("Verse {verse}")
        });
        out.push(format!("[{label}]\n{body}"));
    }
    Some(out.join("\n\n"))
}

/// Two copies differ in a few letters, never in most of their words.
fn same_words(body: &str, part: &Section) -> bool {
    let (one, other) = (normalize(body), normalize(&part.lines.join("\n")));
    let most = one.chars().count().max(other.chars().count()) / 5;
    !other.is_empty() && edit_distance(&one, &other, most).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = "Aku datang ke rumah-Mu\nDengan syukur di hatiku\n\nLentera kasih Tuhan\nTerang bagi jalanku\n\nAku pulang dari ladang\nDengan damai di hatiku";

    #[test]
    fn a_chorus_named_by_another_copy_is_named_here() {
        let other = "[Verse 1]\nAku datang ke rumahMu\nDengan sukur di hatiku\n\n[Chorus]\nLentera kasih Tuhan\nTrang bagi jalanku";
        let text = named_as(PLAIN, other).unwrap();
        assert_eq!(parse_lyrics(&text).iter().map(|part| part.tag.label()).collect::<Vec<_>>(), ["Verse 1", "Chorus", "Verse 2"]);
        assert!(!named(PLAIN) && named(&text));
    }

    #[test]
    fn another_song_of_the_same_name_names_nothing() {
        assert_eq!(named_as(PLAIN, "[Verse 1]\nLain sekali\n\n[Chorus]\nNyanyian yang berbeda\nDari negeri seberang"), None);
        assert_eq!(named_as(PLAIN, PLAIN), None);
    }
}
