//! `cargo run -p artosia-lyrics --example find -- <folder> <languages> "<query>" [--words N]`
//!
//! Reads the sources' titles into the folder (a minute or two the first time, then once a week)
//! and prints the matches: title, language, source, address and how many other copies there are.
//! `languages` are codes with commas, the window's first: `id,en`. With `--words N` it also reads
//! match N (1-based) and prints how many stanzas and lines it has, never the text.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, languages, query, rest @ ..] = args.as_slice() else {
        eprintln!("usage: find <folder> <languages> \"<query>\" [--words N]");
        std::process::exit(2);
    };
    let folder = std::path::Path::new(folder);
    let languages: Vec<String> = languages.split(',').map(str::to_string).collect();
    let mut index = None;
    let start = std::time::Instant::now();
    artosia_lyrics::read_titles(folder, &languages, &mut |reading| {
        eprintln!("{:>6.1?} new titles: {}, whole: {}, done: {}, problem: {:?}", start.elapsed(), reading.index.is_some(), reading.index.as_ref().is_some_and(|index| index.whole()), reading.done, reading.problem);
        index = reading.index.or(index.take());
    });
    let start = std::time::Instant::now();
    let found = artosia_lyrics::browse(query, index.as_ref(), &languages);
    println!("{} match(es) for {query:?} in {:?}", found.len(), start.elapsed());
    for (at, song) in found.iter().enumerate() {
        println!("{:>2}. {} [{}] | {} | {} | {} more", at + 1, song.title, song.lang, song.source, song.url, song.others.len());
    }
    let pick = rest.iter().position(|arg| arg == "--words").and_then(|at| rest.get(at + 1)).and_then(|number| number.parse::<usize>().ok());
    let Some(song) = pick.and_then(|number| found.get(number.checked_sub(1)?)) else { return };
    match artosia_lyrics::words(folder, song) {
        Ok(words) => {
            let lines: Vec<&str> = words.text.lines().filter(|line| !line.trim().is_empty()).collect();
            let named = lines.iter().filter(|line| line.starts_with('[')).count();
            println!("{:?} from {}: {} stanza(s), {} line(s), {named} named part(s)", words.title, words.source, words.text.split("\n\n").count(), lines.len() - named);
        }
        Err(why) => println!("error: {why:?}"),
    }
}
