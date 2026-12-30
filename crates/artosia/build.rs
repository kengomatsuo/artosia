//! Puts Artosia's mark on the program file, so Explorer and a desktop shortcut show it.
//! The window and the taskbar get theirs at run time (`rune::set_app_icon` in `main`).

fn main() {
    guide_clips();
    println!("cargo:rerun-if-changed=../../assets/brand/artosia.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("../../assets/brand/artosia.ico");
    // A machine without the Windows SDK's resource compiler still builds, with a plain icon.
    if let Err(error) = resource.compile() {
        println!("cargo:warning=the program file has no icon: {error}");
    }
}

/// Every clip of the guide as a match on its language and step, so a clip that is recorded is a clip that
/// ships, with where its pointer and its view go, and no list has to be kept by hand (`tools/record-guide.py`).
fn guide_clips() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/guide");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut arms = String::new();
    let listed = |path: &std::path::Path| {
        let mut found: Vec<_> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        found.sort();
        found
    };
    for language in listed(&folder) {
        println!("cargo:rerun-if-changed={}", language.display());
        for clip in listed(&language).iter().filter(|clip| clip.extension().is_some_and(|kind| kind == "webp")) {
            let name = |path: &std::path::Path| path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            arms.push_str(&format!("        ({:?}, {:?}) => (include_bytes!({:?}), include_str!({:?})),\n", name(&language), name(clip), clip.display().to_string(), clip.with_extension("json").display().to_string()));
        }
    }
    let code = format!("pub fn bytes(language: &str, step: &str) -> Option<(&'static [u8], &'static str)> {{\n    Some(match (language, step) {{\n{arms}        _ => return None,\n    }})\n}}\n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("guide_clips.rs");
    if let Err(error) = std::fs::write(out, code) {
        println!("cargo:warning=the guide has no clips: {error}");
    }
}
