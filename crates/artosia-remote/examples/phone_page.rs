//! Writes the page for phones that are not on the church's Wi-Fi, with its fonts, into `docs`, which GitHub
//! Pages serves from main: `cargo run -p artosia-remote --example phone_page`. A folder and relays may be
//! named for a test: `--example page -- <folder> [relay...]`.

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(args.next().unwrap_or_else(|| "docs".into()));
    let named: Vec<String> = args.collect();
    let relays: Vec<&str> = if named.is_empty() { artosia_remote::RELAYS.to_vec() } else { named.iter().map(String::as_str).collect() };
    std::fs::create_dir_all(folder.join("phone"))?;
    std::fs::write(folder.join("index.html"), artosia_remote::relay_page(&relays).replace("\r\n", "\n"))?;
    std::fs::write(folder.join("phone/font-500.ttf"), artosia_remote::FONT_WORDS)?;
    std::fs::write(folder.join("phone/font-700.ttf"), artosia_remote::FONT_STRONG)?;
    println!("the phone page is in {}", folder.display());
    Ok(())
}
