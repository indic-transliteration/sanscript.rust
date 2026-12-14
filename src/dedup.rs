//! Port of `indic_transliteration/deduplication.py`.

use crate::mapper::is_punct_char;
use crate::regexmini::Regex;

fn is_devanagari(c: char) -> bool {
    let cp = c as u32;
    (0x0900..=0x097F).contains(&cp)
        || (0xA8E0..=0xA8FF).contains(&cp)
        || (0x1CD0..=0x1CFF).contains(&cp)
}

fn regex_sub_all(pattern: &str, text: &str, repl: impl Fn(&crate::regexmini::Match) -> String) -> String {
    let re = Regex::new(pattern).unwrap_or_else(|e| panic!("bad pattern {pattern:?}: {e}"));
    let matches = re.find_iter(text);
    if matches.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for m in matches {
        out.push_str(&text[last..m.start_byte()]);
        out.push_str(&repl(&m));
        last = m.end_byte();
    }
    out.push_str(&text[last..]);
    out
}

/// Port of `deduplication.get_approx_deduplicating_key`.
pub fn get_approx_deduplicating_key(text: &str, encoding_scheme: &str) -> String {
    if encoding_scheme != "devanagari" {
        return text.chars().filter(|c| !c.is_whitespace()).collect();
    }
    let mut key: String = text
        .chars()
        .filter(|&c| {
            is_devanagari(c)
                && !c.is_whitespace()
                && !is_punct_char(c)
                && !matches!(
                    c,
                    '०'..='९' | '।' | '॥' | '॰' | 'ऽ' | '\u{0951}'..='\u{0954}'
                )
        })
        .collect();
    for (from, to) in [
        ("य्ँ", "म्"),
        ("र्ँ", "म्"),
        ("ल्ँ", "म्"),
        ("ङ", "म"),
        ("ञ", "म"),
        ("ण", "म"),
        ("न", "म"),
        ("ँ", "म्"),
        ("ं", "म्"),
        ("ॐ", "ओम्"),
        ("ळ", "ल"),
        ("ऴ", "ल"),
    ] {
        key = key.replace(from, to);
    }
    key = regex_sub_all("([क-हक़-य़])्\\1+", &key, |m| {
        m.group_text(&key, 1).unwrap_or("").to_string()
    });
    for (from, to) in [
        ("क्ख्", "ख्"),
        ("ग्ख्", "ख्"),
        ("क्घ्", "घ्"),
        ("ग्घ्", "घ्"),
        ("च्छ्", "छ्"),
        ("ज्झ्", "झ्"),
        ("त्थ्", "थ्"),
        ("द्ध्", "ध्"),
        ("ड्ढ्", "ढ्"),
        ("प्फ्", "फ्"),
        ("ब्भ्", "भ्"),
    ] {
        key = key.replace(from, to);
    }
    crate::transliterate_named(&key, "devanagari", "optitrans").unwrap_or(key)
}
