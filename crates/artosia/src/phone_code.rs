//! The codes a phone scans: one for the pews, who only read along, one for a phone that controls the
//! service, one for a phone that may change words too. Only the first is ever put on the projector,
//! since whoever scans the others holds the service in their hand.

use artosia_core::deck::{DeckSource, words_in_every_language};
use artosia_remote::{FollowState, FollowVoice, Reach, Relay, Room};
use artosia_slides::frame::JoinCode;

use crate::state::{App, Sheet};
use crate::strings as t;

/// The phone page on the internet: `docs/index.html` of the public repository, on GitHub Pages. Its address
/// stays this short, or a code with a PIN needs finer squares.
const PAGE: &str = "https://kengomatsuo.github.io/artosia/";

/// The relays phones and this computer meet at. For a test `ARTOSIA_RELAY` names others, with a space between
/// them, and `ARTOSIA_PHONE_PAGE` the page written for those.
fn relays() -> Vec<String> {
    std::env::var("ARTOSIA_RELAY").map_or_else(|_| artosia_remote::RELAYS.iter().map(ToString::to_string).collect(), |named| named.split_whitespace().map(str::to_string).collect())
}

fn page() -> String {
    std::env::var("ARTOSIA_PHONE_PAGE").unwrap_or_else(|_| PAGE.to_string())
}

/// The white square a code stands in on the Phone page.
pub const CODE_FRAME: f32 = 246.0;

/// The PIN of this sitting. A practice server that listens on this computer only takes a known one, for tests.
pub fn first_pin() -> String {
    crate::data::flag_value("--remote-pin").filter(|_| crate::data::has_flag("--remote-local")).unwrap_or_else(artosia_remote::new_pin)
}

/// Whom a code is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    /// Reads along; needs no PIN and can press nothing.
    Watch,
    /// Changes slides and words. The Phone page can hold one phone to slides alone.
    Lead,
}

impl For {
    pub const ALL: [For; 2] = [For::Watch, For::Lead];
}

/// A code as the Phone page draws it: what it says, its picture, and the picture's side in points.
pub type Code = (String, rune::Pixels, f32);

impl App {
    /// The address behind a code, or None while that kind of phone is not let in.
    pub fn code_url(&self, who: For) -> Option<String> {
        self.remote.as_ref()?;
        // Far phones need no address in the building, so a computer on a cable of its own still has a code.
        let far = self.is_far().then(page);
        let address = if far.is_some() { String::new() } else { self.remote_address()? };
        Some(match (who, &far) {
            (For::Watch, Some(page)) => format!("{page}#{}", artosia_remote::grouped(&self.settings.far_pews.code)),
            (For::Watch, None) => format!("{address}follow"),
            (For::Lead, Some(page)) => format!("{page}#c-{}{}", self.settings.far_control.code, self.remote_pin),
            (For::Lead, None) => format!("{address}?pin={}", self.remote_pin),
        })
    }

    /// The codes go over the internet: it is wanted, and there. Without it they name the church's own Wi-Fi, so
    /// a code on screen always works.
    pub fn is_far(&self) -> bool {
        self.settings.phones_far && (!self.far_is_lost() || self.remote_address().is_none())
    }

    /// What a leader's phone without a camera types on the church's Wi-Fi.
    pub fn wifi_address(&self) -> Option<String> {
        self.remote_address().map(|address| address.trim_start_matches("http://").trim_end_matches('/').to_string())
    }

    /// Lets phones join from any network, or only from the church's again. The codes on screen change with it.
    pub fn set_phones_far(&mut self, on: bool) {
        self.settings.phones_far = on;
        self.ready_rooms();
        self.touch_settings();
        self.join = None;
    }

    /// Makes the rooms far phones join in, once: their codes are kept, so a printed one works again.
    pub(crate) fn ready_rooms(&mut self) {
        for room in [&mut self.settings.far_pews, &mut self.settings.far_control] {
            if self.settings.phones_far && !room.is_ready() {
                *room = Room::new();
                self.settings_dirty = true;
            }
        }
    }

    /// Opens and closes the ways over the internet as the switches stand. True when the dialog has something new to say.
    pub(crate) fn keep_relays(&mut self) -> bool {
        // A picture or a test of the window asks nothing of the internet.
        if rune::is_headless() || cfg!(test) {
            return false;
        }
        let port = self.remote.as_ref().map(artosia_remote::RemoteServer::port).filter(|_| self.settings.phones_far);
        let wanted = [(self.settings.far_pews.clone(), port, None), (self.settings.far_control.clone(), port, port)];
        for (relay, (room, open, port)) in self.relays.iter_mut().zip(wanted) {
            if open.is_none() {
                *relay = None;
            } else if relay.as_ref().is_none_or(|relay| relay.code() != room.code) {
                *relay = Relay::open(&relays(), &room, port).ok();
            }
        }
        // The controlling phones' way is open whenever either is, so it speaks for both.
        let reach = self.relays[1].as_ref().map(Relay::reach);
        let was_far = self.is_far();
        let changed = std::mem::replace(&mut self.relay_reach, reach) != reach;
        // The code on the projector follows the way that works.
        if self.is_far() != was_far && self.join.is_some() {
            self.join = self.join_code();
        }
        changed && self.sheet == Sheet::Remote
    }

    /// The phones reading along in the building. The ones elsewhere only listen, so nobody can count them.
    pub fn reading_along(&self) -> usize {
        self.remote.as_ref().map_or(0, artosia_remote::RemoteServer::reading)
    }

    /// True while the dialog should say that the internet is away.
    pub fn far_is_lost(&self) -> bool {
        self.settings.phones_far && self.relay_reach == Some(Reach::Lost)
    }

    /// Draws the Phone page's codes when what they say has changed.
    pub(crate) fn refresh_code(&mut self) -> bool {
        let mut changed = false;
        for (at, who) in For::ALL.into_iter().enumerate() {
            let wanted = if self.sheet == Sheet::Remote { self.code_url(who) } else { None };
            if self.remote_qr[at].as_ref().map(|(url, _, _)| url) != wanted.as_ref() {
                self.remote_qr[at] = wanted.and_then(|url| crate::actions::qr_picture(&url, CODE_FRAME).map(|(picture, side)| (url, picture, side)));
                changed = true;
            }
        }
        changed
    }

    /// Takes a phone's pass away, and the PIN with it, so the code it scanned opens nothing any more.
    pub fn remove_phone(&mut self, id: u32) {
        let Some(phone) = self.remote.as_ref().and_then(|server| server.remove(id)) else { return };
        let before = self.renew_pin(loop {
            let pin = artosia_remote::new_pin();
            if pin != self.remote_pin {
                break pin;
            }
        });
        self.say(t::phone_removed(&t::phone_label(phone.id, &phone.agent)), Some(crate::state::Undo::Phone(phone, before)));
    }

    /// Lets a removed phone in again, with the PIN of before.
    pub(crate) fn restore_phone(&mut self, phone: artosia_remote::Paired, pin: String) {
        if self.remote.is_some() {
            self.renew_pin(pin);
        }
        if let Some(server) = &self.remote {
            server.pair_again(vec![phone]);
        }
    }

    /// Returns the PIN there was.
    fn renew_pin(&mut self, pin: String) -> String {
        if let Some(server) = &self.remote {
            server.set_pin(pin.clone());
        }
        std::mem::replace(&mut self.remote_pin, pin)
    }

    /// Puts the code for the pews on the projector, or takes it off. Like Show, it lifts what hides the screen.
    pub fn toggle_join(&mut self) {
        if self.join.take().is_some() {
            return;
        }
        let Some(join) = self.join_code() else { return };
        self.join = Some(join);
        self.black = false;
        self.logo_on = false;
    }

    fn join_code(&self) -> Option<JoinCode> {
        let url = self.code_url(For::Watch)?;
        let rows = artosia_remote::qr_modules(&url)?;
        let how = if self.is_far() { t::JOIN_FAR() } else { t::JOIN_WIFI() };
        Some(JoinCode { rows, title: t::JOIN_TITLE().to_string(), how: how.to_string(), address: url.trim_start_matches("https://").trim_start_matches("http://").to_string() })
    }

    /// The words the room sees now, in every language they exist in; no words while something hides them.
    pub fn follow_words(&self) -> FollowState {
        let Some(live) = self.live.as_ref().filter(|_| self.on_air() && !self.black && !self.text_hidden && !self.logo_on) else { return FollowState::default() };
        let Some(slide) = live.deck.slides.get(live.index) else { return FollowState::default() };
        let voice = |code: &str, name: String, text: &str| FollowVoice { code: code.to_string(), name, text: text.to_string() };
        let voices: Vec<FollowVoice> = match &live.deck.source {
            DeckSource::Song(id) => {
                let words = self.song_position(*id).map(|at| words_in_every_language(&live.deck, live.index, &self.songs[at])).unwrap_or_else(|| vec![(slide.lang.clone(), slide.text.clone())]);
                // Each language under its own name: a visitor looks for theirs, not for the computer's word for it.
                words.iter().enumerate().map(|(at, (code, text))| voice(code, if code.is_empty() { (at + 1).to_string() } else { artosia_core::languages::name(code, code) }, text)).collect()
            }
            DeckSource::Passage { bible, second, .. } => {
                // The verse's own Bibles, which a plan may choose apart from the ones in Settings.
                let name = |code: &str| self.bibles.get(code).map_or_else(|| code.to_string(), |bible| bible.short.clone());
                let (first, second) = (name(bible), second.as_deref().map(name).unwrap_or_default());
                std::iter::once(voice(&first, first.clone(), &slide.text)).chain((!slide.second.is_empty()).then(|| voice(&second, second.clone(), &slide.second))).collect()
            }
            _ => {
                let words = [slide.heading.as_str(), slide.text.as_str()].into_iter().filter(|part| !part.trim().is_empty()).collect::<Vec<_>>().join("\n");
                vec![voice("", String::new(), &words)]
            }
        };
        FollowState { title: live.deck.title.clone(), label: slide.label.clone(), voices: voices.into_iter().filter(|voice| !voice.text.trim().is_empty()).collect() }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn live_in_three_languages() -> App {
        let mut app = App::practice();
        let at = app.songs.iter().position(|song| song.translations.len() == 2).expect("the practice library has it");
        app.open_song(at, None);
        app.show(0);
        app
    }

    #[test]
    fn the_pews_get_every_language_while_the_room_sees_one_and_nothing_while_it_sees_none() {
        let mut app = live_in_three_languages();
        let all = app.follow_words();
        assert_eq!(all.voices.len(), 3);
        let other = all.voices[1].code.clone();
        app.toggle_only_language(&other);
        let alone = app.follow_words();
        assert_eq!(alone.voices.len(), 3, "a reader keeps their own language");
        assert_eq!(alone.voices[0].code, other, "the room's language comes first");
        app.toggle_black();
        assert!(app.follow_words().voices.is_empty());
        app.toggle_black();
        app.toggle_text();
        assert!(app.follow_words().voices.is_empty());
    }

    #[test]
    fn a_language_changes_in_the_middle_of_a_song_and_the_place_is_kept() {
        let mut app = live_in_three_languages();
        app.go_to(1);
        let place = |app: &App| app.live.as_ref().map(|live| (live.deck.slides[live.index].tag, live.deck.slides[live.index].more.len()));
        let (tag, further) = place(&app).expect("live");
        assert_eq!(further, 2);
        let code = app.live_languages()[1].0.clone();
        app.toggle_only_language(&code);
        assert_eq!(place(&app), Some((tag, 0)));
        app.show_all_languages();
        assert_eq!(place(&app), Some((tag, 2)));
    }

    #[test]
    fn both_codes_over_the_internet_are_drawn_in_squares_of_one_size() {
        let codes = [format!("{PAGE}#ABCD-EFGH-JKMN"), format!("{PAGE}#c-ABCDEFGHJKMN441627"), format!("{PAGE}#c-0A1B2C3D4E5F907182")];
        for code in codes {
            assert_eq!(artosia_remote::qr_modules(&code).map(|rows| rows.len()), Some(33), "{code}");
        }
    }

    #[test]
    fn the_projector_only_ever_shows_the_code_that_can_press_nothing() {
        let mut app = live_in_three_languages();
        app.remote_pin = "1234".into();
        app.toggle_join();
        assert!(app.join.is_none(), "no phone server, no code");
        app.join = Some(JoinCode { address: "192.0.2.2:4780/follow".into(), ..JoinCode::default() });
        assert!(app.output_state().join.is_some());
        app.next();
        assert!(app.output_state().join.is_none(), "the next slide takes its place");
        app.join = Some(JoinCode::default());
        app.set_remote(false);
        assert!(app.join.is_none());
        assert_eq!(app.code_url(For::Watch), None);
    }
}
