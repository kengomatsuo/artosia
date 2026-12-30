//! LYRICSEDIT1: the song editor's part cards. The song stays marker text (`Song::lyrics`); a
//! card's words are edited on their own and written back through `write_lyrics`, so saving,
//! search, decks and the projector read the song as before. After FreeShow's text editor,
//! which turns its groups to text and back (`~/Shared/inspo/artosia-lyrics-editor/github`).

use artosia_core::song::{Section, SectionKind, Tag, heading, parse_lyrics, parse_order, write_lyrics, write_order};
use rune::TextEdit;

use crate::state::{App, Undo};
use crate::strings as t;

/// Stands before a lyric line that is only a section's word ("Chorus", or "Bridge" while "Bridge
/// over water" is typed), so the reader of marker text leaves it a lyric. It has no width and is
/// taken off again before a card shows the line.
const LYRIC: char = '\u{2060}';

/// The parts a button or Ctrl with a digit starts, in that order.
pub const SECTION_KEYS: [SectionKind; 5] = [SectionKind::Verse, SectionKind::Chorus, SectionKind::PreChorus, SectionKind::Bridge, SectionKind::Ending];

/// The parts of marker text, their lines as they were typed.
fn read_parts(words: &str) -> Vec<Section> {
    let mut sections = parse_lyrics(words);
    for line in sections.iter_mut().flat_map(|section| section.lines.iter_mut()) {
        if let Some(plain) = line.strip_prefix(LYRIC) {
            *line = plain.to_string();
        }
    }
    sections
}

/// Marker text in which only the parts' own names are markers.
fn write_words(sections: &[Section]) -> String {
    let mut sections = sections.to_vec();
    for line in sections.iter_mut().flat_map(|section| section.lines.iter_mut()) {
        if heading(line).is_some() {
            line.insert(0, LYRIC);
        }
    }
    write_lyrics(&sections)
}

/// The parts a card's words make. A line in brackets starts a part, and so does a bare "Chorus"
/// among several lines that came at once, as a pasted song has them; typed, it is a lyric. A
/// marker with nothing under it yet is left out until it has a line.
fn parts_of(tag: Tag, text: &str, pasted: bool) -> Vec<Section> {
    let mut body = Section::from_body(tag, text);
    let marks = |line: &str| heading(line).is_some() && (pasted || !line.starts_with(char::is_alphanumeric));
    while body.lines.last().is_some_and(|line| marks(line)) {
        body.lines.pop();
    }
    if !body.lines.iter().any(|line| marks(line)) {
        return if body.lines.is_empty() { Vec::new() } else { vec![body] };
    }
    for line in &mut body.lines {
        if heading(line).is_some() && !marks(line) {
            line.insert(0, LYRIC);
        }
    }
    read_parts(&write_lyrics(&[body]))
}

/// The card being written in.
pub struct PartEdit {
    /// The section's place among the written ones; for a fresh part, where it will go.
    pub index: usize,
    pub tag: Tag,
    pub text: TextEdit,
    /// Not in the words yet: a part just added, written on its first keystroke.
    pub fresh: bool,
    /// The song's words when this card last wrote them. Anything else that rewrites them (the
    /// proposed marks, Tidy, a language switch, Undo) leaves them different, and the card closes
    /// instead of writing back a stale part.
    pub source: String,
}

impl PartEdit {
    /// Whether the card still stands on the words as they are.
    pub fn current(&self, words: &str) -> bool {
        self.source == words
    }
}

/// The tag a new or retagged part of `kind` takes: the next free number.
fn next_tag(sections: &[Section], kind: SectionKind, skip: Option<usize>) -> Tag {
    let taken = sections.iter().enumerate().filter(|(at, section)| Some(*at) != skip && section.tag.kind == kind).map(|(_, section)| section.tag.number).max().unwrap_or(0);
    Tag::new(kind, taken.saturating_add(1))
}

impl App {
    /// The editor's song as written, part by part, in the language in the field.
    pub fn written_parts(&self) -> Vec<Section> {
        self.editor.as_ref().map(|editor| read_parts(&editor.lyrics.text)).unwrap_or_default()
    }

    fn write_parts(&mut self, sections: &[Section]) {
        if let Some(editor) = self.editor.as_mut() {
            editor.lyrics.replace_text(write_words(sections));
        }
        // Once a new song has words of its own, nothing more is offered for it.
        self.dismiss_suggestions();
    }

    /// Changes the sung order when the song has one of its own; without one the parts are sung as
    /// they are written, and there is nothing to keep in step.
    fn change_order(&mut self, change: impl FnOnce(&mut Vec<Tag>)) {
        let Some(editor) = self.editor.as_mut() else { return };
        let mut order = parse_order(&editor.order.text);
        if order.is_empty() {
            return;
        }
        let before = order.clone();
        change(&mut order);
        if order != before {
            editor.order.replace_text(write_order(&order));
        }
    }

    /// The written parts the song's own order never sings.
    pub fn unsung_parts(&self) -> Vec<Tag> {
        let order = self.editor.as_ref().map(|editor| parse_order(&editor.order.text)).unwrap_or_default();
        let mut unsung: Vec<Tag> = Vec::new();
        for section in self.written_parts() {
            if !order.is_empty() && !order.contains(&section.tag) && !unsung.contains(&section.tag) {
                unsung.push(section.tag);
            }
        }
        unsung
    }

    /// Opens a card for writing, with the caret after its last word.
    pub fn open_part(&mut self, index: usize) {
        let sections = self.written_parts();
        let Some(section) = sections.get(index) else { return };
        let mut text = TextEdit::new(section.body());
        text.focused = true;
        let end = text.text.len();
        text.set_selection(end, end);
        if let Some(editor) = self.editor.as_mut() {
            let source = editor.lyrics.text.clone();
            editor.part = Some(PartEdit { index, tag: section.tag, text, fresh: false, source });
            editor.part_menu = None;
        }
    }

    /// From the title to the words: the first part opens, or the first verse of a song with none.
    pub fn enter_words(&mut self) {
        if self.written_parts().is_empty() { self.add_part(SectionKind::Verse) } else { self.open_part(0) }
    }

    /// From the open part to the words of the one after it. False after the last.
    pub fn enter_next_part(&mut self) -> bool {
        let Some(at) = self.editor.as_ref().and_then(|editor| editor.part.as_ref()).map(|part| part.index + usize::from(!part.fresh)) else { return false };
        if at >= self.written_parts().len() {
            return false;
        }
        self.open_part(at);
        true
    }

    pub fn close_part(&mut self) {
        if let Some(editor) = self.editor.as_mut() {
            editor.part = None;
            editor.part_menu = None;
        }
    }

    /// The open card's words changed: the song is written again with that part replaced. A part
    /// emptied out leaves the words and waits as a fresh one; a part that grew another part
    /// splits the song, and the card closes on the new shape.
    pub fn part_changed(&mut self) {
        let Some(editor) = self.editor.as_mut() else { return };
        let Some(part) = editor.part.as_mut() else { return };
        if !part.current(&editor.lyrics.text) {
            editor.part = None;
            return;
        }
        let mut sections = read_parts(&editor.lyrics.text);
        let at = part.index.min(sections.len());
        let old = if part.fresh { at..at } else { at..(at + 1).min(sections.len()) };
        let had: usize = sections[old.clone()].iter().map(|section| section.lines.len()).sum();
        let typed = part.text.text.lines().filter(|line| !line.trim().is_empty()).count();
        let made = parts_of(part.tag, &part.text.text, typed > had + 1);
        if made.is_empty() && part.fresh {
            return;
        }
        let new = std::mem::replace(&mut part.fresh, made.is_empty());
        part.index = at;
        let (tag, tags) = (part.tag, made.iter().map(|section| section.tag).collect::<Vec<_>>());
        // A part sung again is one part: a word put right in one card is right in each.
        if let ([body], false, Some(own)) = (made.as_slice(), new, sections.get(at).map(|section| section.tag)) {
            sections.iter_mut().filter(|section| section.tag == own).for_each(|section| *section = Section { tag: own, ..body.clone() });
        }
        drop(sections.splice(old, made));
        self.write_parts(&sections);
        // A part that starts here is sung: after the part it grew out of, else at the end. One the
        // order already left out stays out.
        self.change_order(|order| {
            for made in tags.iter().filter(|made| new || **made != tag) {
                if !order.contains(made) {
                    let after = order.iter().rposition(|sung| *sung == tag).map_or(order.len(), |at| at + 1);
                    order.insert(after, *made);
                }
            }
        });
        if tags.len() > 1 || tags.first().is_some_and(|own| *own != tag) {
            self.close_part();
        }
        self.keep_part_source();
    }

    /// The open card stands on the words as this editor just wrote them.
    fn keep_part_source(&mut self) {
        if let Some(editor) = self.editor.as_mut() {
            let words = editor.lyrics.text.clone();
            if let Some(part) = editor.part.as_mut() {
                part.source = words;
            }
        }
    }

    /// A part's kind picked from its chip: a verse takes the next free number.
    pub fn retag_part(&mut self, index: usize, kind: SectionKind) {
        let fresh = self.editor.as_ref().and_then(|editor| editor.part.as_ref()).is_some_and(|part| part.fresh && part.index == index);
        let mut sections = self.written_parts();
        let tag = next_tag(&sections, kind, Some(index));
        if !fresh {
            let Some(section) = sections.get_mut(index) else { return };
            let old = std::mem::replace(&mut section.tag, tag);
            let last = !sections.iter().any(|section| section.tag == old);
            self.write_parts(&sections);
            // The part keeps its places in the order under its new name.
            self.change_order(|order| {
                if last {
                    order.iter_mut().filter(|sung| **sung == old).for_each(|sung| *sung = tag);
                } else if let Some(at) = order.iter().rposition(|sung| *sung == old) {
                    order.insert(at + 1, tag);
                }
            });
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.part_menu = None;
            if let Some(part) = editor.part.as_mut().filter(|part| part.index == index) {
                part.tag = tag;
            }
        }
        self.keep_part_source();
    }

    /// A new part of `kind` after the last one, opened for writing; the words gain it on the
    /// first keystroke.
    pub fn add_part(&mut self, kind: SectionKind) {
        let sections = self.written_parts();
        let tag = next_tag(&sections, kind, None);
        let mut text = TextEdit::default();
        text.focused = true;
        if let Some(editor) = self.editor.as_mut() {
            let source = editor.lyrics.text.clone();
            editor.part = Some(PartEdit { index: sections.len(), tag, text, fresh: true, source });
            editor.part_menu = None;
        }
    }

    /// Moves a part up or down among the written ones.
    pub fn move_part(&mut self, index: usize, by: isize) {
        let to = index as isize + by;
        if to >= 0 {
            self.move_part_to(index, to as usize);
        }
    }

    /// Moves the part at `from` to place `to` among the written ones.
    pub fn move_part_to(&mut self, from: usize, to: usize) {
        let mut sections = self.written_parts();
        if from >= sections.len() || to >= sections.len() || from == to {
            return;
        }
        let part = sections.remove(from);
        sections.insert(to, part);
        self.close_part();
        self.write_parts(&sections);
    }

    /// Splits a line too long for the screen in two at the space nearest its middle.
    pub fn split_line(&mut self, index: usize, line: usize) {
        let mut sections = self.written_parts();
        let Some(section) = sections.get_mut(index) else { return };
        let Some(words) = section.lines.get(line).cloned() else { return };
        let middle = words.len() / 2;
        let cut = words.char_indices().filter(|(_, c)| *c == ' ').map(|(at, _)| at).min_by_key(|at| at.abs_diff(middle));
        let Some(cut) = cut else { return };
        section.lines[line] = words[..cut].trim_end().to_string();
        section.lines.insert(line + 1, words[cut..].trim_start().to_string());
        // Slide breaks after the line move down with it.
        for at in section.breaks.iter_mut() {
            if *at > line {
                *at += 1;
            }
        }
        self.close_part();
        self.write_parts(&sections);
    }

    /// Takes a part out of the song; Undo in the toast puts the words back as they were.
    pub fn delete_part(&mut self, index: usize) {
        let mut sections = self.written_parts();
        if index >= sections.len() {
            return;
        }
        let before = self.editor.as_ref().map(|editor| editor.lyrics.text.clone()).unwrap_or_default();
        sections.remove(index);
        self.close_part();
        self.write_parts(&sections);
        self.say(t::PART_REMOVED(), Some(Undo::EditorWords(before)));
    }

    /// Runs what rewrites all the words, with Undo in the toast: no field on the screen holds them
    /// whole, so none can take it back.
    pub fn change_words(&mut self, change: fn(&mut App)) {
        let words = |app: &App| app.editor.as_ref().map(|editor| editor.lyrics.text.clone()).unwrap_or_default();
        let before = words(self);
        change(self);
        if words(self) != before {
            self.say(t::EDITOR_WORDS_CHANGED(), Some(Undo::EditorWords(before)));
        }
    }

    /// The words of the song in the editor as they were before a change to all of them.
    pub fn restore_editor_words(&mut self, words: String) {
        if let Some(editor) = self.editor.as_mut() {
            editor.part = None;
            editor.lyrics.replace_text(words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with(words: &str) -> App {
        let mut app = App::practice();
        app.edit_new_song(artosia_core::song::Song::default());
        if let Some(editor) = app.editor.as_mut() {
            editor.lyrics.replace_text(words.to_string());
        }
        app
    }

    fn words(app: &App) -> String {
        app.editor.as_ref().map(|editor| editor.lyrics.text.clone()).unwrap_or_default()
    }

    #[test]
    fn the_words_follow_the_title_and_the_next_part_follows_a_part() {
        let open = |app: &App| app.editor.as_ref().and_then(|editor| editor.part.as_ref()).map(|part| (part.index, part.tag, part.fresh, part.text.focused));
        let mut app = editor_with("");
        app.enter_words();
        assert_eq!(open(&app), Some((0, Tag::new(SectionKind::Verse, 1), true, true)), "a new song waits for its first verse");
        assert!(!app.enter_next_part(), "after the last part the key goes on to the buttons");
        let mut app = editor_with("[1]\nsatu\n[chorus]\ndua\n");
        app.enter_words();
        assert_eq!(open(&app).map(|part| (part.0, part.3)), Some((0, true)));
        assert!(app.enter_next_part());
        assert_eq!(open(&app).map(|part| (part.0, part.1.kind)), Some((1, SectionKind::Chorus)));
        assert!(!app.enter_next_part());
        assert_eq!(words(&app).lines().filter(|line| !line.trim().is_empty()).count(), 4, "nothing is written by walking");
    }

    #[test]
    fn writing_in_a_card_changes_only_its_part() {
        let mut app = editor_with("[1]\nFirst line\n[chorus]\nShine on\n");
        app.open_part(0);
        if let Some(part) = app.editor.as_mut().and_then(|editor| editor.part.as_mut()) {
            part.text.replace_text("New first line\n\nSecond slide".to_string());
        }
        app.part_changed();
        let parts = app.written_parts();
        assert_eq!(parts[0].lines, ["New first line", "Second slide"]);
        assert_eq!(parts[0].breaks, [1], "the empty line starts a slide");
        assert_eq!(parts[1].lines, ["Shine on"], "the chorus is untouched");
    }

    /// Types `text` into the open card a letter at a time, as a person does.
    fn typed(app: &mut App, text: &str) {
        for letter in text.chars() {
            let part = app.editor.as_mut().and_then(|editor| editor.part.as_mut()).expect("the card stays open");
            let so_far = format!("{}{letter}", part.text.text);
            part.text.replace_text(so_far);
            app.part_changed();
        }
    }

    fn order(app: &App) -> Vec<Tag> {
        parse_order(&app.editor.as_ref().expect("an editor").order.text)
    }

    fn with_order(words: &str, order: &str) -> App {
        let mut app = editor_with(words);
        app.editor.as_mut().expect("an editor").order.replace_text(order.to_string());
        app
    }

    #[test]
    fn a_line_that_starts_with_a_section_s_word_is_a_lyric_while_it_is_typed_and_after() {
        for line in ["Chorus of lanterns", "Bridge over the brook", "Chorus", "Verse 2", "Reff:"] {
            let mut app = editor_with("");
            app.add_part(SectionKind::Verse);
            typed(&mut app, line);
            assert_eq!(app.written_parts().len(), 1, "{line}");
            assert_eq!(app.written_parts()[0].lines, [line]);
            // Read again as it is saved, it is still one part with that line.
            app.close_part();
            assert_eq!(app.written_parts()[0].lines, [line]);
            app.open_part(0);
            assert_eq!(app.editor.as_ref().and_then(|editor| editor.part.as_ref()).map(|part| part.text.text.as_str()), Some(line), "the card shows no hidden mark");
        }
    }

    #[test]
    fn a_section_s_word_typed_inside_a_verse_leaves_the_parts_as_they_are() {
        let mut app = editor_with("[1]\nFirst line\n[chorus]\nShine on\n");
        app.open_part(0);
        typed(&mut app, "\nBridge of rope\nLast line");
        let parts = app.written_parts();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].lines, ["First line", "Bridge of rope", "Last line"]);
        assert_eq!(parts[1].lines, ["Shine on"]);
    }

    #[test]
    fn a_marker_in_brackets_starts_a_part_once_it_has_words() {
        let mut app = editor_with("[1]\nFirst line\n[2]\nSecond line\n");
        app.open_part(0);
        typed(&mut app, "\n[bridge]\n");
        assert_eq!(app.written_parts().len(), 2, "a marker alone waits in the card");
        typed(&mut app, "O");
        let parts = app.written_parts();
        assert_eq!(parts.iter().map(|part| part.lines[0].as_str()).collect::<Vec<_>>(), ["First line", "O", "Second line"]);
        assert_eq!(parts[1].tag.kind, SectionKind::Bridge);
        assert!(app.editor.as_ref().is_some_and(|editor| editor.part.is_none()), "the card closes on the new shape");
    }

    #[test]
    fn a_marker_typed_first_in_a_card_never_writes_over_the_next_part() {
        let mut app = editor_with("[1]\nFirst line\n[2]\nSecond line\n");
        app.open_part(0);
        app.editor.as_mut().and_then(|editor| editor.part.as_mut()).expect("a card").text.replace_text(String::new());
        app.part_changed();
        typed(&mut app, "[chorus]\nS");
        assert!(app.written_parts().iter().any(|part| part.lines == ["Second line"]), "{:?}", app.written_parts());
    }

    #[test]
    fn a_whole_song_pasted_into_a_card_falls_into_its_parts() {
        let mut app = editor_with("");
        app.add_part(SectionKind::Verse);
        app.editor.as_mut().and_then(|editor| editor.part.as_mut()).expect("a card").text.replace_text("Verse 1\nOne lantern\nTwo lanterns\n\nChorus\nShine on".to_string());
        app.part_changed();
        let parts = app.written_parts();
        assert_eq!(parts.iter().map(|part| part.tag.kind).collect::<Vec<_>>(), [SectionKind::Verse, SectionKind::Chorus]);
        assert_eq!(parts[1].lines, ["Shine on"]);
    }

    #[test]
    fn a_part_keeps_its_places_in_the_order_under_its_new_kind() {
        let mut app = with_order("[1]\nOne\n[chorus]\nShine\n", "V1 C V1");
        app.retag_part(0, SectionKind::Bridge);
        let kinds: Vec<SectionKind> = order(&app).iter().map(|tag| tag.kind).collect();
        assert_eq!(kinds, [SectionKind::Bridge, SectionKind::Chorus, SectionKind::Bridge]);
        assert!(app.unsung_parts().is_empty());
        assert_eq!(app.editor_song().expect("a song").arranged().len(), 3, "every singing still has its words");
    }

    #[test]
    fn a_new_part_joins_an_order_of_its_own_and_a_song_without_one_stays_without() {
        let mut app = with_order("[1]\nOne\n[chorus]\nShine\n", "V1 C");
        app.add_part(SectionKind::Verse);
        typed(&mut app, "Two");
        assert_eq!(order(&app), [Tag::new(SectionKind::Verse, 1), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Verse, 2)]);
        let mut plain = editor_with("[1]\nOne\n");
        plain.add_part(SectionKind::Verse);
        typed(&mut plain, "Two");
        assert!(order(&plain).is_empty());
    }

    #[test]
    fn tidying_the_words_can_be_taken_back() {
        let mut app = editor_with("[1]\nC G Am F\nOne lantern\n");
        let before = words(&app);
        app.change_words(App::tidy_editor);
        assert!(!words(&app).contains("Am"), "the chord line is gone");
        app.undo();
        assert_eq!(words(&app), before);
    }

    #[test]
    fn a_part_the_order_leaves_out_is_named() {
        let app = with_order("[1]\nOne\n[2]\nTwo\n[chorus]\nShine\n", "V1 C");
        assert_eq!(app.unsung_parts(), [Tag::new(SectionKind::Verse, 2)]);
    }

    #[test]
    fn a_word_put_right_in_a_chorus_is_right_each_time_it_is_written() {
        let mut app = editor_with("[chorus]\nShine onn\n[1]\nA verse\n[chorus]\nShine onn\n");
        app.open_part(0);
        if let Some(part) = app.editor.as_mut().and_then(|editor| editor.part.as_mut()) {
            part.text.replace_text("Shine on".to_string());
        }
        app.part_changed();
        let parts = app.written_parts();
        assert_eq!(parts.iter().map(|part| part.tag.short()).collect::<Vec<_>>(), ["C", "V1", "C"]);
        assert_eq!((parts[0].lines[0].as_str(), parts[2].lines[0].as_str()), ("Shine on", "Shine on"));
    }

    #[test]
    fn a_new_part_is_written_on_its_first_word_and_takes_the_next_number() {
        let mut app = editor_with("[1]\nFirst line\n");
        app.add_part(SectionKind::Verse);
        assert_eq!(app.written_parts().len(), 1, "nothing is written before a word");
        if let Some(part) = app.editor.as_mut().and_then(|editor| editor.part.as_mut()) {
            assert_eq!(part.tag, Tag::new(SectionKind::Verse, 2));
            part.text.replace_text("A second verse".to_string());
        }
        app.part_changed();
        assert_eq!(app.written_parts().len(), 2);
        assert!(words(&app).contains("A second verse"));
    }

    #[test]
    fn a_long_line_splits_at_the_space_nearest_its_middle_and_keeps_its_slide_breaks() {
        let mut app = editor_with("[1]\nOne two three four five six\n\nNext slide\n");
        app.split_line(0, 0);
        let part = &app.written_parts()[0];
        assert_eq!(part.lines, ["One two three", "four five six", "Next slide"]);
        assert_eq!(part.breaks, [2], "the slide break moved down with the line");
    }

    #[test]
    fn a_kind_is_picked_and_a_removed_part_comes_back_with_undo() {
        let mut app = editor_with("[1]\nOne\n[2]\nTwo\n");
        app.retag_part(1, SectionKind::Chorus);
        assert_eq!(app.written_parts()[1].tag.kind, SectionKind::Chorus);
        app.move_part(1, -1);
        assert_eq!(app.written_parts()[0].tag.kind, SectionKind::Chorus);
        let before = words(&app);
        app.delete_part(0);
        assert_eq!(app.written_parts().len(), 1);
        app.undo();
        assert_eq!(words(&app), before);
    }
}
