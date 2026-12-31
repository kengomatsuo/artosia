//! What a crash of this window must not lose: what the room sees, which the projector goes on
//! showing by itself, and the words being typed in the song editor. Each is a small file beside
//! the library, written when it changes and gone once the window was closed on purpose or the
//! song was saved. A file and not the library, since the library waits for the disk on every write.

use std::path::{Path, PathBuf};

use artosia_slides::frame::{Countdown, ToOutput};
use rune::TextEdit;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::run::Playing;
use crate::state::{App, Editor, LiveDeck, Undo};

const ON_AIR: &str = "on-air.json";
const DRAFT: &str = "draft.json";
/// A service is over by then: what was live is left alone, as after a power cut the day before.
const SERVICE: f64 = 3.0 * 3600.0;
/// Seconds between two writes of the words being typed.
const TYPING: f64 = 1.0;

/// What the projector was last told, in the operator's own terms.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct OnAir {
    plan: i64,
    live: Option<LiveDeck>,
    resume: Option<u64>,
    looping: bool,
    playing: Option<Playing>,
    /// The live PowerPoint's own show was over, and it went on as pictures.
    show_over: Option<u64>,
    black: bool,
    text_hidden: bool,
    logo_on: bool,
    off_air: bool,
    only_language: Option<String>,
    message: Option<String>,
    stage_message: Option<String>,
    countdown: Option<Countdown>,
    phones: Option<Phones>,
}

/// The phones that are paired and the PIN they used, so no leader walks back to the computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Phones {
    pin: String,
    paired: Vec<artosia_remote::Paired>,
}

/// The song editor's words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Draft {
    id: i64,
    title: String,
    author: String,
    copyright: String,
    ccli: String,
    key: String,
    order: String,
    texts: Vec<(String, String)>,
    at: usize,
    credit: Option<(String, String)>,
    for_plan: bool,
}

/// When it was written, in seconds since 1970, and what.
#[derive(Serialize, Deserialize)]
struct Dated<T> {
    at: f64,
    held: T,
}

/// What the two files hold now, so only a change is written.
#[derive(Default)]
pub struct Kept {
    on_air: Option<OnAir>,
    draft: Option<Draft>,
    /// The app clock when the words were last written.
    typed_at: f64,
}

/// Written beside and renamed, so a crash half way leaves the file from before.
fn write<T: Serialize>(path: &Path, value: &T) {
    let Ok(text) = serde_json::to_vec(value) else { return };
    let beside = path.with_extension("new");
    if std::fs::write(&beside, text).is_ok() {
        let _ = std::fs::rename(&beside, path);
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

impl Draft {
    fn of(editor: &Editor, for_plan: bool) -> Draft {
        let text = |field: &TextEdit| field.text.clone();
        Draft {
            id: editor.id,
            title: text(&editor.title),
            author: text(&editor.author),
            copyright: text(&editor.copyright),
            ccli: text(&editor.ccli),
            key: text(&editor.key),
            order: text(&editor.order),
            texts: editor.texts(),
            at: editor.at,
            credit: editor.credit.clone(),
            for_plan,
        }
    }

    fn editor(self) -> Editor {
        let (codes, parked) = Editor::languages_of(self.texts);
        let at = self.at.min(parked.len().saturating_sub(1));
        let mut editor = Editor {
            id: self.id,
            title: TextEdit::new(self.title),
            author: TextEdit::new(self.author),
            copyright: TextEdit::new(self.copyright),
            ccli: TextEdit::new(self.ccli),
            key: TextEdit::new(self.key),
            order: TextEdit::new(self.order),
            lyrics: TextEdit::new(parked.get(at).cloned().unwrap_or_default()),
            codes,
            parked,
            at,
            credit: self.credit,
            ..Editor::default()
        };
        editor.lyrics.focused = true;
        editor
    }
}

impl App {
    fn kept_file(&self, name: &str) -> Option<PathBuf> {
        self.folder.as_ref().map(|folder| folder.join(name))
    }

    fn on_air_now(&self) -> OnAir {
        let shown = |on: bool, field: &TextEdit| on.then(|| field.text.clone());
        OnAir {
            plan: self.plan.id,
            live: self.live.clone(),
            resume: self.resume,
            looping: self.looping,
            // Where it stands moves twice a second, and the projector says it again.
            playing: self.run.playing.map(|playing| Playing { position_ms: 0, length_ms: 0, ..playing }),
            show_over: self.show_over,
            black: self.black,
            text_hidden: self.text_hidden,
            logo_on: self.logo_on,
            off_air: self.off_air,
            only_language: self.only_language.clone(),
            message: shown(self.message_on, &self.message),
            stage_message: shown(self.stage_message_on, &self.stage_message),
            countdown: self.countdown.clone(),
            phones: self.remote.as_ref().map(|server| Phones { pin: self.remote_pin.clone(), paired: server.paired() }),
        }
    }

    /// Runs at the end of every poll. The words being typed are written once a second, or at once
    /// with `now`; `wake` is lowered to when they are due.
    pub(crate) fn keep_for_a_crash(&mut self, wake: &mut f64, now: bool) {
        if rune::is_headless() || (rune::quitting() && !now) {
            return;
        }
        let (Some(on_air_file), Some(draft_file)) = (self.kept_file(ON_AIR), self.kept_file(DRAFT)) else { return };
        let on_air = self.on_air_now();
        if self.kept.on_air.as_ref() != Some(&on_air) {
            write(&on_air_file, &Dated { at: self.now, held: &on_air });
            self.kept.on_air = Some(on_air);
        }
        let draft = match (&self.editor, self.toast.as_ref().and_then(|toast| toast.undo.as_ref())) {
            (Some(editor), _) if self.editor_changed() => Some(Draft::of(editor, self.plan_new_song)),
            (_, Some(Undo::Editor(editor))) => Some(Draft::of(editor, self.plan_new_song)),
            _ => None,
        };
        if draft == self.kept.draft {
            return;
        }
        let due = self.kept.typed_at + TYPING - self.clock;
        match draft {
            Some(_) if due > 0.0 && !now => *wake = wake.min(due),
            Some(draft) => {
                write(&draft_file, &draft);
                (self.kept.draft, self.kept.typed_at) = (Some(draft), self.clock);
            }
            None => {
                let _ = std::fs::remove_file(draft_file);
                self.kept.draft = None;
            }
        }
    }

    /// The window is being closed on purpose: what was typed is kept, and nothing is live next time.
    fn leave(&mut self) {
        if self.notices.is_some() {
            self.settle_notice();
        }
        self.save_pending();
        self.keep_for_a_crash(&mut 1.0, true);
        if let Some(file) = self.kept_file(ON_AIR).filter(|_| !rune::is_headless()) {
            let _ = std::fs::remove_file(file);
        }
        // A shutdown another program refused leaves this one running, and it writes again.
        self.kept.on_air = None;
    }

    /// The program or its window ends on purpose. With `outputs` the projector closes too, and a
    /// stream ends cleanly; a crash never gets here, and then both go on. During the tour all of it
    /// belongs to the church's own app, which waits behind the practice one.
    pub fn close_down(&mut self, outputs: bool) {
        let owner = match self.church.as_mut() {
            Some(church) => church.as_mut(),
            None => self,
        };
        owner.leave();
        if outputs {
            if let Some(stream) = owner.stream.as_mut() {
                stream.stop();
            }
            owner.link.send(ToOutput::Quit);
        }
    }

    /// Takes up what was live when this window died, so the projector is told what it already
    /// shows. True when there was something.
    pub(crate) fn resume_on_air(&mut self) -> bool {
        let Some(Dated { at, held }) = self.kept_file(ON_AIR).and_then(|file| read::<Dated<OnAir>>(&file)) else { return false };
        if !(0.0..SERVICE).contains(&(self.now - at)) {
            return false;
        }
        self.switch_plan(held.plan);
        let same_plan = self.plan.id == held.plan;
        self.live = held.live.map(|live| LiveDeck { item: live.item.filter(|_| same_plan), ..live });
        self.resume = held.resume.filter(|_| same_plan);
        self.looping = held.looping;
        // Under its own number again: the projector goes on playing it.
        self.show_over = held.show_over;
        self.run.playing = held.playing;
        self.run.serial = held.playing.map_or(0, |playing| playing.id);
        (self.black, self.text_hidden, self.logo_on, self.off_air) = (held.black, held.text_hidden, held.logo_on, held.off_air);
        self.only_language = held.only_language;
        for (words, field, on) in [(held.message, &mut self.message, &mut self.message_on), (held.stage_message, &mut self.stage_message, &mut self.stage_message_on)] {
            if let Some(words) = words {
                field.replace_text(words);
                *on = true;
            }
        }
        self.countdown = held.countdown;
        if let Some(Phones { pin, paired }) = held.phones {
            (self.remote_pin, self.phones_again) = (pin, paired);
        }
        if self.live.is_some() {
            self.open = None;
            self.requeue();
        }
        true
    }

    /// Opens the song editor on words that were typed and never saved.
    pub(crate) fn resume_draft(&mut self) {
        let Some(mut draft) = self.kept_file(DRAFT).and_then(|file| read::<Draft>(&file)) else { return };
        if self.song_position(draft.id).is_none() {
            draft.id = 0;
        }
        self.kept.draft = Some(draft.clone());
        let for_plan = draft.for_plan;
        self.editor = Some(draft.editor());
        if self.editor_changed() {
            self.plan_new_song = for_plan;
        } else {
            self.editor = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use artosia_core::plan::PlanEntry;

    /// A church's library in a folder of its own, gone with the test.
    struct Church(PathBuf);

    impl Church {
        fn new(name: &str) -> Church {
            let folder = std::env::temp_dir().join(format!("artosia-resume-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a folder");
            Church(folder)
        }

        fn open(&self) -> App {
            App::load_in(Some(self.0.clone()))
        }

        /// Two songs in the plan, the first live on its second slide.
        fn in_service(&self) -> App {
            let mut app = self.open();
            for mut song in crate::data::practice_songs().into_iter().take(2) {
                app.store.save_song(&mut song).expect("saved");
                app.plan.push(PlanEntry::song(song.id, song.title));
            }
            app.save_plan_now();
            app.reload_songs();
            app.open_plan_item(app.plan.items[0].id);
            app.show(1);
            app
        }
    }

    impl Drop for Church {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn crash(mut app: App) {
        app.keep_for_a_crash(&mut 1.0, true);
        drop(app);
    }

    #[test]
    fn a_restarted_window_tells_the_projector_what_it_already_shows() {
        let church = Church::new("live");
        let mut app = church.in_service();
        app.message.replace_text("Car park is full");
        app.message_on = true;
        app.toggle_black();
        let before = app.output_state();
        assert!(before.slide.is_some());
        crash(app);
        let app = church.open();
        assert_eq!(app.output_state(), before);
        assert_eq!(app.open.as_ref().and_then(|open| open.item), Some(app.plan.items[1].id), "Preview goes on with the plan");
    }

    #[test]
    fn a_video_goes_on_under_the_number_the_projector_knows() {
        let church = Church::new("video");
        let mut app = church.in_service();
        let file = church.0.join("clip.mp4");
        std::fs::write(&file, b"").expect("a file");
        app.add_media(true, &file);
        let video = app.plan.items.iter().find(|item| item.entry.media_key().is_some()).map(|item| item.id).expect("in the plan");
        app.save_plan_now();
        app.show_plan_item(video);
        let before = app.output_state().media.expect("playing");
        crash(app);
        assert_eq!(church.open().output_state().media, Some(before));
    }

    #[test]
    fn a_window_closed_on_purpose_starts_with_nothing_live_and_so_does_one_after_the_service() {
        let church = Church::new("closed");
        let mut app = church.in_service();
        app.keep_for_a_crash(&mut 1.0, true);
        app.close_down(true);
        drop(app);
        assert!(church.open().live.is_none());
        let mut app = church.in_service();
        app.now -= SERVICE + 60.0;
        crash(app);
        assert!(church.open().live.is_none());
    }

    #[test]
    fn words_never_saved_open_again_and_saved_ones_do_not() {
        let church = Church::new("draft");
        let mut app = church.in_service();
        app.song_from_clipboard("Lantern Song\n\nCarry the lantern\nThrough the night\n");
        crash(app);
        let mut app = church.open();
        let song = app.editor_song().expect("the editor is open again");
        assert_eq!(song.title, "Lantern Song");
        assert!(song.lyrics.contains("Through the night"));
        app.save_editor();
        crash(app);
        assert!(church.open().editor.is_none());
        // Closing the window keeps them as a crash does.
        let mut app = church.open();
        app.song_from_clipboard("Harbour Song\n\nThe lamps are lit\n");
        app.close_down(true);
        drop(app);
        assert_eq!(church.open().editor_song().map(|song| song.title), Some("Harbour Song".to_string()));
    }

    #[test]
    fn closing_during_the_tour_closes_the_church_s_own() {
        let church = Church::new("tour");
        let mut app = church.in_service();
        app.keep_for_a_crash(&mut 1.0, true);
        app.start_tour();
        assert!(app.church.is_some());
        app.close_down(true);
        assert!(!church.0.join(ON_AIR).exists());
    }

    #[test]
    fn one_setting_nobody_can_read_leaves_the_others() {
        let church = Church::new("settings");
        let app = church.open();
        app.store.set_setting("settings", &serde_json::json!({"church": "Sample Church", "appearance": "Sepia", "bible": "KJV", "verses_per_slide": 3})).expect("saved");
        drop(app);
        let app = church.open();
        assert_eq!((app.settings.church.as_str(), app.settings.verses_per_slide, app.settings.appearance), ("Sample Church", 3, crate::state::Appearance::Auto));
        assert!(!app.first_run, "it is not a new church's");
        assert!(app.store.setting::<serde_json::Value>("settings_unread").is_some());
    }
}
