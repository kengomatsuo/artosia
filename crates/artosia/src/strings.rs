//! Every word the operator reads, in English and in Indonesian. No language is the source the
//! other is translated from: each was written from what the screen has to say
//! (`docs/i18n/brief.json`), the Indonesian by a writer who never saw the English.
//! Counted nouns go through a function: English needs "1 slide" and "2 slides".
#![allow(non_snake_case)]

use crate::languages::{self, Arg, ENGLISH, INDONESIAN, counted, text_arg};

#[cfg(not(test))]
static LANGUAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(ENGLISH);

// Tests run side by side, one thread each: a language per thread keeps one test's Indonesian
// out of another's English.
#[cfg(test)]
thread_local! {
    static LANGUAGE: std::cell::Cell<usize> = const { std::cell::Cell::new(ENGLISH) };
}

/// Chooses the language of every later call by its code. False, and nothing changes, for a code
/// the registry does not know.
pub fn set_language(code: &str) -> bool {
    let Some(at) = languages::index_of(code) else { return false };
    #[cfg(not(test))]
    LANGUAGE.store(at, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    LANGUAGE.with(|language| language.set(at));
    // Markers written into lyrics from here on use this language's names for the sections.
    languages::teach_markers();
    // The window's Han characters are drawn as its language writes them.
    rune::text::set_language(Some(code));
    artosia_core::song::set_marker_words(marker_words());
    artosia_core::song::set_marker_pattern(languages::text(language(), "section_numbered").map(str::to_string));
    true
}

/// The window's names for the kinds of section, in the order of `SectionKind`, for a language
/// that has a table; None for English, whose markers stay `[1]` and `[chorus]`.
fn marker_words() -> Option<[String; 7]> {
    if !languages::has_table(language()) {
        return None;
    }
    Some(["verse", "pre_chorus", "chorus", "bridge", "intro", "ending", "other"].map(|kind| languages::text(language(), &format!("section.{kind}")).unwrap_or_default().to_string()))
}

/// The chosen language's position in `languages::LANGUAGES`.
pub fn language() -> usize {
    #[cfg(not(test))]
    return LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return LANGUAGE.with(|language| language.get());
}

pub fn language_code() -> &'static str {
    languages::LANGUAGES[language()].code
}

/// The two-language switch, kept for the code written before the language was a code.
#[allow(dead_code)]
pub fn set_indonesian(on: bool) {
    set_language(if on { "id" } else { "en" });
}

pub fn indonesian() -> bool {
    language() == INDONESIAN
}

/// One text in English and Indonesian, read through a function so the language can change while
/// the program runs. Any other language reads its table by this key, and English when it lacks it.
macro_rules! text {
    ($name:ident, $en:expr, $id:expr) => {
        pub fn $name() -> &'static str {
            match language() {
                ENGLISH => $en,
                // Indonesian reads its table once it has one, and what is written here until then.
                INDONESIAN => languages::text(INDONESIAN, stringify!($name)).unwrap_or($id),
                other => languages::text(other, stringify!($name)).unwrap_or($en),
            }
        }
    };
}

/// A sentence of a table language. None for English and Indonesian, which the function writes
/// itself, and for a key the table lacks, which the function then writes in English.
fn say(key: &str, case: Option<&str>, count: Option<usize>, args: &[(&str, Arg)]) -> Option<String> {
    let lang = language();
    if !languages::has_table(lang) {
        return None;
    }
    languages::sentence(lang, key, case, count, args)
}

/// What an import of a song folder said, in a table language.
fn import_summary_table(added: usize, updated: usize, kept: usize) -> Option<String> {
    if !languages::has_table(language()) {
        return None;
    }
    let both = [("added", counted("songs", added)), ("updated", counted("songs", updated)), ("kept", counted("songs", kept))];
    let case = match (added, updated) {
        (0, 0) => None,
        (_, 0) => Some("changed_added"),
        (0, _) => Some("changed_updated"),
        _ => Some("changed_both"),
    };
    let changed = case.and_then(|case| say("import_summary", Some(case), None, &both));
    match (case.is_none(), kept) {
        (true, 0) => say("import_summary", Some("nothing_changed"), None, &[]),
        (false, 0) => changed,
        (true, _) => say("import_summary", Some("only_kept"), None, &both),
        (false, _) => say("import_summary", Some("changed_and_kept"), None, &[("changed", text_arg(changed?)), ("kept", counted("songs", kept))]),
    }
}

/// A section's name in a table language: `section.verse` and the others, English where missing.
fn section_label_table(tag: artosia_core::song::Tag) -> String {
    use artosia_core::song::SectionKind;
    let (key, english) = match tag.kind {
        SectionKind::Verse => ("verse", "Verse"),
        SectionKind::PreChorus => ("pre_chorus", "Pre-chorus"),
        SectionKind::Chorus => ("chorus", "Chorus"),
        SectionKind::Bridge => ("bridge", "Bridge"),
        SectionKind::Intro => ("intro", "Intro"),
        SectionKind::Ending => ("ending", "Ending"),
        SectionKind::Other => ("other", "Part"),
    };
    let name = languages::text(language(), &format!("section.{key}")).unwrap_or(english);
    if !(tag.kind == SectionKind::Verse || tag.number > 1) {
        return name.to_string();
    }
    say("section_numbered", None, None, &[("name", text_arg(name)), ("number", text_arg(tag.number))]).unwrap_or_else(|| format!("{name} {}", tag.number))
}

text!(APP_NAME, "Artosia", "Artosia");

// Keys, as printed on a keyboard.
text!(KEY_SEARCH, "Ctrl K", "Ctrl K");
text!(KEY_ENTER, "Enter", "Enter");
text!(KEY_SHOW_NOW, "Ctrl Enter", "Ctrl Enter");
text!(KEY_ADD, "Shift Enter", "Shift Enter");
text!(KEY_SAVE, "Ctrl S", "Ctrl S");
text!(KEY_START_HERE, "Ctrl M", "Ctrl M");

pub fn ctrl_digit(digit: usize) -> String {
    if let Some(text) = say("ctrl_digit", None, None, &[("digit", text_arg(digit))]) {
        return text;
    }
    format!("Ctrl {digit}")
}

// Search.
text!(SEARCH_PLACEHOLDER, "Search songs and the Bible", "Cari lagu atau ayat");
text!(SEARCH_SONGS, "Title or any line of a song", "Cari judul atau satu baris lirik");
text!(SEARCH_RESULTS, "Results", "Hasil");
text!(SCOPE_LABEL, "Search in", "Cari di");
text!(SCOPE_ALL, "All", "Semua");
text!(SCOPE_SONGS, "Songs", "Lagu");
text!(SCOPE_BIBLE, "Bible", "Alkitab");
text!(HINT_OPEN, "Open", "Buka");
text!(HINT_SECTIONS, "Its sections", "Cari bagian");
text!(SEARCH_SECTIONS, "Chorus, verse 2, or any line", "Bait 2, Reff, atau satu baris lirik");
text!(IN_PLAN, "In today's plan", "Sudah ada di acara");
text!(PLAN_CHIP, "Plan", "Di acara");
text!(KIND_LOOK, "Look", "Tampilan");
text!(KIND_BIBLE, "Bible translation", "Versi Alkitab");
text!(COUNTDOWN_DETAIL, "Shows on the projector until it ends", "Tayang di layar sampai waktu habis");
text!(MESSAGE_DETAIL, "Show this message to the room", "Pesan tampil di layar jemaat");

pub fn countdown_for(minutes: u32) -> String {
    if let Some(text) = say("countdown_for", None, Some(minutes as usize), &[("minutes", text_arg(minutes))]) {
        return text;
    }
    if indonesian() {
        return format!("Hitung mundur {minutes} menit");
    }
    if minutes == 1 { "Countdown, 1 minute".to_string() } else { format!("Countdown, {minutes} minutes") }
}
text!(BIBLE_LOADING, "Opening the Bible", "Menyiapkan Alkitab");
text!(OLD_TESTAMENT, "Old Testament", "Perjanjian Lama");
text!(NEW_TESTAMENT, "New Testament", "Perjanjian Baru");

pub fn pick_chapter(book: &str) -> String {
    if let Some(text) = say("pick_chapter", None, None, &[("book", text_arg(book))]) {
        return text;
    }
    if indonesian() {
        return format!("{book}: pilih pasal");
    }
    format!("{book}: pick a chapter")
}
text!(SONGS_EMPTY, "No songs yet", "Belum ada lagu");

pub fn nothing_found(query: &str) -> String {
    if let Some(text) = say("nothing_found", None, None, &[("query", text_arg(query))]) {
        return text;
    }
    if indonesian() {
        return format!("Tidak ada hasil untuk \u{201c}{query}\u{201d}");
    }
    format!("Nothing matches \u{201c}{query}\u{201d}")
}

pub fn new_song_called(title: &str) -> String {
    if let Some(text) = say("new_song_called", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("Buat lagu \u{201c}{title}\u{201d}");
    }
    format!("New song \u{201c}{title}\u{201d}")
}

pub fn songs(count: usize) -> String {
    if let Some(text) = say("songs", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return format!("{count} lagu");
    }
    if count == 1 { "1 song".to_string() } else { format!("{count} songs") }
}

/// The counted noun the plural tests of every language are written against.
#[allow(dead_code)]
pub fn slides(count: usize) -> String {
    if let Some(text) = say("slides", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return format!("{count} slide");
    }
    if count == 1 { "1 slide".to_string() } else { format!("{count} slides") }
}

pub fn chapters(count: usize) -> String {
    if let Some(text) = say("chapters", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return format!("{count} pasal");
    }
    if count == 1 { "1 chapter".to_string() } else { format!("{count} chapters") }
}

pub fn verses(count: usize) -> String {
    if let Some(text) = say("verses", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return format!("{count} ayat");
    }
    if count == 1 { "1 verse".to_string() } else { format!("{count} verses") }
}

// Commands in the search panel.
text!(CMD_NEW_SONG, "New song", "Lagu baru");
text!(CMD_NEW_SONG_DETAIL, "Type or paste the words", "Ketik atau tempel liriknya");
text!(CMD_PASTE_SONG, "Paste lyrics as a song", "Tempel lirik sebagai lagu");
text!(CMD_PASTE_SONG_DETAIL, "Copy lyrics anywhere, then choose this", "Salin liriknya dulu, lalu pilih ini");
text!(CMD_ANNOUNCEMENTS, "Announcements", "Pengumuman");
text!(CMD_ANNOUNCEMENTS_DETAIL, "Notices that loop before the service", "Tayang bergantian sebelum ibadah mulai");
text!(CMD_HEADING, "Add a heading to the plan", "Pemisah acara");
text!(CMD_HEADING_DETAIL, "A divider such as Worship or Word", "Misalnya Pujian dan Firman");
text!(CMD_LOOKS, "Design", "Design");
text!(CMD_LOOKS_DETAIL, "Background, words and logo on the projector", "Background, words and logo on the projector");
text!(CMD_SETTINGS, "Settings", "Settings");
text!(CMD_SETTINGS_DETAIL, "Language, Bible, keys and help", "Language, Bible, keys and help");
text!(CMD_SCREENS, "Screens", "Layar");
text!(CMD_SCREENS_DETAIL, "Choose the projector and the stage screen", "Pilih layar dan monitor panggung");
text!(CMD_REMOTE, "Phone", "Ponsel");
text!(CMD_REMOTE_DETAIL, "Watch the words or control the service from a phone", "Ikut baca atau kendalikan ibadah dari ponsel");
text!(CMD_IMPORT_FOLDER, "Import songs from a folder", "Impor lagu dari folder");
text!(CMD_IMPORT_FOLDER_DETAIL, "A folder of OpenLyrics song files", "Berkas OpenLyrics");
text!(IMPORT_FOLDER_EMPTY, "That folder has no OpenLyrics songs", "Tidak ada berkas OpenLyrics di folder itu");
text!(CMD_IMPORT_ZIP, "Import songs from a zip file", "Import songs from a zip file");
text!(CMD_IMPORT_ZIP_DETAIL, "A downloaded file of songs, as it is", "A downloaded file of songs, as it is");
text!(IMPORT_ZIP_EMPTY, "That zip file has no songs in it", "That zip file has no songs in it");
text!(CMD_IMPORT, "Bring over EasiSlides", "Impor dari EasiSlides");
text!(CMD_IMPORT_DETAIL, "Songs and Bibles from EasiSlides on this computer", "Lagu dan Alkitab di komputer ini");
text!(CMD_STREAM, "Stream and record", "Siaran dan rekaman");
text!(CMD_STREAM_DETAIL, "Send the projector picture to YouTube or a file", "Kirim gambar layar ke situs video atau berkas");
text!(BTN_STREAM, "Stream", "Siaran");
text!(BTN_LISTEN, "Listen", "Dengar");
text!(STREAM_HINT, "The stream shows what the projector shows, with the room's sound.", "Penonton melihat isi layar dan mendengar suara ruangan");
text!(STREAM_ADDRESS, "Stream address", "URL streaming");
text!(STREAM_ADDRESS_HINT, "rtmp://a.rtmp.youtube.com/live2", "rtmp://a.rtmp.youtube.com/live2");
text!(STREAM_KEY, "Stream key", "Kunci streaming");
text!(STREAM_RECORD, "Keep a recording", "Simpan rekaman");
text!(STREAM_RECORD_HINT, "Saved with Artosia's library on this computer", "Disimpan di komputer ini bersama data Artosia");
text!(BTN_STREAM_START, "Start", "Mulai");
text!(BTN_STREAM_STOP, "Stop", "Berhenti");
text!(STREAM_STARTING, "Starting", "Sedang bersiap");
text!(STREAM_RECONNECTING, "The connection dropped. Trying again.", "Koneksi terputus, mencoba lagi");
text!(STREAM_STOPPING, "Finishing", "Sedang menyelesaikan");
text!(STREAM_LOCKED, "Stop the stream to change the quality or the recording", "Stop the stream to change the quality or the recording");
text!(STREAM_ONLY_RECORDING, "Not on air, only recording", "Not on air, only recording");
text!(STREAM_DIED, "The stream stopped by itself. Press Start to go on.", "The stream stopped by itself. Press Start to go on.");
text!(STREAM_NO_ENCODER, "This computer could not make the video for the stream", "This computer could not make the video for the stream");
text!(STREAM_ENCODER_FAILED, "The computer stopped making the video for the stream. Press Start to try again.", "The computer stopped making the video for the stream. Press Start to try again.");
text!(STREAM_BAD_ADDRESS, "The stream address does not work. Check how it is written.", "The stream address does not work. Check how it is written.");
text!(STREAM_UNREACHABLE, "The video site does not answer. Trying again.", "The video site does not answer. Trying again.");
text!(STREAM_REFUSED, "The video site keeps closing the stream. Check the stream key.", "The video site keeps closing the stream. Check the stream key.");
text!(STREAM_SLOW, "The internet is too slow for the stream, so parts of it are skipped", "The internet is too slow for the stream, so parts of it are skipped");
text!(RECORDING_STOPPED, "The recording stopped. Check the space left on this computer.", "The recording stopped. Check the space left on this computer.");
text!(RECORDING_UNCLEAN, "The recording may miss its last second", "The recording may miss its last second");
text!(STREAM_NO_PICTURE, "The projector picture is off, so the stream still shows the last one", "The projector picture is off, so the stream still shows the last one");
text!(
    STREAM_SCREEN_REFUSED,
    "This computer did not share its screen. Stop the stream, start it again and choose the projector's screen.",
    "This computer did not share its screen. Stop the stream, start it again and choose the projector's screen."
);
text!(
    STREAM_SCREEN_FORBIDDEN,
    "The Mac does not let Artosia record the screen yet. Allow it in System Settings, under Privacy & Security.",
    "The Mac does not let Artosia record the screen yet. Allow it in System Settings, under Privacy & Security."
);
text!(STREAM_NO_SOUND, "No microphone was found, so the stream has no sound", "No microphone was found, so the stream has no sound");
text!(STREAM_QUIET, "No sound is coming in. Check the microphone or the mixer.", "No sound is coming in. Check the microphone or the mixer.");
text!(STREAM_MISSING, "This copy of Artosia came without the streaming program.", "Bagian siaran belum terpasang di Artosia ini");
text!(STREAM_NOTHING, "Give an address, or turn on the recording", "Isi URL streaming, atau nyalakan rekaman");

pub fn stream_failed(problem: &str) -> String {
    if let Some(text) = say("stream_failed", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Siaran gagal dimulai: {problem}");
    }
    format!("The stream could not start: {problem}")
}

/// How long the stream has been live, and how many pictures were lost on the way.
pub fn stream_live(seconds: u64, dropped: u64) -> String {
    if let Some(text) = say("stream_live", Some(if dropped == 0 { "none_lost" } else { "some_lost" }), Some(dropped as usize), &[("time", text_arg(languages::clock(seconds))), ("dropped", text_arg(dropped))]) {
        return text;
    }
    if indonesian() {
        return {
            let time = format!("{}:{:02}", seconds / 60, seconds % 60);
            if dropped == 0 { format!("Siaran langsung {time}") } else { format!("Siaran langsung {time}, {dropped} gambar hilang") }
        };
    }
    let time = format!("On air for {}:{:02}", seconds / 60, seconds % 60);
    match dropped {
        0 => time,
        1 => format!("{time}. 1 frame lost"),
        _ => format!("{time}. {dropped} frames lost"),
    }
}
text!(CMD_LISTEN, "Listen to the room", "Dengarkan lewat mikrofon");
text!(CMD_LISTEN_DETAIL, "Suggests the verse or song it hears", "Mengusulkan lagu atau ayat dari suara");
text!(LISTEN_SWITCH, "Listen", "Dengarkan suara");
text!(LISTEN_HINT, "It only suggests. Nothing shows by itself.", "Hanya mengusulkan. Layar tidak berubah sendiri.");
text!(LISTEN_MICROPHONE, "Microphone", "Mikrofon");
text!(LISTEN_DEFAULT, "The computer's own", "Bawaan komputer");
text!(LISTEN_SYSTEM_AUDIO, "System audio", "System audio");
text!(LISTEN_LANGUAGE, "Language", "Bahasa lisan");
text!(LISTEN_INDONESIAN, "Indonesian", "Indonesia");
text!(LISTEN_ENGLISH, "English", "Inggris");
text!(LISTEN_LEVEL, "Sound coming in", "Tingkat suara");
text!(LISTEN_HEARD, "Heard", "Yang terdengar");
text!(LISTEN_NOT_CONNECTED, "That microphone is not connected. Choose another.", "That microphone is not connected. Choose another.");
text!(LISTEN_WOULD_NOT_OPEN, "That microphone would not open. Choose another.", "That microphone would not open. Choose another.");
text!(LISTEN_INPUT_STOPPED, "The microphone stopped. Check its cable.", "The microphone stopped. Check its cable.");
text!(LISTEN_BEAT_ONLY, "This version hears the beat, not words.", "This version hears the beat, not words.");
text!(LISTEN_TOO_SLOW, "This computer reads words too slowly to keep up.", "This computer reads words too slowly to keep up.");
text!(LISTEN_MODEL_DAMAGED, "The speech model is damaged. Download it again.", "The speech model is damaged. Download it again.");
text!(LISTEN_MODEL_MISSING, "To hear words, Artosia needs its speech model, 57 MB", "To hear words, Artosia needs its speech model, 57 MB");
text!(LISTEN_MODEL_BETTER, "This computer can run the better speech model, 190 MB", "This computer can run the better speech model, 190 MB");
pub fn listen_model_failed(why: &str) -> String {
    if let Some(text) = say("listen_model_failed", None, None, &[("why", text_arg(why))]) {
        return text;
    }
    format!("The speech model did not arrive: {why}")
}
text!(LISTEN_PART_LISTENING, "Listening", "Listening");
text!(LISTEN_PART_RECORDINGS, "Recordings", "Recordings");
text!(REC_SWITCH, "Keep recordings", "Keep recordings");
text!(REC_HINT, "Heard phrases and guesses, in a folder on this computer.", "Heard phrases and guesses, in a folder on this computer.");
text!(REC_NONE, "Nothing kept yet", "Nothing kept yet");
text!(REC_OPEN, "Open folder", "Open folder");
text!(REC_MOVE, "Move folder", "Move folder");
text!(REC_SAVE, "Save as one file", "Save as one file");
text!(REC_SAVING, "Saving", "Saving");
text!(REC_DELETE, "Delete all", "Delete all");
text!(REC_DELETED, "Recordings deleted", "Recordings deleted");
text!(REC_FAILED, "Recordings cannot be written there. Move the folder.", "Recordings cannot be written there. Move the folder.");
text!(REC_ON, "Recording", "Recording");
pub fn rec_kept(size: &str) -> String {
    if let Some(text) = say("rec_kept", None, None, &[("size", text_arg(size))]) {
        return text;
    }
    format!("{size} kept")
}
pub fn rec_saved(name: &str) -> String {
    if let Some(text) = say("rec_saved", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Saved as {name}")
}
text!(LISTEN_TEMPO, "Tempo", "Tempo");
text!(LISTEN_BPM, "BPM", "BPM");
text!(LISTEN_TEMPO_HALF, "Half", "Half");
text!(LISTEN_TEMPO_AS_HEARD, "As heard", "As heard");
text!(LISTEN_TEMPO_DOUBLE, "Double", "Double");
text!(LISTEN_BEAT_BLINK, "Live marker follows the beat", "Live marker follows the beat");
text!(LISTEN_BEAT_BLINK_HINT, "A gentle pulse, just for fun.", "A gentle pulse, just for fun.");
text!(CMD_UPDATE, "Check for a new version", "Periksa pembaruan");
text!(CMD_UPDATE_DETAIL, "Artosia also checks by itself at each start", "Artosia juga memeriksa sendiri saat dibuka");

pub fn update_ready(version: &str) -> String {
    if let Some(text) = say("update_ready", None, None, &[("version", text_arg(version))]) {
        return text;
    }
    if indonesian() {
        return format!("Artosia {version} siap");
    }
    format!("Artosia {version} is ready")
}

pub fn update_none(version: &str) -> String {
    if let Some(text) = say("update_none", None, None, &[("version", text_arg(version))]) {
        return text;
    }
    if indonesian() {
        return format!("Versi {version} adalah yang terbaru");
    }
    format!("Version {version} is the newest")
}
text!(CMD_KEYS, "Keyboard shortcuts", "Tombol pintas");
text!(CMD_KEYS_DETAIL, "Every key Artosia answers to", "Semua tombol yang dikenali Artosia");
text!(CMD_START, "Start the service", "Mulai ibadah");
text!(CMD_START_DETAIL, "Show the first thing in the plan", "Yang pertama di acara tayang di layar");
text!(CMD_PREVIOUS, "Previous slide", "Kembali");
text!(CMD_PREVIOUS_DETAIL, "Go back one slide", "Mundur satu slide");
text!(CMD_NEXT_DETAIL, "Go on one slide", "Maju satu slide");
text!(CMD_BLACK_DETAIL, "Turn the projector black, or bring it back", "Layar jadi hitam. Pilih lagi untuk batal");
text!(CMD_CLEAR_DETAIL, "Hide the words and keep the background", "Teks hilang, latar tetap tayang");
text!(CMD_LOGO_DETAIL, "Show the logo in place of the slide", "Logo gereja menggantikan slide di layar");
text!(CMD_STOP_COUNTDOWN, "Stop the countdown", "Hentikan hitung mundur");
text!(CMD_STOP_COUNTDOWN_DETAIL, "Take the countdown off the projector", "Hitungan hilang dari layar");
text!(CMD_MESSAGE, "Message to the room", "Message to the room");
text!(CMD_STAGE_MESSAGE, "Message to the musicians", "Message to the musicians");
text!(CMD_HIDE_MESSAGE, "Hide the message", "Sembunyikan pesan");
text!(CMD_HIDE_MESSAGE_DETAIL, "Take the message off the screens", "Pesan hilang dari setiap layar");
text!(CMD_EDIT_SONG, "Edit this song", "Edit lagu");
text!(CMD_EDIT_SONG_DETAIL, "Change the words of the open song", "Perbaiki lirik lagu yang terbuka");
text!(CMD_UNDO_DETAIL, "Take back the last removal", "Mengembalikan yang terakhir dihapus");
text!(CMD_LOOP, "Loop the announcements", "Putar pengumuman");
text!(CMD_LOOP_DETAIL, "Show each one in turn until you stop", "Tayang bergantian sampai dihentikan");

// Top bar and status bar.
text!(BTN_LOOK, "Design", "Design");
text!(TAB_PLAN, "Service plan", "Service plan");
text!(TAB_CALENDAR, "Calendar", "Calendar");
text!(TAB_PEOPLE, "Members", "Members");
text!(TAB_GIVING, "Offerings", "Offerings");
text!(BTN_SETTINGS, "Settings", "Settings");
text!(DESIGN_BACKGROUND, "Background", "Background");
text!(DESIGN_TEXT, "Words", "Words");
text!(SETTINGS_SONGS, "Songs", "Songs");
text!(SETTINGS_ABOUT, "About", "About");
pub fn about_version(version: &str) -> String {
    if let Some(text) = say("about_version", None, None, &[("version", text_arg(version))]) {
        return text;
    }
    if indonesian() {
        return format!("Artosia {version}");
    }
    format!("Artosia {version}")
}
text!(BTN_SCREENS, "Screens", "Layar");
text!(BTN_PHONE, "Phone", "Remote HP");
text!(HINT_KEYS, "Keys", "Tombol");
text!(OUTPUT_OFF, "The projector is off", "Layar dimatikan");
text!(OUTPUT_PRACTICE, "Practice: nothing reaches a real screen", "Practice: nothing reaches a real screen");
text!(OUTPUT_STARTING, "Starting the projector", "Layar sedang dinyalakan");
text!(OUTPUT_MISSING, "The projector program is missing from Artosia's folder", "Program layar tidak ada di folder Artosia");
text!(OUTPUT_KEEPS_CLOSING, "The projector keeps closing as it starts", "Program layar terus menutup sendiri setelah mulai");

pub fn output_failed(problem: &str) -> String {
    if let Some(text) = say("output_failed", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Layar gagal dinyalakan: {problem}");
    }
    format!("The projector could not start: {problem}")
}
text!(OUTPUT_NO_SCREEN, "No second screen yet", "Belum ada layar kedua");
text!(OUTPUT_HERE, "Projector showing on this screen", "Layar ditampilkan di jendela ini");
text!(OUTPUT_STUCK, "The projector is not answering", "Layar tidak merespons");
text!(REMOTE_ON, "Phones can connect", "Ponsel bisa tersambung");

pub fn output_on_screen(number: usize) -> String {
    if let Some(text) = say("output_on_screen", None, None, &[("number", text_arg(number))]) {
        return text;
    }
    if indonesian() {
        return format!("Tayang di layar {number}");
    }
    format!("Projector on screen {number}")
}

pub fn library_in_memory(problem: &str) -> String {
    if let Some(text) = say("library_in_memory", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Pustaka gagal dibuka. Pekerjaan sesi ini hilang saat ditutup: {problem}");
    }
    format!("The library could not be opened, so nothing will be saved: {problem}")
}

// Plan.
text!(PLAN_EMPTY, "Nothing planned yet", "Acara masih kosong");
text!(PLAN_ADD, "Add to the plan", "Tambah ke acara");
text!(PLAN_NEW, "Start a new plan", "Acara baru");
text!(PLAN_ITEM_MENU, "More", "Opsi");
text!(PLAN_MOVE_UP, "Move up", "Naikkan");
text!(PLAN_MOVE_DOWN, "Move down", "Turunkan");
text!(PLAN_REMOVE, "Remove", "Keluarkan");
text!(PLAN_MISSING, "Deleted", "Hilang");
text!(PLAN_HEADING_NEW, "Heading", "Pemisah baru");
text!(PLAN_HEADING_RENAME, "Rename", "Rename");
text!(PLAN_HEADING_WORSHIP, "Worship", "Pujian");
text!(PLAN_HEADING_WORD, "Word", "Firman");
// Several plans, one for each service. The Indonesian slots hold the English until a person writes them from the briefs.
text!(PLANS_TITLE, "Plans", "Plans");
text!(PLANS_TODAY, "Today", "Today");
text!(PLANS_NO_DAY, "No day yet", "No day yet");
text!(PLAN_DUPLICATE, "Duplicate plan", "Duplicate plan");
text!(PLAN_RENAME, "Day and time", "Day and time");
text!(PLAN_DELETE, "Delete plan", "Delete plan");
text!(PLAN_NEW_DETAIL, "Start a plan for another service", "Start a plan for another service");
text!(PLAN_DAY, "Day", "Day");
text!(PLAN_HOUR, "Hour", "Hour");
text!(PLAN_MINUTE, "Minute", "Minute");
text!(PLAN_NAME_LABEL, "Name, if it has one", "Name, if it has one");
/// The days of the week, Monday first, as a plan's day is stored.
const WEEKDAYS_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
pub fn WEEKDAYS() -> &'static [&'static str; 7] {
    if languages::has_table(language()) {
        return languages::weekdays(language(), &WEEKDAYS_EN);
    }
    &WEEKDAYS_EN
}
/// A month's short name (January is 1), as the language abbreviates it.
pub fn month_short(month: u8) -> &'static str {
    &artosia_core::cldr::short(language_code()).months[usize::from(month.clamp(1, 12)) - 1]
}

/// A weekday's short name (0 is Sunday), as the language abbreviates it.
pub fn weekday_short(weekday: u8) -> &'static str {
    &artosia_core::cldr::short(language_code()).days[usize::from(weekday % 7)]
}

/// A time of day as the language writes it: 07:00, and 07.00 where a dot is used.
pub fn time_of_day(hour: u8, minute: u8) -> String {
    if let Some(text) = say("time_of_day", None, None, &[("hour", text_arg(format!("{hour:02}"))), ("minute", text_arg(format!("{minute:02}")))]) {
        return text;
    }
    format!("{hour:02}:{minute:02}")
}
/// A weekly service by its day and time: Sunday 07:00.
pub fn service_slot(day: &str, time: &str) -> String {
    if let Some(text) = say("service_slot", None, None, &[("day", text_arg(day)), ("time", text_arg(time))]) {
        return text;
    }
    format!("{day} {time}")
}
// A plan's own look. The Indonesian slots hold the English until a person writes them from the briefs.
text!(LOOK_FOR_USUAL, "The usual look", "The usual look");
text!(LOOK_FOR_PLAN, "This plan's own look", "This plan's own look");
text!(PLAN_OWN_LOOK, "Has its own look", "Has its own look");
text!(KIND_PLAN, "Plan", "Plan");

// A song in several languages (board card MULTI1).
text!(LANGUAGE_ADD, "Add lyric language", "Tambah bahasa lirik");
text!(LANGUAGE_PICK_TITLE, "Which lyric language to add?", "Tambah bahasa lirik apa?");
text!(LANGUAGE_FILTER, "Type a language's name", "Ketik nama bahasa");
text!(LANGUAGE_REMOVE, "Remove lyric language", "Hapus bahasa lirik");
text!(LANGUAGES_ON_SLIDE, "Lyric languages on slides", "Bahasa lirik di slide");
text!(LANGUAGES_HINT, "A song with these lyric languages puts them on one slide, top to bottom.", "Lagu yang punya bahasa ini tayang bersama di satu slide, urut dari atas ke bawah");
text!(LANGUAGES_USUAL, "Usual lyric languages", "Seperti biasa");
text!(LANGUAGES_THIS_PLAN, "Chosen for this plan", "Khusus rundown ini");
text!(LIVE_LANGUAGES, "Lyric languages on screen", "Bahasa lirik yang tayang");
text!(CMD_ALL_LANGUAGES, "Show all lyric languages", "Tayangkan semua bahasa lirik");
text!(ONBOARD_SING_TITLE, "Which languages does your church sing in?", "Gerejamu menyanyi dalam bahasa apa saja?");
text!(ONBOARD_SING_HINT, "A song in these languages puts them on one slide. You can change this later", "Lagu yang punya bahasa ini tayang bersama di satu slide. Pilihan ini bisa diubah nanti");

/// The toast after a plan went back to the church's usual languages.
pub fn languages_own_dropped(name: &str) -> String {
    if let Some(text) = say("languages_own_dropped", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("{name} uses the usual lyric languages again")
}

/// The placeholder of the empty field of a language just added to a song.
pub fn editor_language_empty(language: &str) -> String {
    if let Some(text) = say("editor_language_empty", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("Type or paste the words in {language}, marked the way the first one is.")
}

/// The toast after a language's words were taken out of a song.
pub fn language_removed(language: &str) -> String {
    if let Some(text) = say("language_removed", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("Removed the {language} lyrics")
}

/// The status line while one language is showing alone.
pub fn only_language_showing(language: &str) -> String {
    if let Some(text) = say("only_language_showing", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("Showing only {language} lyrics")
}

/// The same line while the live song has no words in that language, so the room sees its others.
pub fn only_language_missing(language: &str) -> String {
    if let Some(text) = say("only_language_missing", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("This song has no {language} lyrics")
}

/// The chip on a search result that was found by a line in another language of the song.
pub fn match_language(language: &str) -> String {
    if let Some(text) = say("match_language", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("{language} lyrics")
}

/// The command that shows one language alone.
pub fn cmd_only_language(language: &str) -> String {
    if let Some(text) = say("cmd_only_language", None, None, &[("language", text_arg(language))]) {
        return text;
    }
    format!("Show only {language} lyrics")
}

/// The toast after a plan goes back to the usual look.
pub fn look_own_dropped(name: &str) -> String {
    if let Some(text) = say("look_own_dropped", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("{name} uses the usual look again")
}

pub fn plan_deleted(name: &str) -> String {
    if let Some(text) = say("plan_deleted", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Deleted plan {name}")
}

pub fn added_to_plan(title: &str) -> String {
    if let Some(text) = say("added_to_plan", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("\u{201c}{title}\u{201d} masuk ke acara");
    }
    format!("Added {title} to the plan")
}

pub fn removed_from_plan(title: &str) -> String {
    if let Some(text) = say("removed_from_plan", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("\u{201c}{title}\u{201d} keluar dari acara");
    }
    format!("Removed {title}")
}

// Slides.
text!(START_TITLE, "What do you want to show?", "Mau menayangkan apa?");
text!(START_HINT, "or just start typing", "atau langsung ketik");
text!(CMD_TOUR, "Take the tour", "Take the tour");
text!(CMD_TOUR_DETAIL, "Five short stops through this window", "Five short stops through this window");
text!(TOUR_SKIP, "Skip", "Skip");
text!(GUIDE_SERVICE, "Run a service", "Run a service");
text!(HELP_SERVICE, "Send a song to the projector, follow the singing slide by slide, and hide the screen while someone prays or talks.", "Put a song on the projector, move through it, and make the screen dark when nobody should read.");
text!(CMD_LESSONS, "Lessons", "Lessons");
text!(CMD_LESSONS_DETAIL, "Short films of every part, each one yours to try", "Every part of Artosia, shown step by step");
text!(GUIDE_ALL, "All lessons", "All lessons");
text!(GUIDE_SERVICE_PICK, "Press this song", "Press this song");
text!(GUIDE_SERVICE_PICK_MORE, "Its slides open in Preview, where only you can see them.", "It opens in Preview, and only you can see it");
text!(GUIDE_SERVICE_PREVIEW, "These are the song's slides", "Its slides are here, in the order you will sing");
text!(GUIDE_SERVICE_PREVIEW_MORE, "The outlined one goes up first. Press another one to begin there instead.", "The outlined slide goes up first. Press another one to begin there");
text!(GUIDE_SERVICE_SHOW, "Press Show", "Press Show");
text!(GUIDE_SERVICE_SHOW_MORE, "The slide appears on the projector, and Preview moves on to the next item. The Enter key does the same.", "Everyone in the room now sees it. The Enter key does the same");
text!(GUIDE_SERVICE_NEXT, "Press Next when the singing moves on", "Press Next when the singing moves on");
text!(GUIDE_SERVICE_NEXT_MORE, "The following slide replaces it at once. The Space bar does the same, and Prev goes one back.", "The Space bar does the same, and Prev goes back");
text!(GUIDE_SERVICE_BLACK, "Press Black", "Press Black");
text!(GUIDE_SERVICE_BLACK_MORE, "The projector goes dark for a prayer or a talk. The slide waits behind it.", "The room's screen goes dark, for a prayer or a talk");
text!(GUIDE_SERVICE_BACK, "Press Black again", "Press Black again");
text!(GUIDE_SERVICE_BACK_MORE, "The same slide returns, so you never have to look for your place.", "The slide comes back where you left it");
text!(GUIDE_SERVICE_COLOURS, "Red is on the projector, yellow is hidden", "Red means the room can see it");
text!(GUIDE_SERVICE_COLOURS_MORE, "The title is red while everyone can see the slide, and yellow while Black or No text covers it.", "Yellow means it is hidden for now, by Black, No text or Logo");
text!(GUIDE_SERVICE_AFTER, "Preview already holds the next item", "Preview already holds what comes next");
text!(GUIDE_SERVICE_AFTER_MORE, "When this song ends, press Show again. A whole service is just that: Show, then Next until the song is over.", "When the song ends, press Show again. That is the whole service");
text!(GUIDE_PLAN_ORDER, "Drag a line to move it", "Drag an item to change the order");
text!(GUIDE_PLAN_ORDER_MORE, "The others step aside as you go. The three dots beside a line take it out again.", "The three dots beside it take it out, or start a song at its chorus");
text!(GUIDE_PLAN_OTHERS, "Each service has a plan of its own", "Every service has a plan of its own");
text!(GUIDE_PLAN_OTHERS_MORE, "The plus makes one for another day and time. Press a name to go to that plan.", "The plus starts one for next Sunday, and a press opens another");
text!(GUIDE_NOTICE_STYLE, "Press a style to change how it looks", "Press a style to change how it looks");
text!(GUIDE_NOTICE_STYLE_MORE, "The slide changes at once. The two buttons above it give that style to all your announcements, or to this plan's.", "The two buttons above give the same style to every announcement, or to this plan's");
text!(GUIDE_NOTICE_SHOW, "Show it now, or start the loop", "Put announcements on the screen from here");
text!(GUIDE_NOTICE_SHOW_MORE, "The loop changes the announcements by itself while people come in. The other button puts up only this one.", "Show now puts up this one. The loop changes them by itself before the service");
text!(GUIDE_LOOK_PICK, "Press a background to try it", "Choose a background, then the words and the logo");
text!(GUIDE_LOOK_PICK_MORE, "The large slide changes at once, so you see what the room will get. Words and logo are in the tabs above.", "The large slide shows each change at once");
text!(GUIDE_CAL_SAVE, "Name it, pick the time, then save", "Save puts it in the calendar");
text!(GUIDE_CAL_SAVE_MORE, "It appears in the calendar at once, and in the schedule that the room sees.", "The schedule announcement lists it from then on");
text!(GUIDE_PEOPLE_SAVE, "Type the name, pick the day, then save", "Save adds the person");
text!(GUIDE_PEOPLE_SAVE_MORE, "In the week of that birthday the name comes up in the announcements by itself.", "Their name comes up by itself in the week of their birthday");
text!(GUIDE_GIVING_SAVE, "Type the amount, then save", "Save records the gift");
text!(GUIDE_GIVING_SAVE_MORE, "The totals change at once, here and on the offering slide.", "The offering announcement counts it in");
text!(GUIDE_SCREENS_OPEN, "Press here to set up the projector", "Tekan tombol berlingkar untuk atur proyektor");
text!(GUIDE_SCREENS_OPEN_MORE, "It opens the list of screens plugged into this computer.", "Pilih monitor untuk jemaat dan monitor untuk panggung");
text!(GUIDE_OPEN_SEARCH, "Open search", "Buka pencarian");
text!(WHATSNEW_TRY, "Try it", "Coba sekarang");
text!(CMD_WHATSNEW, "What's new", "Yang baru");
text!(CMD_WHATSNEW_DETAIL, "Shows what this version brought, with a short clip of each", "Fitur baru versi ini, masing-masing dengan klip singkat");
text!(HELP_NOTICES, "Slides for before the service. The schedule, birthdays and offerings write themselves from the other pages.", "Slide yang tayang sebelum ibadah dan di sela bagiannya: sambutan, jadwal, ulang tahun, persembahan.");
text!(HELP_LOOK, "How slides look on the projector: what is behind the words, their letters and colour, and your logo.", "Tema mengatur isi layar proyektor: gambar atau video latar, jenis huruf dan warna teks, serta logo.");
text!(HELP_PLAN, "Everything you will show, in the order of the service. You work down it from top to bottom.", "Urutan ibadah: lagu, bacaan Alkitab, pengumuman, video, dan scene, tayang satu per satu.");
text!(GUIDE_NOTICE_NEW, "Press here for a new announcement", "Tekan tombol berlingkar untuk tambah pengumuman");
text!(GUIDE_NOTICE_NEW_MORE, "You choose from six kinds, each drawn the way it will look.", "Mulai dari templat atau tulis yang sederhana");
text!(GUIDE_LOOK_FOR, "For every service, or only this one", "Satu tema untuk semua ibadah, atau hanya ibadah ini");
text!(GUIDE_LOOK_FOR_MORE, "The first button sets the look you always use. The second changes this plan alone, for Easter or a wedding.", "Ibadah dengan tema sendiri tetap memakainya saat kamu pindah ibadah");
text!(GUIDE_PLAN_EXPLAIN, "Press a line to open it", "Semua untuk ibadah ini masuk ke daftar ini");
text!(GUIDE_PLAN_EXPLAIN_MORE, "Songs, Bible readings, announcements and videos all wait here until you need them.", "Lagu, bacaan Alkitab, pengumuman, video, scene, berurutan");
text!(GUIDE_PLAN_ADD, "Press here to add something", "Tekan tombol berlingkar untuk tambah ke ibadah");
text!(GUIDE_PLAN_ADD_MORE, "Choose a song, a reading, a video or a heading, and it joins the plan.", "Pilih yang mau ditambah dari daftar yang terbuka");
text!(HELP_SCREENS, "Tells Artosia which screen is the projector and which one the musicians look at.", "Atur monitor mana yang dilihat jemaat dan mana yang dilihat pemusik di panggung.");
text!(
    HELP_PHONE,
    "People follow the words on their own phones, and whoever leads changes slides and words from theirs. A phone needs only its browser.",
    "Jemaat ikut baca di ponsel masing-masing, dan pemimpin bisa ganti slide dan ubah teks dari ponselnya. Tidak perlu memasang aplikasi."
);
text!(HELP_LISTEN, "Listens through a microphone and suggests the song or verse it hears. It never shows anything by itself.", "Mendengarkan ruangan lewat mikrofon, lalu menyarankan lagu atau ayat. Tidak menampilkan apa pun sendiri.");
text!(GUIDE_SCREENS_SWITCH, "This switch turns the projector on and off", "Saklar ini menyalakan dan mematikan proyektor");
text!(GUIDE_SCREENS_SWITCH_MORE, "Off, nothing you do reaches the room, which is handy while you practise.", "Saat mati, tidak ada yang sampai ke layar jemaat");
text!(GUIDE_PHONE_OPEN, "Press here to use a phone", "Tekan tombol berlingkar untuk buka remote ponsel");
text!(GUIDE_PHONE_OPEN_MORE, "Phones can then follow the words, or change the slides.", "Setelah itu ponsel bisa ikut baca, atau mengganti slide.");
text!(GUIDE_PHONE_SWITCH, "Switch it on and scan one of the codes", "Nyalakan, lalu pindai kodenya dengan kamera ponsel");
text!(GUIDE_PHONE_SWITCH_MORE, "The left code is for everyone to read along. The right one is for whoever leads.", "Kode kiri untuk jemaat ikut baca. Kode kanan untuk yang memimpin.");
text!(GUIDE_LISTEN_OPEN, "Press here to let it listen", "Tekan tombol berlingkar untuk buka mikrofon");
text!(GUIDE_LISTEN_OPEN_MORE, "With a microphone in the room, Artosia can follow what is sung and read.", "Program mendengar ruangan lewat mikrofon");
text!(GUIDE_LISTEN_MICS, "Pick the microphone that hears the room", "Pilih mikrofon yang menangkap suara ruangan");
text!(GUIDE_LISTEN_MICS_MORE, "The bar moves when it hears something. Suggestions then appear above Preview, for you to press or ignore.", "Hasilnya muncul sebagai saran di atas Preview, tidak ada yang langsung tayang");
text!(GUIDE_SCREENS_JOBS, "Give each screen its job", "Beri tiap monitor tugasnya");
text!(GUIDE_SCREENS_JOBS_MORE, "One shows the slides to the room. The other shows musicians the words, the next slide and a clock.", "Proyektor untuk jemaat, Panggung untuk pemusik, atau Tidak dipakai");
text!(HELP_STREAM, "Sends the projector's picture and the room's sound to YouTube or another video site, live.", "Kirim gambar proyektor dan suara ruangan secara langsung ke situs video.");
text!(HELP_WEB, "Finds a song's words on the internet and puts them in your songs, already divided into slides.", "Cari lirik sebuah lagu di internet, periksa, lalu impor ke daftar lagu.");
text!(HELP_PPTX, "Turns a PowerPoint file into announcements, either exactly as it was made or redrawn in your own style.", "Impor PowerPoint apa adanya, atau susun ulang tulisannya dengan tampilan program.");
text!(GUIDE_STREAM_OPEN, "Press here to broadcast the service", "Tekan tombol berlingkar untuk buka streaming");
text!(GUIDE_STREAM_OPEN_MORE, "People at home then watch the same slides you show, with the sound of the room.", "Gambar proyektor tayang langsung bersama suara ruangan");
text!(GUIDE_STREAM_FIELDS, "Paste the address and the key", "Tempel URL dan kunci dari situs video");
text!(GUIDE_STREAM_FIELDS_MORE, "Your video site shows both on its page for going live. You paste them once, and Artosia remembers.", "Keduanya ada di halaman siaran langsung situs videonya.");
text!(GUIDE_STREAM_START, "Press start when the service begins", "Tekan Mulai streaming saat ibadah dimulai");
text!(GUIDE_STREAM_START_MORE, "The same button stops it. Recording keeps a copy on this computer as well.", "Dengan rekaman aktif, file video tersimpan di komputer ini.");
text!(GUIDE_WEB_OPEN, "Press here to find a song online", "Tekan tombol berlingkar untuk cari lagu di internet");
text!(GUIDE_WEB_OPEN_MORE, "You type its name, and Artosia looks through several song sites for you.", "Program mencari di situs lagu dan menampilkan liriknya.");
text!(GUIDE_WEB_FIND, "Type a title, a hymn number or a link", "Ketik judul lagu, nomor KJ, atau alamat halaman web");
text!(GUIDE_WEB_FIND_MORE, "Press a result to read its words on the right before you take it.", "Pilih hasilnya, liriknya muncul di kanan");
text!(GUIDE_WEB_BROWSER, "Not there? Look in your own browser", "Tidak ketemu? Cari di peramban");
text!(GUIDE_WEB_BROWSER_MORE, "Copy the address of the page you find and paste it here. Artosia reads the words from it.", "Salin alamat halaman pilihan, lalu tempel di kolom pencarian ini");
text!(GUIDE_WEB_IMPORT, "Press to keep the song", "Impor menambahkan lagu ke lagu gereja");
text!(GUIDE_WEB_IMPORT_MORE, "It joins your songs, and search finds it from now on, even without internet.", "Periksa dulu liriknya. Belum ada yang tersimpan sebelum ditekan.");
text!(GUIDE_PPTX_OPEN, "Press here and choose a PowerPoint file", "Tekan tombol berlingkar, lalu pilih file PowerPoint");
text!(GUIDE_PPTX_OPEN_MORE, "You see its slides first. Nothing is added until you agree.", "Slide-nya tampil dulu, sebelum ada yang ditambahkan");
text!(GUIDE_PPTX_WAY, "Keep it as made, or pick a style", "Slide dibiarkan apa adanya, atau disusun ulang");
text!(GUIDE_PPTX_WAY_MORE, "A style draws the words again, large and clear. Names and amounts it finds are offered to your lists.", "Susun ulang memakai tampilan program, dan isi tabel ditawarkan ke Jemaat dan Persembahan");
text!(GUIDE_PPTX_IMPORT, "Press to add the slides", "Impor menambahkan slide ke pengumuman");
text!(GUIDE_PPTX_IMPORT_MORE, "They join your announcements, and you can change them like any other.", "Belum ada yang ditambahkan sebelum ditekan");
text!(HELP_SONGS, "Your church's own songs. Write one once, and it is there for every service.", "Tulis lagu sekali, lengkap dengan bait dan reff, lalu tampilkan kapan saja.");
text!(HELP_BIBLE, "Finds any passage by book, chapter and verse, or by words you remember from it.", "Cari ayat dari nama kitab, pasal, dan ayat, atau dari kata-katanya.");
text!(GUIDE_SONG_NEW, "Press here to write a song", "Tekan tombol berlingkar untuk tulis lagu baru");
text!(GUIDE_SONG_NEW_MORE, "You can type the words, or paste them from anywhere.", "Liriknya juga bisa ditempel dari mana saja.");
text!(GUIDE_SONG_WORDS, "Type or paste the words here", "Ketik atau tempel lirik di sini");
text!(GUIDE_SONG_WORDS_MORE, "Leave an empty line, and what follows goes on a slide of its own.", "Baris kosong memulai slide berikutnya.");
text!(GUIDE_SONG_PARTS, "Say which part this is", "Beri nama tiap bagian: bait, reff, bridge");
text!(GUIDE_SONG_PARTS_MORE, "Mark the verse and the chorus, and Artosia can repeat the chorus for you. Each part gets its own colour.", "Taruh kursor di satu bagian, lalu tekan tombol namanya.");
text!(GUIDE_SONG_SAVE, "Press save, and it is yours", "Simpan menambah lagu ke daftar lagu gereja");
text!(GUIDE_SONG_SAVE_MORE, "Search finds the song by its title or by any words in it.", "Lalu pencarian menemukannya lewat judul atau liriknya.");
text!(GUIDE_BIBLE_OPEN, "Press here to open the Bible", "Tekan tombol berlingkar untuk cari ayat Alkitab");
text!(GUIDE_BIBLE_OPEN_MORE, "It opens in the translation your church reads.", "Ayat tampil dalam terjemahan Alkitab pilihan gereja.");
text!(GUIDE_BIBLE_BOOKS, "Press a book, a chapter, then the verses", "Pilih kitab, lalu pasal dan ayatnya");
text!(GUIDE_BIBLE_BOOKS_MORE, "The passage opens in Preview, already divided into slides.", "Ayatnya lalu masuk ke Preview, siap tampil.");
text!(GUIDE_BIBLE_TYPE, "Or just type it", "Atau ketik rujukan, atau kata dari ayatnya");
text!(GUIDE_BIBLE_TYPE_MORE, "Write a reference like John 3:16, or a few words of the verse, and press Enter.", "Misalnya Yohanes 3:16, atau kata yang teringat.");
text!(PART_NEW, "New part", "Bagian baru");
text!(EDITOR_DETAILS, "Details", "Detail lagu");
text!(PART_REMOVED, "Part removed", "Bagian dihapus");
text!(TOUR_END, "End tour", "Akhiri");
text!(PART_TOO_LONG, "Too long for the screen", "Kepanjangan di proyektor");
text!(PART_SPLIT, "Split", "Pisah");
text!(UPDATE_BUTTON, "Update ready", "Pembaruan");
text!(UPDATE_CARD_HINT, "Restarting takes a few seconds. The projector comes back on its own.", "Mulai ulang hanya butuh beberapa detik. Proyektor menyala lagi sendiri.");
text!(UPDATE_RESTART, "Restart now", "Mulai ulang");
text!(UPDATE_LATER, "Later", "Nanti");
text!(UPDATE_RESTART_FAILED, "Could not restart. Close Artosia and open it again to update.", "Gagal memulai ulang. Tutup program lalu buka lagi untuk memperbarui.");
text!(LOOK_MOVING, "Moving", "Latar bergerak");
text!(LOOK_MOVING_COLOURS, "Colours", "Warna");
text!(LOOK_MOVING_PACE, "Speed", "Kecepatan");
text!(LIVE_FLOW, "Flow", "Arus");
text!(LIVE_AURORA, "Aurora", "Aurora");
text!(LIVE_INK, "Ink", "Tinta");
text!(LIVE_SEA, "Waves", "Ombak");
text!(LIVE_GLASS, "Glass", "Kaca patri");
text!(LIVE_LAVA, "Lava", "Lava");
text!(LIVE_STARS, "Stars", "Bintang");
text!(LIVE_KALEIDOSCOPE, "Kaleidoscope", "Kaleidoskop");
text!(PACE_SLOW, "Slow", "Lambat");
text!(PACE_NORMAL, "Normal", "Sedang");
text!(PACE_FAST, "Fast", "Cepat");
text!(COLOURS_DUSK, "Dusk", "Senja");
text!(COLOURS_OCEAN, "Ocean", "Samudra");
text!(COLOURS_FOREST, "Forest", "Hutan");
text!(COLOURS_EMBER, "Ember", "Bara");
text!(COLOURS_ROYAL, "Royal", "Kerajaan");
text!(COLOURS_NIGHT, "Night", "Malam");
text!(COLOURS_GLASS, "Glass", "Kaca patri");
text!(COLOURS_DAWN, "Dawn", "Fajar");
text!(DROP_HINT, "Release to add to Artosia", "Lepas untuk tambah ke Artosia");
text!(DOUBLE_CLICK_SHOWS, "Double-click shows an item", "Klik dua kali menayangkan item");
text!(DOUBLE_CLICK_SHOWS_HINT, "On: double-click shows a plan item. Off: it opens in Preview only", "Aktif: klik dua kali menayangkan item. Mati: hanya dibuka di Preview");
text!(DROP_TO_PREVIEW, "Drop to open in Preview", "Lepas untuk lihat di Preview");
text!(DROP_TO_LIVE, "Drop to show on projector", "Lepas untuk menayangkan");
text!(SPLIT_PLAN, "Resize plan column", "Lebar kolom rundown");
text!(SPLIT_PANES, "Resize Preview and Live", "Lebar Preview dan Live");
text!(GUIDE_HELP, "Help", "Bantuan");
text!(GUIDE_SHOW_ME, "Show me", "Tunjukkan caranya");
text!(HELP_CALENDAR, "Your services and events, entered once. The schedule announcement is written from them.", "Kalender berisi ibadah dan acara gereja, cukup diisi sekali. Slide pengumuman jadwal terisi sendiri.");
text!(HELP_PEOPLE, "Your people and their birthdays. The birthday announcement finds the names for each week here.", "Daftar nama dan tanggal lahir jemaat. Slide pengumuman ulang tahun membacanya dari sini.");
text!(HELP_GIVING, "What your church receives, written down as it comes in. The offering announcement adds it up.", "Catatan persembahan beserta jumlahnya. Totalnya dihitung sendiri untuk slide pengumuman.");
text!(GUIDE_CAL_NEW, "Press here to add an event", "Tekan tombol berlingkar untuk tambah acara");
text!(GUIDE_CAL_NEW_MORE, "A weekly service is entered once. It then repeats by itself.", "Kamu pilih hari dan jamnya. Ibadah mingguan cukup dicatat sekali.");
text!(GUIDE_PEOPLE_ADD, "Press here to add a person", "Tekan tombol berlingkar untuk tambah jemaat");
text!(GUIDE_PEOPLE_ADD_MORE, "A name and a birthday are enough.", "Ketik namanya, lalu pilih tanggal lahir.");
text!(GUIDE_GIVING_ADD, "Press here to write down a gift", "Tekan tombol berlingkar untuk catat persembahan");
text!(GUIDE_GIVING_ADD_MORE, "The amount is all it needs. A giver's name is optional.", "Ketik jumlahnya. Total dihitung sendiri.");
text!(GUIDE_TPL_USE, "Press the service schedule", "Tekan jenis yang kamu perlukan");
text!(GUIDE_TPL_USE_MORE, "It fills itself from your calendar, so you never type it. Birthdays and offerings do the same.", "Isinya terisi sendiri dari data gerejamu.");
text!(TOUR_DONE, "Done", "Done");
text!(TOUR_PLAN, "The plan is your service, top to bottom", "The plan holds everything you will show, in order.");
text!(TOUR_PLAN_MORE, "Press a line and its slides open beside it. Nobody in the room sees them yet.", "Drag an item to move it.");
text!(TOUR_PREVIEW, "Preview is what you are about to show", "Preview is the slide that comes next.");
text!(TOUR_PREVIEW_MORE, "Press any slide here to begin from that one. The projector does not change until you say so.", "Nothing here reaches the room.");
text!(TOUR_SHOW, "Show puts it on the projector", "Show moves Preview into Live.");
text!(TOUR_SHOW_MORE, "The outlined slide goes up for everyone, and Preview moves on to the next item by itself.", "The room sees it only while the projector is on.");
text!(TOUR_LIVE, "These buttons work the projector", "Live is what the room sees right now.");
text!(TOUR_LIVE_MORE, "Next and Prev change the slide. Black hides it for a while, and Live switches the projector off and on.", "The Live button switches the projector on and off.");
text!(TOUR_SEARCH, "Not in the plan? Search for it", "Search finds any song or verse.");
text!(TOUR_SEARCH_MORE, "Type a title, a few words of the song, or a verse like John 3:16. Enter opens it in Preview.", "Open it, then press Add to plan.");
text!(START_SONGS, "Songs", "Lagu");
text!(START_SONGS_DETAIL, "Browse every song", "Telusuri semua lagu");
text!(START_BIBLE, "Bible", "Alkitab");
text!(START_BIBLE_DETAIL, "Pick a book and a verse", "Pilih kitab, lalu ayat");
text!(START_NEW_DETAIL, "Type or paste the words", "Ketik atau tempel liriknya");
text!(START_NO_SONGS, "The library has no songs yet", "Pustaka masih kosong, belum ada lagu");
text!(START_ANNOUNCEMENTS_DETAIL, "Notices before the service", "Tayang sebelum ibadah mulai");
text!(BTN_BRING_OVER, "Bring them over", "Impor sekarang");
text!(BTN_ADD_TO_PLAN, "Add to plan", "Tambah ke acara");
text!(BTN_EDIT, "Edit", "Edit");
text!(BTN_NEXT_VERSE, "Add the next verse", "Tambah ayat berikutnya");
text!(DECK_EMPTY, "This has no slides", "Belum ada slide");
text!(BTN_LOOP_START, "Start the loop", "Putar otomatis");
text!(BTN_LOOP_STOP, "Stop the loop", "Hentikan putaran");
text!(PANE_PREVIEW, "Preview", "Pratinjau");
text!(LIVE, "Live", "Tayang");

// Live column.
text!(BTN_NEXT, "Next", "Lanjut");
text!(BTN_CLEAR_TEXT, "Clear text", "Sembunyikan teks");
text!(BTN_BLACK, "Black", "Layar hitam");
text!(BTN_LOGO, "Logo", "Logo");
text!(LOGO_MISSING, "Choose a logo picture in Look first", "Pasang gambar logo di Tampilan dulu");
text!(STATE_BLACK, "Screen is black", "Layar sedang hitam");
text!(STATE_LOGO, "Logo is showing", "Logo sedang tayang");
text!(STATE_MESSAGE, "Message showing", "Pesan tampil");
text!(STATE_STAGE_MESSAGE, "Stage message showing", "Pesan pemusik tampil");
text!(STAGE_MESSAGE_DETAIL, "Show this message on the stage screen", "Tampil di monitor panggung saja");
text!(HEARD_NOTHING, "Nothing heard yet", "Belum ada yang dikenali");
text!(SUGGEST_HEARD, "Heard just now", "Heard just now");
text!(SUGGEST_HERE, "The singing is here", "The singing is here");
text!(SUGGEST_FOLLOWS, "Often sung after this", "Often sung after this");
text!(SUGGEST_LOST, "The words being sung are not on the screen", "The words being sung are not on the screen");
text!(SUGGEST_SEARCH, "Search", "Search");

pub fn state_countdown(clock: &str) -> String {
    if let Some(text) = say("state_countdown", None, None, &[("clock", text_arg(clock))]) {
        return text;
    }
    if indonesian() {
        return format!("Hitung mundur {clock}");
    }
    format!("Countdown {clock}")
}
text!(LIVE_NOTHING, "Nothing is on the projector", "Nothing is on the projector");
text!(BTN_SHOW, "Show", "Tayangkan");
text!(BTN_PREV, "Prev", "Prev");
text!(BTN_NO_TEXT, "No text", "No text");
text!(STATE_OFF, "Off", "Off");
text!(TIP_SHOW, "Send Preview to Live", "Send Preview to Live");
text!(TIP_PREV, "Previous slide", "Previous slide");
text!(TIP_NEXT, "Next slide", "Next slide");
text!(TIP_LIVE, "Projector on or off", "Projector on or off");
text!(BTN_PREVIOUS_ITEM, "Previous item", "Previous item");
text!(BTN_NEXT_ITEM, "Next item", "Next item");
text!(HELD_CTRL, "Ctrl held", "Ctrl held");
text!(HELD_SHIFT, "Shift held", "Shift held");
text!(HINT_RING, "Move in Preview", "Move in Preview");
text!(HINT_PICK, "Pick a live slide", "Pick a live slide");
text!(HINT_LET_GO, "Let go to show it", "Let go to show it");
text!(HINT_CANCEL, "Cancel", "Cancel");
text!(PLAN_ADD_SONG, "Song", "Song");
text!(PLAN_ADD_PASSAGE, "Bible passage", "Bible passage");
text!(PLAN_ADD_HEADING, "Divider", "Divider");
text!(PLAN_ADD_VIDEO, "Video", "Video");
text!(PLAN_ADD_AUDIO, "Sound", "Sound");
text!(PLAN_ADD_SCENE, "Scene", "Scene");
text!(RUN_PICK_VIDEO, "Choose a video", "Choose a video");
text!(RUN_PICK_AUDIO, "Choose a sound", "Choose a sound");
text!(RUN_PICK_BACKGROUND, "Choose a picture or video", "Choose a picture or video");
text!(RUN_END_STOP, "Stop at the end", "Stop at the end");
text!(RUN_END_LOOP, "Play again and again", "Play again and again");
text!(RUN_END_NEXT, "Go to the next item", "Go to the next item");
text!(RUN_VOLUME, "Volume", "Volume");
text!(RUN_LAYER_BACKGROUND, "Background", "Background");
text!(RUN_LAYER_VIDEO, "Video", "Video");
text!(RUN_LAYER_MUSIC, "Music", "Music");
text!(RUN_LAYER_LOGO, "Logo", "Logo");
text!(RUN_CLEARS, "Clears when the video ends", "Clears when the video ends");
text!(RUN_CLEARS_NONE, "Nothing", "Nothing");
text!(RUN_SCENE_NEW, "New scene", "New scene");
text!(RUN_SCENE_NAME, "Name", "Name");
text!(RUN_MISSING, "Not found", "Not found");
text!(PLAN_DRAG, "Drag to reorder", "Drag to reorder");
text!(ADDING_TO_PLAN, "Adding to the plan", "Adding to the plan");
text!(BTN_DONE, "Done", "Done");
text!(BTN_EARLIER, "Earlier", "Earlier");
text!(EARLIER_HINT, "Shown before. Opens in Preview.", "Shown before. Opens in Preview.");
text!(LETTER_KEYS, "Letters jump to sections", "Letters jump to sections");
text!(LETTER_KEYS_HINT, "C is the chorus, V a verse. Off, every letter starts a search.", "C is the chorus, V a verse. Off, every letter starts a search.");
text!(SEASON_FOLLOW, "Follow the church year", "Follow the church year");
text!(SEASON_ADVENT, "Advent", "Advent");
text!(SEASON_CHRISTMAS, "Christmas", "Christmas");
text!(SEASON_EPIPHANY, "Epiphany", "Epiphany");
text!(SEASON_LENT, "Lent", "Lent");
text!(SEASON_HOLY_WEEK, "Holy Week", "Holy Week");
text!(SEASON_GOOD_FRIDAY, "Good Friday", "Good Friday");
text!(SEASON_EASTER, "Easter", "Easter");
text!(SEASON_ASCENSION, "Ascension Day", "Ascension Day");
text!(SEASON_PENTECOST, "Pentecost", "Pentecost");
text!(SEASON_REFORMATION, "Reformation Sunday", "Reformation Sunday");
text!(SEASON_ORDINARY, "Ordinary Time", "Ordinary Time");
/// The name of a season of the church year.
pub fn season_name(season: artosia_core::church_year::Season) -> &'static str {
    use artosia_core::church_year::Season;
    match season {
        Season::Advent => SEASON_ADVENT(),
        Season::Christmas => SEASON_CHRISTMAS(),
        Season::Epiphany => SEASON_EPIPHANY(),
        Season::Lent => SEASON_LENT(),
        Season::HolyWeek => SEASON_HOLY_WEEK(),
        Season::GoodFriday => SEASON_GOOD_FRIDAY(),
        Season::Easter => SEASON_EASTER(),
        Season::Ascension => SEASON_ASCENSION(),
        Season::Pentecost => SEASON_PENTECOST(),
        Season::Reformation => SEASON_REFORMATION(),
        Season::Ordinary => SEASON_ORDINARY(),
    }
}
/// The line under the church-year switch, naming today's season.
pub fn season_hint(season: &str) -> String {
    if let Some(text) = say("season_hint", None, None, &[("season", text_arg(season))]) {
        return text;
    }
    if indonesian() {
        return format!("Today is {season}: cards take its colours where they have them.");
    }
    format!("Today is {season}: cards take its colours where they have them.")
}
text!(COUNTDOWN, "Countdown", "Hitung mundur");
text!(COUNTDOWN_LABEL, "We start in", "Ibadah dimulai dalam");

// Editor.
text!(EDITOR_NEW, "New song", "Lagu baru");
text!(EDITOR_EDIT, "Edit song", "Edit lagu");
text!(EDITOR_NO_SLIDES, "Slides appear here as you type", "Slide muncul di sini saat mengetik");
text!(FIELD_TITLE, "Title", "Judul");
text!(FIELD_AUTHOR, "Author", "Pencipta");
text!(FIELD_KEY, "Key", "Nada");
text!(FIELD_COPYRIGHT, "Copyright", "Hak cipta");
text!(FIELD_CCLI, "CCLI song number", "Nomor CCLI");
text!(FIELD_LYRICS, "Words", "Lirik");
text!(ORDER, "Order", "Urutan");
text!(ORDER_UNSUNG, "Not sung", "Not sung");
text!(EDITOR_WORDS_CHANGED, "Words changed", "Words changed");
text!(ORDER_AS_WRITTEN, "As written", "Sesuai ketikan");
text!(ORDER_EMPTY, "The order appears once the words have sections", "Urutan muncul setelah lirik dibagi per bagian");
text!(ORDER_CHORUS_EACH, "Chorus after each verse", "Reff setelah tiap bait");
text!(BTN_TIDY, "Tidy", "Rapikan");
text!(TIDY_HELP, "Make headings into markers and drop chord lines", "Judul bagian jadi penanda, baris akord dihapus");
text!(SUGGEST_LABEL, "Songs with this title", "Lagu dengan judul sama");
text!(SUGGEST_LIBRARY, "Already in your library", "Sudah di pustaka");
text!(SUGGEST_FETCHING, "Getting the words", "Mengambil dari internet");
text!(LICENCE_NOTE, "Projecting lyrics needs a licence such as CCLI.", "Lirik di layar perlu lisensi, misalnya CCLI");
text!(CMD_WEB_SONGS, "Songs from the internet", "Songs from the internet");
text!(CMD_WEB_SONGS_DETAIL, "Find the words by title, hymn number or page address", "Find the words by title, hymn number or page address");
text!(WEB_IMPORT, "Import", "Import");
text!(WEB_FIELD, "Title, KJ 4 or a page address", "Title, KJ 4 or a page address");
text!(WEB_TYPE_HINT, "Type a title or a hymn number, or paste the address of a lyrics page", "Type a title or a hymn number, or paste the address of a lyrics page");
text!(WEB_SEARCHING, "Searching", "Searching");
text!(WEB_NOTHING, "No song found. Try other words, or search in your browser and paste the page address here", "No song found. Try other words, or search in your browser and paste the page address here");
text!(WEB_PICK_HINT, "Choose a song to see its words as Artosia will show them", "Choose a song to see its words as Artosia will show them");
text!(WEB_LIST_LOADING, "Getting the list of songs. The first time takes a minute or two", "Getting the list of songs. The first time takes a minute or two");
text!(WEB_OTHERS, "Also from", "Also from");
text!(WEB_AS_WRITTEN, "Spell as on the page", "Spell as on the page");
text!(WEB_MEND_SPELLING, "Correct the spelling", "Correct the spelling");
text!(WEB_MAKE_CHORUS, "Make this the chorus", "Make this the chorus");
text!(WEB_MAKE_VERSE, "Make this a verse", "Make this a verse");
text!(START_WEB_DETAIL, "Find the words by title or page", "Find the words by title or page");
text!(KEY_IMPORT, "Ctrl Enter", "Ctrl Enter");
text!(WEB_BROWSER, "Search in my browser", "Search in my browser");
text!(
    WEB_BROWSER_HELP,
    "Opens your browser on a Google search for these words and lirik. Paste the address of the page you choose back here",
    "Opens your browser on a Google search for these words and lirik. Paste the address of the page you choose back here"
);
text!(
    WEB_LICENCE,
    "Song words found online still belong to their writers. Your church needs a licence, such as CCLI, to project them.",
    "Song words found online still belong to their writers. Your church needs a licence, such as CCLI, to project them."
);
text!(WEB_PASTED, "The page you pasted", "The page you pasted");

pub fn suggest_web(artist: &str, source: &str) -> String {
    if let Some(text) = say("suggest_web", Some(if artist.is_empty() { "without_artist" } else { "with_artist" }), None, &[("artist", text_arg(artist)), ("source", text_arg(source))]) {
        return text;
    }
    if indonesian() {
        return if artist.is_empty() { source.to_string() } else { format!("{artist}, {source}") };
    }
    if artist.is_empty() { format!("From {source}") } else { format!("{artist}, from {source}") }
}

pub fn words_from(source: &str) -> String {
    if let Some(text) = say("words_from", None, None, &[("source", text_arg(source))]) {
        return text;
    }
    if indonesian() {
        return format!("Lirik dari {source}. Cocokkan dulu dengan salinan gereja.");
    }
    format!("Words from {source}. Check them against your own copy.")
}
text!(MARK_VERSE, "Verse", "Bait");
text!(MARK_CHORUS, "Chorus", "Reff");
text!(MARK_BRIDGE, "Bridge", "Bridge");
text!(MARK_PRECHORUS, "Pre-chorus", "Pra-reff");
text!(MARK_ENDING, "Ending", "Penutup");
text!(KEY_MARK, "Ctrl M", "Ctrl M");
text!(MARKS_APPLY, "Mark", "Mark");
text!(MARKS_APPLY_HELP, "Write these section markers into the words", "Write these section markers into the words");
text!(MARKS_HIDE, "Hide suggestions", "Hide suggestions");
text!(MARKS_THIS, "This stanza", "This stanza");
text!(MARKS_WHY_NAMED, "Read from the name written in the words", "Read from the name written in the words");
text!(MARKS_WHY_REPEAT, "Sung again word for word", "Sung again word for word");
text!(MARKS_WHY_TITLE, "The part that sings the title", "The part that sings the title");
text!(MARKS_WHY_SHAPE, "Sung differently from the verses", "Sung differently from the verses");
text!(MARKS_WHY_BRIDGE, "Short, and sung once near the end", "Short, and sung once near the end");
text!(MARKS_WHY_ORDER, "The next verse in order", "The next verse in order");
text!(BTN_SAVE, "Save", "Simpan");
text!(BTN_CANCEL, "Cancel", "Batal");
text!(BTN_DELETE, "Delete", "Hapus");
text!(BTN_DUPLICATE, "Duplicate", "Buat salinan");
text!(BTN_CLOSE, "Close", "Tutup");
text!(BTN_UNDO, "Undo", "Urungkan");
text!(BTN_OPEN, "Open", "Buka");
text!(BTN_CHOOSE, "Choose", "Pilih");
text!(BTN_SHOW_NOW, "Show now", "Tayangkan");
text!(SONG_SAVED, "Song saved", "Lagu disimpan");
text!(EDITOR_CLOSED, "Closed without saving", "Ditutup, perubahan tidak disimpan");
text!(SONG_UNTITLED, "Untitled song", "Tanpa judul");
text!(PASTE_EMPTY, "The clipboard has no text", "Tidak ada teks yang disalin");

pub fn could_not_save(problem: &str) -> String {
    if let Some(text) = say("could_not_save", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Lagu gagal disimpan: {problem}");
    }
    format!("The song was not saved: {problem}")
}

pub fn song_deleted(title: &str) -> String {
    if let Some(text) = say("song_deleted", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("\u{201c}{title}\u{201d} dihapus");
    }
    format!("Deleted {title}")
}

// Look.
text!(LOOK_SAMPLE, "The words appear\nlike this", "Contoh teks\nBaris kedua");
text!(LOOK_CUSTOM, "Your own", "Kustom");
/// The name a look is stored under once the person changed it; the screen says `LOOK_CUSTOM`.
pub const LOOK_CUSTOM_ID: &str = "Custom";
text!(LOOK_MIDNIGHT, "Midnight", "Midnight");
text!(LOOK_CLASSIC_BLUE, "Classic blue", "Classic blue");
text!(LOOK_BLACK, "Black", "Black");
text!(LOOK_FOREST, "Forest", "Forest");
text!(LOOK_EMBER, "Ember", "Ember");
text!(LOOK_PAPER, "Paper", "Paper");
/// A look's name on screen. Looks are stored under their English names, which never change,
/// so a library opened in another language still knows which look it has.
pub fn look_label(name: &str) -> String {
    match name {
        "Midnight" => LOOK_MIDNIGHT(),
        "Classic blue" => LOOK_CLASSIC_BLUE(),
        "Black" => LOOK_BLACK(),
        "Forest" => LOOK_FOREST(),
        "Ember" => LOOK_EMBER(),
        "Paper" => LOOK_PAPER(),
        // Libraries from before the fixed name stored the word of the day.
        "Custom" | "Your own" | "Kustom" => LOOK_CUSTOM(),
        other => other,
    }
    .to_string()
}
text!(SETTINGS_ADD_BIBLE, "More versions", "More versions");
text!(BTN_DELETE_SONG, "Delete song", "Delete song");
text!(CMD_PLAN_DUPLICATE_DETAIL, "The same items again, for another service", "The same items again, for another service");
text!(CMD_PLAN_RENAME_DETAIL, "This plan's day, its time and its name", "This plan's day, its time and its name");
text!(CMD_PLAN_DELETE_DETAIL, "Remove this plan. Undo brings it back", "Remove this plan. Undo brings it back");
text!(CMD_START_HERE, "Start the song here", "Start the song here");
text!(CMD_EARLIER, "Back to what was shown before", "Back to what was shown before");
text!(CMD_EARLIER_DETAIL, "Opens it in Preview at the slide it had reached", "Opens it in Preview at the slide it had reached");
text!(START_HERE_HOW, "Open the song in Preview and go to the slide it should start at, then choose this again", "Open the song in Preview and go to the slide it should start at, then choose this again");
text!(CMD_START_HERE_DETAIL, "The Preview song begins at the picked slide, for a medley", "The Preview song begins at the picked slide, for a medley");
text!(CMD_NEW_ANNOUNCEMENT_DETAIL, "A card for before the service, a verse or birthdays", "A card for before the service, a verse or birthdays");
text!(KEYS_MORE, "Everything else is in search: type what you want, such as copy plan or design", "Everything else is in search: type what you want, such as copy plan or design");
text!(SETTINGS_GENERAL, "General", "General");
/// The hint in the search box while it looks through the Bible. `passage` is an example in
/// the open Bible's own book names, so a KJV says Psalms and an Indonesian Bible says Mazmur.
pub fn search_bible(passage: &str) -> String {
    if let Some(text) = say("search_bible", None, None, &[("passage", text_arg(passage))]) {
        return text;
    }
    format!("{passage}, or words from the verse")
}
text!(BTN_START_HERE, "Start here", "Start here");
text!(TOUR_BACK, "Back", "Back");
text!(TOUR_NEXT, "Next", "Next");
text!(KEYS_TO, "to", "to");
text!(KEYS_OR, "or", "or");
/// A language's name as the Bible catalogues write it in English, in the window's language; a name
/// CLDR does not have stays as the catalogue has it.
pub fn language_word(english: &str) -> String {
    artosia_core::languages::translated(english, language_code())
}
/// A reason written to follow a colon, shown as a line of its own: its first letter a capital.
pub fn as_sentence(clause: &str) -> String {
    let mut letters = clause.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// The key that jumps to the chorus: the first letter of the language's own word for it (R
/// where the word is Reff), unless another kind of section owns that letter; C otherwise. C
/// works in every language as well. Three native readers each said a volunteer who reads
/// Reff never learns that C means it.
pub fn chorus_key() -> char {
    let word = section_label(artosia_core::song::Tag::new(artosia_core::song::SectionKind::Chorus, 1));
    match word.chars().next().map(|letter| letter.to_ascii_uppercase()) {
        Some(letter) if letter.is_ascii_alphabetic() && !"VPBIEX".contains(letter) => letter,
        _ => 'C',
    }
}

/// Whether the language's word for a verse begins with V, so that the V key can stand beside
/// one. Where it does not, verses are reached by their digits and V still works unseen.
pub fn verse_key_shown() -> bool {
    section_label(artosia_core::song::Tag::new(artosia_core::song::SectionKind::Verse, 1)).to_uppercase().starts_with('V')
}

/// The letters of the keys sheet's row about sections, as this language shows them.
pub fn section_keys() -> String {
    if verse_key_shown() { format!("{} V B", chorus_key()) } else { format!("{} B", chorus_key()) }
}

text!(LOOK_BACKGROUND, "Picture or video", "Latar");
text!(LOOK_CHOOSE_FILE, "Choose a file", "Pilih berkas");
text!(LOOK_NO_FILE, "None chosen", "Belum ada berkas");
text!(LOOK_LINES, "Lines on a slide", "Baris per slide");
text!(LOOK_LINES_ALL, "All", "Semua");
text!(LOOK_ENHANCE, "Enhance", "Percantik gambar");
text!(LOOK_ENHANCE_HINT, "Clearer light, truer colour and sharper edges", "Cahaya lebih jelas, warna lebih pas, tepi lebih tajam");
text!(VIDEO_SIZE, "Video size", "Ukuran video");
text!(VIDEO_RATE, "Video frame rate", "Kecepatan gambar");
text!(VIDEO_AUTO, "Automatic", "Otomatis");
text!(VIDEO_HELD, "Turned down to stay smooth", "Diturunkan supaya tetap lancar");
text!(STREAM_QUALITY, "Stream quality", "Kualitas siaran");
text!(LOOK_DARKEN, "Darken", "Gelapkan latar");
text!(LOOK_SIZE, "Text size", "Ukuran teks");
text!(LOOK_SIZE_SMALL, "Small", "Kecil");
text!(LOOK_SIZE_NORMAL, "Normal", "Normal");
text!(LOOK_SIZE_LARGE, "Large", "Besar");
text!(LOOK_PLACE, "Text position", "Posisi teks");
text!(LOOK_PLACE_TOP, "Top", "Atas");
text!(LOOK_PLACE_MIDDLE, "Middle", "Tengah");
text!(LOOK_PLACE_BOTTOM, "Bottom", "Bawah");
text!(LOOK_BIBLE, "Bible", "Versi Alkitab");
text!(LOOK_SECOND_BIBLE, "Second Bible", "Versi Alkitab kedua");
text!(LOOK_NONE, "None", "Tanpa");
text!(LOOK_LOGO, "Logo", "Logo gereja");
text!(LOOK_CHOOSE_LOGO, "Choose a picture", "Pilih gambar");
text!(LOOK_LICENCE, "CCLI licence", "Nomor lisensi CCLI");
text!(LOOK_LICENCE_HINT, "Number", "Nomor");
text!(BACKGROUND_UNKNOWN, "That file is not a picture or a video", "Berkas ini bukan gambar atau video yang didukung");

pub fn bible_failed(code: &str, problem: &str) -> String {
    if let Some(text) = say("bible_failed", None, None, &[("code", text_arg(code)), ("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Alkitab {code} gagal dimuat: {problem}");
    }
    format!("{code} could not be opened: {problem}")
}

// Screens.
text!(SCREENS_OFF, "The projector is off in practice mode.", "Mode latihan: layar tidak dipakai");
text!(SCREENS_SAME_PICTURE, "If the projector shows this same window, press Windows and P together and choose Extend.", "If the projector shows this same window, press Windows and P together and choose Extend.");
text!(SCREENS_ONE, "Plug in the projector and it turns on by itself.", "Layar kedua yang tersambung akan menyala sendiri");
text!(SCREENS_SWITCH, "Projector", "Nyalakan layar");
text!(WALL, "Picture on the wall", "Gambar proyeksi");
text!(WALL_HINT, "Pick a corner, then move it until the picture is square.", "Pilih satu sudut, geser sampai gambar di dinding lurus");
text!(WALL_RESET, "Put it back", "Setel ulang");
text!(WALL_BRIGHTNESS, "Brightness", "Kecerahan");
text!(WALL_CONTRAST, "Contrast", "Kontras");
text!(WALL_COLOUR, "Colour", "Warna");
text!(CORNER_TOP_LEFT, "Top left corner", "Sudut kiri atas");
text!(CORNER_TOP_RIGHT, "Top right corner", "Sudut kanan atas");
text!(CORNER_BOTTOM_RIGHT, "Bottom right corner", "Sudut kanan bawah");
text!(CORNER_BOTTOM_LEFT, "Bottom left corner", "Sudut kiri bawah");
text!(NUDGE_UP, "Up", "Naik");
text!(NUDGE_DOWN, "Down", "Turun");
text!(NUDGE_LEFT, "Left", "Kiri");
text!(NUDGE_RIGHT, "Right", "Kanan");
text!(LESS, "Less", "Kurangi");
text!(MORE, "More", "Tambah");
text!(LOOK_CAMERA, "Camera", "Kamera");
text!(LOOK_CAMERA_FAR, "Network camera", "Network camera");
text!(LOOK_CAMERA_FAR_HINT, "rtsp://192.168.1.20:8554/live", "rtsp://192.168.1.20:8554/live");
text!(LOOK_CAMERA_FAR_USE, "Use", "Use");
text!(LOOK_CAMERA_FAR_NOTE, "A phone works too, with a camera app that sends RTSP or SRT.", "A phone works too, with a camera app that sends RTSP or SRT.");
text!(MEDIA_CAMERA_NONE, "No camera found. The background stays black.", "No camera found. The background stays black.");
pub fn media_camera_missing(name: &str) -> String {
    if let Some(text) = say("media_camera_missing", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Camera {name} is not connected. The background stays black.")
}
text!(MEDIA_CAMERA_BUSY, "The camera will not start. Another program may be using it.", "The camera will not start. Another program may be using it.");
text!(MEDIA_CAMERA_STOPPED, "The camera stopped sending. The background stays black.", "The camera stopped sending. The background stays black.");
text!(MEDIA_CAMERA_FAR, "The network camera does not answer. Trying again.", "The network camera does not answer. Trying again.");
pub fn media_video_missing(file: &str) -> String {
    if let Some(text) = say("media_video_missing", None, None, &[("file", text_arg(file))]) {
        return text;
    }
    format!("Video file missing: {file}")
}
pub fn media_video_failed(file: &str) -> String {
    if let Some(text) = say("media_video_failed", None, None, &[("file", text_arg(file))]) {
        return text;
    }
    format!("The video will not play: {file}")
}
pub fn media_audio_missing(file: &str) -> String {
    if let Some(text) = say("media_audio_missing", None, None, &[("file", text_arg(file))]) {
        return text;
    }
    format!("Sound file missing: {file}")
}
pub fn media_audio_failed(file: &str) -> String {
    if let Some(text) = say("media_audio_failed", None, None, &[("file", text_arg(file))]) {
        return text;
    }
    format!("The sound will not play: {file}")
}
text!(MEDIA_ITEM_NONE, "Video and sound need the full edition.", "Video and sound need the full edition.");
text!(MEDIA_VIDEO_NONE, "This copy of Artosia cannot play videos or cameras.", "This copy of Artosia cannot play videos or cameras.");
text!(MEDIA_VIDEO_SOFTWARE, "The graphics card cannot play this video. The processor does.", "The graphics card cannot play this video. The processor does.");
text!(SCREENS_HERE, "Show it on this screen", "Layar di jendela ini");
text!(SCREENS_HERE_HINT, "Escape on the picture closes it.", "Tutup dengan Esc saat kursor di gambar");
text!(LOOK_WINDOW, "Artosia's window", "Warna jendela Artosia");
text!(LOOK_WINDOW_AUTO, "As the computer", "Ikut komputer");
text!(LOOK_WINDOW_LIGHT, "Light", "Terang");
text!(LOOK_WINDOW_DARK, "Dark", "Gelap");
text!(LOOK_TEXT_COLOUR, "Text colour", "Text colour");
text!(LOOK_COLOUR_WHITE, "White", "White");
text!(LOOK_COLOUR_WARM, "Warm white", "Warm white");
text!(LOOK_COLOUR_YELLOW, "Yellow", "Yellow");
text!(LOOK_COLOUR_BLACK, "Black", "Black");
text!(LOOK_COLOUR_HEX, "Custom colour", "Custom colour");
text!(LOOK_COLOUR_HEX_HINT, "Hex, like ffcc00", "Hex, like ffcc00");
text!(COLOUR_MORE, "More colours", "More colours");
text!(COLOUR_USE, "Use colour", "Use colour");
text!(COLOUR_DESIGN, "In this design", "In this design");
text!(COLOUR_SAMPLES, "Samples", "Samples");
text!(COLOUR_OWN, "Your own", "Your own");
text!(COLOUR_RECENT, "Used lately", "Used lately");
text!(COLOUR_CODE, "Colour code", "Colour code");
text!(COLOUR_SHADE, "Lightness and strength", "Lightness and strength");
text!(COLOUR_HUE, "Hue", "Hue");
text!(COLOUR_DROPPER, "From the slide", "From the slide");
text!(COLOUR_DROPPER_ON, "Click the slide to take its colour", "Click the slide to take its colour");
text!(COLOUR_DROPPER_NONE, "Only from a picture or a colour background", "Only from a picture or a colour background");
text!(LOOK_FONT, "Font", "Font");
text!(LOOK_FONT_DEFAULT, "Artosia's font", "Artosia's font");
text!(LOOK_FONT_SEARCH, "Search fonts", "Search fonts");
text!(LOOK_FONT_NONE, "No font matches", "No font matches");
text!(LOOK_OUTLINE, "Outline", "Outline");
text!(LOOK_OUTLINE_OFF, "Off", "Off");
text!(LOOK_OUTLINE_THIN, "Thin", "Thin");
text!(LOOK_OUTLINE_MEDIUM, "Medium", "Medium");
text!(LOOK_OUTLINE_THICK, "Thick", "Thick");
text!(LOOK_OUTLINE_COLOUR, "Outline colour", "Outline colour");
text!(SCREEN_PROJECTOR, "Projector", "Layar jemaat");
text!(SCREEN_STAGE, "Stage", "Panggung");
text!(SCREEN_UNUSED, "Not used", "Tak dipakai");
text!(SCREENS_STAGE_WINDOW, "Show the stage screen in a window", "Monitor panggung di jendela terpisah");
text!(SCREENS_IDENTIFY, "Show numbers on the screens", "Tampilkan nomor layar");

pub fn screen_name(number: usize) -> String {
    if let Some(text) = say("screen_name", None, None, &[("number", text_arg(number))]) {
        return text;
    }
    if indonesian() {
        return format!("Layar {number}");
    }
    format!("Screen {number}")
}

/// The name in the list of screens, which also says which one Artosia's window is on.
pub fn screen_title(number: usize, this: bool) -> String {
    if let Some(text) = say("screen_title", Some(if this { "with_this" } else { "without_this" }), None, &[("number", text_arg(number))]) {
        return text;
    }
    if indonesian() {
        return if this { format!("Layar {number} (layar ini)") } else { format!("Layar {number}") };
    }
    if this { format!("Screen {number}, this one") } else { format!("Screen {number}") }
}

/// A screen's size, and its zoom when it has one.
pub fn screen_detail(width: u32, height: u32, scale: f32) -> String {
    if let Some(text) = say(
        "screen_detail",
        Some(if scale > 0.0 && (scale - 1.0).abs() > 0.01 { "with_zoom" } else { "normal_zoom" }),
        None,
        &[("width", text_arg(width)), ("height", text_arg(height)), ("scale", text_arg(format!("{}%", (scale * 100.0).round() as u32)))],
    ) {
        return text;
    }
    if indonesian() {
        return {
            if scale > 0.0 && (scale - 1.0).abs() > 0.01 {
                let scale = format!("{}%", (scale * 100.0).round() as u32);
                format!("{width} x {height}, zoom {scale}")
            } else {
                format!("{width} x {height}")
            }
        };
    }
    let mut out = format!("{width} by {height}");
    if scale > 0.0 && (scale - 1.0).abs() > 0.01 {
        out.push_str(&format!(" at {}%", (scale * 100.0).round() as u32));
    }
    out
}

// Phone remote.
text!(REMOTE_SWITCH, "Let phones connect", "Izinkan ponsel tersambung");
text!(REMOTE_SWITCH_DETAIL, "Let phones connect", "Izinkan ponsel tersambung");
text!(REMOTE_PIN, "PIN", "PIN");
// The Indonesian argument of the next two is the English again, until a writer who never sees it fills `docs/i18n/id.json`.
text!(REMOTE_FIREWALL_ASKING, "Windows will ask for permission once, so phones can connect", "Windows akan minta izin sekali, agar ponsel bisa tersambung");
text!(REMOTE_FIREWALL_REFUSED, "Windows is not letting phones in. Switch this off and on to be asked again", "Pengaman komputer menolak ponsel. Matikan lalu nyalakan lagi, dan beri izin.");
// What a paired phone may do, set in the Phone dialog (PHONEEDIT1). English twice until a writer fills the tables.
text!(PHONE_PAIRED, "Paired phones", "Paired phones");
text!(BACKUPS, "Backups", "Backups");
text!(BACKUPS_HINT, "Artosia copies your library every day and keeps the last 14 days on this computer.", "Artosia copies your library every day and keeps the last 14 days on this computer.");
text!(BACKUP_RESTORE, "Restore", "Restore");
text!(BACKUP_EMPTY, "None yet. The first one is made today.", "None yet. The first one is made today.");
text!(SONGS_SAVE_ALL, "Export all songs", "Export all songs");

pub fn backup_waits(day: &str) -> String {
    say("backup_waits", None, None, &[("day", text_arg(day))]).unwrap_or_else(|| format!("Close and reopen Artosia to go back to {day}"))
}

pub fn backup_back(day: &str) -> String {
    say("backup_back", None, None, &[("day", text_arg(day))]).unwrap_or_else(|| format!("Your library is back to {day}. The one before it was kept as a backup."))
}

pub fn backup_mended(day: &str) -> String {
    say("backup_mended", None, None, &[("day", text_arg(day))]).unwrap_or_else(|| format!("Your library was damaged, so the backup of {day} is in use. The damaged file was kept."))
}

pub fn songs_saved_all(count: usize) -> String {
    say("songs_saved_all", None, Some(count), &[]).unwrap_or_else(|| if count == 1 { "1 song saved".to_string() } else { format!("{count} songs saved") })
}

/// Entries of the library that could not be read; they stay in its file.
pub fn library_unread(count: usize) -> String {
    say("library_unread", None, Some(count), &[])
        .unwrap_or_else(|| if count == 1 { "1 item in your library can't be read. It was left as it is.".to_string() } else { format!("{count} items in your library can't be read. They were left as they are.") })
}

text!(PHONE_ON_WIFI, "On the church Wi-Fi", "Di Wi-Fi gereja");
text!(PHONE_WATCH, "Watch", "Ikut baca");
text!(PHONE_SHOW_CODE, "Show on the projector", "Tayangkan di proyektor");
text!(PHONE_HIDE_CODE, "Hide from the projector", "Sembunyikan dari proyektor");
text!(JOIN_TITLE, "Follow along on your phone", "Follow along on your phone");
text!(JOIN_WIFI, "Join the church Wi-Fi, then scan this code", "Join the church Wi-Fi, then scan this code");
text!(PHONE_FAR, "Phones can join from any network", "Phones can join from any network");
text!(PHONE_FAR_WAITING, "Connecting", "Menyambungkan");
text!(PHONE_FAR_READY, "Connected", "Tersambung");
text!(PHONE_CONTROL_EDIT, "Control and edit", "Kendali dan ubah");
text!(PHONE_REMOVE, "Remove", "Lepas");
text!(PHONE_FAR_LOST, "No internet. The codes work on the church Wi-Fi only.", "Tidak ada internet. Kode hanya untuk ponsel di Wi-Fi gereja.");
text!(JOIN_FAR, "Point your phone's camera at this code", "Point your phone's camera at this code");
text!(STATE_CODE, "Phone code", "Phone code");
text!(PHONE_CONTROL, "Control", "Control");
text!(PHONE_EDIT, "Edit", "Edit");
text!(PHONE_EDIT_BUSY, "A phone's change was not kept: it is open here", "A phone's change was not kept: it is open here");
text!(PHONE_EDIT_OLD, "A phone's change was not kept: it was out of date", "A phone's change was not kept: it was out of date");

/// "Phone 2, Android": a paired phone in the Phone dialog; the kind is as the phone said it.
pub fn phone_label(number: u32, kind: &str) -> String {
    if let Some(text) = say("phone_label", Some(if kind.is_empty() { "plain" } else { "kind" }), None, &[("number", text_arg(number.to_string())), ("kind", text_arg(kind))]) {
        return text;
    }
    let word = if indonesian() { "HP" } else { "Phone" };
    if kind.is_empty() { format!("{word} {number}") } else { format!("{word} {number}, {kind}") }
}

/// The Remove button of one phone, as it is read out.
pub fn phone_remove(name: &str) -> String {
    say("phone_remove", None, None, &[("name", text_arg(name))]).unwrap_or_else(|| format!("Remove {name}"))
}

pub fn phone_removed(name: &str) -> String {
    say("phone_removed", None, None, &[("name", text_arg(name))]).unwrap_or_else(|| format!("{name} removed"))
}

/// How many phones in the pews read along.
pub fn watchers(count: usize) -> String {
    if let Some(text) = say("watchers", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "Nobody is following yet".to_string(),
        1 => "1 phone is following".to_string(),
        _ => format!("{count} phones are following"),
    }
}

pub fn phones(count: usize) -> String {
    if let Some(text) = say("phones", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return if count == 0 { "Belum ada HP tersambung".to_string() } else { format!("{count} HP tersambung") };
    }
    match count {
        0 => "No phone connected".to_string(),
        1 => "1 phone connected".to_string(),
        _ => format!("{count} phones connected"),
    }
}

pub fn remote_failed(problem: &str) -> String {
    if let Some(text) = say("remote_failed", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Ponsel tidak bisa tersambung: {problem}");
    }
    format!("Phones cannot connect: {problem}")
}

// Import.
text!(IMPORT_FOUND, "Artosia will copy the songs and Bibles from this folder. EasiSlides keeps working.", "Lagu dan Alkitab EasiSlides akan disalin ke sini. EasiSlides tetap bisa dipakai.");
text!(IMPORT_NOT_FOUND, "EasiSlides was not found on this computer.", "EasiSlides tidak terpasang di komputer ini");

pub fn import_done(songs: usize, bibles: usize) -> String {
    if let Some(text) = say("import_done", Some(if bibles == 0 { "songs_only" } else { "songs_and_bibles" }), None, &[("songs", counted("songs", songs)), ("bibles", counted("bibles", bibles))]) {
        return text;
    }
    if indonesian() {
        return if bibles == 0 { format!("{songs} lagu ditambahkan") } else { format!("{songs} lagu dan {bibles} Alkitab ditambahkan") };
    }
    let songs = if songs == 1 { "1 song".to_string() } else { format!("{songs} songs") };
    match bibles {
        0 => format!("Added {songs}"),
        1 => format!("Added {songs} and 1 Bible"),
        _ => format!("Added {songs} and {bibles} Bibles"),
    }
}

/// What an import of a song folder did, as one or two whole sentences.
pub fn import_summary(added: usize, updated: usize, kept: usize) -> String {
    if let Some(text) = import_summary_table(added, updated, kept) {
        return text;
    }
    if indonesian() {
        return {
            let changed = match (added, updated) {
                (0, 0) => String::new(),
                (_, 0) => format!("{added} lagu ditambahkan"),
                (0, _) => format!("{updated} lagu diperbarui"),
                _ => format!("{added} lagu baru, {updated} diperbarui"),
            };
            match (changed.is_empty(), kept) {
                (true, 0) => "Semua lagu sudah ada".to_string(),
                (false, 0) => changed,
                (true, _) => format!("{kept} lagu dibiarkan karena diedit di sini"),
                (false, _) => format!("{changed}. {kept} dibiarkan karena diedit di sini."),
            }
        };
    }
    let count = |n: usize| if n == 1 { "1 song".to_string() } else { format!("{n} songs") };
    let changed = match (added, updated) {
        (0, 0) => String::new(),
        (added, 0) => format!("Added {}", count(added)),
        (0, updated) => format!("Updated {}", count(updated)),
        (added, updated) => format!("Added {added} and updated {}", count(updated)),
    };
    match (changed.is_empty(), kept) {
        (true, 0) => "Everything in that folder is already here".to_string(),
        (false, 0) => changed,
        (true, kept) => format!("Kept {} you edited here", count(kept)),
        (false, kept) => format!("{changed}. Kept {} you edited here", count(kept)),
    }
}

pub fn files_unreadable(failed: usize) -> String {
    if let Some(text) = say("files_unreadable", None, Some(failed), &[]) {
        return text;
    }
    if indonesian() {
        return format!("{failed} berkas gagal dimuat");
    }
    if failed == 1 { "1 file could not be read".to_string() } else { format!("{failed} files could not be read") }
}

pub fn import_partial(songs: usize, failed: usize) -> String {
    if let Some(text) = say("import_partial", None, None, &[("songs", counted("songs", songs)), ("files", counted("files", failed))]) {
        return text;
    }
    if indonesian() {
        return format!("{songs} lagu masuk, {failed} berkas gagal dimuat");
    }
    format!("{}. {}", import_done(songs, 0), files_unreadable(failed))
}

// Announcements.
text!(ANNOUNCEMENTS_EMPTY, "No announcements yet", "Belum ada pengumuman");
text!(ANNOUNCEMENT_NEW, "New announcement", "Pengumuman baru");
text!(BTN_ADD, "Add", "Tambah");
text!(NOTICE_NOT_SAVED, "The announcement could not be saved on this computer", "Pengumuman gagal disimpan di komputer ini");
text!(ANNOUNCEMENT_BODY, "Details", "Keterangan");
text!(ANNOUNCEMENT_TITLE_HINT, "Such as Youth night", "Such as Youth night");
text!(ANNOUNCEMENT_BODY_HINT, "Such as Friday at 7 pm in the hall", "Such as Friday at 7 pm in the hall");
text!(ANNOUNCEMENT_SECONDS, "Seconds on screen", "Detik per pengumuman");
text!(ANNOUNCEMENT_BRING_IN, "Bring in", "Ambil dari berkas");
text!(ANNOUNCEMENT_PICTURE, "Picture", "Gambar");
text!(BTN_REMOVE_PICTURE, "Remove", "Lepas");
text!(ANNOUNCEMENT_PICTURE2, "Second picture", "Gambar kedua");
text!(ANNOUNCEMENT_QRIS, "QRIS picture", "Gambar QRIS");
text!(SETTINGS_CHURCH, "Church name", "Nama gereja");
text!(SETTINGS_CHURCH_HINT, "Shown on announcements", "Tampil di pengumuman");
text!(CMD_IMPORT_PPTX, "Import a PowerPoint", "Impor dari PowerPoint");
text!(CMD_IMPORT_PPTX_DETAIL, "Pictures or redrawn, tables to Members and Offerings", "Pictures or redrawn, tables to Members and Offerings");
text!(CMD_IMPORT_BIRTHDAYS, "Import a birthday list", "Impor ulang tahun");
text!(CMD_IMPORT_BIRTHDAYS_DETAIL, "Names and dates from Word, PowerPoint, Excel or csv", "Tabel nama dan tanggal lahir di Word");
text!(BIRTHDAYS_NONE_FOUND, "No names with dates were found in that file", "Tidak ada baris berisi nama dan tanggal lahir");
const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_ID: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
pub fn MONTHS() -> &'static [&'static str; 12] {
    if languages::has_table(language()) {
        return languages::months(language(), &MONTHS_EN);
    }
    if indonesian() { &MONTHS_ID } else { &MONTHS_EN }
}

pub fn could_not_read(problem: &str) -> String {
    if let Some(text) = say("could_not_read", None, None, &[("problem", text_arg(problem))]) {
        return text;
    }
    if indonesian() {
        return format!("Berkas gagal dibuka: {problem}");
    }
    format!("That file could not be read: {problem}")
}

pub fn pptx_imported(added: usize, lost: usize) -> String {
    if let Some(text) = say("pptx_imported", Some(if lost == 0 { "without_lost" } else { "with_lost" }), None, &[("added", counted("announcements", added)), ("lost", counted("pictures", lost))]) {
        return text;
    }
    if indonesian() {
        return if lost == 0 { format!("{added} pengumuman dibuat") } else { format!("{added} pengumuman dibuat, {lost} gambar gagal dipindahkan") };
    }
    let added = if added == 1 { "Added 1 announcement".to_string() } else { format!("Added {added} announcements") };
    match lost {
        0 => added,
        1 => format!("{added}. 1 picture could not be brought in"),
        _ => format!("{added}. {lost} pictures could not be brought in"),
    }
}

text!(PPTX_AS_MADE, "As made", "As made");
text!(PPTX_REDRAW, "Redraw", "Redraw");
text!(PPTX_DRAWING, "Drawing the slides", "Drawing the slides");
text!(
    PPTX_NO_RENDERER,
    "Slides can only be drawn as made when PowerPoint or LibreOffice is installed, and neither is on this computer.",
    "Slides can only be drawn as made when PowerPoint or LibreOffice is installed, and neither is on this computer."
);
text!(PPTX_FAILED, "The slides could not be drawn as pictures.", "The slides could not be drawn as pictures.");
text!(PPTX_STOPPED, "Drawing the slides was stopped.", "Drawing the slides was stopped.");
text!(PPTX_TO, "Where they go", "Where they go");
text!(PPTX_GIVEN, "Given on", "Given on");
text!(DECK_PLAY, "Play in PowerPoint", "Play in PowerPoint");
text!(DECK_PLAY_HELP, "PowerPoint shows these slides, with their animations, video and sound. Off, they show as still pictures.", "PowerPoint shows these slides, with their animations, video and sound. Off, they show as still pictures.");
text!(DECK_PLAY_MISSING, "PowerPoint is not on this computer, so the slides show as still pictures.", "PowerPoint is not on this computer, so the slides show as still pictures.");
text!(DECK_PLAY_FAILED, "PowerPoint could not play this file, so the slides show as still pictures.", "PowerPoint could not play this file, so the slides show as still pictures.");
text!(PPTX_FOUND, "Found in the tables", "Found in the tables");
text!(PPTX_PICK, "How the slides come in", "How the slides come in");
text!(PPTX_NO_FAMILY, "No design can hold these slides redrawn, so only As made is left.", "No design can hold these slides redrawn, so only As made is left.");

/// The rows of a money table past the ones listed.
pub fn pptx_more(count: usize) -> String {
    if let Some(text) = say("pptx_more", None, Some(count), &[("count", text_arg(count))]) {
        return text;
    }
    format!("and {count} more")
}

/// The slides, by number, whose chart or diagram a redraw leaves out.
pub fn pptx_drawings(slides: &str) -> String {
    if let Some(text) = say("pptx_drawings", None, None, &[("slides", text_arg(slides))]) {
        return text;
    }
    format!("Charts and diagrams only show as made. Slides with one: {slides}")
}

/// The progress of the export, beside its bar.
pub fn pptx_progress(done: usize, total: usize) -> String {
    if let Some(text) = say("pptx_progress", None, None, &[("done", text_arg(done)), ("total", text_arg(total))]) {
        return text;
    }
    format!("{done} of {total} slides drawn")
}

/// A birthday table found in the slides, offered for Members.
pub fn pptx_members(count: usize) -> String {
    if let Some(text) = say("pptx_members", None, Some(count), &[("count", text_arg(count))]) {
        return text;
    }
    if count == 1 { "1 person for Members".to_string() } else { format!("{count} people for Members") }
}

/// A money table found in the slides, offered for Offerings.
pub fn pptx_gifts(count: usize) -> String {
    if let Some(text) = say("pptx_gifts", None, Some(count), &[("count", text_arg(count))]) {
        return text;
    }
    if count == 1 { "1 gift for Offerings".to_string() } else { format!("{count} gifts for Offerings") }
}

/// A money table whose printed total is not what its rows add up to; both are rupiah.
pub fn pptx_total_differs(printed: &str, sum: &str) -> String {
    if let Some(text) = say("pptx_total_differs", None, None, &[("printed", text_arg(printed)), ("sum", text_arg(sum))]) {
        return text;
    }
    format!("The table prints a total of {printed}, but its rows add up to {sum}")
}

/// What an import also wrote besides the cards, after the toast that counts the cards.
pub fn pptx_also(members: usize, gifts: usize) -> String {
    let case = match (members > 0, gifts > 0) {
        (true, true) => "both",
        (true, false) => "members",
        _ => "gifts",
    };
    if let Some(text) = say("pptx_also", Some(case), None, &[("members", text_arg(members)), ("gifts", text_arg(gifts))]) {
        return text;
    }
    match case {
        "both" => format!("Added {members} to Members and {gifts} to Offerings"),
        "members" => format!("Added {members} to Members"),
        _ => format!("Added {gifts} to Offerings"),
    }
}

pub fn birthdays_on_file(count: usize) -> String {
    if let Some(text) = say("birthdays_on_file", None, Some(count), &[]) {
        return text;
    }
    if indonesian() {
        return if count == 0 { "Belum ada data ulang tahun".to_string() } else { format!("{count} ulang tahun tersimpan") };
    }
    match count {
        0 => "No birthdays on file".to_string(),
        1 => "1 birthday on file".to_string(),
        _ => format!("{count} birthdays on file"),
    }
}

pub fn birthdays_imported(count: usize, unread: usize) -> String {
    if let Some(text) =
        say("birthdays_imported", Some(if unread == 0 { "none_skipped" } else { "some_skipped" }), if unread == 0 { Some(count) } else { None }, &[("birthdays", counted("birthdays", count)), ("rows", counted("rows", unread))])
    {
        return text;
    }
    if indonesian() {
        return if unread == 0 { format!("{count} ulang tahun tersimpan") } else { format!("{count} ulang tahun tersimpan, {unread} baris dilewati") };
    }
    let kept = birthdays_on_file(count);
    match unread {
        0 => kept,
        1 => format!("{kept}. 1 row could not be read"),
        _ => format!("{kept}. {unread} rows could not be read"),
    }
}
text!(ANNOUNCEMENT_PREVIEW, "On the projector", "Pratinjau");

// Cards that fill themselves: a Bible passage and the birthdays. Indonesian is written later
// from the brief; English stands in both.
text!(ANNOUNCEMENT_PASSAGE, "Bible reference", "Bible reference");
text!(PASSAGE_NO_BIBLE, "No Bible is installed, so this card has no words", "No Bible is installed, so this card has no words");
text!(PASSAGE_UNREADABLE, "The Bible has no verse at that reference", "The Bible has no verse at that reference");
text!(NOTICE_NOTHING_TO_SHOW, "This card has nothing to show today", "This card has nothing to show today");

/// Which days a birthday card that follows the week covers.
pub fn birthdays_cover_week(from: (u8, u8), to: (u8, u8)) -> String {
    let month = |month: u8| MONTHS()[usize::from(month.clamp(1, 12)) - 1];
    if let Some(text) = say("birthdays_cover_week", None, None, &[("from_day", text_arg(from.1)), ("from_month", text_arg(month(from.0))), ("to_day", text_arg(to.1)), ("to_month", text_arg(month(to.0)))]) {
        return text;
    }
    format!("Covers {} {} to {} {}", from.1, month(from.0), to.1, month(to.0))
}

/// Which days a birthday card that follows the month covers.
pub fn birthdays_cover_month(month: u8) -> String {
    if let Some(text) = say("birthdays_cover_month", None, None, &[("month", text_arg(MONTHS()[usize::from(month.clamp(1, 12)) - 1]))]) {
        return text;
    }
    format!("Covers all of {}", MONTHS()[usize::from(month.clamp(1, 12)) - 1])
}

/// How many names a birthday card holds today.
pub fn names_today(count: usize) -> String {
    if let Some(text) = say("names_today", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "No names today".to_string(),
        1 => "1 name today".to_string(),
        _ => format!("{count} names today"),
    }
}
/// Ready-made announcements: a title and words to replace.
/// The four announcements of the practice library, in the window's language: a welcome, an
/// evening for the young people, a prayer meeting, and the week as a table (a tab between
/// words makes columns, as a table brought in from PowerPoint has).
const PRACTICE_NOTICES_EN: [(&str, &str); 4] = [
    ("Welcome", "We are glad you are here.\nThe service starts soon."),
    ("Youth night", "Friday at 7 pm in the hall.\nBring a friend."),
    ("Prayer meeting", "Wednesday at 6 am.\nEveryone is welcome."),
    ("This week", "Sunday\t9 am\tMain service\nSunday\t5 pm\tEvening service\nWednesday\t7 pm\tPrayer meeting\nSaturday\t4 pm\tYouth"),
];
pub fn PRACTICE_NOTICES() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "PRACTICE_NOTICES", &PRACTICE_NOTICES_EN);
    }
    &PRACTICE_NOTICES_EN
}
const ANNOUNCEMENT_TEMPLATES_EN: [(&str, &str); 6] = [
    ("Welcome", "We are glad you are here."),
    ("Service times", "Sunday at 9 am and 5 pm"),
    ("This week", "Wednesday: prayer meeting at 7 pm"),
    ("Verse of the week", "Write the verse here"),
    ("Offering", "Account name and number"),
    ("Birthdays", "Names this week"),
];
const ANNOUNCEMENT_TEMPLATES_ID: [(&str, &str); 6] = [
    ("Selamat datang", "Kami senang bisa beribadah bersama hari ini"),
    ("Jam ibadah", "Minggu, jam 07.00 dan 17.00"),
    ("Minggu ini", "Doa bersama Rabu malam, jam 19.00"),
    ("Ayat minggu ini", "Ganti baris ini dengan ayatnya"),
    ("Persembahan", "Tulis atas nama dan nomor rekening di sini"),
    ("Ulang tahun", "Tulis nama yang berulang tahun minggu ini"),
];
pub fn ANNOUNCEMENT_TEMPLATES() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "ANNOUNCEMENT_TEMPLATES", &ANNOUNCEMENT_TEMPLATES_EN);
    }
    if indonesian() { &ANNOUNCEMENT_TEMPLATES_ID } else { &ANNOUNCEMENT_TEMPLATES_EN }
}

// The key sheet: what a key is called and what it does.
text!(KEYS_TITLE, "Keyboard shortcuts", "Tombol pintas");
text!(KEYS_SHOWING, "Showing", "Saat tayang");
text!(KEYS_FINDING, "Finding", "Mencari");
text!(KEYS_PLAN, "The plan", "Acara");
text!(KEYS_EDITING, "Editing", "Editor lagu");
const KEYS_SHOWING_ROWS_EN: [(&str, &str); 18] = [
    ("Down Space", "Next slide"),
    ("Up", "Previous slide"),
    ("Left", "First slide of the live song"),
    ("Right", "Last slide of the live song"),
    ("Shift Up Down", "Pick a slide of the live song, let go to show it"),
    ("Ctrl Up Down", "Move the ring in Preview, Enter shows it"),
    ("Enter", "Show the slide with the ring"),
    ("1 to 9", "Jump to that section of the live song"),
    ("C V B", "Jump to the chorus, the next verse, the bridge"),
    ("Ctrl 1 to 9", "Put the ring on that section in Preview"),
    ("Esc", "Bring the live song into Preview"),
    ("Backspace", "Bring what was shown before into Preview"),
    ("F1", "Clear the text"),
    ("F2", "Black"),
    ("F3", "Logo"),
    ("F4", "Bring what the listener heard into Preview"),
    ("F5", "Bring the announcements into Preview"),
    ("F6", "Switch the projector on or off"),
];
const KEYS_SHOWING_ROWS_ID: [(&str, &str); 18] = [
    ("Panah bawah, Spasi", "Tayangkan slide berikutnya"),
    ("Panah atas", "Tayangkan slide sebelumnya"),
    ("Panah kiri", "Loncat ke slide pertama lagu yang tayang"),
    ("Panah kanan", "Loncat ke slide terakhir lagu yang tayang"),
    ("Shift panah", "Pilih slide lagu tayang, lepas Shift tayangkan"),
    ("Ctrl panah", "Geser bingkai di pratinjau, tayang saat Enter"),
    ("Enter", "Tayangkan slide yang berbingkai putih"),
    ("1 sampai 9", "Loncat ke bagian lagu sesuai nomor"),
    ("C, V, B", "Jump to the chorus, the next verse, the bridge"),
    ("Ctrl 1 to 9", "Put the ring on that section in Preview"),
    ("Esc", "Bawa lagu yang tayang ke pratinjau"),
    ("Backspace", "Bring what was shown before into Preview"),
    ("F1", "Sembunyikan teks, latar tetap tayang"),
    ("F2", "Hitamkan layar"),
    ("F3", "Tayangkan logo saja"),
    ("F4", "Bawa ayat atau lagu yang dikenali ke pratinjau"),
    ("F5", "Bawa pengumuman ke pratinjau"),
    ("F6", "Switch the projector on or off"),
];
/// The key column of each group of the keys sheet. Keys are drawn as the keyboard prints
/// them and are never translated; only the second column is.
pub fn KEYS_SHOWING_KEYS() -> &'static [(&'static str, &'static str)] {
    &KEYS_SHOWING_ROWS_EN
}
pub fn KEYS_FINDING_KEYS() -> &'static [(&'static str, &'static str)] {
    &KEYS_FINDING_ROWS_EN
}
pub fn KEYS_PLAN_KEYS() -> &'static [(&'static str, &'static str)] {
    &KEYS_PLAN_ROWS_EN
}
pub fn KEYS_EDITING_KEYS() -> &'static [(&'static str, &'static str)] {
    &KEYS_EDITING_ROWS_EN
}
pub fn KEYS_SHOWING_ROWS() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "KEYS_SHOWING_ROWS", &KEYS_SHOWING_ROWS_EN);
    }
    if indonesian() { &KEYS_SHOWING_ROWS_ID } else { &KEYS_SHOWING_ROWS_EN }
}
const KEYS_FINDING_ROWS_EN: [(&str, &str); 7] = [
    ("A to Z", "Search songs, the Bible and commands"),
    ("Ctrl K or /", "Search, or browse every song"),
    ("Enter", "Open the picked result"),
    ("Ctrl Enter", "Show it now"),
    ("Shift Enter", "Add it to the plan, next in line"),
    ("Tab", "Search inside the picked song"),
    ("Esc", "Close the search"),
];
const KEYS_FINDING_ROWS_ID: [(&str, &str); 7] = [
    ("Huruf apa saja", "Ketik huruf di mana saja untuk mencari"),
    ("Ctrl K", "Buka pencarian, kosong berarti semua lagu"),
    ("Enter", "Buka hasil yang disorot"),
    ("Ctrl Enter", "Buka dan langsung tayangkan"),
    ("Shift Enter", "Tambah setelah yang tayang, atau di akhir"),
    ("Tab", "Cari bagian lagu yang disorot"),
    ("Esc", "Close the search"),
];
pub fn KEYS_FINDING_ROWS() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "KEYS_FINDING_ROWS", &KEYS_FINDING_ROWS_EN);
    }
    if indonesian() { &KEYS_FINDING_ROWS_ID } else { &KEYS_FINDING_ROWS_EN }
}
const KEYS_PLAN_ROWS_EN: [(&str, &str); 9] = [
    ("Tab", "Bring the next plan item into Preview"),
    ("Shift Tab", "Bring the item before it into Preview"),
    ("Alt Up Down", "Move the Preview item earlier or later"),
    ("Ctrl M", "Start the Preview song at the ring"),
    ("Delete", "Take the Preview item out of the plan"),
    ("Shift Enter", "Add what is in Preview to the plan"),
    ("Ctrl Tab", "Open the next plan; with Shift, the one before"),
    ("Ctrl Shift N", "Start a new plan"),
    ("Ctrl PgDn", "Open the next window; with PgUp, the one before"),
];
const KEYS_PLAN_ROWS_ID: [(&str, &str); 9] = [
    ("Tab", "Bawa item acara berikutnya ke pratinjau"),
    ("Shift Tab", "Bawa item acara sebelumnya ke pratinjau"),
    ("Alt panah atas, bawah", "Geser item pratinjau naik atau turun"),
    ("Ctrl M", "Start the Preview song at the ring"),
    ("Delete", "Keluarkan item pratinjau, bisa diurungkan"),
    ("Shift Enter", "Add what is in Preview to the plan"),
    ("Ctrl Tab", "Open the next plan; with Shift, the one before"),
    ("Ctrl Shift N", "Start a new plan"),
    ("Ctrl PgDn", "Open the next window; with PgUp, the one before"),
];
pub fn KEYS_PLAN_ROWS() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "KEYS_PLAN_ROWS", &KEYS_PLAN_ROWS_EN);
    }
    if indonesian() { &KEYS_PLAN_ROWS_ID } else { &KEYS_PLAN_ROWS_EN }
}
const KEYS_EDITING_ROWS_EN: [(&str, &str); 11] = [
    ("Ctrl N", "New song"),
    ("Ctrl E", "Edit the open song"),
    ("Ctrl S", "Save"),
    ("Ctrl 1 to 5", "Start a verse, chorus or other section"),
    ("Down Enter", "Fill in the whole song offered under the title"),
    ("Ctrl Z", "Undo the last removal"),
    ("Tab", "Pick the next part of the announcement's slide"),
    ("Enter", "Type in the part that is picked"),
    ("Esc", "Leave the part, then the announcement"),
    ("Ctrl Shift Z", "Bring back the edit that was taken back"),
    ("Ctrl B or I", "Bold or slanted words in the part that is picked"),
];
const KEYS_EDITING_ROWS_ID: [(&str, &str); 11] = [
    ("Ctrl N", "Mulai lagu baru"),
    ("Ctrl E", "Edit lagu yang terbuka"),
    ("Ctrl S", "Simpan"),
    ("Ctrl 1 sampai 5", "Sisipkan penanda bait, reff, atau lainnya"),
    ("Down Enter", "Terima lagu yang diusulkan sekaligus"),
    ("Ctrl Z", "Kembalikan yang terakhir dihapus"),
    // The rows below wait for their writers; until then they read as the English does.
    ("Tab", "Pick the next part of the announcement's slide"),
    ("Enter", "Type in the part that is picked"),
    ("Esc", "Leave the part, then the announcement"),
    ("Ctrl Shift Z", "Bring back the edit that was taken back"),
    ("Ctrl B or I", "Bold or slanted words in the part that is picked"),
];
pub fn KEYS_EDITING_ROWS() -> &'static [(&'static str, &'static str)] {
    if languages::has_table(language()) {
        return languages::rows(language(), "KEYS_EDITING_ROWS", &KEYS_EDITING_ROWS_EN);
    }
    if indonesian() { &KEYS_EDITING_ROWS_ID } else { &KEYS_EDITING_ROWS_EN }
}

pub fn announcement_deleted(title: &str) -> String {
    if let Some(text) = say("announcement_deleted", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("Pengumuman \u{201c}{title}\u{201d} dihapus");
    }
    format!("Deleted {title}")
}

// The screen that faces the musicians. Its words travel to the projector program with each state.
text!(STAGE_CLOCK, "Clock", "Jam");
text!(STAGE_TIMER, "Timer", "Hitung mundur");
text!(STAGE_BLACK, "Screen is black", "Layar jemaat hitam");
text!(STAGE_NOTHING, "Nothing on screen", "Belum ada yang tayang");

/// The live slide's name while the room does not see its words. Called with "{label}" it gives the pattern itself.
pub fn stage_hidden(label: &str) -> String {
    if let Some(text) = say("stage_hidden", None, None, &[("label", text_arg(label))]) {
        return text;
    }
    format!("{label} (hidden from the room)")
}

/// What comes after the live slide. Called with "{label}" it gives the pattern itself.
pub fn stage_next(label: &str) -> String {
    if let Some(text) = say("stage_next", None, None, &[("label", text_arg(label))]) {
        return text;
    }
    if indonesian() {
        return format!("Berikutnya: {label}");
    }
    format!("Next: {label}")
}

/// Which stop of the tour is showing, out of how many.
/// What's new's heading, naming the version whose features it shows.
pub fn whats_new_title(version: &str) -> String {
    if let Some(text) = say("whats_new_title", None, None, &[("version", text_arg(version))]) {
        return text;
    }
    if indonesian() {
        return format!("Yang baru di Artosia {version}");
    }
    format!("New in Artosia {version}")
}

/// A lesson step whose control is not on screen: the search finds it by the command's name.
pub fn guide_find(name: &str) -> String {
    if let Some(text) = say("guide_find", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    if indonesian() {
        return format!("Cari \u{201c}{name}\u{201d} di pencarian");
    }
    format!("Find \u{201c}{name}\u{201d} in the search")
}

/// The heading of the list of lessons: how many of them are done.
pub fn lessons_title(done: usize, total: usize) -> String {
    let case = if done == 0 { "none" } else { "some" };
    if let Some(text) = say("lessons_title", Some(case), None, &[("done", text_arg(done.to_string())), ("total", text_arg(total.to_string()))]) {
        return text;
    }
    if done == 0 { format!("{total} lessons") } else { format!("{done} of {total} lessons done") }
}

/// Where the whole tour stands: which part of how many, and the feature it shows.
pub fn course_part(at: usize, total: usize, name: &str) -> String {
    if let Some(text) = say("course_part", None, None, &[("at", text_arg(at.to_string())), ("total", text_arg(total.to_string())), ("name", text_arg(name))]) {
        return text;
    }
    if indonesian() {
        return format!("Bagian {at} dari {total}: {name}");
    }
    format!("Part {at} of {total}: {name}")
}

/// A dropped file Artosia cannot read, named, with how many more there were.
pub fn drop_unknown(name: &str, count: usize) -> String {
    let more = count.saturating_sub(1);
    let case = if more == 0 { "alone" } else { "more" };
    if let Some(text) = say("drop_unknown", Some(case), None, &[("name", text_arg(name)), ("more", text_arg(more.to_string()))]) {
        return text;
    }
    if indonesian() {
        return if more == 0 { format!("{name} tidak bisa dibuka") } else { format!("{name} dan {more} berkas lain tidak bisa dibuka") };
    }
    if more == 0 { format!("Could not open {name}") } else { format!("Could not open {name} and {more} more") }
}

/// A lesson step that sends the person to a tab, named as the tab bar names it.
pub fn guide_open_tab(tab: &str) -> String {
    if let Some(text) = say("guide_open_tab", None, None, &[("tab", text_arg(tab))]) {
        return text;
    }
    if indonesian() {
        return format!("Buka tab {tab}");
    }
    format!("Open the {tab} tab")
}

pub fn tour_place(at: usize, total: usize) -> String {
    if let Some(text) = say("tour_place", None, None, &[("at", text_arg(at.to_string())), ("total", text_arg(total.to_string()))]) {
        return text;
    }
    if indonesian() {
        return format!("{at} dari {total}");
    }
    format!("{at} of {total}")
}

/// Which slide of how many. Called with "{index}" and "{count}" it gives the pattern itself.
pub fn stage_place(index: &str, count: &str) -> String {
    if let Some(text) = say("stage_place", None, None, &[("index", text_arg(index)), ("count", text_arg(count))]) {
        return text;
    }
    if indonesian() {
        return format!("{index} dari {count}");
    }
    format!("Slide {index} of {count}")
}

/// A song section's name as a volunteer reads it: "Verse 2", "Chorus"; "Bait 2", "Reff".
pub fn section_label(tag: artosia_core::song::Tag) -> String {
    if languages::has_table(language()) {
        return section_label_table(tag);
    }
    use artosia_core::song::SectionKind;
    if !indonesian() {
        return tag.label();
    }
    let name = match tag.kind {
        SectionKind::Verse => "Bait",
        SectionKind::PreChorus => "Pra-reff",
        SectionKind::Chorus => "Reff",
        SectionKind::Bridge => "Bridge",
        SectionKind::Intro => "Intro",
        SectionKind::Ending => "Penutup",
        SectionKind::Other => "Bagian",
    };
    let numbered = matches!(tag.kind, SectionKind::Verse | SectionKind::Other) || tag.number > 1;
    if numbered { format!("{name} {}", tag.number) } else { name.to_string() }
}

// The language switch, named in each language's own word.
text!(LOOK_LANGUAGE, "Language", "Bahasa");
pub const LANGUAGE_ENGLISH: &str = "English";
pub const LANGUAGE_INDONESIAN: &str = "Bahasa Indonesia";

// What the search learned. Indonesian is written later from the brief; English stands in both.
text!(LEARN_SECTION, "Search", "Pencarian");
text!(LEARN_ON, "Learn from use", "Ingat pilihan di PC ini");
text!(LEARN_ON_HINT, "Songs you pick often come first among equal matches", "Hanya mengurutkan hasil yang sama cocok, acara tetap di atas");
text!(LEARN_FORGET, "Forget what the search learned", "Lupakan pilihan yang diingat");
text!(LEARN_FORGOTTEN, "Search history forgotten", "Semua pilihan sudah dilupakan");
text!(GROUP_WEEKDAY, "Sung on this day of the week", "Lagu di hari yang sama");
text!(GROUP_RECENT, "Picked from the list lately", "Lagu yang baru dipilih");

/// The heading over the songs that came after the live song.
pub fn group_follows(title: &str) -> String {
    if let Some(text) = say("group_follows", None, None, &[("title", text_arg(title))]) {
        return text;
    }
    if indonesian() {
        return format!("Lagu yang pernah menyusul {title}");
    }
    format!("Often sung after {title}")
}

fn times_of(count: u32) -> String {
    if count == 1 { "1 time".to_string() } else { format!("{count} times") }
}

fn services_of(count: u32) -> String {
    if count == 1 { "1 service".to_string() } else { format!("{count} services") }
}

/// On the row: how often this text led to this song, with the text.
pub fn habit_chip(typed: &str, picks: u32) -> String {
    if let Some(text) = say("habit_chip", None, Some(picks as usize), &[("typed", text_arg(typed)), ("picks", text_arg(picks))]) {
        return text;
    }
    if indonesian() {
        return format!("Dipilih {picks} kali untuk \u{201c}{typed}\u{201d}");
    }
    format!("Picked for \u{201c}{typed}\u{201d} {}", times_of(picks))
}

/// The same with the day of the last pick, in the preview.
pub fn habit_line(typed: &str, picks: u32, when: &str) -> String {
    if let Some(text) = say("habit_line", None, Some(picks as usize), &[("typed", text_arg(typed)), ("picks", text_arg(picks)), ("when", text_arg(when))]) {
        return text;
    }
    if indonesian() {
        return format!("Dipilih {picks} kali untuk \u{201c}{typed}\u{201d}, terakhir {when}");
    }
    format!("Picked for \u{201c}{typed}\u{201d} {}, last {when}", times_of(picks))
}

/// Under a song that came after the live one.
pub fn follows_line(count: u32, when: &str) -> String {
    if let Some(text) = say("follows_line", None, Some(count as usize), &[("when", text_arg(when))]) {
        return text;
    }
    if indonesian() {
        return format!("Menyusul {count} kali, terakhir {when}");
    }
    format!("Came next {}, last {when}", times_of(count))
}

/// Under a song sung on this day of the week: in `count` of the last `of` services that day.
pub fn weekday_line(count: u32, of: u32) -> String {
    if let Some(text) = say("weekday_line", None, Some(of as usize), &[("count", text_arg(count)), ("of", text_arg(of))]) {
        return text;
    }
    if indonesian() {
        return format!("Dinyanyikan {count} dari {of} ibadah");
    }
    format!("Sung on this day in {count} of {}", services_of(of))
}

/// Under a song picked from the list with nothing typed.
pub fn recent_line(picks: u32, when: &str) -> String {
    if let Some(text) = say("recent_line", None, Some(picks as usize), &[("picks", text_arg(picks)), ("when", text_arg(when))]) {
        return text;
    }
    if indonesian() {
        return format!("Dipilih {picks} kali, terakhir {when}");
    }
    format!("Picked {}, last {when}", times_of(picks))
}

/// A short chip: the song usually begins at this section.
pub fn starts_chip(section: &str) -> String {
    if let Some(text) = say("starts_chip", None, None, &[("section", text_arg(section))]) {
        return text;
    }
    if indonesian() {
        return format!("Mulai di {section}");
    }
    format!("Starts at {section}")
}

/// In the preview: the section it usually begins at, and how often.
pub fn starts_line(section: &str, times: u32, of: u32) -> String {
    if let Some(text) = say("starts_line", None, None, &[("section", text_arg(section)), ("times", text_arg(times)), ("of", text_arg(of))]) {
        return text;
    }
    if indonesian() {
        return format!("Biasanya mulai di {section}, {times} dari {of} kali");
    }
    format!("Usually started at {section}, {times} of {of} times")
}

// Where a song of the plan begins. Indonesian is written later from the brief; English stands in both.
text!(TIP_START_HERE, "Start the song at this slide", "Start the song at this slide");
text!(PLAN_STARTS_AT, "Starts at", "Starts at");
text!(PLAN_START_BEGINNING, "The beginning", "The beginning");

text!(SCREEN_OWN, "Artosia is on this screen", "Layar untuk Artosia sendiri");

// Bibles: a file the church holds, and eBible's free list.
text!(BIBLES_TITLE, "Bibles", "Tambah Alkitab");
text!(BIBLES_MORE, "More Bibles", "Tambah terjemahan");
text!(BIBLES_OWN_FILE, "Your own file", "Terjemahan dari berkas");
text!(BIBLES_CHOOSE_FILE, "Choose a Bible file", "Pilih berkas");
text!(BIBLES_FILE_HINT, "MyBible, USFX, or a zip of USFM files", "MyBible, USFX, atau zip berisi USFM");
text!(BIBLES_PRACTICE, "Practice mode keeps no Bibles", "Tidak bisa tambah Alkitab saat latihan");
text!(BIBLES_FILE_UNSUPPORTED, "That file is not a Bible Artosia can read", "Berkas ini bukan Alkitab yang bisa dibaca");
text!(BIBLES_FILE_EMPTY, "That file holds no verses", "Berkas ini tidak berisi ayat");
text!(CMD_BIBLE_FILE, "Add a Bible from a file", "Tambah Alkitab dari berkas");
text!(CMD_BIBLE_FILE_DETAIL, "MyBible, USFX, or a zip of USFM files", "MyBible, USFX, atau zip berisi USFM");
text!(CMD_BIBLES, "Get more Bibles", "Tambah terjemahan Alkitab");
text!(CMD_BIBLES_FIND_DETAIL, "Download translations in many languages", "Download translations in many languages");

text!(BIBLES_LIST, "Bibles to download", "Bibles to download");
text!(BIBLES_SEARCH, "Search by language or name", "Cari bahasa atau terjemahan");
text!(BIBLES_LOADING, "Getting the list of Bibles", "Mengambil daftar Alkitab");
text!(BIBLES_LOAD_FAILED, "Could not get the list of Bibles", "Daftar Alkitab tidak bisa diambil");
text!(BIBLES_RETRY, "Try again", "Coba lagi");
text!(BIBLES_INSTALLED, "Installed", "Sudah ada");
text!(BIBLES_DOWNLOAD, "Download", "Unduh");
text!(BIBLES_DOWNLOADING, "Downloading", "Mengunduh");
text!(BIBLES_USE, "Use this Bible", "Pakai terjemahan ini");
text!(BIBLES_IN_USE, "In use", "Sedang dipakai");
text!(BIBLES_COPYRIGHT, "Copyright", "Hak cipta");
text!(BIBLES_PICK_HINT, "Pick a Bible to read its copyright", "Pilih terjemahan untuk melihat hak ciptanya");
text!(BIBLES_SCOPE_WHOLE, "Whole Bible", "Alkitab lengkap");
text!(BIBLES_SCOPE_PART, "Some books", "Sebagian kitab");
text!(BIBLES_SOURCE_EBIBLE, "eBible", "eBible");
text!(BIBLES_SOURCE_BEBLIA, "Beblia", "Beblia");
text!(BIBLES_NO_COPYRIGHT, "This file states no copyright", "This file states no copyright");
text!(BIBLES_NOTICE_LOADING, "Reading the file's own notice", "Reading the file's own notice");
text!(BIBLES_NOTICE_FAILED, "Could not read the file's notice", "Could not read the file's notice");

// Backdrops: ready pictures and videos to put behind the words. English in both slots until the brief is written for each language.
text!(BACKDROPS_TITLE, "Backdrops", "Backdrops");
text!(BACKDROPS_SEARCH, "Search backdrops", "Search backdrops");
text!(BACKDROPS_ALL, "All", "All");
text!(BACKDROPS_SKY, "Sky", "Sky");
text!(BACKDROPS_MOUNTAINS, "Mountains", "Mountains");
text!(BACKDROPS_WATER, "Water", "Water");
text!(BACKDROPS_NATURE, "Nature", "Nature");
text!(BACKDROPS_LIGHT, "Light", "Light");
text!(BACKDROPS_NIGHT, "Night", "Night");
text!(BACKDROPS_CANDLES, "Candles", "Candles");
text!(BACKDROPS_CHURCH, "Church", "Church");
text!(BACKDROPS_PEOPLE, "Hands", "Hands");
text!(BACKDROPS_TEXTURE, "Textures", "Textures");
text!(BACKDROPS_USE, "Use", "Use");
text!(BACKDROPS_DOWNLOADING, "Downloading", "Downloading");
text!(BACKDROPS_OFFLINE, "No internet connection", "No internet connection");
text!(BACKDROPS_AUTHOR, "Author", "Author");
text!(BACKDROPS_LICENCE, "Licence", "Licence");
text!(BACKDROPS_PAGE, "Page", "Page");
text!(BACKDROPS_SIZE, "Size", "Size");
text!(BACKDROPS_PICK_HINT, "Pick a backdrop to see its author and licence", "Pick a backdrop to see its author and licence");
text!(BACKDROPS_DIM, "Bright or busy, so dim the look", "Bright or busy, so dim the look");
text!(BACKDROPS_HERE, "On this computer", "On this computer");
text!(BACKDROPS_IN_USE, "Behind the words now", "Behind the words now");

pub fn backdrop_failed(why: &str) -> String {
    if let Some(text) = say("backdrop_failed", None, None, &[("why", text_arg(why))]) {
        return text;
    }
    format!("Could not get the backdrop: {why}")
}
text!(CMD_BACKDROPS_DETAIL, "Ready pictures and videos to put behind the words", "Ready pictures and videos to put behind the words");

// Why a download or a file failed: clauses that finish "Could not ...: {why}".
text!(WHY_OFFLINE, "there is no internet connection", "there is no internet connection");
text!(WHY_SLOW, "it took too long", "it took too long");
text!(WHY_BUSY, "the site is busy, try again in a minute", "the site is busy, try again in a minute");
text!(WHY_BROKEN, "the connection broke on the way", "the connection broke on the way");
text!(WHY_UNREADABLE, "what arrived could not be read", "what arrived could not be read");
text!(WHY_NOT_BIBLE, "the file is not a Bible", "the file is not a Bible");
text!(WHY_FILE_IN_USE, "it is gone, or another program holds it open", "it is gone, or another program holds it open");
text!(WHY_LOCKED, "a password protects it", "a password protects it");
text!(WHY_DAMAGED, "the file arrived damaged", "the file arrived damaged");
text!(WHY_DISK, "the file could not be saved on this computer", "the file could not be saved on this computer");
text!(WHY_PLACE_TAKEN, "another program is in the way, restart the computer", "another program is in the way, restart the computer");
text!(WHY_NO_NETWORK, "this computer did not open its network", "this computer did not open its network");
pub fn why_status(code: u16) -> String {
    if let Some(text) = say("why_status", None, None, &[("code", text_arg(code))]) {
        return text;
    }
    format!("the server answered {code}")
}
text!(LYRICS_OFFLINE, "Could not reach the lyrics service. Check the internet connection", "Could not reach the lyrics service. Check the internet connection");
text!(LYRICS_NOT_FOUND, "The lyrics service does not have this song", "The lyrics service does not have this song");
text!(LYRICS_BUSY, "The lyrics service is busy. Try again in a minute", "The lyrics service is busy. Try again in a minute");
text!(LYRICS_UNREADABLE, "The lyrics service sent something Artosia cannot read", "The lyrics service sent something Artosia cannot read");
pub fn lyrics_busy_for(seconds: u64) -> String {
    if let Some(text) = say("lyrics_busy_for", None, Some(seconds as usize), &[("seconds", text_arg(seconds))]) {
        return text;
    }
    format!("The lyrics service is busy. Try again in {seconds} seconds")
}

pub fn bibles_download_failed(why: &str) -> String {
    if let Some(text) = say("bibles_download_failed", None, None, &[("why", text_arg(why))]) {
        return text;
    }
    if indonesian() {
        return format!("Alkitab tidak bisa diunduh: {why}");
    }
    format!("Could not download the Bible: {why}")
}

pub fn bible_added(name: &str, verses: usize) -> String {
    if let Some(text) = say("bible_added", None, Some(verses), &[("name", text_arg(name)), ("verses", text_arg(verses))]) {
        return text;
    }
    if indonesian() {
        return format!("{name} ditambah, {verses} ayat");
    }
    format!("{name} added, {verses} verses")
}

pub fn bibles_file_failed(why: &str) -> String {
    if let Some(text) = say("bibles_file_failed", None, None, &[("why", text_arg(why))]) {
        return text;
    }
    if indonesian() {
        return format!("Alkitab tidak bisa ditambah: {why}");
    }
    format!("Could not add the Bible: {why}")
}

// The first run (`ui/onboard.rs`). English stands in both slots until the brief is written for each language.
text!(ONBOARD_SKIP, "Skip setup", "Skip setup");
text!(ONBOARD_BACK, "Back", "Back");
text!(ONBOARD_YES, "Yes", "Yes");
text!(ONBOARD_NEXT, "Next", "Next");
text!(ONBOARD_SKIP_FOR_NOW, "Skip for now", "Skip for now");
text!(ONBOARD_LANGUAGE_TITLE, "Is this the right language?", "Is this the right language?");
text!(ONBOARD_COUNTRY_TITLE, "Is this the right country or region?", "Is this the right country or region?");
text!(ONBOARD_COUNTRY_HINT, "Artosia offers Bibles in its languages first", "Artosia offers Bibles in its languages first");
text!(ONBOARD_COUNTRY_FILTER, "Find a country or region", "Find a country or region");
text!(ONBOARD_BIBLE_TITLE, "Which Bible should Artosia show?", "Which Bible should Artosia show?");
text!(ONBOARD_BIBLE_HINT, "The languages of your country come first. You can add more later", "The languages of your country come first. You can add more later");
text!(ONBOARD_SONGS_TITLE, "Where are your church's songs?", "Where are your church's songs?");
text!(ONBOARD_SONGS_EASI, "In EasiSlides on this computer", "In EasiSlides on this computer");
text!(ONBOARD_SONGS_FOLDER, "In a folder", "In a folder");
text!(ONBOARD_SONGS_FOLDER_HINT, "EasiSlides or OpenLyrics files", "EasiSlides or OpenLyrics files");
text!(ONBOARD_SONGS_ZIP, "In a zip file", "In a zip file");
text!(ONBOARD_SONGS_ZIP_HINT, "One downloaded file, picked as it is", "One downloaded file, picked as it is");
text!(ONBOARD_SONGS_NONE, "Nowhere yet", "Nowhere yet");
text!(ONBOARD_SONGS_NONE_HINT, "Start with none and add them whenever you like", "Start with none and add them whenever you like");
text!(ONBOARD_SCREENS_TITLE, "Does the room see the test picture?", "Does the room see the test picture?");
text!(ONBOARD_SCREENS_HINT, "Artosia put it on the screen it will use as the projector", "Artosia put it on the screen it will use as the projector");
text!(ONBOARD_ROW_WINDOW, "This window is on", "This window is on");
text!(ONBOARD_ROW_PICTURE, "The test picture is on", "The test picture is on");
text!(ONBOARD_ROW_SIZE, "Its size", "Its size");
text!(ONBOARD_WORKS, "Yes, it works", "Yes, it works");
text!(ONBOARD_OTHER_SCREEN, "No, try another screen", "No, try another screen");
text!(ONBOARD_NO_PROJECTOR, "No projector is connected yet", "No projector is connected yet");
text!(ONBOARD_NO_PROJECTOR_HINT, "Artosia will use one when it is plugged in", "Artosia will use one when it is plugged in");
text!(ONBOARD_READY_TITLE, "Getting Artosia ready", "Getting Artosia ready");
text!(ONBOARD_READY_HINT, "You can go on at any time. What is left carries on in the background", "You can go on at any time. What is left carries on in the background");
text!(ONBOARD_JOB_LANGUAGE, "Language and country", "Language and country");
text!(ONBOARD_JOB_SONGS, "Songs", "Songs");
text!(ONBOARD_STATE_DONE, "Done", "Done");
text!(ONBOARD_STATE_WAITING, "Waiting", "Waiting");
text!(ONBOARD_STATE_FAILED, "Failed", "Failed");
text!(ONBOARD_BIBLE_FAILED, "Artosia goes on without it. Add a Bible later in Settings, under More Bibles", "Artosia goes on without it. Add a Bible later in Settings, under More Bibles");
text!(ONBOARD_DONE_TITLE, "Artosia is ready", "Artosia is ready");
text!(ONBOARD_DONE_HINT, "Start with one of these", "Start with one of these");
text!(ONBOARD_CARD_TOUR, "See how the window works in five stops", "See how the window works in five stops");
text!(ONBOARD_CARD_PLAN, "Open this week's plan", "Open this week's plan");
text!(ONBOARD_OPEN_PLAN, "Open the plan", "Open the plan");
text!(ONBOARD_CARD_SONG, "Type or paste the words of a song", "Type or paste the words of a song");
text!(CMD_FIRST_RUN, "Set up Artosia again", "Set up Artosia again");
text!(CMD_FIRST_RUN_DETAIL, "Language, country, Bible, songs and screens, one question at a time", "Language, country, Bible, songs and screens, one question at a time");

/// What the songs row says when EasiSlides was found: how many songs it holds.
pub fn onboard_songs_found(count: usize) -> String {
    if let Some(text) = say("onboard_songs_found", None, Some(count), &[("songs", counted("songs", count))]) {
        return text;
    }
    format!("{} found. EasiSlides stays as it is", songs(count))
}

/// How far a download has come.
pub fn onboard_percent(percent: u8) -> String {
    if let Some(text) = say("onboard_percent", None, None, &[("percent", text_arg(percent))]) {
        return text;
    }
    format!("{percent}%")
}

/// How many songs of how many are in.
pub fn onboard_progress(done: usize, of: usize) -> String {
    if let Some(text) = say("onboard_progress", None, None, &[("done", text_arg(done)), ("of", text_arg(of))]) {
        return text;
    }
    format!("{done} of {of}")
}

/// A day of the month and the month's name as a date reads in the language: "9 November".
pub fn day_month(day: u8, month: &str) -> String {
    if let Some(text) = say("day_month", None, None, &[("day", text_arg(day)), ("month", text_arg(month))]) {
        return text;
    }
    format!("{day} {month}")
}

// ---- The calendar window (OVCAL1) ----
text!(CAL_TODAY, "Today", "Today");
text!(CAL_PREVIOUS, "Previous", "Previous");
text!(CAL_NEXT, "Next", "Next");
text!(CAL_WEEK, "Week", "Week");
text!(CAL_MONTH, "Month", "Month");
text!(CAL_NEW_EVENT, "New event", "New event");
text!(CAL_EVENT, "Event", "Event");
text!(CAL_CALENDARS, "Calendars", "Calendars");
text!(CAL_MANAGE, "Manage", "Manage");
text!(CAL_READ_BY, "Read by the announcements", "Read by the announcements");
text!(CAL_READ_BY_HINT, "The schedule card reads this calendar. Change an event here and its slide follows.", "The schedule card reads this calendar. Change an event here and its slide follows.");
text!(CAL_EVENT_NAME, "Event name", "Event name");
text!(CAL_CALENDAR, "Calendar", "Calendar");
text!(CAL_DATE, "Date", "Date");
text!(CMD_CALENDAR_DETAIL, "The week and month of services and meetings", "The week and month of services and meetings");
text!(CMD_NEW_EVENT_DETAIL, "A service, meeting or rehearsal on the calendar", "A service, meeting or rehearsal on the calendar");
text!(CAL_REPEAT, "Repeats", "Repeats");
text!(CAL_ONCE, "Once", "Once");
text!(CAL_EVERY_WEEK, "Every week", "Every week");
text!(CAL_EVERY_MONTH, "Every month", "Every month");
text!(CAL_DAYS, "Days", "Days");
text!(CAL_WHICH, "Which", "Which");
text!(CAL_POS_FIRST, "First", "First");
text!(CAL_POS_SECOND, "Second", "Second");
text!(CAL_POS_THIRD, "Third", "Third");
text!(CAL_POS_FOURTH, "Fourth", "Fourth");
text!(CAL_POS_LAST, "Last", "Last");
text!(CAL_WEEKDAY, "Day", "Day");
text!(CAL_START, "Start", "Start");
text!(CAL_END, "End", "End");
text!(CAL_FIRST_DATE, "First date", "First date");
text!(CAL_UNTIL, "Until", "Until");
text!(CAL_NO_END, "No end", "No end");
text!(CAL_DATES, "Dates, press x to skip one", "Dates, press x to skip one");
text!(CAL_SKIPPED, "Skipped, press to bring one back", "Skipped, press to bring one back");
text!(CAL_NO_DATES, "No dates in the coming years", "No dates in the coming years");
text!(CAL_EVERY_2_WEEKS, "Every 2 weeks", "Every 2 weeks");
text!(CAL_EVERY_2_MONTHS, "Every 2 months", "Every 2 months");
text!(CAL_CUSTOM, "Custom", "Custom");
text!(CAL_EVERY, "Every", "Every");
text!(CAL_UNIT_WEEKS, "Weeks", "Weeks");
text!(CAL_UNIT_MONTHS, "Months", "Months");
text!(CAL_THIS_EVENT, "This event", "This event");
text!(CAL_THIS_AND_FOLLOWING, "This and following events", "This and following events");
text!(CAL_ALL_EVENTS, "All events", "All events");
text!(CAL_ASK_TITLE, "Change which events?", "Change which events?");
text!(CAL_CANCEL_DATE, "Cancel this date", "Cancel this date");
text!(CAL_MOVE_DATE, "Move this date", "Move this date");
text!(CAL_RESTORE_DATE, "Restore", "Restore");
text!(CAL_ALL_DATES, "All dates", "All dates");
text!(CAL_ADD_CALENDAR, "Add calendar", "Add calendar");
text!(CAL_CALENDAR_NAME, "Calendar name", "Calendar name");
text!(CAL_COLOUR, "Colour", "Colour");
text!(CAL_DELETE_CALENDAR, "Delete calendar", "Delete calendar");
text!(CAL_NEW_CALENDAR, "New calendar", "New calendar");
text!(CAL_SERVICES, "Services", "Services");

/// The month and year over a month of the calendar.
pub fn month_year(month: &str, year: i32) -> String {
    if let Some(text) = say("month_year", None, None, &[("month", text_arg(month)), ("year", text_arg(year))]) {
        return text;
    }
    format!("{month} {year}")
}

/// The title over a week that runs into another month (or year): both ends in full.
pub fn week_title(from: (u8, &str, i32), to: (u8, &str, i32)) -> String {
    let case = if from.2 == to.2 { "two_months" } else { "two_years" };
    let args = [("from_day", text_arg(from.0)), ("from_month", text_arg(from.1)), ("from_year", text_arg(from.2)), ("to_day", text_arg(to.0)), ("to_month", text_arg(to.1)), ("to_year", text_arg(to.2))];
    if let Some(text) = say("week_title", Some(case), None, &args) {
        return text;
    }
    if from.2 == to.2 { format!("{} {} to {} {} {}", from.0, from.1, to.0, to.1, to.2) } else { format!("{} {} {} to {} {} {}", from.0, from.1, from.2, to.0, to.1, to.2) }
}

/// A whole date: day, month and year.
pub fn date_long(day: u8, month: &str, year: i32) -> String {
    if let Some(text) = say("date_long", None, None, &[("day", text_arg(day)), ("month", text_arg(month)), ("year", text_arg(year))]) {
        return text;
    }
    format!("{day} {month} {year}")
}

/// The events a day cell has no room to draw.
pub fn more_events(count: usize) -> String {
    if let Some(text) = say("more_events", None, Some(count), &[]) {
        return text;
    }
    format!("+{count} more")
}

/// Weekday names run together: "Sunday and Wednesday", "Sunday, Tuesday and Friday".
pub fn weekday_list(days: &[&str]) -> String {
    // One day is its own name in every language; a table without a plural "one" read it as two.
    let [before @ .., last] = days else { return String::new() };
    if before.is_empty() {
        return (*last).to_string();
    }
    if let Some(text) = say("weekday_list", None, Some(days.len()), &[("first", text_arg(days[0])), ("last", text_arg(*last)), ("all", text_arg(before.join(", ")))]) {
        return text;
    }
    format!("{} and {last}", before.join(", "))
}

/// The rule of a one-time event, said back as the dialog is filled in.
pub fn rule_once(date: &str, start: &str, end: &str) -> String {
    if let Some(text) = say("rule_once", None, None, &[("date", text_arg(date)), ("start", text_arg(start)), ("end", text_arg(end))]) {
        return text;
    }
    format!("On {date}, from {start} to {end}.")
}

/// The rule of an event that repeats every week on some days.
pub fn rule_week(days: &str, start: &str, end: &str, from: &str, until: Option<&str>) -> String {
    let until_text = until.unwrap_or_default();
    if let Some(text) = say("rule_week", Some(if until.is_some() { "until" } else { "open" }), None, &[("days", text_arg(days)), ("start", text_arg(start)), ("end", text_arg(end)), ("from", text_arg(from)), ("until", text_arg(until_text))])
    {
        return text;
    }
    match until {
        Some(until) => format!("Every {days}, {start} to {end}, from {from} until {until}."),
        None => format!("Every {days}, {start} to {end}, from {from}, with no end."),
    }
}

/// The rule of an event that repeats every month on a numbered weekday.
pub fn rule_month(position: &str, weekday: &str, start: &str, end: &str, from: &str, until: Option<&str>) -> String {
    let until_text = until.unwrap_or_default();
    if let Some(text) = say(
        "rule_month",
        Some(if until.is_some() { "until" } else { "open" }),
        None,
        &[("position", text_arg(position)), ("weekday", text_arg(weekday)), ("start", text_arg(start)), ("end", text_arg(end)), ("from", text_arg(from)), ("until", text_arg(until_text))],
    ) {
        return text;
    }
    let position = position.to_lowercase();
    match until {
        Some(until) => format!("Every month on the {position} {weekday}, {start} to {end}, from {from} until {until}."),
        None => format!("Every month on the {position} {weekday}, {start} to {end}, from {from}, with no end."),
    }
}

/// The rule of an event that repeats every few weeks on some days.
pub fn rule_weeks(every: u8, days: &str, start: &str, end: &str, from: &str, until: Option<&str>) -> String {
    let until_text = until.unwrap_or_default();
    if let Some(text) = say(
        "rule_weeks",
        Some(if until.is_some() { "until" } else { "open" }),
        None,
        &[("every", text_arg(every)), ("days", text_arg(days)), ("start", text_arg(start)), ("end", text_arg(end)), ("from", text_arg(from)), ("until", text_arg(until_text))],
    ) {
        return text;
    }
    match until {
        Some(until) => format!("Every {every} weeks on {days}, {start} to {end}, from {from} until {until}."),
        None => format!("Every {every} weeks on {days}, {start} to {end}, from {from}, with no end."),
    }
}

/// The rule of an event that repeats every few months on a numbered weekday.
pub fn rule_months(every: u8, position: &str, weekday: &str, start: &str, end: &str, from: &str, until: Option<&str>) -> String {
    let until_text = until.unwrap_or_default();
    if let Some(text) = say(
        "rule_months",
        Some(if until.is_some() { "until" } else { "open" }),
        None,
        &[("every", text_arg(every)), ("position", text_arg(position)), ("weekday", text_arg(weekday)), ("start", text_arg(start)), ("end", text_arg(end)), ("from", text_arg(from)), ("until", text_arg(until_text))],
    ) {
        return text;
    }
    let position = position.to_lowercase();
    match until {
        Some(until) => format!("Every {every} months on the {position} {weekday}, {start} to {end}, from {from} until {until}."),
        None => format!("Every {every} months on the {position} {weekday}, {start} to {end}, from {from}, with no end."),
    }
}

/// The toast after one date of an event was cancelled.
pub fn date_cancelled(name: &str, date: &str) -> String {
    if let Some(text) = say("date_cancelled", None, None, &[("name", text_arg(name)), ("date", text_arg(date))]) {
        return text;
    }
    format!("Cancelled {name} on {date}")
}

/// The toast after a cancelled or moved date went back to the rule's.
pub fn date_restored(name: &str, date: &str) -> String {
    if let Some(text) = say("date_restored", None, None, &[("name", text_arg(name)), ("date", text_arg(date))]) {
        return text;
    }
    format!("Restored {name} on {date}")
}

/// The toast after one date of an event was moved, by the dialog, the menu or a drag.
pub fn date_moved(name: &str, date: &str) -> String {
    if let Some(text) = say("date_moved", None, None, &[("name", text_arg(name)), ("date", text_arg(date))]) {
        return text;
    }
    format!("Moved {name} to {date}")
}

/// The toast after a move was applied to every date of the series.
pub fn dates_moved_all(name: &str) -> String {
    if let Some(text) = say("dates_moved_all", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Moved every date of {name}")
}

/// The toast after a change to the later dates or to all dates of an event; Undo puts the series back as it was.
pub fn series_changed(name: &str) -> String {
    if let Some(text) = say("series_changed", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Changed {name}")
}

/// What a choice of the question costs: the changed dates the new rule does not give any more.
pub fn scope_drops(scope: &str, count: usize) -> String {
    if let Some(text) = say("scope_drops", None, Some(count), &[("scope", text_arg(scope)), ("count", text_arg(count))]) {
        return text;
    }
    match count {
        1 => format!("{scope} drops 1 changed date that no longer fits."),
        _ => format!("{scope} drops {count} changed dates that no longer fit."),
    }
}

/// How a screen reader reads a chip of a cancelled date: the chip's own words, then the fact.
pub fn chip_cancelled(label: &str) -> String {
    if let Some(text) = say("chip_cancelled", None, None, &[("label", text_arg(label))]) {
        return text;
    }
    format!("{label}, cancelled")
}

/// The toast after an event was deleted.
pub fn event_deleted(name: &str) -> String {
    if let Some(text) = say("event_deleted", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Deleted {name}")
}

/// The toast after a calendar was deleted with its events.
pub fn calendar_deleted(name: &str) -> String {
    if let Some(text) = say("calendar_deleted", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Deleted {name} and its events")
}

// ---- The Members window (OVPEOPLE1)

text!(PEOPLE_SEARCH, "Search names", "Search names");
text!(PEOPLE_BIRTH_MONTH, "Birth month", "Birth month");
text!(PEOPLE_IMPORT, "Import", "Import");
text!(PEOPLE_ADD, "Add person", "Add person");
text!(PEOPLE_EDIT, "Edit person", "Edit person");
text!(PEOPLE_COL_NAME, "Name", "Name");
text!(PEOPLE_COL_SURNAME, "Last name", "Last name");
text!(PEOPLE_COL_BORN, "Birth date", "Birth date");
text!(PEOPLE_COL_NEXT, "Next birthday", "Next birthday");
text!(PEOPLE_COL_GROUP, "Group", "Group");
text!(PEOPLE_COL_AGE, "Age", "Age");
text!(PEOPLE_TODAY, "today", "today");
text!(PEOPLE_CHILD, "Child", "Child");
text!(PEOPLE_YOUTH, "Youth", "Youth");
text!(PEOPLE_ADULT, "Adult", "Adult");
text!(PEOPLE_USED_BY, "Used by", "Used by");
text!(PEOPLE_USED_BY_HINT, "The birthday card reads this list, so no name is typed on a slide.", "The birthday card reads this list, so no name is typed on a slide.");
text!(PEOPLE_OPEN_CARD, "Open the card", "Open the card");
text!(PEOPLE_IMPORT_LIST, "Import a list", "Import a list");
text!(PEOPLE_IMPORT_HINT, "From a Word, PowerPoint, Excel or csv file. A next step matches its columns.", "From a Word, PowerPoint, Excel or csv file. A next step matches its columns.");
text!(PEOPLE_DROP, "Choose a file or drop it here", "Choose a file or drop it here");
text!(PEOPLE_EMPTY, "No members yet", "No members yet");
text!(PEOPLE_EMPTY_HINT, "Add a person, or bring in the church's list.", "Add a person, or bring in the church's list.");
text!(PEOPLE_NONE, "Nobody matches", "Nobody matches");
text!(PEOPLE_NONE_HINT, "Change the month or the name.", "Change the month or the name.");
text!(PEOPLE_DAY, "Day", "Day");
text!(PEOPLE_MONTH, "Month", "Month");
text!(PEOPLE_YEAR, "Year", "Year");
text!(PEOPLE_YEAR_UNKNOWN, "Not known", "Not known");
text!(PEOPLE_COL_IGNORE, "Ignore", "Ignore");
text!(PEOPLE_COLUMNS_HINT, "Choose what each column holds.", "Choose what each column holds.");
text!(PEOPLE_DATE_ORDER, "The date 3/5 in this file is", "The date 3/5 in this file is");
text!(PEOPLE_FIRST_ROW, "First row is a heading", "First row is a heading");
text!(PEOPLE_REPLACE, "Replace the list", "Replace the list");
text!(PEOPLE_ADD_TO, "Add to the list", "Add to the list");
text!(PEOPLE_READ_AS_IS, "The tables of this file are read as they are.", "The tables of this file are read as they are.");
text!(CMD_PEOPLE_DETAIL, "The members, their birthdays and ages", "The members, their birthdays and ages");
text!(CMD_ADD_PERSON_DETAIL, "A member and their birth date", "A member and their birth date");

/// The count under the Members title.
pub fn people_listed(count: usize) -> String {
    if let Some(text) = say("people_listed", None, Some(count), &[]) {
        return text;
    }
    match count {
        1 => "1 person".to_string(),
        _ => format!("{count} people"),
    }
}

/// The line under the table: how many of the list its filters show.
pub fn people_showing(shown: usize, total: usize) -> String {
    if let Some(text) = say("people_showing", None, None, &[("shown", text_arg(shown)), ("total", text_arg(total))]) {
        return text;
    }
    format!("Showing {shown} of {total}")
}

/// When the next birthday comes, in the table: "tomorrow", "in 5 days".
pub fn people_in_days(days: u32) -> String {
    // Tomorrow is a case, not a plural form: Indonesian and others have no "one" form.
    if let Some(text) = say("people_in_days", Some(if days == 1 { "tomorrow" } else { "later" }), None, &[("count", text_arg(days))]) {
        return text;
    }
    match days {
        1 => "tomorrow".to_string(),
        _ => format!("in {days} days"),
    }
}

/// What the import dialog found with the columns as they are set.
pub fn people_found(count: usize, skipped: usize) -> String {
    if let Some(text) = say("people_found", Some(if skipped == 0 { "none_skipped" } else { "some_skipped" }), if skipped == 0 { Some(count) } else { None }, &[("count", text_arg(count)), ("skipped", text_arg(skipped))]) {
        return text;
    }
    let found = if count == 1 { "1 person found".to_string() } else { format!("{count} people found") };
    match skipped {
        0 => found,
        1 => format!("{found}, 1 row skipped"),
        _ => format!("{found}, {skipped} rows skipped"),
    }
}

/// The toast after a person was deleted.
pub fn person_deleted(name: &str) -> String {
    if let Some(text) = say("person_deleted", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Deleted {name}")
}

// ---- The Offerings window (OVGIVING1)

text!(GIVING_COL_DATE, "Date", "Date");
text!(GIVING_COL_GIVER, "Giver", "Giver");
text!(GIVING_COL_FUND, "Fund", "Fund");
text!(GIVING_COL_METHOD, "Method", "Method");
text!(GIVING_COL_AMOUNT, "Amount", "Amount");
text!(GIVING_DATES, "Dates", "Dates");
text!(GIVING_ALL_DATES, "All dates", "All dates");
text!(GIVING_THIS_MONTH, "This month", "This month");
text!(GIVING_ALL_FUNDS, "All funds", "All funds");
text!(GIVING_ALL_METHODS, "All", "All");
text!(GIVING_CASH, "Cash", "Cash");
text!(GIVING_TRANSFER, "Transfer", "Transfer");
text!(GIVING_PLATE, "Collection plate", "Collection plate");
text!(GIVING_TOTAL, "Total", "Total");
text!(GIVING_ADD, "Add gift", "Add gift");
text!(GIVING_EDIT, "Edit gift", "Edit gift");
text!(GIVING_EMPTY, "No gifts yet", "No gifts yet");
text!(GIVING_EMPTY_HINT, "Add the first gift.", "Add the first gift.");
text!(GIVING_NONE, "No gift matches", "No gift matches");
text!(GIVING_NONE_HINT, "Change the dates, the fund or the method.", "Change the dates, the fund or the method.");
text!(GIVING_SUMS_HINT, "The total adds itself from the rows. Press an amount to change it.", "The total adds itself from the rows. Press an amount to change it.");
text!(GIVING_USED_BY, "Used by", "Used by");
text!(GIVING_USED_BY_HINT, "The offering card reads this table, so no figure is typed on a slide.", "The offering card reads this table, so no figure is typed on a slide.");
text!(GIVING_BY_FUND, "By fund", "By fund");
text!(GIVING_OPEN_CARD, "Open the card", "Open the card");
text!(GIVING_ACCOUNT, "Transfer account", "Transfer account");
text!(GIVING_ACCOUNT_HINT, "The transfer card reads this account, so the number is never typed twice.", "The transfer card reads this account, so the number is never typed twice.");
text!(GIVING_ACCOUNT_NONE, "No account written yet", "No account written yet");
text!(GIVING_ACCOUNT_EDIT, "Edit account", "Edit account");
text!(GIVING_BANK, "Bank", "Bank");
text!(GIVING_NUMBER, "Account number", "Account number");
text!(GIVING_HOLDER, "Account holder", "Account holder");
text!(GIVING_NOTE, "Note", "Note");
text!(SAVE_FAILED, "That was not saved. The disk may be full", "That was not saved. The disk may be full");
text!(GIVING_CURRENCY, "Currency", "Currency");
text!(GIVING_FUNDS, "Funds", "Funds");
text!(GIVING_FUND_NAME, "Fund name", "Fund name");
text!(GIVING_FUND_COLOUR, "Fund colour", "Fund colour");
text!(GIVING_ADD_FUND, "Add fund", "Add fund");
text!(GIVING_DELETE_FUND, "Delete fund", "Delete fund");
text!(GIVING_NEW_FUND, "New fund", "New fund");
text!(GIVING_GENERAL_FUND, "General offering", "General offering");
text!(CMD_GIVING_DETAIL, "The offerings, gift by gift, and their totals", "The offerings, gift by gift, and their totals");
text!(CMD_ADD_GIFT_DETAIL, "A gift, its date, giver, fund and amount", "A gift, its date, giver, fund and amount");

// ---- The fixed words an announcement slide writes (SLIDEWORDS1) ----
text!(SLIDE_CHURCH_NEWS, "Church news", "Church news");
text!(SLIDE_LOCAL_TIME, "All times are local", "All times are local");
text!(SLIDE_SPECIAL, "Special", "Special");
text!(SLIDE_TOTAL_GIFTS, "Total given", "Total given");
text!(SLIDE_CHURCH_ACCOUNT, "Church account", "Church account");
text!(SLIDE_HOLDER, "in the name of", "in the name of");
text!(SLIDE_SCAN, "Scan to give", "Scan to give");
text!(SLIDE_STICKER, "Info", "Info");
text!(SLIDE_COL_DATE, "Date", "Date");
text!(SLIDE_COL_NAME, "Name", "Name");
text!(SLIDE_COL_NO, "No.", "No.");
text!(SLIDE_COL_FUND, "Fund", "Fund");
text!(SLIDE_COL_SHARE, "Share", "Share");
text!(SLIDE_COL_SUM, "Amount", "Amount");

/// The language's own pattern for a date, its marks left in for the slide to fill.
fn date_pattern(key: &str, english: &str) -> String {
    say(key, None, None, &[("day", text_arg("{day}")), ("month", text_arg("{month}")), ("year", text_arg("{year}"))]).unwrap_or_else(|| english.to_string())
}

/// The words the announcement styles write on the screen, in the window's language.
pub fn notice_words() -> artosia_core::deck::NoticeWords {
    let owned = |words: &[&str]| words.iter().map(|word| word.to_string()).collect::<Vec<_>>();
    // The window lists weekdays Monday first; a slide counts them from Sunday.
    let monday_first = WEEKDAYS();
    let weekdays = std::iter::once(monday_first[6]).chain(monday_first[..6].iter().copied()).map(str::to_string).collect();
    artosia_core::deck::NoticeWords {
        months: owned(MONTHS()),
        weekdays,
        months_short: (1..=12).map(|month| month_short(month).to_string()).collect(),
        weekdays_short: (0..7).map(|weekday| weekday_short(weekday).to_string()).collect(),
        day_month: date_pattern("day_month", "{day} {month}"),
        date_long: date_pattern("date_long", "{day} {month} {year}"),
        kinds: owned(&[TPL_SCHEDULE(), TPL_BIRTHDAYS(), TPL_OFFERINGS(), CMD_ANNOUNCEMENTS(), TPL_PASSAGE()]),
        church_news: SLIDE_CHURCH_NEWS().into(),
        local_time: SLIDE_LOCAL_TIME().into(),
        special: SLIDE_SPECIAL().into(),
        total: GIVING_TOTAL().into(),
        total_gifts: SLIDE_TOTAL_GIFTS().into(),
        account: SLIDE_CHURCH_ACCOUNT().into(),
        holder: SLIDE_HOLDER().into(),
        scan: SLIDE_SCAN().into(),
        sticker: SLIDE_STICKER().into(),
        col_date: SLIDE_COL_DATE().into(),
        col_name: SLIDE_COL_NAME().into(),
        col_no: SLIDE_COL_NO().into(),
        col_fund: SLIDE_COL_FUND().into(),
        col_share: SLIDE_COL_SHARE().into(),
        col_sum: SLIDE_COL_SUM().into(),
    }
}

// ---- Announcement templates (OVTEMPL1) ----
text!(TPL_SCHEDULE, "Service schedule", "Service schedule");
text!(TPL_BIRTHDAYS, "Birthdays", "Birthdays");
text!(TPL_OFFERINGS, "Offering", "Offering");
text!(TPL_TRANSFER, "Offering transfer", "Offering transfer");
text!(TPL_PASSAGE, "Verse of the week", "Verse of the week");
text!(TPL_PLAIN, "Plain text", "Plain text");
text!(TPL_READS_CALENDAR, "Reads the calendar", "Reads the calendar");
text!(TPL_READS_MEMBERS, "Reads the members", "Reads the members");
text!(TPL_READS_OFFERINGS, "Reads the offerings", "Reads the offerings");
text!(TPL_READS_BIBLE, "Reads the Bible", "Reads the Bible");
text!(TPL_READS_NOTHING, "Holds the words you type", "Holds the words you type");
text!(TPL_STYLE, "Style", "Style");
text!(STYLE_HAIRLINE, "Hairline", "Hairline");
text!(STYLE_LEDGER, "Ledger", "Ledger");
text!(STYLE_BAND, "Band", "Band");
text!(STYLE_GREIGE, "Editorial", "Editorial");
text!(STYLE_PILL, "Pill poster", "Pill poster");
text!(STYLE_NEON, "Neon night", "Neon night");
text!(STYLE_SPLIT, "Split panel", "Split panel");
text!(STYLE_SIMPLE, "Simple", "Simple");
text!(STYLE_SIMPLE_DARK, "Simple dark", "Simple dark");
text!(STYLE_SWISS_NUMERALS, "Swiss numerals", "Swiss numerals");
text!(STYLE_SERIF_ITALIC, "Serif italic", "Serif italic");
text!(STYLE_CIVIC_BOARD, "Civic board", "Civic board");
text!(STYLE_QUIET_TINT, "Quiet tint", "Quiet tint");
text!(STYLE_WARM, "Warm", "Warm");
text!(STYLE_MAGAZINE, "Magazine", "Magazine");
text!(STYLE_LITURGY, "Liturgy", "Liturgy");
text!(STYLE_BLOCK, "Block", "Block");
text!(STYLE_GLASS, "Glass", "Glass");
text!(STYLE_FIGURES, "Figures", "Figures");
text!(STYLE_DIAGONAL, "Diagonal", "Diagonal");
text!(STYLE_GLOW, "Soft light", "Soft light");
text!(NOTICE_CALENDARS, "Calendars used", "Calendars used");
text!(NOTICE_KIND, "What it shows", "What it shows");
text!(NOTICE_WINDOW, "Show", "Show");
text!(NOTICE_WEEK, "This week", "This week");
text!(NOTICE_MONTH, "This month", "This month");
text!(NOTICE_NEXT_WEEK, "Next week", "Next week");
text!(NOTICE_NEXT_MONTH, "Next month", "Next month");
text!(NOTICE_WEEKLY, "Weekly", "Weekly");
text!(NOTICE_MONTHLY, "Monthly", "Monthly");
text!(NOTICE_QUARTERLY, "Quarterly", "Quarterly");
text!(NOTICE_CUSTOM, "Custom", "Custom");
text!(NOTICE_FROM, "From", "From");
text!(NOTICE_TO, "To", "To");
text!(NOTICE_HIGHLIGHT, "Highlight", "Highlight");
text!(NOTICE_HL_NONE, "None", "None");
text!(NOTICE_HL_PAST, "Past week", "Past week");
text!(NOTICE_HL_COMING, "Coming week", "Coming week");
text!(NOTICE_HL_TODAY, "Today", "Today");
text!(NOTICE_CUT, "Cut to fit: a highlight stays inside the days shown, and a range stops at a year", "Cut to fit: a highlight stays inside the days shown, and a range stops at a year");
text!(SETTINGS_WEEK_START, "Week starts on", "Week starts on");
text!(NOTICE_TITLE_COLOUR, "Title colour", "Title colour");
text!(NOTICE_READ_ACCOUNT, "Read from the transfer account", "Read from the transfer account");
text!(NOTICE_READ_BIBLE, "Read from the Bible", "Read from the Bible");
text!(NOTICE_EMPTY_CALENDAR, "No events in this window. Add some in the calendar.", "No events in this window. Add some in the calendar.");
text!(NOTICE_EMPTY_MEMBERS, "Nobody has a birthday in this window.", "Nobody has a birthday in this window.");
text!(TPL_APPLY, "Apply style to", "Apply style to");
text!(TPL_APPLY_ALL, "Every announcement", "Every announcement");
text!(TPL_APPLY_PLAN, "This plan", "This plan");
text!(TPL_APPLIED_PLAN, "Style applied to this plan", "Style applied to this plan");
// NOTICEEDIT1: editing a card on its slide.
text!(EDIT_ROLE_BODY, "Body", "Body");
text!(EDIT_FIT, "Fit", "Fit");
text!(EDIT_SIZE, "Size", "Size");
text!(EDIT_REDO, "Redo", "Redo");
text!(EDIT_BOLD, "Bold", "Bold");
text!(EDIT_ITALIC, "Italic", "Italic");
text!(EDIT_ALIGN_LEFT, "Align left", "Align left");
text!(EDIT_ALIGN_CENTRE, "Align centre", "Align centre");
text!(EDIT_ALIGN_RIGHT, "Align right", "Align right");
text!(EDIT_SHRUNK, "Shrunk to fit", "Shrunk to fit");
text!(EDIT_SMALLEST, "Smallest size", "Smallest size");
text!(EDIT_NO_FIT_LONG, "Does not fit at the smallest size", "Does not fit at the smallest size");
text!(EDIT_CONTINUE, "Continue on a second slide", "Continue on a second slide");
text!(EDIT_NEXT_STARTS, "Next slide starts here", "Next slide starts here");
text!(EDIT_ADDS_SLIDE, "Adds a slide after this one", "Adds a slide after this one");
text!(EDIT_OPEN_CALENDAR, "Open Calendar", "Open Calendar");
text!(EDIT_OPEN_MEMBERS, "Open Members", "Open Members");
text!(EDIT_OPEN_OFFERINGS, "Open Offerings", "Open Offerings");
text!(EDIT_READ_CAL, "Read from the calendar", "Read from the calendar");
text!(EDIT_READ_MEMBERS, "Read from the members", "Read from the members");
text!(EDIT_READ_OFFERINGS, "Read from the offerings", "Read from the offerings");
text!(EDIT_PART_ROWS, "Schedule rows", "Schedule rows");
text!(EDIT_PART_NAMES, "Birthday names", "Birthday names");
text!(EDIT_PART_FUNDS, "Offering rows", "Offering rows");
text!(EDIT_PART_ACCOUNT, "The account", "The account");
text!(EDIT_PART_VERSE, "The verses", "The verses");
text!(EDIT_CARD_SETTINGS, "Card settings", "Card settings");
text!(NOTICE_CONTINUED, "Added a second slide", "Added a second slide");
text!(NOTICE_CONTINUE_FAILED, "Could not add the second slide", "Could not add the second slide");

/// What a schedule card reads, as a line at the top of its slide.
pub fn read_calendar(count: usize) -> String {
    if let Some(text) = say("read_calendar", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "Read from the calendar, no events".to_string(),
        1 => "Read from the calendar, 1 event".to_string(),
        _ => format!("Read from the calendar, {count} events"),
    }
}

/// What a birthday card reads.
pub fn read_members(count: usize) -> String {
    if let Some(text) = say("read_members", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "Read from the members, nobody".to_string(),
        1 => "Read from the members, 1 name".to_string(),
        _ => format!("Read from the members, {count} names"),
    }
}

/// What a birthday card reads when some of the names stand out.
pub fn read_members_marked(count: usize, marked: usize) -> String {
    if let Some(text) = say("read_members_marked", None, Some(count), &[("marked", text_arg(marked))]) {
        return text;
    }
    match count {
        1 => format!("Read from the members, 1 name, {marked} highlighted"),
        _ => format!("Read from the members, {count} names, {marked} highlighted"),
    }
}

/// What an offering card reads: the gifts of the newest date.
pub fn read_gifts(count: usize) -> String {
    if let Some(text) = say("read_gifts", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "Read from the offerings, no gifts".to_string(),
        1 => "Read from the offerings, 1 gift".to_string(),
        _ => format!("Read from the offerings, {count} gifts"),
    }
}

/// The toast after a style is applied to the announcements.
pub fn style_applied(count: usize) -> String {
    if let Some(text) = say("style_applied", None, Some(count), &[]) {
        return text;
    }
    match count {
        0 => "No announcement to change".to_string(),
        1 => "Style applied to 1 announcement".to_string(),
        _ => format!("Style applied to {count} announcements"),
    }
}

/// The name of a colourway swatch of a style, by its place in the row.
pub fn tpl_colourway(n: usize) -> String {
    if let Some(text) = say("tpl_colourway", None, Some(n), &[("n", text_arg(n))]) {
        return text;
    }
    format!("Colours {n}")
}

/// The noun under the figure that counts the gifts the table lists.
pub fn giving_count(count: usize) -> String {
    if let Some(text) = say("giving_count", None, Some(count), &[]) {
        return text;
    }
    match count {
        1 => "gift".to_string(),
        _ => "gifts".to_string(),
    }
}

/// The day of the newest gift, beside the title.
pub fn giving_latest(date: &str) -> String {
    if let Some(text) = say("giving_latest", None, None, &[("date", text_arg(date))]) {
        return text;
    }
    format!("Latest service: {date}")
}

/// The range of days the date filter shows.
pub fn giving_range(from: &str, to: &str) -> String {
    if let Some(text) = say("giving_range", None, None, &[("from", text_arg(from)), ("to", text_arg(to))]) {
        return text;
    }
    format!("{from} - {to}")
}

/// The toast after a gift's amount was changed where it stands.
pub fn gift_changed(before: &str, after: &str) -> String {
    if let Some(text) = say("gift_changed", None, None, &[("before", text_arg(before)), ("after", text_arg(after))]) {
        return text;
    }
    format!("Changed {before} to {after}")
}

/// The toast after a gift was deleted.
pub fn gift_deleted(amount: &str) -> String {
    if let Some(text) = say("gift_deleted", None, None, &[("amount", text_arg(amount))]) {
        return text;
    }
    format!("Deleted the gift of {amount}")
}

/// The toast after a fund was deleted with its gifts.
pub fn fund_deleted(name: &str) -> String {
    if let Some(text) = say("fund_deleted", None, None, &[("name", text_arg(name))]) {
        return text;
    }
    format!("Deleted {name} and its gifts")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counted_nouns_have_a_singular() {
        assert_eq!(slides(1), "1 slide");
        assert_eq!(slides(8), "8 slides");
        assert_eq!(phones(0), "No phone connected");
        assert_eq!(import_done(1, 1), "Added 1 song and 1 Bible");
        assert_eq!(import_summary(0, 0, 0), "Everything in that folder is already here");
        assert_eq!(import_summary(3, 1, 0), "Added 3 and updated 1 song");
        assert_eq!(import_summary(0, 12, 2), "Updated 12 songs. Kept 2 songs you edited here");
        assert_eq!(import_summary(0, 0, 1), "Kept 1 song you edited here");
    }

    /// The house rules for words on screen: no dash or dot used as punctuation.
    #[test]
    fn no_dash_or_middot_in_any_string() {
        let source = include_str!("strings.rs");
        let (code, _) = source.split_once("#[cfg(test)]").unwrap_or((source, ""));
        for banned in ['\u{2014}', '\u{2013}', '\u{b7}'] {
            assert!(!code.contains(banned), "found {banned:?}");
        }
    }

    /// Spellings Indonesian readers catch at once. Each is a known-wrong form: the right one
    /// is beside it. A space after the prefix di- makes a verb read as a place.
    #[test]
    fn indonesian_keeps_its_own_spelling() {
        let source = include_str!("strings.rs");
        let (code, _) = source.split_once("#[cfg(test)]").unwrap_or((source, ""));
        let lower = code.to_lowercase();
        let wrong = [
            ("resiko", "risiko"),
            ("aktifitas", "aktivitas"),
            ("silahkan", "silakan"),
            ("merubah", "mengubah"),
            ("ijin", "izin"),
            ("di tampilkan", "ditampilkan"),
            ("di simpan", "disimpan"),
            ("di hapus", "dihapus"),
            ("di tambahkan", "ditambahkan"),
            ("dilayar", "di layar"),
            ("diatas", "di atas"),
            ("dibawah", "di bawah"),
            ("kedalam", "ke dalam"),
            ("proyektor", "layar"),
            ("al kitab", "Alkitab"),
            ("jema'at", "jemaat"),
            ("praktek", "praktik"),
            (" anda ", "no honorific"),
        ];
        for (bad, good) in wrong {
            assert!(!lower.contains(bad), "found {bad:?}; write {good:?}");
        }
    }

    /// The Indonesian in this file is the Indonesian that was reviewed (`docs/i18n/id.json`).
    /// A line changed here and not there, or there and not here, fails.
    /// The Indonesian table against the briefs it was written from: every brief has a text,
    /// no text is longer than its brief allows, and a variable the brief names is in the text.
    #[test]
    fn the_indonesian_table_answers_every_brief() {
        let table: serde_json::Value = serde_json::from_str(include_str!("../../../docs/i18n/id.json")).unwrap_or_default();
        let briefs: serde_json::Value = serde_json::from_str(include_str!("../../../docs/i18n/brief.json")).unwrap_or_default();
        let mut checked = 0;
        for brief in briefs.as_array().into_iter().flatten() {
            let key = brief["key"].as_str().unwrap_or_default();
            let entry = &table[key]["text"];
            assert!(!entry.is_null(), "{key} has a brief and no Indonesian text");
            // A text is one string, or one string per case or per plural form.
            let texts: Vec<&str> = match entry {
                serde_json::Value::String(text) => vec![text.as_str()],
                serde_json::Value::Object(forms) => forms
                    .values()
                    .flat_map(|form| match form {
                        serde_json::Value::String(text) => vec![text.as_str()],
                        serde_json::Value::Object(inner) => inner.values().filter_map(|text| text.as_str()).collect(),
                        _ => Vec::new(),
                    })
                    .collect(),
                _ => Vec::new(),
            };
            assert!(!texts.is_empty(), "{key} has no Indonesian text to read");
            let budget = brief["budget"].as_u64().unwrap_or(u64::MAX) as usize;
            for text in &texts {
                // A text of several lines is measured by its longest line.
                // A text that carries a variable is as long as what fills it; the writer's own
                // check measured those with the brief's examples.
                let longest = text.lines().map(|line| line.chars().count()).max().unwrap_or(0);
                assert!(text.contains('{') || longest <= budget.max(1), "{key} is {longest} characters and its brief allows {budget}");
                assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}') && !text.contains('\u{b7}') && !text.contains('!'), "{key} carries a mark the interface never uses");
            }
            checked += 1;
        }
        assert!(checked > 500, "only {checked} briefs were checked");
    }

    /// Each row of the keys sheet is described by the brief written for those very keys. A
    /// brief names its keys in words, and a row that moved in the code without its brief put
    /// "take it out of the plan" beside Ctrl M (2026-11-11).
    #[test]
    fn every_key_row_has_the_brief_of_its_own_keys() {
        let briefs: serde_json::Value = serde_json::from_str(include_str!("../../../docs/i18n/brief.json")).unwrap_or_default();
        let screen_of = |key: &str| briefs.as_array().into_iter().flatten().find(|brief| brief["key"] == key).and_then(|brief| brief["screen"].as_str()).unwrap_or_default().to_string();
        let groups: [(&str, &[(&str, &str)]); 4] = [("KEYS_SHOWING_ROWS", &KEYS_SHOWING_ROWS_EN), ("KEYS_FINDING_ROWS", &KEYS_FINDING_ROWS_EN), ("KEYS_PLAN_ROWS", &KEYS_PLAN_ROWS_EN), ("KEYS_EDITING_ROWS", &KEYS_EDITING_ROWS_EN)];
        for (name, rows) in groups {
            for (at, (keys, _)) in rows.iter().enumerate() {
                let screen = screen_of(&format!("{name}[{at}].1"));
                let said = screen.rsplit("The keys at the left are:").next().unwrap_or_default();
                let named = keys.split(' ').filter(|token| token.len() > 1 && token.starts_with(char::is_uppercase) && !matches!(*token, "Up" | "Down" | "Left" | "Right" | "Space"));
                for token in named {
                    assert!(said.contains(token), "{name}[{at}] is drawn with {keys} and its brief describes: {said}");
                }
            }
        }
    }

    #[test]
    fn both_languages_answer() {
        set_indonesian(false);
        assert_eq!((BTN_SAVE(), slides(2), section_label(artosia_core::song::Tag::new(artosia_core::song::SectionKind::Chorus, 1))), ("Save", "2 slides".to_string(), "Chorus".to_string()));
        // Indonesian says what its table says, for a word, a counted noun and a section's name.
        let table: serde_json::Value = serde_json::from_str(include_str!("../../../docs/i18n/id.json")).unwrap_or_default();
        let of = |key: &str| table[key]["text"].as_str().unwrap_or_default().to_string();
        set_indonesian(true);
        assert_eq!(BTN_SAVE(), of("BTN_SAVE"));
        assert_eq!(slides(2), of("slides").replace("{count}", "2"));
        assert_eq!(section_label(artosia_core::song::Tag::new(artosia_core::song::SectionKind::Chorus, 1)), of("section.chorus"));
        assert_ne!(BTN_SAVE(), "Save");
        set_indonesian(false);
    }
}
