//! Port of indic_transliteration's `detect.py` (`detect.detect` and
//! `likely_dravidian`).

use crate::Scheme;

/// A detected scheme.  Variants cover every id `detect.py`'s `SCHEMES`
/// list can return; [`DetectedScheme::as_str`] gives the Python id
/// string (e.g. `"devanagari"`, `"hk"`, `"kolkata_v2"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetectedScheme {
    Bengali,
    Devanagari,
    Gujarati,
    Gurmukhi,
    Kannada,
    Malayalam,
    Oriya,
    Tamil,
    Telugu,
    Hk,
    Iast,
    Itrans,
    KolkataV2,
    Slp1,
    Velthuis,
}

impl DetectedScheme {
    /// The Python scheme id string.
    pub fn as_str(&self) -> &'static str {
        match self {
            DetectedScheme::Bengali => "bengali",
            DetectedScheme::Devanagari => "devanagari",
            DetectedScheme::Gujarati => "gujarati",
            DetectedScheme::Gurmukhi => "gurmukhi",
            DetectedScheme::Kannada => "kannada",
            DetectedScheme::Malayalam => "malayalam",
            DetectedScheme::Oriya => "oriya",
            DetectedScheme::Tamil => "tamil",
            DetectedScheme::Telugu => "telugu",
            DetectedScheme::Hk => "hk",
            DetectedScheme::Iast => "iast",
            DetectedScheme::Itrans => "itrans",
            DetectedScheme::KolkataV2 => "kolkata_v2",
            DetectedScheme::Slp1 => "slp1",
            DetectedScheme::Velthuis => "velthuis",
        }
    }

    /// The corresponding [`Scheme`] of this crate, when the detected
    /// scheme is one it supports (`hk`, `iast`, `devanagari`).
    pub fn to_scheme(&self) -> Option<Scheme> {
        match self {
            DetectedScheme::Hk => Some(Scheme::HarvardKyoto),
            DetectedScheme::Iast => Some(Scheme::Iast),
            DetectedScheme::Devanagari => Some(Scheme::Devanagari),
            _ => None,
        }
    }

    /// The corresponding named scheme definition, when the crate has
    /// tables for it (all detected ids: use with
    /// `transliterate_with` or via `as_str()` with
    /// `transliterate_named`).
    pub fn to_scheme_def(&self) -> Option<&'static crate::SchemeDef> {
        crate::scheme_by_name(self.as_str())
    }
}

impl std::fmt::Display for DetectedScheme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Brahmic blocks sorted by descending block start (Python `BLOCKS`).
const BLOCKS: &[(&str, u32)] = &[
    ("malayalam", 0x0d00),
    ("kannada", 0x0c80),
    ("telugu", 0x0c00),
    ("tamil", 0x0b80),
    ("oriya", 0x0b00),
    ("gujarati", 0x0a80),
    ("gurmukhi", 0x0a00),
    ("bengali", 0x0980),
    ("devanagari", 0x0900),
];

const BRAHMIC_FIRST: u32 = 0x0900;
const BRAHMIC_LAST: u32 = 0x0d7f;

fn block_scheme(name: &str) -> DetectedScheme {
    match name {
        "bengali" => DetectedScheme::Bengali,
        "devanagari" => DetectedScheme::Devanagari,
        "gujarati" => DetectedScheme::Gujarati,
        "gurmukhi" => DetectedScheme::Gurmukhi,
        "kannada" => DetectedScheme::Kannada,
        "malayalam" => DetectedScheme::Malayalam,
        "oriya" => DetectedScheme::Oriya,
        "tamil" => DetectedScheme::Tamil,
        _ => DetectedScheme::Telugu,
    }
}

/// Python regex `[āīūṛṝḷḹēōṃḥṅñṭḍṇśṣḻĀĪŪṚṜḶḸĒŌṂḤṄÑṬḌṆŚṢḺ]`.
const IAST_OR_KOLKATA_ONLY: &str = "āīūṛṝḷḹēōṃḥṅñṭḍṇśṣḻĀĪŪṚṜḶḸĒŌṂḤṄÑṬḌṆŚṢḺ";

fn contains_any(text: &str, set: &str) -> bool {
    text.chars().any(|c| set.contains(c))
}

fn contains_substr(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| text.contains(n))
}

/// `ITRANS_ONLY = ee|oo|\^[iI]|RR[iI]|L[iI]|~N|N\^|Ch|chh|JN|sh|Sh|\.a`
fn matches_itrans_only(text: &str) -> bool {
    if contains_substr(text, &["ee", "oo", "~N", "N^", "Ch", "chh", "JN", "sh", "Sh", ".a"]) {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        if chars[i] == '^' && i + 1 < chars.len() && matches!(chars[i + 1], 'i' | 'I') {
            return true;
        }
        if chars[i] == 'R'
            && i + 2 < chars.len()
            && chars[i + 1] == 'R'
            && matches!(chars[i + 2], 'i' | 'I')
        {
            return true;
        }
        if chars[i] == 'L' && i + 1 < chars.len() && matches!(chars[i + 1], 'i' | 'I') {
            return true;
        }
    }
    false
}

/// `SLP1_ONLY = [fFxXEOCYwWqQPB]|kz|Nk|Ng|tT|dD|Sc|Sn|[aAiIuUfFxXeEoO]R|G[yr]|(\W|^)G`
fn matches_slp1_only(text: &str) -> bool {
    if contains_any(text, "fFxXEOCYwWqQPB") {
        return true;
    }
    if contains_substr(text, &["kz", "Nk", "Ng", "tT", "dD", "Sc", "Sn", "Gy", "Gr"]) {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        if "aAiIuUfFxXeEoO".contains(chars[i])
            && i + 1 < chars.len()
            && chars[i + 1] == 'R'
        {
            return true;
        }
        if chars[i] == 'G' {
            // (\W|^)G — at start, or preceded by a non-word character.
            if i == 0 {
                return true;
            }
            let prev = chars[i - 1];
            if !(prev == '_' || prev.is_alphanumeric()) {
                return true;
            }
        }
    }
    false
}

/// `VELTHUIS_ONLY = \.[mhnrltds]|"n|~s`
fn matches_velthuis_only(text: &str) -> bool {
    if contains_substr(text, &["\"n", "~s"]) {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len().saturating_sub(1) {
        if chars[i] == '.' && "mhnrltds".contains(chars[i + 1]) {
            return true;
        }
    }
    false
}

/// Port of `detect.detect(text)`, returning a [`DetectedScheme`].
pub fn detect(text: &str) -> DetectedScheme {
    // Brahmic schemes are all within a specific range of code points.
    // (Exact Python loop: characters >= 0x900 whose code point falls in
    // 0x0900..=0x0D7F select the block with the highest start <= code;
    // characters outside that span are skipped.)
    for ch in text.chars() {
        let code = ch as u32;
        if code >= BRAHMIC_FIRST {
            for (name, start) in BLOCKS {
                if *start <= code && code <= BRAHMIC_LAST {
                    return block_scheme(name);
                }
            }
        }
    }

    // Romanizations, in Python's order.
    if contains_any(text, IAST_OR_KOLKATA_ONLY) {
        if contains_any(text, "ēō") {
            return DetectedScheme::KolkataV2;
        }
        return DetectedScheme::Iast;
    }
    if matches_itrans_only(text) {
        return DetectedScheme::Itrans;
    }
    if matches_slp1_only(text) {
        return DetectedScheme::Slp1;
    }
    if matches_velthuis_only(text) {
        return DetectedScheme::Velthuis;
    }
    if contains_substr(text, &["aa", "ii", "uu", "~n"]) {
        return DetectedScheme::Itrans;
    }
    DetectedScheme::Hk
}

/// Port of `detect.likely_dravidian(script)`, where `script` is a
/// Python sanscript scheme id string (e.g. `"devanagari"`, `"tamil"`).
/// Note the Python list contains `sanscript.PUNJABI`, whose id is
/// `"gurmukhi"`.
pub fn likely_dravidian(script: &str) -> bool {
    !matches!(
        script,
        "devanagari" | "gujarati" | "bengali" | "gurmukhi" | "oriya"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docstring_examples() {
        assert_eq!(detect("pitRRIn"), DetectedScheme::Itrans);
        assert_eq!(detect("pitRRn"), DetectedScheme::Hk);
        assert_eq!(detect("pitFn"), DetectedScheme::Slp1);
        assert_eq!(detect("पितॄन्"), DetectedScheme::Devanagari);
        assert_eq!(detect("পিতৄন্"), DetectedScheme::Bengali);
    }

    #[test]
    fn script_and_roman_samples() {
        assert_eq!(detect("saMskRtam"), DetectedScheme::Hk);
        assert_eq!(detect("saṃskṛtam"), DetectedScheme::Iast);
        assert_eq!(detect("saṁskṛtam"), DetectedScheme::Iast);
        assert_eq!(detect("saṃskṛtam ē"), DetectedScheme::KolkataV2);
        assert_eq!(detect("এটা বাংলা"), DetectedScheme::Bengali);
        assert_eq!(detect("the lazy gypsy"), DetectedScheme::Hk);
        assert_eq!(detect("Gita"), DetectedScheme::Slp1);
        assert_eq!(detect("aa ka"), DetectedScheme::Itrans);
        assert_eq!(detect("~n"), DetectedScheme::Itrans);
        assert_eq!(detect("x"), DetectedScheme::Slp1);
        assert_eq!(detect("அகரம்"), DetectedScheme::Tamil);
        assert_eq!(detect("అకారం"), DetectedScheme::Telugu);
        assert_eq!(detect("ਅਕਾਰ"), DetectedScheme::Gurmukhi);
        assert_eq!(detect("અકાર"), DetectedScheme::Gujarati);
        assert_eq!(
            detect("\u{c85}\u{c95}\u{cbe}\u{cb0}"),
            DetectedScheme::Kannada
        );
        assert_eq!(detect("അകാരം"), DetectedScheme::Malayalam);
        assert_eq!(detect("ଅକାର"), DetectedScheme::Oriya);
        assert_eq!(detect(""), DetectedScheme::Hk);
        // Devanagari accent codepoints (> U+0D7F) do not trigger the
        // Brahmic branch; with no other signal this falls through to HK.
        assert_eq!(detect("᳓᳙"), DetectedScheme::Hk);
        assert_eq!(DetectedScheme::KolkataV2.as_str(), "kolkata_v2");
        assert_eq!(DetectedScheme::Hk.to_scheme(), Some(Scheme::HarvardKyoto));
        assert_eq!(DetectedScheme::Tamil.to_scheme(), None);
        assert!(!likely_dravidian("devanagari"));
        assert!(!likely_dravidian("gurmukhi"));
        assert!(likely_dravidian("tamil"));
        assert!(likely_dravidian("kannada"));
    }
}
