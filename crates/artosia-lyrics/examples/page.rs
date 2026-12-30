//! `cargo run -p artosia-lyrics --example page -- <address>` reads one pasted page as the window
//! would and prints its title, source and counts only, never the words.

fn main() {
    let url = std::env::args().nth(1).unwrap_or_default();
    let read = artosia_lyrics::browse(&url, None, &[]).first().map(|found| artosia_lyrics::words(std::path::Path::new("."), found));
    match read {
        Some(Ok(song)) => {
            let stanzas = song.text.split("\n\n").count();
            let lines = song.text.lines().filter(|l| !l.trim().is_empty()).count();
            println!("title {:?}, source {}, {stanzas} stanzas, {lines} lines", song.title, song.source);
        }
        Some(Err(why)) => println!("error: {why:?}"),
        None => println!("usage: page <address>"),
    }
}
