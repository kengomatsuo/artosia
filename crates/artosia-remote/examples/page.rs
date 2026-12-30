//! Writes the page the relay serves to phones that are not on the church's Wi-Fi, with its fonts:
//! `cargo run -p artosia-remote --example page -- relay/public`.

fn main() -> std::io::Result<()> {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "relay/public".into()));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("index.html"), artosia_remote::relay_page())?;
    std::fs::write(folder.join("font-500.ttf"), artosia_remote::FONT_WORDS)?;
    std::fs::write(folder.join("font-700.ttf"), artosia_remote::FONT_STRONG)?;
    // No other site may put the page in a frame, and it may talk to nobody but the relay.
    std::fs::write(folder.join("_headers"), "/*\n  Referrer-Policy: no-referrer\n  X-Content-Type-Options: nosniff\n  X-Frame-Options: DENY\n  Strict-Transport-Security: max-age=31536000\n")?;
    println!("the relay's page is in {}", folder.display());
    Ok(())
}
