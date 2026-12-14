//! Converter for Omkarananda Ashram `Sanskrit 99` / `Sanskrit 98` fonts.

use crate::common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, reorder_devanagari_repha,
    reorder_devanagari_short_i, to_devanagari_digits, translate_chars,
};
use crate::tables;

pub const SANSKRIT99_FONT_FAMILIES: &[&str] = tables::SANSKRIT99_FONT_FAMILIES;
pub const SANSKRIT98_FONT_FAMILIES: &[&str] = tables::SANSKRIT98_FONT_FAMILIES;
pub const SANSKRIT99_CHAR_MAP: &[(&str, &str)] = tables::SANSKRIT99_CHAR_MAP;

pub fn decode_sanskrit99(text: &str, is_sanskrit98: bool, devanagari_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut s = apply_ordered_replacements(text, tables::SANSKRIT99_MULTI_SEQ);
    if is_sanskrit98 {
        let mut overridden: Vec<(char, &str)> = tables::SANSKRIT99_CHAR_MAP_CHARS.to_vec();
        if let Some(entry) = overridden.iter_mut().find(|(c, _)| *c == '-') {
            entry.1 = "भ";
        } else {
            overridden.push(('-', "भ"));
        }
        s = translate_chars(&s, &overridden);
    } else {
        s = translate_chars(&s, tables::SANSKRIT99_CHAR_MAP_CHARS);
    }
    s = reorder_devanagari_short_i(&s);
    s = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&s, false));
    s = s.replace("््", "्");
    if devanagari_digits {
        s = to_devanagari_digits(&s);
    }
    s
}
