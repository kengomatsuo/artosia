//! The announcements page: every card down the left as the slide it is, the open one large in the middle,
//! and beside it the panel that changes it, as Pitch, Canva and PowerPoint lay a deck out.

use artosia_core::calendar::Date;
use artosia_core::deck::{Announcement, Fill, PassageState, Template, passage_state};
use artosia_core::window::{Range, Window};
use artosia_slides::look::rgb;
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, ScrollBar, SegmentedControl};

use crate::calendar::date_words;
use crate::edit_slide::{Field, Stage};
use crate::state::{App, Edge, NoticePart, Notices};
use crate::strings as t;
use crate::theme::{self, icons, space, type_};
use crate::ui::calendar;
use crate::ui::gallery::{self, empty_note, glyph, read_line};
use crate::ui::slide_edit;
use crate::ui::widgets::{btn, enter_key, section_label};

/// The width of the strip of slides, and of one slide in it.
const STRIP: f32 = 196.0;
const THUMB: f32 = STRIP - 2.0 * space::S3 - 20.0;
/// The width of the panel beside the slide.
const PANEL: f32 = 344.0;
/// The room inside it.
pub(super) const INSIDE: f32 = PANEL - 2.0 * space::S4;
/// The height of the page's head.
const HEAD: f32 = 60.0;
const STAGE_HEAD: f32 = 86.0;
/// How long an announcement may stay up, in seconds.
const SECONDS: [u32; 6] = [5, 8, 10, 15, 20, 30];

pub(super) fn escape_closes(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // From any field, Ctrl and an arrow goes to the card before or after, as Ctrl moves the
    // highlight in Preview. A keys-only tester could edit only the first card.
    if (ev.mods.ctrl || ev.mods.cmd) && matches!(ev.key, Key::Up | Key::Down) {
        s.step_notice(if ev.key == Key::Up { -1 } else { 1 });
        return true;
    }
    if !matches!(ev.key, Key::Escape) {
        return false;
    }
    s.close_announcements();
    tx.blur();
    true
}

/// The form field a text input writes to; the spare edit once the editor has closed under it.
pub(super) fn edit_of(s: &mut App, pick: fn(&mut Notices) -> &mut rune::TextEdit) -> &mut rune::TextEdit {
    match s.notices.as_mut() {
        Some(form) => pick(form),
        None => &mut s.spare_edit,
    }
}

/// A card's name in the list: its title, or its first line, or Picture for a card that is a
/// picture alone (a slide of only a picture imported from PowerPoint had no name at all). The
/// card in the form reads what is being typed, so the list never shows an old name beside the new one.
fn shown_title(item: &artosia_core::deck::Announcement, form: Option<&Notices>) -> String {
    let (title, body) = match form {
        Some(form) => (form.title.text.as_str(), form.body.text.as_str()),
        None => (item.title.as_str(), item.body.as_str()),
    };
    let first = if title.trim().is_empty() { body.lines().next().unwrap_or_default().trim() } else { title.trim() };
    if first.is_empty() && !item.image.is_empty() { t::ANNOUNCEMENT_PICTURE().to_string() } else { first.to_string() }
}

/// The cards as their slides, in the order they are shown: one Tab stop, where the arrows open a card,
/// Alt and an arrow moves it, and the pointer carries it (GESTURES1).
fn strip(s: &App, k: &Kit, form: &Notices) -> El {
    let count = s.announcements.len();
    let mut rows = col().key("notice-rows").role("list").label(t::CMD_ANNOUNCEMENTS()).w_full().gap(space::S2).focus_group().focus_follows();
    let heights = crate::ui::widgets::row_heights(s.announcements.iter().map(|item| format!("notice-{}", item.id)), 124.0);
    // Under each slide its name and the button that puts it before the room: one press, whichever card is open.
    let slide = |at: usize, card: &Announcement, picked: bool, name: String| {
        let id = card.id;
        let show = (id != 0).then(|| {
            btn(t::BTN_SHOW_NOW()).icon(&icons::PLAY).icon_only().ghost().small().build(k, move |s, tx| {
                if s.notices.as_ref().is_some_and(|form| form.id == id) { s.show_form_notice_now() } else { s.show_notice_now(id) }
                tx.blur();
            }).key(format!("notice-show-{id}"))
        });
        let mut frame = el().size(THUMB, s.slide_height(THUMB)).child(gallery::slide_or_note(s, k, card, THUMB));
        if picked {
            frame = frame.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).border(3.0, theme::accent()).a11y_hidden());
        }
        let ink = if picked { k.c.text_base } else { k.c.text_muted };
        row()
            .w_full()
            .gap(space::S1)
            .items_start()
            .child(text((at + 1).to_string()).font(type_::SMALL_STRONG.features("'tnum' 1")).color(ink).w(16.0))
            .child(col().gap(3.0).child(frame).child(row().w(THUMB).center_y().child(text(name).font(if picked { type_::SMALL_STRONG } else { type_::SMALL }).color(ink).truncate().grow(1.0).min_w(0.0)).children(show)))
    };
    let draft = s.notice_draft();
    for (at, item) in s.announcements.iter().enumerate() {
        let id = item.id;
        let picked = form.id == id;
        // The open card is drawn as it is being written, never as it was stored.
        let card = draft.as_ref().filter(|_| picked).unwrap_or(item);
        let mut line = col()
            .key(format!("notice-{id}"))
            .role("listitem")
            .label(shown_title(item, None))
            .w_full()
            .gap(space::S1)
            .py(space::S1)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_selected(picked)
            .on_key(move |s: &mut App, ev: &rune::KeyEvent, _: &mut Tx| match &ev.key {
                rune::Key::Up if ev.mods.alt => {
                    s.move_notice(id, -1);
                    true
                }
                rune::Key::Down if ev.mods.alt => {
                    s.move_notice(id, 1);
                    true
                }
                rune::Key::Delete => {
                    s.delete_announcement(id);
                    true
                }
                _ => false,
            })
            .child(slide(at, card, picked, shown_title(item, picked.then_some(form))));
        if picked {
            let tool = |label: &'static str, glyph: &'static rune::Icon, off: bool, press: fn(&mut App, i64)| btn(label).icon(glyph).icon_only().ghost().small().disabled(off).build(k, move |s, _| press(s, id));
            line = line.child(
                row()
                    .pl(20.0)
                    .gap(2.0)
                    .child(tool(t::PLAN_MOVE_UP(), &icons::ARROW_UP, at == 0, |s, id| s.move_notice(id, -1)))
                    .child(tool(t::PLAN_MOVE_DOWN(), &icons::ARROW_DOWN, at + 1 >= count, |s, id| s.move_notice(id, 1)))
                    .child(tool(t::BTN_DUPLICATE(), &icons::COPY, false, App::duplicate_notice))
                    .child(tool(t::BTN_DELETE(), &icons::TRASH, false, App::delete_announcement)),
            );
        }
        rows = rows.child(crate::ui::widgets::sortable(s, line.on_press(move |s: &mut App| s.pick_notice(id)), crate::state::Sorted::Notices, at, &heights, space::S2));
    }
    // A card not saved yet stands after the last one.
    if let Some(card) = draft.as_ref().filter(|_| form.id == 0) {
        rows = rows.child(col().key("notice-new").role("listitem").label(shown_title(card, Some(form))).w_full().py(space::S1).child(slide(count, card, true, shown_title(card, Some(form)))));
    } else if count == 0 {
        rows = rows.child(crate::ui::widgets::wrapped(t::ANNOUNCEMENTS_EMPTY()).font(type_::BODY).color(k.c.text_muted).wrap());
    }
    let add = row()
        .w_full()
        .h(HEAD)
        .px(space::S3)
        .gap(space::S1)
        .center_y()
        .child(btn(t::BTN_ADD()).icon(&icons::PLUS).primary().hint("Ctrl N").focusable().grow().build(k, |s, _| s.gallery = true).key("notice-add"))
        .child(crate::ui::tour::help_mark(s, k, crate::guide::lessons::Feature::Notices));
    let scrolled = col().key("notice-list").w_full().grow(1.0).min_h(0.0).px(space::S3).pb(space::S4).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(theme::size::FADE).child(rows).scroll_bar(k);
    col().key("notice-strip-pane").w(STRIP).h_full().min_h(0.0).fill(theme::surf().side).child(add).child(scrolled)
}

/// What the card shows: words a person types, or what the calendar, the members, the offerings or the
/// Bible holds. The kinds are the gallery's, so a card is changed where it once had to be made again.
fn kinds(k: &Kit, form: &Notices) -> El {
    let names = Template::ALL.map(crate::templates::name);
    let on = Template::ALL.iter().position(|template| *template == form.fill.template());
    col().w_full().gap(space::S1).child(section_label(k, t::NOTICE_KIND())).child(choice_chips(k, "notice-kind", t::NOTICE_KIND(), &names, on, 24.0, |s, at| s.set_notice_kind(Template::ALL[at.min(Template::ALL.len() - 1)])))
}

/// The calendars a schedule card reads, as chips in the calendars' own colours.
pub(super) fn calendar_chips(s: &App, k: &Kit, form: &Notices) -> El {
    let mut chips = row().key("notice-calendars").role("group").label(t::NOTICE_CALENDARS()).w_full().gap(space::S1).flex_wrap();
    for calendar in &s.calendars {
        let id = calendar.id;
        let on = form.calendars.is_empty() || form.calendars.contains(&id);
        let colour = rgb(calendar.colour);
        let chip = row()
            .key(format!("notice-calendar-{id}"))
            .role("checkbox")
            .label(calendar.name.clone())
            .checked(on)
            .h(24.0)
            .px(space::S2)
            .gap(6.0)
            .center_y()
            .radius(k.radius.md)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .on_key(enter_key);
        let chip = if on {
            chip.fill(colour).child(icon(&icons::CHECK, 12.0).color(theme::on(colour)).a11y_hidden()).child(text(calendar.name.clone()).font(type_::SMALL_STRONG).color(theme::on(colour)).a11y_hidden())
        } else {
            chip.fill(k.c.layer_03).child(crate::ui::calendar::dot(calendar.colour, 10.0)).child(text(calendar.name.clone()).font(type_::SMALL).color(k.c.text_base).a11y_hidden())
        };
        chips = chips.child(chip.on_press(move |s: &mut App| s.toggle_notice_calendar(id)));
    }
    col().w_full().gap(space::S1).child(section_label(k, t::NOTICE_CALENDARS())).child(chips)
}

/// The quick ranges of a window, in the order of their chips; Custom is the chip after them.
const QUICK: [Range; 7] = [Range::Coming(7), Range::Coming(30), Range::Coming(90), Range::Week(0), Range::Week(1), Range::Month(0), Range::Month(1)];
/// What can stand out, in the order of its chips; Custom is the chip after them.
const HIGHLIGHTS: [Option<Range>; 4] = [None, Some(Range::Past(7)), Some(Range::Coming(7)), Some(Range::Coming(1))];

/// The Custom chip's range: its dates are the days the card reads now, which the action puts in.
const CUSTOM: Range = Range::Custom(Date { year: 1970, month: 1, day: 1 }, Date { year: 1970, month: 1, day: 1 });

/// A row of choices that wraps, one lit: the chip's key is `{key}-{place}`.
fn choice_chips(k: &Kit, key: &str, label: &str, names: &[&str], on: Option<usize>, height: f32, press: fn(&mut App, usize)) -> El {
    let mut chips = row().key(key.to_string()).role("radiogroup").label(label.to_string()).w_full().gap(space::S1).flex_wrap().focus_group();
    for (at, name) in names.iter().enumerate() {
        let lit = on == Some(at);
        let chip = row()
            .key(format!("{key}-{at}"))
            .role("radio")
            .label(name.to_string())
            .checked(lit)
            .h(height)
            .px(space::S3)
            .center()
            .radius(k.radius.md)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .on_key(enter_key);
        let chip = if lit {
            chip.fill(theme::accent()).child(text(name.to_string()).font(type_::BODY_STRONG).color(theme::on_accent()).a11y_hidden())
        } else {
            chip.fill(k.c.layer_03).hover(k.c.hover).child(text(name.to_string()).font(type_::BODY).color(k.c.text_base).a11y_hidden())
        };
        chips = chips.child(chip.on_press(move |s: &mut App| press(s, at)));
    }
    chips
}

/// The two dates of a custom range or highlight, as pickers, with the month under the open one.
fn date_pickers(s: &App, k: &Kit, form: &Notices, edges: (Edge, Edge), dates: (Date, Date), within: (Date, Date)) -> El {
    let key = |edge: Edge| match edge {
        Edge::RangeFrom => "notice-range-from",
        Edge::RangeTo => "notice-range-to",
        Edge::HighlightFrom => "notice-highlight-from",
        Edge::HighlightTo => "notice-highlight-to",
    };
    let one = |edge: Edge, name: &str, date: Date| {
        let open = form.pick.is_some_and(|(at, _)| at == edge);
        calendar::field(k, name, calendar::picker(k, key(edge), name, None, date_words(date), open).w(PICKER).on_press(move |s: &mut App| s.notice_open_pick(edge)))
    };
    let mut both = col().w_full().gap(space::S2).child(row().w_full().gap(space::S2).child(one(edges.0, t::NOTICE_FROM(), dates.0)).child(one(edges.1, t::NOTICE_TO(), dates.1)));
    if let Some((edge, shown)) = form.pick.filter(|(edge, _)| *edge == edges.0 || *edge == edges.1) {
        let sf = theme::surf();
        let chosen = if edge == edges.0 { dates.0 } else { dates.1 };
        let grid = calendar::month_grid(s, k, "notice", shown, move |date| date == chosen, move |date| date >= within.0 && date <= within.1, |_| true, |s, by| s.notice_pick_month(by), |s, date| s.notice_pick_date(date), el());
        both = both.child(col().key("notice-picker").w(2.0 * PICKER + space::S2).padding(space::S3).radius(k.radius.md).fill(sf.raised).border(1.0, sf.edge).child(grid));
    }
    both
}

/// The days a schedule or birthday card reads: the quick ranges, two dates for a custom one, and for
/// birthdays what stands out, with the dates they come to and a word when a choice was cut to fit.
pub(super) fn window_panel(s: &App, k: &Kit, form: &Notices, window: Window, birthdays: bool) -> El {
    let shown = s.today().shown(&window);
    let range = form.window.range;
    let names = [t::NOTICE_WEEKLY(), t::NOTICE_MONTHLY(), t::NOTICE_QUARTERLY(), t::NOTICE_WEEK(), t::NOTICE_NEXT_WEEK(), t::NOTICE_MONTH(), t::NOTICE_NEXT_MONTH(), t::NOTICE_CUSTOM()];
    let place = QUICK.iter().position(|quick| *quick == range).or(matches!(range, Range::Custom(..)).then_some(QUICK.len()));
    let covers = if shown.from.day == 1 && shown.from.plus_months(1).plus_days(-1) == shown.to {
        t::birthdays_cover_month(shown.from.month)
    } else {
        t::birthdays_cover_week((shown.from.month, shown.from.day), (shown.to.month, shown.to.day))
    };
    // The days the card covers are said on the label's own line, as the mock sets them.
    let label = row().key("notice-covers").w_full().gap(space::S2).center_y().child(section_label(k, t::NOTICE_WINDOW())).child(spacer()).child(text(covers).font(type_::SMALL).color(k.c.text_muted));
    let mut panel = col().key("notice-window").w_full().gap(space::S1).child(label).child(choice_chips(
        k,
        "notice-range",
        t::NOTICE_WINDOW(),
        &names,
        place,
        24.0,
        |s, at| s.set_notice_range(QUICK.get(at).copied().unwrap_or(CUSTOM)),
    ));
    if let Range::Custom(..) = range {
        panel = panel.child(date_pickers(s, k, form, (Edge::RangeFrom, Edge::RangeTo), (shown.from, shown.to), (shown.from, shown.to)));
    }
    if birthdays {
        let marks = [t::NOTICE_HL_NONE(), t::NOTICE_HL_PAST(), t::NOTICE_HL_COMING(), t::NOTICE_HL_TODAY(), t::NOTICE_CUSTOM()];
        let lit = HIGHLIGHTS.iter().position(|own| *own == form.window.highlight).or(matches!(form.window.highlight, Some(Range::Custom(..))).then_some(HIGHLIGHTS.len()));
        panel = panel.child(el().h(space::S1)).child(section_label(k, t::NOTICE_HIGHLIGHT())).child(choice_chips(k, "notice-highlight", t::NOTICE_HIGHLIGHT(), &marks, lit, 24.0, |s, at| {
            s.set_notice_highlight(HIGHLIGHTS.get(at).copied().unwrap_or(Some(CUSTOM)))
        }));
        if let Some(Range::Custom(a, b)) = form.window.highlight {
            panel = panel.child(date_pickers(s, k, form, (Edge::HighlightFrom, Edge::HighlightTo), (a.min(b), a.max(b)), shown.highlight.unwrap_or((a.min(b), a.max(b)))));
        }
    }
    if shown.clamped {
        panel = panel.child(crate::ui::widgets::wrapped(t::NOTICE_CUT()).font(type_::SMALL).color(theme::warn_ink()).wrap());
    }
    panel
}

/// The passage of a card is picked from the books, chapters and verses, never typed.
pub(super) fn passage_field(s: &App, k: &Kit, form: &Notices) -> El {
    let draft = s.notice_draft();
    let bible = s.bible().map(|bible| &**bible);
    let state = draft.as_ref().map(|draft| passage_state(draft, bible)).unwrap_or(PassageState::NotAPassage);
    let chosen = form.passage.text.trim().to_string();
    let words = if chosen.is_empty() { t::START_BIBLE_DETAIL().to_string() } else { chosen };
    let mut field = col().w_full().gap(space::S1).child(section_label(k, t::ANNOUNCEMENT_PASSAGE())).child(btn(words).icon(&icons::BOOK).focusable().build(k, |s, _| s.pick_notice_passage()).key("notice-passage"));
    // Without words the card says why, and the Bibles dialog is one press away.
    let problem = match state {
        PassageState::NoBible if !s.bible_is_loading() => Some(t::PASSAGE_NO_BIBLE()),
        PassageState::Unreadable if !form.passage.text.trim().is_empty() => Some(t::PASSAGE_UNREADABLE()),
        _ => None,
    };
    if let Some(problem) = problem {
        field = field.child(
            row()
                .w_full()
                .gap(space::S2)
                .center_y()
                .child(crate::ui::widgets::wrapped(problem).font(type_::SMALL).color(k.c.text_muted).wrap().grow(1.0))
                .child(btn(t::BIBLES_MORE()).small().focusable().build(k, |s, _| s.open_bibles())),
        );
    }
    field
}

/// The picture rows of a card: its picture, a second one once it has the first, and the QRIS of a transfer.
pub(super) fn picture_rows(k: &Kit, form: &Notices) -> Vec<El> {
    let file_of = |path: &str| std::path::Path::new(path).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    let line = |label: &str, path: &str, choose: fn(&mut App), remove: fn(&mut App)| {
        let mut line = row()
            .w_full()
            .h(36.0)
            .gap(space::S2)
            .center_y()
            .child(text(label.to_string()).font(type_::BODY).color(k.c.text_base))
            .child(text(file_of(path)).font(type_::SMALL).color(k.c.text_muted).truncate().grow(1.0))
            .child(btn(t::LOOK_CHOOSE_LOGO()).icon(&icons::IMAGE).small().focusable().build(k, move |s, _| choose(s)));
        if !path.is_empty() {
            line = line.child(btn(t::BTN_REMOVE_PICTURE()).small().ghost().focusable().build(k, move |s, _| remove(s)));
        }
        line
    };
    let mut rows = vec![line(t::ANNOUNCEMENT_PICTURE(), &form.image, |s| s.want_notice_image = true, |s| s.set_notice_image(None))];
    if !form.image.is_empty() {
        rows.push(line(t::ANNOUNCEMENT_PICTURE2(), &form.image2, |s| s.want_notice_image2 = true, |s| s.set_notice_image2(None)));
    }
    if form.fill == Fill::Transfer {
        rows.push(line(t::ANNOUNCEMENT_QRIS(), &form.qris, |s| s.want_notice_qris = true, |s| s.set_notice_qris(None)));
    }
    rows
}

/// What the card's window holds today, in a grey line: the last date of the offerings, the
/// account's bank, or the ask for a list of birthdays; the days a card reads are in its window panel.
pub(super) fn holds(s: &App, k: &Kit, draft: Option<&artosia_core::deck::Announcement>) -> Option<El> {
    let draft = draft?;
    let note = |words: String| Some(col().key("notice-holds").w_full().child(text(words).font(type_::SMALL).color(k.c.text_muted)));
    match draft.fill.template() {
        Template::Schedule | Template::Plain | Template::Passage => None,
        // The money cards write their lines from the Offerings window: what they hold is said once.
        Template::Offerings => note(artosia_core::giving::latest(&s.gifts).map_or_else(|| t::GIVING_EMPTY().to_string(), |date| t::giving_latest(&crate::calendar::date_words(date)))),
        Template::Transfer => note(if s.account.ready() { s.account.bank.clone() } else { t::GIVING_ACCOUNT_NONE().to_string() }),
        // With no list on file the card can hold nobody, so the list is asked for here.
        Template::Birthdays if s.people.is_empty() => Some(
            row()
                .key("notice-holds")
                .w_full()
                .gap(space::S2)
                .center_y()
                .child(text(t::birthdays_on_file(0)).font(type_::BODY).color(k.c.text_base).grow(1.0))
                .child(btn(t::CMD_IMPORT_BIRTHDAYS()).icon(&icons::IMPORT).small().focusable().build(k, |s, _| s.want_birthdays = true)),
        ),
        Template::Birthdays => None,
    }
}


/// The width of one date picker of a custom range.
const PICKER: f32 = ((INSIDE - space::S2) / 2.0).floor();

/// What the open card says: where its words come from and which of them, or the words a style has no box
/// for, then its pictures and how long it stays.
fn content(s: &App, k: &Kit, form: &Notices, stage: Option<&Stage>) -> El {
    let mut panel = col().key("notice-content").w_full().gap(space::S4).child(kinds(k, form));
    let window = stage.map_or(form.window, |stage| stage.card.window);
    let template = form.fill.template();
    if let Some((words, tab)) = slide_edit::source(form.fill) {
        // The line that says what is read, and the way to where it is written.
        panel = panel.child(btn(words).icon(&icons::EXTERNAL).focusable().build(k, move |s, _| s.open_tab(tab)).key("notice-source"));
    }
    panel = match template {
        Template::Schedule => panel.child(window_panel(s, k, form, window, false)).child(calendar_chips(s, k, form)),
        Template::Birthdays => panel.child(window_panel(s, k, form, window, true)).children(holds(s, k, stage.map(|stage| &stage.card))),
        Template::Passage => panel.child(passage_field(s, k, form)),
        Template::Offerings | Template::Transfer => panel.children(holds(s, k, stage.map(|stage| &stage.card))),
        Template::Plain => panel,
    };
    // A part with no box on the slide, because it has no words yet, is typed here instead.
    let missing = stage.and_then(|stage| stage.layout.as_ref()).map_or((false, false), |layout| (layout.of(Field::Title).is_none(), form.fill == Fill::Nothing && layout.of(Field::Body).is_none()));
    let colours = crate::ui::colour::rows(s, k, crate::ui::colour::ColourFor::NoticeTitle, t::NOTICE_TITLE_COLOUR(), &crate::ui::look::text_colours());
    let at = SECONDS.iter().position(|seconds| *seconds == form.seconds);
    let labels: Vec<String> = SECONDS.iter().map(|seconds| seconds.to_string()).collect();
    let seconds = SegmentedControl::new(&labels, at).label(t::ANNOUNCEMENT_SECONDS()).fit().on_pick(|s: &mut App, picked, _: &mut Tx| s.set_notice_seconds(SECONDS[picked.min(SECONDS.len() - 1)])).build(k);
    panel.children(slide_edit::words(k, form, missing)).children(picture_rows(k, form)).children(colours).child(super::sheets::field(k, t::ANNOUNCEMENT_SECONDS(), row().child(seconds)))
}

/// The panel beside the slide: how it looks, or what it says.
fn panel(s: &App, k: &Kit, form: &Notices, stage: Option<&Stage>) -> El {
    let part = s.notice_part;
    let parts = SegmentedControl::new(&[t::TPL_STYLE(), t::DESIGN_TEXT()], Some(usize::from(part == NoticePart::Content)))
        .label(t::EDIT_CARD_SETTINGS())
        .fit()
        .on_pick(|s: &mut App, picked, _: &mut Tx| s.notice_part = if picked == 1 { NoticePart::Content } else { NoticePart::Style })
        .build(k)
        .key("notice-parts");
    let body = match (part, stage) {
        (NoticePart::Style, Some(stage)) => gallery::styles(s, k, &stage.card, INSIDE),
        _ => content(s, k, form, stage),
    };
    let scrolled = col().key(format!("notice-panel-{part:?}").to_lowercase()).w_full().grow(1.0).min_h(0.0).px(space::S4).pb(space::S4).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(theme::size::FADE).child(body).scroll_bar(k);
    col().key("notice-panel").w(PANEL).h_full().min_h(0.0).fill(theme::surf().side).child(row().w_full().h(HEAD).px(space::S4).center_y().child(parts)).child(scrolled)
}

/// The page's head over the slide: what the card is and what it read today, and what puts it before the room.
fn head(s: &App, k: &Kit, form: &Notices, stage: Option<&Stage>) -> El {
    let in_plan = s.announcements_in_plan();
    let card = stage.map(|stage| &stage.card);
    let empty = card.is_some_and(|card| empty_note(s, card, s.card_slides(card).len()).is_some());
    let reads = card.filter(|card| card.fill != Fill::Nothing).map(|card| {
        let ink = if empty { theme::warn_ink() } else { k.c.text_muted };
        row().key("notice-reads").gap(6.0).center_y().min_w(0.0).child(icon(glyph(card.fill.template()), 14.0).color(ink).a11y_hidden()).child(text(read_line(s, card)).font(type_::SMALL).color(ink).truncate())
    });
    let can_show = stage.is_some_and(|stage| !stage.shown.is_empty() && stage.overflow() == crate::edit_slide::Overflow::None);
    let named = row().w_full().h(28.0).gap(space::S3).center_y().child(text(crate::templates::name(form.fill.template())).font(type_::HEADING).color(k.c.text_base)).children(reads);
    let acts = row()
        .w_full()
        .gap(space::S2)
        .center_y()
        .child(btn(if in_plan { t::IN_PLAN() } else { t::BTN_ADD_TO_PLAN() }).icon(if in_plan { &icons::CHECK } else { &icons::PLUS }).disabled(in_plan || s.announcements.is_empty()).focusable().build(k, |s, _| s.add_announcements_to_plan()))
        .child(btn(if s.looping { t::BTN_LOOP_STOP() } else { t::BTN_LOOP_START() }).icon(&icons::LOOP).active(s.looping).disabled(s.announcements.is_empty() && !s.looping).focusable().build(k, |s, tx| {
            s.toggle_loop();
            tx.blur();
        }).key("notice-loop"))
        .child(btn(t::BTN_SHOW_NOW()).icon(&icons::SEND).disabled(!can_show).focusable().build(k, |s, _| s.show_form_notice_now()).key("notice-show-now"));
    // The name has the line to itself: beside three buttons Indonesian cut it to "Jadwal iba...".
    col().key("notice-header").w_full().h(STAGE_HEAD).px(space::S5).gap(6.0).justify_center().child(named).child(acts)
}

pub fn view(s: &App, k: &Kit, size: [f32; 2]) -> El {
    let Some(form) = s.notices.as_ref() else { return el() };
    // A key typed into a text that does not fit draws the slide as it is; the cut waits for the caret to leave.
    artosia_slides::warta::while_typing(form.slide.editing, || {
        let stage = s.notice_stage();
        let middle = [size[0] - STRIP - PANEL, size[1] - STAGE_HEAD];
        let seam = || el().w(1.0).h_full().fill(theme::surf().edge).a11y_hidden();
        row()
            .key("notices")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(strip(s, k, form))
            .child(seam())
            .child(col().grow(1.0).min_w(0.0).h_full().min_h(0.0).child(head(s, k, form, stage.as_ref())).child(slide_edit::main(s, k, form, stage.as_ref(), middle)))
            .child(seam())
            .child(panel(s, k, form, stage.as_ref()))
    })
}
