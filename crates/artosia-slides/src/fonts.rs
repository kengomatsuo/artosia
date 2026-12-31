//! The font families a look can name.
//!
//! Rune draws a family by name (`Family::Named`): a registered or installed one loads the first
//! time text asks for it, and a name this computer lacks draws in the sans font, so a look
//! saved on another PC still shows its words. Rune has no call that lists the installed
//! families, so the list comes from fontique, the library Rune itself reads the system with.

use std::sync::{Mutex, OnceLock};

use rune::Family;

/// Rune wants the name as a `&'static str`. Each distinct name a look has used is kept once.
fn interned(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(kept) = names.iter().find(|kept| **kept == name) {
        return kept;
    }
    let kept: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.push(kept);
    kept
}

/// The family a look's font name stands for: Artosia's own font (Inter) for an empty name.
pub fn family(name: &str) -> Family {
    let name = name.trim();
    if name.is_empty() { Family::Sans } else { Family::Named(interned(name)) }
}

/// A writing that shares the Han characters and draws many of them its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Han {
    Japanese,
    Korean,
    Simplified,
    Traditional,
}

/// Characters of everyday Traditional Chinese that Simplified Chinese and Japanese write otherwise.
const TRADITIONAL_ONLY: &str = "們這說麼沒還對從讓應聽與靈榮權錢賣歡樂關處將歸會國來讀寫";

impl Han {
    /// The writing of `text`: what its language code says, else what its letters give away. None for
    /// text with no Han characters, and for one nobody can tell, which the window's language draws.
    pub fn of(code: &str, text: &str) -> Option<Han> {
        let is = |low: char, high: char| text.chars().any(|c| (low..=high).contains(&c));
        if !is('\u{3400}', '\u{9fff}') && !is('\u{f900}', '\u{faff}') {
            return None;
        }
        let code = code.trim().to_ascii_lowercase().replace('_', "-");
        let mut parts = code.split('-');
        match parts.next().unwrap_or("") {
            "ja" => return Some(Han::Japanese),
            "ko" => return Some(Han::Korean),
            "zh" => match parts.find_map(|part| match part {
                "hant" | "tw" | "hk" | "mo" => Some(Han::Traditional),
                "hans" | "cn" | "sg" => Some(Han::Simplified),
                _ => None,
            }) {
                Some(han) => return Some(han),
                None => return Some(if text.chars().any(|c| TRADITIONAL_ONLY.contains(c)) { Han::Traditional } else { Han::Simplified }),
            },
            _ => {}
        }
        if is('\u{3041}', '\u{30ff}') {
            Some(Han::Japanese)
        } else if is('\u{ac00}', '\u{d7a3}') {
            Some(Han::Korean)
        } else {
            text.chars().any(|c| TRADITIONAL_ONLY.contains(c)).then_some(Han::Traditional)
        }
    }

    /// The families that draw it, on Windows, macOS and Linux.
    fn families(self) -> &'static str {
        match self {
            Han::Japanese => "\"Yu Gothic\", \"Hiragino Sans\", \"Noto Sans CJK JP\", \"Noto Sans JP\"",
            Han::Korean => "\"Malgun Gothic\", \"Apple SD Gothic Neo\", \"Noto Sans CJK KR\", \"Noto Sans KR\"",
            Han::Simplified => "\"Microsoft YaHei\", \"PingFang SC\", \"Noto Sans CJK SC\", \"Noto Sans SC\"",
            Han::Traditional => "\"Microsoft JhengHei\", \"PingFang TC\", \"Noto Sans CJK TC\", \"Noto Sans TC\"",
        }
    }
}

/// A family with the one that draws `han` behind it. Rune's language is one for the whole program
/// (`rune::text::set_language`), and a slide may hold Japanese over Chinese.
pub fn with_han(family: Family, han: Option<Han>) -> Family {
    let Some(han) = han else { return family };
    match family {
        Family::Sans => Family::Named(interned(&format!("Inter, {}", han.families()))),
        Family::Named(name) if !name.contains(',') => Family::Named(interned(&format!("\"{name}\", {}", han.families()))),
        other => other,
    }
}

/// Whether `text` holds Chinese, Japanese or Korean, which have no slanted letters.
pub fn cjk(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{3041}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}'))
}

/// The family that draws `text`, whose language is `code` (empty when nobody named it), in a look's font.
pub fn family_for(name: &str, code: &str, text: &str) -> Family {
    with_han(family(name), Han::of(code, text))
}

/// Every family installed on this computer, sorted, found once and kept. The first call asks
/// the system for its fonts, which takes a moment and some memory, so only the Look dialog's
/// font picker makes it.
pub fn installed() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut collection = fontique::Collection::new(fontique::CollectionOptions { shared: false, system_fonts: true });
        // A name starting with @ is a vertical-writing duplicate Windows lists beside its family.
        let mut names: Vec<String> = collection.family_names().filter(|name| !name.starts_with('@') && !name.trim().is_empty()).map(str::to_string).collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    })
}

/// Artosia's own font and the static cuts of the poster styles' open-licence families (`assets/warta/licences`), embedded
/// so a face costs memory only when a style draws with it; Rune takes fonts at start.
///
/// Inter leads them: a program that hands Rune any font of its own loses the Inter Rune brings, and
/// `Family::Sans` then draws in whatever the system falls back to (on Windows a symbol font with
/// one weight and no Vietnamese). Cut to Latin, Greek and Cyrillic; docs/third-party.md has how.
const FACES: &[(&str, &[u8])] = &[
    ("Inter-400.ttf", include_bytes!("../assets/warta/fonts/Inter-400.ttf")),
    ("Inter-500.ttf", include_bytes!("../assets/warta/fonts/Inter-500.ttf")),
    ("Inter-600.ttf", include_bytes!("../assets/warta/fonts/Inter-600.ttf")),
    ("Inter-700.ttf", include_bytes!("../assets/warta/fonts/Inter-700.ttf")),
    ("Archivo-800.ttf", include_bytes!("../assets/warta/fonts/Archivo-800.ttf")),
    ("Archivo-900.ttf", include_bytes!("../assets/warta/fonts/Archivo-900.ttf")),
    ("ArchivoCondensed-800.ttf", include_bytes!("../assets/warta/fonts/ArchivoCondensed-800.ttf")),
    ("ArchivoCondensed-900.ttf", include_bytes!("../assets/warta/fonts/ArchivoCondensed-900.ttf")),
    ("ArchivoSemiCondensed-400.ttf", include_bytes!("../assets/warta/fonts/ArchivoSemiCondensed-400.ttf")),
    ("ArchivoSemiCondensed-500.ttf", include_bytes!("../assets/warta/fonts/ArchivoSemiCondensed-500.ttf")),
    ("ArchivoSemiCondensed-600.ttf", include_bytes!("../assets/warta/fonts/ArchivoSemiCondensed-600.ttf")),
    ("ArchivoSemiCondensed-700.ttf", include_bytes!("../assets/warta/fonts/ArchivoSemiCondensed-700.ttf")),
    ("ArchivoSemiCondensed-800.ttf", include_bytes!("../assets/warta/fonts/ArchivoSemiCondensed-800.ttf")),
    ("BarlowSemiCondensed-500.ttf", include_bytes!("../assets/warta/fonts/BarlowSemiCondensed-500.ttf")),
    ("BarlowSemiCondensed-600.ttf", include_bytes!("../assets/warta/fonts/BarlowSemiCondensed-600.ttf")),
    ("BarlowSemiCondensed-700.ttf", include_bytes!("../assets/warta/fonts/BarlowSemiCondensed-700.ttf")),
    ("Cinzel-600.ttf", include_bytes!("../assets/warta/fonts/Cinzel-600.ttf")),
    ("Cinzel-700.ttf", include_bytes!("../assets/warta/fonts/Cinzel-700.ttf")),
    ("BigShouldersDisplay-900.ttf", include_bytes!("../assets/warta/fonts/BigShouldersDisplay-900.ttf")),
    ("BodoniModaDisplay-600.ttf", include_bytes!("../assets/warta/fonts/BodoniModaDisplay-600.ttf")),
    ("BodoniModaDisplay-600i.ttf", include_bytes!("../assets/warta/fonts/BodoniModaDisplay-600i.ttf")),
    ("BodoniModaText-500.ttf", include_bytes!("../assets/warta/fonts/BodoniModaText-500.ttf")),
    ("BodoniModaText-700.ttf", include_bytes!("../assets/warta/fonts/BodoniModaText-700.ttf")),
    ("Allura-400.ttf", include_bytes!("../assets/warta/fonts/Allura-400.ttf")),
    ("Jost-300.ttf", include_bytes!("../assets/warta/fonts/Jost-300.ttf")),
    ("Jost-500.ttf", include_bytes!("../assets/warta/fonts/Jost-500.ttf")),
    ("Jost-600.ttf", include_bytes!("../assets/warta/fonts/Jost-600.ttf")),
    ("Figtree-500.ttf", include_bytes!("../assets/warta/fonts/Figtree-500.ttf")),
    ("Figtree-700.ttf", include_bytes!("../assets/warta/fonts/Figtree-700.ttf")),
    ("Fraunces-400.ttf", include_bytes!("../assets/warta/fonts/Fraunces-400.ttf")),
    ("Fraunces-400i.ttf", include_bytes!("../assets/warta/fonts/Fraunces-400i.ttf")),
    ("Fraunces-600.ttf", include_bytes!("../assets/warta/fonts/Fraunces-600.ttf")),
    ("HankenGrotesk-300.ttf", include_bytes!("../assets/warta/fonts/HankenGrotesk-300.ttf")),
    ("HankenGrotesk-500.ttf", include_bytes!("../assets/warta/fonts/HankenGrotesk-500.ttf")),
    ("HankenGrotesk-700.ttf", include_bytes!("../assets/warta/fonts/HankenGrotesk-700.ttf")),
    ("IBMPlexSansCondensed-500.ttf", include_bytes!("../assets/warta/fonts/IBMPlexSansCondensed-500.ttf")),
    ("IBMPlexSansCondensed-600.ttf", include_bytes!("../assets/warta/fonts/IBMPlexSansCondensed-600.ttf")),
    ("IBMPlexSansCondensed-700.ttf", include_bytes!("../assets/warta/fonts/IBMPlexSansCondensed-700.ttf")),
    ("Unbounded-700.ttf", include_bytes!("../assets/warta/fonts/Unbounded-700.ttf")),
    ("Unbounded-800.ttf", include_bytes!("../assets/warta/fonts/Unbounded-800.ttf")),
    ("Montserrat-700.ttf", include_bytes!("../assets/warta/fonts/Montserrat-700.ttf")),
    ("Montserrat-800.ttf", include_bytes!("../assets/warta/fonts/Montserrat-800.ttf")),
    ("IBMPlexMono-500.ttf", include_bytes!("../assets/warta/fonts/IBMPlexMono-500.ttf")),
    ("IBMPlexMono-700.ttf", include_bytes!("../assets/warta/fonts/IBMPlexMono-700.ttf")),
    ("InstrumentSans-500.ttf", include_bytes!("../assets/warta/fonts/InstrumentSans-500.ttf")),
    ("InstrumentSans-600.ttf", include_bytes!("../assets/warta/fonts/InstrumentSans-600.ttf")),
    ("InstrumentSans-700.ttf", include_bytes!("../assets/warta/fonts/InstrumentSans-700.ttf")),
    ("InstrumentSansCondensed-500.ttf", include_bytes!("../assets/warta/fonts/InstrumentSansCondensed-500.ttf")),
    ("InstrumentSansCondensed-600.ttf", include_bytes!("../assets/warta/fonts/InstrumentSansCondensed-600.ttf")),
    ("PlusJakartaSans-600.ttf", include_bytes!("../assets/warta/fonts/PlusJakartaSans-600.ttf")),
    ("PlusJakartaSans-700.ttf", include_bytes!("../assets/warta/fonts/PlusJakartaSans-700.ttf")),
    ("PlusJakartaSans-800.ttf", include_bytes!("../assets/warta/fonts/PlusJakartaSans-800.ttf")),
    ("Sora-300.ttf", include_bytes!("../assets/warta/fonts/Sora-300.ttf")),
    ("Sora-600.ttf", include_bytes!("../assets/warta/fonts/Sora-600.ttf")),
    ("SourceSerif4Display-400.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Display-400.ttf")),
    ("SourceSerif4Display-400i.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Display-400i.ttf")),
    ("SourceSerif4Display-600.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Display-600.ttf")),
    ("SourceSerif4Oldstyle-400i.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Oldstyle-400i.ttf")),
    ("SourceSerif4Text-400.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Text-400.ttf")),
    ("SourceSerif4Text-400i.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Text-400i.ttf")),
    ("SourceSerif4Text-600.ttf", include_bytes!("../assets/warta/fonts/SourceSerif4Text-600.ttf")),
    ("LibreCaslonDisplay-400.ttf", include_bytes!("../assets/warta/fonts/LibreCaslonDisplay-400.ttf")),
    ("LibreCaslonText-400.ttf", include_bytes!("../assets/warta/fonts/LibreCaslonText-400.ttf")),
    ("LibreCaslonText-400i.ttf", include_bytes!("../assets/warta/fonts/LibreCaslonText-400i.ttf")),
    ("LibreCaslonText-700.ttf", include_bytes!("../assets/warta/fonts/LibreCaslonText-700.ttf")),
    ("SpaceGrotesk-500.ttf", include_bytes!("../assets/warta/fonts/SpaceGrotesk-500.ttf")),
    ("SpaceGrotesk-700.ttf", include_bytes!("../assets/warta/fonts/SpaceGrotesk-700.ttf")),
];

/// Every bundled face, for the app's font list.
pub fn bundled() -> &'static [&'static [u8]] {
    static ALL: OnceLock<Vec<&'static [u8]>> = OnceLock::new();
    ALL.get_or_init(|| FACES.iter().map(|(_, bytes)| *bytes).collect())
}

/// A bundled face by file name.
pub fn face_bytes(file: &str) -> Option<&'static [u8]> {
    FACES.iter().find(|(name, _)| *name == file).map(|(_, bytes)| *bytes)
}

/// The letters of Vietnamese that no other language here uses: a font without them would take each
/// one from another font.
pub fn vietnamese(c: char) -> bool {
    matches!(c, '\u{1a0}' | '\u{1a1}' | '\u{1af}' | '\u{1b0}' | '\u{1ea0}'..='\u{1ef9}')
}

/// Whether a bundled face holds the letters of Vietnamese.
pub fn holds_vietnamese(file: &str) -> bool {
    use read_fonts::{FontRef, TableProvider};
    let holds = |bytes| FontRef::new(bytes).ok().and_then(|font| font.cmap().ok()?.map_codepoint('\u{1edd}')).is_some();
    face_bytes(file).is_some_and(holds)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use rune::TextStyle;

    /// Measures from here on are taken with the fonts a program of Artosia's hands Rune.
    fn with_our_fonts() {
        let _ = rune::text::TextSystem::new(bundled(), ("Inter", "JetBrains Mono"));
    }

    #[test]
    fn artosia_s_own_font_has_its_weights_and_whole_vietnamese() {
        with_our_fonts();
        let wide = |family: Family, weight: f32, text: &str| rune::text::advance(text, TextStyle::new(100.0, weight).family(family));
        let words = "Ánh sáng đầu ngày trên đồi cỏ, những đường ướt đẫm sương";
        let weights = [400.0, 500.0, 600.0, 700.0].map(|weight| wide(Family::Sans, weight, words));
        assert!(weights.windows(2).all(|pair| pair[1] > pair[0] + 5.0), "each weight is a cut of its own: {weights:?}");
        assert_eq!(wide(Family::Sans, 700.0, words), wide(Family::Named("Inter"), 700.0, words));
        for file in ["Inter-400.ttf", "Inter-500.ttf", "Inter-600.ttf", "Inter-700.ttf"] {
            let font = read_fonts::FontRef::new(face_bytes(file).expect(file)).expect(file);
            use read_fonts::TableProvider;
            let map = font.cmap().expect(file);
            let missing: String = ('\u{1ea0}'..='\u{1ef9}').chain("ăâđêôơưĂÂĐÊÔƠƯáàảãạ…–“”’".chars()).filter(|c| map.map_codepoint(*c).is_none()).collect();
            assert_eq!(missing, "", "{file}");
        }
    }

    #[test]
    fn han_characters_are_drawn_by_the_language_they_are_in() {
        assert_eq!(Han::of("ja", "直す"), Some(Han::Japanese));
        assert_eq!(Han::of("zh-Hant", "直"), Some(Han::Traditional));
        assert_eq!(Han::of("zh_TW", "直"), Some(Han::Traditional));
        assert_eq!((Han::of("zh", "我們"), Han::of("zh", "我们")), (Some(Han::Traditional), Some(Han::Simplified)));
        // Nobody named the language: kana and Hangul give it away, and plain Han is left to the window.
        assert_eq!((Han::of("", "朝の光"), Han::of("", "아침 光"), Han::of("", "光")), (Some(Han::Japanese), Some(Han::Korean), None));
        assert_eq!(Han::of("ja", "Morning"), None, "no Han, no other font");
        assert_eq!(family_for("", "en", "Morning"), Family::Sans);
        let (ja, zh) = (family_for("", "ja", "直"), family_for("", "zh-Hans", "直"));
        assert!(ja != zh && matches!(ja, Family::Named(list) if list.starts_with("Inter, \"Yu Gothic\"")), "{ja:?} {zh:?}");
        assert!(matches!(family_for("Georgia", "ja", "直"), Family::Named(list) if list.starts_with("\"Georgia\", ")));
    }

    #[test]
    fn an_empty_name_is_rune_s_own_font_and_a_name_is_kept_once() {
        assert_eq!(family(""), Family::Sans);
        assert_eq!(family("  "), Family::Sans);
        let (Family::Named(a), Family::Named(b)) = (family("Some Family"), family("Some Family")) else { panic!("a name is a named family") };
        assert!(std::ptr::eq(a, b));
    }
}
