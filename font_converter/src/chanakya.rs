//! Converter for Summit Indica `Chanakya` / `Natraj` (MacRoman) fonts.

use crate::common::{
    cleanup_devanagari_sentinels, compose_devanagari_vowels, is_dev_matra,
    reorder_devanagari_repha, reorder_devanagari_short_i, to_devanagari_digits, translate_chars,
    SENTINEL_REPHA, SENTINEL_REPHA_ANUSVARA,
};
use crate::tables;

pub const CHANAKYA_FONT_FAMILIES: &[&str] = tables::CHANAKYA_FONT_FAMILIES;
pub const CHANAKYA_CHAR_MAP: &[(&str, &str)] = tables::CHANAKYA_CHAR_MAP;

pub fn decode_chanakya(text: &str, devanagari_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = translate_chars(text, tables::CHANAKYA_CHAR_MAP_CHARS);
    out = out.replace("्ा", "");
    // `्{2,}` -> `्`
    let mut collapsed = String::with_capacity(out.len());
    let mut prev_virama = false;
    for c in out.chars() {
        if c == '्' {
            if !prev_virama {
                collapsed.push(c);
            }
            prev_virama = true;
        } else {
            prev_virama = false;
            collapsed.push(c);
        }
    }
    out = collapsed.replace("ृृ", "ॄ");
    out = reorder_devanagari_short_i(&out);

    // `([\u093e-\u094c])(\u094d\u0930)` -> `\2\1`
    {
        let cs: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs.len() {
            if i + 2 < cs.len()
                && ('\u{093e}'..='\u{094c}').contains(&cs[i])
                && cs[i + 1] == '\u{094d}'
                && cs[i + 2] == '\u{0930}'
            {
                s.push_str("\u{094d}\u{0930}");
                s.push(cs[i]);
                i += 3;
            } else {
                s.push(cs[i]);
                i += 1;
            }
        }
        out = s;
    }

    // `([\u0901\u0902])([\u093e-\u094c\u0962\u0963])` -> `\2\1`
    {
        let cs: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs.len() {
            if i + 1 < cs.len() && matches!(cs[i], '\u{0901}' | '\u{0902}') && is_dev_matra(cs[i + 1]) {
                s.push(cs[i + 1]);
                s.push(cs[i]);
                i += 2;
            } else {
                s.push(cs[i]);
                i += 1;
            }
        }
        out = s;
    }

    out = compose_devanagari_vowels(&out);
    out = out
        .replace(&format!("इ{SENTINEL_REPHA}"), "ई")
        .replace(&format!("इ{SENTINEL_REPHA_ANUSVARA}"), "ईं");

    // `([\u093e-\u094d])\u093c` -> `़\1`
    {
        let cs: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs.len() {
            if i + 1 < cs.len()
                && ('\u{093e}'..='\u{094d}').contains(&cs[i])
                && cs[i + 1] == '\u{093c}'
            {
                s.push('\u{093c}');
                s.push(cs[i]);
                i += 2;
            } else {
                s.push(cs[i]);
                i += 1;
            }
        }
        out = s;
    }

    out = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&out, false));
    if devanagari_digits {
        out = to_devanagari_digits(&out);
    }
    out
}
