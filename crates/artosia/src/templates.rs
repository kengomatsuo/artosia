//! What an announcement can be, the card a press in the gallery adds, and a style given to them all.

use artosia_core::deck::{Announcement, NoticeStyle, Template};
use artosia_core::window::{self, Range};

use crate::state::App;
use crate::strings as t;

/// Whom a card's style is given to besides itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Every,
    /// Every card, and the plan's own look, so a card made later follows.
    Plan,
}

/// The name of a template, as its row and its tile print it.
pub fn name(template: Template) -> &'static str {
    match template {
        Template::Schedule => t::TPL_SCHEDULE(),
        Template::Birthdays => t::TPL_BIRTHDAYS(),
        Template::Offerings => t::TPL_OFFERINGS(),
        Template::Transfer => t::TPL_TRANSFER(),
        Template::Passage => t::TPL_PASSAGE(),
        Template::Plain => t::TPL_PLAIN(),
    }
}

/// Whether a card's title is one Artosia wrote, for any kind: the names kinds have now, and the ready-made
/// titles cards started with before.
pub fn is_ready_title(title: &str) -> bool {
    let title = title.trim();
    Template::ALL.into_iter().any(|template| name(template) == title) || t::ANNOUNCEMENT_TEMPLATES().iter().any(|(ready, _)| *ready == title)
}

impl App {
    /// The style and colours a new card starts in: the church's own when its cards agree on one, else
    /// the style every new card has had (owner's pick).
    fn house_style(&self) -> (Option<NoticeStyle>, String) {
        let first = self.announcements.first().map(|card| (card.style, card.colourway.clone()));
        match first {
            Some((Some(style), colourway)) if self.announcements.iter().all(|card| card.style == Some(style) && card.colourway == colourway) => (Some(style), colourway),
            _ => (Announcement::new().style, String::new()),
        }
    }

    /// A card of `template` as the gallery draws it and as a press on it adds it.
    pub fn new_card(&self, template: Template) -> Announcement {
        let (title, body) = match template {
            // Typed words need a first line to replace.
            Template::Plain => t::ANNOUNCEMENT_TEMPLATES()[0],
            other => (name(other), ""),
        };
        // A month of birthdays: the list a church keeps is longer than a week's.
        let window = if template == Template::Birthdays { window::Window { range: Range::Month(0), highlight: None } } else { window::Window::default() };
        let passage = if template == Template::Passage { self.example_passage("23:1") } else { String::new() };
        let (style, colourway) = self.house_style();
        Announcement { title: title.into(), body: body.into(), fill: template.fill(), passage, style, colourway, window, seconds: if template == Template::Plain { 10 } else { 12 }, ..Announcement::default() }
    }

    /// Adds a card of `template` after the others and opens it. Typed words open with the caret in
    /// their first line, and are not kept until they are the person's own.
    pub fn add_card(&mut self, template: Template) {
        self.gallery = false;
        if template == Template::Plain {
            self.new_notice("", "");
            return;
        }
        self.settle_notice();
        let card = self.new_card(template);
        if let Ok(id) = self.apply_card(card) {
            self.edit_announcements();
            self.pick_notice(id);
            self.notice_part = crate::state::NoticePart::Content;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Tab;

    #[test]
    fn a_new_card_is_serif_italic_until_the_church_s_cards_agree_on_a_style() {
        let mut app = App::practice();
        assert_eq!(App::notices_for(None).style, Some(NoticeStyle::SerifItalic), "the editor's blank card");
        let own = |style: Option<NoticeStyle>| Announcement { title: "Picnic".into(), seconds: 10, style, ..Announcement::default() };
        // By hand or by import a card is made by `Announcement::new`; one that says its style, or has none, keeps that.
        for (given, kept) in [(Announcement { title: "Picnic".into(), seconds: 10, ..Announcement::new() }, Some(NoticeStyle::SerifItalic)), (own(Some(NoticeStyle::Band)), Some(NoticeStyle::Band)), (own(None), None)] {
            let id = app.apply_card(given).unwrap_or_default();
            assert_eq!(app.announcements.iter().find(|card| card.id == id).map(|card| card.style), Some(kept));
        }
        assert_eq!(app.new_card(Template::Schedule).style, Some(NoticeStyle::SerifItalic));
        for card in &mut app.announcements {
            (card.style, card.colourway) = (Some(NoticeStyle::Neon), "second".into());
        }
        let next = app.new_card(Template::Schedule);
        assert_eq!((next.style, next.colourway.as_str()), (Some(NoticeStyle::Neon), "second"));
    }

    #[test]
    fn a_press_in_the_gallery_adds_a_card_and_opens_it() {
        let mut app = App::practice();
        let before = app.announcements.len();
        app.gallery = true;
        app.add_card(Template::Schedule);
        assert!(!app.gallery && app.announcements.len() == before + 1);
        let card = app.announcements.last().cloned().unwrap_or_default();
        assert_eq!(card.fill, artosia_core::deck::Fill::Schedule);
        assert_eq!((app.tab, app.notices.as_ref().map(|form| form.id)), (Tab::Notices, Some(card.id)));
        // It reads the calendar, so the practice week gives it a slide.
        assert!(!app.card_slides(&card).is_empty());
        // Typed words are a card once they are changed.
        app.add_card(Template::Plain);
        assert_eq!(app.announcements.len(), before + 1);
        assert!(app.notices.as_ref().is_some_and(|form| form.id == 0 && form.slide.editing));
    }

    #[test]
    fn a_card_that_said_this_week_no_longer_does_once_it_reads_other_days() {
        use artosia_core::window::Range;
        let mut app = App::practice();
        let mut open = |title: &str| {
            let id = app.apply_card(Announcement { title: title.into(), fill: Template::Schedule.fill(), seconds: 12, ..Announcement::default() }).unwrap_or_default();
            app.pick_notice(id);
            app.set_notice_range(Range::Week(1));
            app.announcements.iter().find(|card| card.id == id).map(|card| card.title.clone()).unwrap_or_default()
        };
        assert_eq!(open("This week"), name(Template::Schedule));
        assert_eq!(open("Our gatherings"), "Our gatherings", "a person's own title is theirs");
        assert_eq!(open(""), "");
    }

    #[test]
    fn what_a_card_reads_is_changed_on_the_card_and_taken_back() {
        use artosia_core::deck::Fill;
        let mut app = App::practice();
        let id = app.apply_card(Announcement { title: "Picnic".into(), body: "Bring a plate".into(), seconds: 10, ..Announcement::new() }).unwrap_or_default();
        app.pick_notice(id);
        let card = |app: &App| app.announcements.iter().find(|card| card.id == id).cloned().unwrap_or_default();
        app.set_notice_kind(Template::Schedule);
        assert_eq!((card(&app).fill, card(&app).title.as_str()), (Fill::Schedule, "Picnic"));
        assert!(app.card_slides(&card(&app)).iter().all(|slide| !slide.text.contains("plate")), "it reads the calendar and nothing typed");
        app.set_notice_kind(Template::Plain);
        assert_eq!((card(&app).fill, card(&app).body.as_str()), (Fill::Nothing, "Bring a plate"), "the typed words waited");
        app.notice_undo();
        assert_eq!(card(&app).fill, Fill::Schedule);
        // A title Artosia wrote names the new kind, for each kind there is.
        app.add_card(Template::Offerings);
        let id = app.notices.as_ref().map(|form| form.id).unwrap_or_default();
        for template in Template::ALL {
            app.set_notice_kind(template);
            let card = app.announcements.iter().find(|card| card.id == id).cloned().unwrap_or_default();
            // Typed words keep the title there was: a kind's name is no title for them.
            let title = if template == Template::Plain { name(Template::Passage) } else { name(template) };
            assert_eq!((card.fill, card.title.as_str()), (template.fill(), title));
        }
    }

    #[test]
    fn following_the_church_year_recolours_the_projected_cards_and_not_the_saved_card_or_a_tile() {
        let mut app = App::practice();
        let card = Announcement { title: "Welcome".into(), body: "Hello".into(), style: Some(NoticeStyle::Greige), colourway: "moss".into(), ..Announcement::default() };
        let first_advent = artosia_core::calendar::Date { year: 2026, month: 11, day: 29 };
        app.pinned_now = Some(first_advent.days() as f64 * 86400.0 + 43200.0);
        app.now = app.pinned_now.unwrap();
        app.announcements = vec![card.clone()];
        assert_eq!(app.announcements_deck().slides[0].colourway, "moss");
        app.settings.follow_church_year = true;
        assert_eq!(app.announcements_deck().slides[0].colourway, "adven");
        // The tile and the editor's preview keep the colourway the card was saved with.
        assert_eq!(app.card_slides(&card)[0].colourway, "moss");
        assert_eq!(app.announcements[0].colourway, "moss");
        // A day with no tagged colourway in the family leaves the card as saved.
        let ordinary = artosia_core::calendar::Date { year: 2026, month: 11, day: 1 };
        app.pinned_now = Some(ordinary.days() as f64 * 86400.0 + 43200.0);
        app.now = app.pinned_now.unwrap();
        assert_eq!(app.announcements_deck().slides[0].colourway, "moss");
    }

    #[test]
    fn the_gallery_and_the_styles_build_their_slides_well_inside_a_frame() {
        let app = App::practice();
        let styles = |card: &Announcement| NoticeStyle::ALL.iter().map(|style| Announcement { style: Some(*style), ..card.clone() }).collect::<Vec<_>>();
        let mut cards: Vec<Announcement> = Template::ALL.into_iter().map(|template| app.new_card(template)).collect();
        cards.extend(styles(&app.new_card(Template::Schedule)));
        // One pass first: a face is read from its file the first time a slide measures with it, once per run.
        for card in &cards {
            let _ = app.card_slides(card);
        }
        // The fastest of five batches: other tests share the cores, and their load is not this work's cost.
        let each = (0..5)
            .map(|_| {
                let started = std::time::Instant::now();
                for card in cards.iter().cycle().take(cards.len() * 20) {
                    let _ = app.card_slides(card);
                }
                started.elapsed().as_secs_f64() * 1000.0 / 20.0
            })
            .fold(f64::MAX, f64::min);
        println!("{} tiles: {each:.3} ms per frame", cards.len());
        // A frame is the program people run; the build without optimising beside other tests gets more.
        assert!(each < if cfg!(debug_assertions) { 48.0 } else { 16.0 }, "{each} ms");
    }
}
