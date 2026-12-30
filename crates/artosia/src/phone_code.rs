//! The codes a phone scans: one for the pews, who only read along, one for a phone that controls the
//! service, one for a phone that may change words too. Only the first is ever put on the projector,
//! since whoever scans the others holds the service in their hand.

use artosia_core::deck::{DeckSource, words_in_every_language};
use artosia_remote::{FollowState, FollowVoice, Reach, Relay, Room};
use artosia_slides::frame::JoinCode;

use crate::state::{App, Sheet};
use crate::strings as t;

/// Where phones that are not on the church's Wi-Fi meet this computer (`relay/`).
const RELAY: &str = "live.artosia.matsuokengo.com";

/// `wss://` and a name; `ARTOSIA_RELAY` names another one, such as `ws://127.0.0.1:8787` for a test.
fn relay_host() -> String {
    std::env::var("ARTOSIA_RELAY").unwrap_or_else(|_| format!("wss://{RELAY}"))
}

/// The PIN of this sitting. A practice server that listens on this computer only takes a known one, for tests.
pub fn first_pin() -> String {
    crate::data::flag_value("--remote-pin").filter(|_| crate::data::has_flag("--remote-local")).unwrap_or_else(artosia_remote::new_pin)
}

/// Whom a code is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum For {
    /// Reads along; needs no PIN and can press nothing.
    Watch,
    #[default]
    Control,
    Edit,
}

impl For {
    pub const ALL: [For; 3] = [For::Watch, For::Control, For::Edit];
}

impl App {
    /// The address behind a code, or None while that kind of phone is not let in.
    pub fn code_url(&self, who: For) -> Option<String> {
        self.remote.as_ref()?;
        // Far phones need no address in the building, so a computer on a cable of its own still has a code.
        let address = if self.settings.phones_far { String::new() } else { self.remote_address()? };
        let far = self.settings.phones_far.then(|| relay_host().replacen("ws", "http", 1));
        let control = |mark: &str, pin: &str| match &far {
            Some(host) => format!("{host}/#{mark}-{}{pin}", self.settings.far_control.code),
            None => format!("{address}?{}={pin}", if mark == "e" { "edit" } else { "pin" }),
        };
        match who {
            For::Watch => self.settings.follow_on.then(|| match &far {
                Some(host) => format!("{host}/#{}", artosia_remote::grouped(&self.settings.far_pews.code)),
                None => format!("{address}follow"),
            }),
            For::Control => Some(control("c", &self.remote_pin)),
            For::Edit => self.remote_edit_pin.as_ref().map(|pin| control("e", pin)),
        }
    }

    /// What a person without a camera types: the address of a code with nothing secret in it but the pews' own code.
    pub fn code_address(&self, who: For) -> Option<String> {
        let url = self.code_url(who)?;
        let plain = if who == For::Watch { url.as_str() } else { url.split(['?', '#']).next().unwrap_or(&url) };
        Some(plain.trim_start_matches("https://").to_string())
    }

    /// The address on the church's own Wi-Fi, for a code that goes over the internet: a leader's phone
    /// keeps its control there when the internet dies. None while the code itself is that address.
    pub fn wifi_address(&self, who: For) -> Option<String> {
        if !self.settings.phones_far || (who == For::Watch && !self.settings.follow_on) || (who == For::Edit && self.remote_edit_pin.is_none()) {
            return None;
        }
        self.remote_address().map(|address| if who == For::Watch { format!("{address}follow") } else { address })
    }

    /// Lets phones join from any network, or only from the church's again. The codes on screen change with it.
    pub fn set_phones_far(&mut self, on: bool) {
        self.settings.phones_far = on;
        for room in [&mut self.settings.far_pews, &mut self.settings.far_control] {
            if on && !room.is_ready() {
                *room = Room::new();
            }
        }
        self.touch_settings();
        self.join = None;
    }

    /// Opens and closes the ways over the internet as the switches stand. True when the dialog has something new to say.
    pub(crate) fn keep_relays(&mut self) -> bool {
        let port = self.remote.as_ref().map(artosia_remote::RemoteServer::port).filter(|_| self.settings.phones_far && !rune::is_headless() && !cfg!(test));
        let wanted = [(self.settings.far_pews.clone(), port.filter(|_| self.settings.follow_on), None), (self.settings.far_control.clone(), port, port)];
        for (relay, (room, open, port)) in self.relays.iter_mut().zip(wanted) {
            if open.is_none() || !room.is_ready() {
                *relay = None;
            } else if relay.as_ref().is_none_or(|relay| relay.code() != room.code) {
                *relay = Relay::open(&relay_host(), &room, port).ok();
            }
        }
        // The controlling phones' way is open whenever either is, so it speaks for both.
        let reach = self.relays[1].as_ref().map(Relay::reach);
        std::mem::replace(&mut self.relay_reach, reach) != reach && self.sheet == Sheet::Remote
    }

    /// The phones reading along, in the building and far away.
    pub fn reading_along(&self) -> usize {
        self.remote.as_ref().map_or(0, artosia_remote::RemoteServer::reading) + self.relays[0].as_ref().map_or(0, Relay::guests)
    }

    /// True while the dialog should say that the internet is away.
    pub fn far_is_lost(&self) -> bool {
        self.settings.phones_far && self.relay_reach == Some(Reach::Lost)
    }

    /// Draws the Phone dialog's code when the one it shows is for another address.
    pub(crate) fn refresh_code(&mut self) -> bool {
        let wanted = if self.sheet == Sheet::Remote { self.code_url(self.remote_code) } else { None };
        if self.remote_qr.as_ref().map(|(url, _)| url) == wanted.as_ref() {
            return false;
        }
        self.remote_qr = wanted.and_then(|url| crate::actions::qr_picture(&url).map(|picture| (url, picture)));
        true
    }

    /// Lets the whole room read along, or closes that again.
    pub fn set_follow(&mut self, on: bool) {
        self.settings.follow_on = on;
        self.touch_settings();
        if !on {
            self.join = None;
        }
    }

    /// Puts the code for the pews on the projector, or takes it off. Like Show, it lifts what hides the screen.
    pub fn toggle_join(&mut self) {
        if self.join.take().is_some() {
            return;
        }
        let Some(url) = self.code_url(For::Watch) else { return };
        let Some(rows) = artosia_remote::qr_modules(&url) else { return };
        self.join = Some(JoinCode { rows, title: t::JOIN_TITLE().to_string(), how: if self.settings.phones_far { t::JOIN_FAR() } else { t::JOIN_WIFI() }.to_string(), address: self.code_address(For::Watch).unwrap_or_default().trim_start_matches("http://").to_string() });
        self.black = false;
        self.logo_on = false;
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
        app.set_follow(false);
        assert!(app.join.is_none());
        assert_eq!(app.code_url(For::Watch), None);
    }
}
