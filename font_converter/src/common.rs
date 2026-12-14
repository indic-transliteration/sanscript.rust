//! Shared sentinels, font-family matching, and Devanāgarī visual-to-logical helpers.

use std::collections::HashMap;

pub const SENTINEL_I: char = '\u{e010}';
pub const SENTINEL_I_ANUSVARA: char = '\u{e011}';
pub const SENTINEL_I_REPHA: char = '\u{e012}';
pub const SENTINEL_I_REPHA_ANUSVARA: char = '\u{e013}';
pub const SENTINEL_REPHA: char = '\u{e014}';
pub const SENTINEL_REPHA_ANUSVARA: char = '\u{e015}';
pub const SENTINEL_DOLLAR_STEM: char = '\u{e016}';
pub const SENTINEL_OT_REPH: char = '\u{e000}';
pub const SENTINEL_OT_VATTU: char = '\u{e001}';
pub const SENTINEL_TAM_E: char = '\u{e101}';
pub const SENTINEL_TAM_EE: char = '\u{e102}';
pub const SENTINEL_TAM_AI: char = '\u{e103}';

#[inline]
pub fn is_dev_cons(c: char) -> bool {
    matches!(c, '\u{0915}'..='\u{0939}' | '\u{0958}'..='\u{095f}')
}

#[inline]
pub fn is_dev_matra(c: char) -> bool {
    matches!(c, '\u{093e}'..='\u{094c}' | '\u{0962}' | '\u{0963}')
}

#[inline]
pub fn is_wide_reph_tail(c: char) -> bool {
    matches!(
        c,
        'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'ॅ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ँ' | 'ः'
            | '़' | '्'
    )
}

/// Match `(?:DEV_CONS \u094d)* DEV_CONS` starting at `chars[i]`; returns end index.
pub fn match_dev_cluster(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if j >= chars.len() || !is_dev_cons(chars[j]) {
        return None;
    }
    j += 1;
    while j + 1 < chars.len() && chars[j] == '\u{094d}' && is_dev_cons(chars[j + 1]) {
        j += 2;
    }
    Some(j)
}

pub fn matches_font_family(font_name: &str, families: &[&str], exclude: &[&str]) -> bool {
    if font_name.is_empty() {
        return false;
    }
    let stripped = if font_name.len() > 7
        && font_name.as_bytes()[6] == b'+'
        && font_name.as_bytes()[..6].iter().all(|b| b.is_ascii_uppercase())
    {
        &font_name[7..]
    } else {
        font_name
    };
    let low = stripped.to_lowercase();
    if !exclude.is_empty() && exclude.iter().any(|ex| low.contains(ex)) {
        return false;
    }
    families.iter().any(|tok| low.contains(tok))
}

pub fn apply_ordered_replacements(text: &str, replacements: &[(&str, &str)]) -> String {
    let mut s = text.to_string();
    for &(src, dst) in replacements {
        if !src.is_empty() && s.contains(src) {
            s = s.replace(src, dst);
        }
    }
    s
}

pub fn translate_chars(text: &str, map: &[(char, &str)]) -> String {
    let lut: HashMap<char, &str> = map.iter().copied().collect();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if let Some(&rep) = lut.get(&c) {
            out.push_str(rep);
        } else {
            out.push(c);
        }
    }
    out
}

pub fn to_devanagari_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32('०' as u32 + (c as u32 - '0' as u32)).unwrap(),
            _ => c,
        })
        .collect()
}

pub fn compose_devanagari_vowels(text: &str) -> String {
    text.replace("अाे", "ओ")
        .replace("अाै", "औ")
        .replace("अा", "आ")
        .replace("अो", "ओ")
        .replace("अौ", "औ")
        .replace("एे", "ऐ")
        .replace("ाे", "ो")
        .replace("ाै", "ौ")
}

fn reorder_single_sentinel(text: &str, sentinel: char, prefix: &str, suffix: &str) -> String {
    if !text.contains(sentinel) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == sentinel {
            if let Some(end) = match_dev_cluster(&chars, i + 1) {
                out.push_str(prefix);
                out.extend(&chars[i + 1..end]);
                out.push_str(suffix);
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn reorder_devanagari_short_i(text: &str) -> String {
    let mut s = reorder_single_sentinel(text, SENTINEL_I, "", "ि");
    s = reorder_single_sentinel(&s, SENTINEL_I_ANUSVARA, "", "िं");
    s = reorder_single_sentinel(&s, SENTINEL_I_REPHA, "र्", "ि");
    reorder_single_sentinel(&s, SENTINEL_I_REPHA_ANUSVARA, "र्", "िं")
}

fn reorder_repha_sentinel(text: &str, sentinel: char, suffix: &str, wide_matras: bool) -> String {
    if !text.contains(sentinel) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if let Some(cend) = match_dev_cluster(&chars, i) {
            let mut end = cend;
            if wide_matras {
                while end < chars.len() && is_wide_reph_tail(chars[end]) {
                    end += 1;
                }
            } else if end < chars.len() && chars[end] == '\u{094d}' {
                end += 1;
            } else {
                while end < chars.len() && is_dev_matra(chars[end]) {
                    end += 1;
                }
            }
            if end < chars.len() && chars[end] == sentinel {
                out.push_str("र्");
                out.extend(&chars[i..end]);
                out.push_str(suffix);
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn reorder_devanagari_repha(text: &str, wide_matras: bool) -> String {
    let s = reorder_repha_sentinel(text, SENTINEL_REPHA, "", wide_matras);
    reorder_repha_sentinel(&s, SENTINEL_REPHA_ANUSVARA, "ं", wide_matras)
}

pub fn cleanup_devanagari_sentinels(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            SENTINEL_I | SENTINEL_I_REPHA => out.push('ि'),
            SENTINEL_I_ANUSVARA | SENTINEL_I_REPHA_ANUSVARA => out.push_str("िं"),
            SENTINEL_REPHA => out.push_str("र्"),
            SENTINEL_REPHA_ANUSVARA => out.push_str("र्ं"),
            SENTINEL_DOLLAR_STEM => {}
            _ => out.push(c),
        }
    }
    out
}
