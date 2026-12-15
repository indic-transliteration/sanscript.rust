//! Legacy Tamil and Grantha-Tamil font converters.

use std::collections::HashMap;

use crate::common::{translate_chars, SENTINEL_TAM_AI, SENTINEL_TAM_E, SENTINEL_TAM_EE};
use crate::tables;

pub const TAM_FONT_FAMILIES: &[&str] = tables::TAM_FONT_FAMILIES;
pub const INAI_FONT_FAMILIES: &[&str] = tables::INAI_FONT_FAMILIES;
pub const MYLAI_SRI_FONT_FAMILIES: &[&str] = tables::MYLAI_SRI_FONT_FAMILIES;
pub const ADHAWIN_FONT_FAMILIES: &[&str] = tables::ADHAWIN_FONT_FAMILIES;
pub const TM_TT_FONT_FAMILIES: &[&str] = tables::TM_TT_FONT_FAMILIES;
pub const BAMINI_FONT_FAMILIES: &[&str] = tables::BAMINI_FONT_FAMILIES;
pub const VANAVIL_FONT_FAMILIES: &[&str] = tables::VANAVIL_FONT_FAMILIES;
pub const SUNTOMMY_FONT_FAMILIES: &[&str] = tables::SUNTOMMY_FONT_FAMILIES;
pub const SHREE_TAM_FONT_FAMILIES: &[&str] = tables::SHREE_TAM_FONT_FAMILIES;

pub const TAM_CHAR_MAP: &[(&str, &str)] = tables::TAM_CHAR_MAP;
pub const INAI_BASE_CHAR_MAP: &[(&str, &str)] = tables::INAI_BASE_CHAR_MAP;
pub const INAI_CID_CHAR_MAP: &[(&str, &str)] = tables::INAI_CID_CHAR_MAP;
pub const INAI_WINANSI_CHAR_MAP: &[(&str, &str)] = tables::INAI_WINANSI_CHAR_MAP;
pub const MYLAI_SRI_CHAR_MAP: &[(&str, &str)] = tables::MYLAI_SRI_CHAR_MAP;
pub const ADHAWIN_CHAR_MAP: &[(&str, &str)] = tables::ADHAWIN_CHAR_MAP;
pub const TM_TT_CHAR_MAP: &[(&str, &str)] = tables::TM_TT_CHAR_MAP;
pub const BAMINI_CHAR_MAP: &[(&str, &str)] = tables::BAMINI_CHAR_MAP;
pub const VANAVIL_CHAR_MAP: &[(&str, &str)] = tables::VANAVIL_CHAR_MAP;
pub const SUNTOMMY_CHAR_MAP: &[(&str, &str)] = tables::SUNTOMMY_CHAR_MAP;
pub const SHREE_TAM_CHAR_MAP: &[(&str, &str)] = tables::SHREE_TAM_CHAR_MAP;
pub const EGRANTAMIL_GLYPH_NAME_MAP: &[(&str, &str)] = tables::EGRANTAMIL_GLYPH_NAME_MAP;
pub const LATHA_GLYPH_NAME_MAP: &[(&str, &str)] = tables::LATHA_GLYPH_NAME_MAP;
pub const LATHA_PDF_LIGATURE_MAP: &[(&str, &str)] = tables::LATHA_PDF_LIGATURE_MAP;
pub const NIRMALA_TAMIL_GLYPH_MAP: &[(&str, &str)] = tables::NIRMALA_TAMIL_GLYPH_MAP;
pub const ARIAL_UNICODE_TAMIL_GLYPH_MAP: &[(&str, &str)] = tables::ARIAL_UNICODE_TAMIL_GLYPH_MAP;

/// Match `க்ஷ` / `ஸ்ரீ` / `[\u0b95-\u0bb9]` starting at `chars[i]`.
fn match_tamil_base(chars: &[char], i: usize) -> Option<usize> {
    if i + 2 < chars.len() && chars[i] == 'க' && chars[i + 1] == '்' && chars[i + 2] == 'ஷ' {
        return Some(i + 3);
    }
    if i + 3 < chars.len()
        && chars[i] == 'ஸ'
        && chars[i + 1] == '்'
        && chars[i + 2] == 'ர'
        && chars[i + 3] == 'ீ'
    {
        return Some(i + 4);
    }
    if i < chars.len() && ('\u{0b95}'..='\u{0bb9}').contains(&chars[i]) {
        return Some(i + 1);
    }
    None
}

fn apply_prebase_rules(
    text: &str,
    e_tok: char,
    ee_tok: char,
    ai_tok: char,
    au_mark: char,
    au_guard_marks: bool,
    allow_space: bool,
    guard_marks: bool,
) -> String {
    let apply_one = |input: &str, pre: char, trailing: Option<(char, bool)>, out_sign: char| -> String {
        let cs: Vec<char> = input.chars().collect();
        let mut out = String::with_capacity(input.len());
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == pre {
                let mut bstart = i + 1;
                if allow_space && bstart < cs.len() && cs[bstart] == ' ' {
                    bstart += 1;
                }
                if let Some(bend) = match_tamil_base(&cs, bstart) {
                    if let Some((tr, tr_guard)) = trailing {
                        if bend < cs.len() && cs[bend] == tr {
                            let ok = !tr_guard
                                || !cs
                                    .get(bend + 1)
                                    .map(|c| ('\u{0bbe}'..='\u{0bcd}').contains(c))
                                    .unwrap_or(false);
                            if ok {
                                out.extend(&cs[bstart..bend]);
                                out.push(out_sign);
                                i = bend + 1;
                                continue;
                            }
                        }
                    } else {
                        let ok = !guard_marks
                            || !cs
                                .get(bend)
                                .map(|c| ('\u{0bbe}'..='\u{0bcd}').contains(c))
                                .unwrap_or(false);
                        if ok {
                            out.extend(&cs[bstart..bend]);
                            out.push(out_sign);
                            i = bend;
                            continue;
                        }
                    }
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        out
    };

    let mut s = apply_one(text, e_tok, Some(('\u{0bbe}', false)), '\u{0bca}');
    s = apply_one(&s, ee_tok, Some(('\u{0bbe}', false)), '\u{0bcb}');
    s = apply_one(&s, e_tok, Some((au_mark, au_guard_marks)), '\u{0bcc}');
    s = apply_one(&s, e_tok, None, '\u{0bc6}');
    s = apply_one(&s, ee_tok, None, '\u{0bc7}');
    apply_one(&s, ai_tok, None, '\u{0bc8}')
}

fn finish_sentinels(text: &str) -> String {
    text.replace(SENTINEL_TAM_E, "ெ")
        .replace(SENTINEL_TAM_EE, "ே")
        .replace(SENTINEL_TAM_AI, "ை")
}

pub fn decode_latha_glyph_name(glyph_name: &str) -> Option<String> {
    if glyph_name.is_empty() {
        return None;
    }
    if let Some(&(_, v)) = tables::LATHA_GLYPH_NAME_MAP.iter().find(|&&(k, _)| k == glyph_name) {
        return Some(v.to_string());
    }
    let base = glyph_name.split('.').next().unwrap_or("");
    let mut out = String::new();
    for part in base.split('_') {
        if part.len() != 7 || !part.starts_with("uni") {
            return None;
        }
        let cp = u32::from_str_radix(&part[3..], 16).ok()?;
        out.push(char::from_u32(cp)?);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn reorder_tamil_visual(text: &str) -> String {
    let normalized = text
        .replace("\u{0bbe}\u{0bbf}", "ரி")
        .replace("\u{0bbe}\u{0bc0}", "ரீ");
    apply_prebase_rules(&normalized, '\u{0bc6}', '\u{0bc7}', '\u{0bc8}', '\u{0bd7}', false, false, false)
}

pub fn decode_tam_tamil(text: &str) -> String {
    let pre = text.replace("\u{00a1}\u{00a2}", "ரி").replace("\u{00a1}\u{00a3}", "ரீ");
    let mapped = translate_chars(&pre, tables::TAM_CHAR_MAP_CHARS);
    let reordered = apply_prebase_rules(
        &mapped,
        SENTINEL_TAM_E,
        SENTINEL_TAM_EE,
        SENTINEL_TAM_AI,
        '\u{0bd7}',
        false,
        false,
        false,
    );
    finish_sentinels(&reordered)
}

pub fn decode_tscii_tamil(text: &str) -> String {
    decode_tam_tamil(text)
}

pub fn decode_arial_unicode_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let s = translate_chars(text, tables::ARIAL_UNICODE_TAMIL_GLYPH_MAP_CHARS)
        .replace("\u{0bbe}\u{0bbf}", "ரி")
        .replace("\u{0bbe}\u{0bc0}", "ரீ");
    reorder_tamil_visual(&s)
}

pub fn decode_latha_pdf_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    reorder_tamil_visual(&translate_chars(text, tables::LATHA_PDF_LIGATURE_MAP_CHARS))
}

pub fn decode_egrantamil(text: &str, char_map: Option<&HashMap<String, String>>) -> String {
    let mut s = text.to_string();
    if let Some(cmap) = char_map {
        let has_tamil = text.chars().any(|c| ('\u{0b80}'..='\u{0bff}').contains(&c));
        let mut owned: HashMap<char, &str> = cmap
            .iter()
            .filter_map(|(k, v)| k.chars().next().map(|c| (c, v.as_str())))
            .collect();
        if has_tamil {
            for (k, v) in [
                ('\u{09b6}', "ஶ"),
                ('\u{09b8}', "ஸ"),
                ('\u{09b9}', "ஹ"),
                ('\u{09c1}', "ு"),
                ('\u{09be}', "ா"),
                ('\u{0982}', "ம்"),
            ] {
                owned.insert(k, v);
            }
        }
        s = text
            .chars()
            .map(|c| owned.get(&c).copied().map(str::to_string).unwrap_or_else(|| c.to_string()))
            .collect();
    }
    reorder_tamil_visual(&s)
}

pub fn reorder_inai_tamil_sentinels(text: &str) -> String {
    let mut s = apply_prebase_rules(
        text,
        SENTINEL_TAM_E,
        SENTINEL_TAM_EE,
        SENTINEL_TAM_AI,
        'ள',
        false,
        true,
        true,
    );
    // `{SENTINEL_TAM_E}(?=[\u0b80-\u0bff])` -> `எ`
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in cs.iter().enumerate() {
        if c == SENTINEL_TAM_E
            && cs.get(i + 1).map(|n| ('\u{0b80}'..='\u{0bff}').contains(n)).unwrap_or(false)
        {
            out.push('எ');
        } else {
            out.push(c);
        }
    }
    s = out;
    finish_sentinels(&s)
}

pub fn decode_inai_tamil(text: &str, winansi_subset: bool, reorder: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let table = if winansi_subset {
        tables::INAI_WINANSI_CHAR_MAP_CHARS
    } else {
        tables::INAI_CID_CHAR_MAP_CHARS
    };
    let mapped = translate_chars(text, table);
    if reorder {
        reorder_inai_tamil_sentinels(&mapped)
    } else {
        mapped
    }
}

pub fn decode_inai_tamil_runs(runs: &[(&str, bool)]) -> String {
    if runs.is_empty() {
        return String::new();
    }
    let mut mapped = String::new();
    for &(raw, is_winansi) in runs {
        mapped.push_str(&decode_inai_tamil(raw, is_winansi, false));
    }
    reorder_inai_tamil_sentinels(&mapped)
}

fn adhawin_prebase(text: &str) -> String {
    apply_prebase_rules(
        text,
        SENTINEL_TAM_E,
        SENTINEL_TAM_EE,
        SENTINEL_TAM_AI,
        'ள',
        true,
        false,
        false,
    )
}

fn unmangle_rawdict_diacritics(text: &str) -> String {
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < cs.len() {
        if i + 1 < cs.len() {
            if let Some(prefix) = match cs[i + 1] {
                '\u{0308}' => Some('\u{00a8}'),
                '\u{0304}' => Some('\u{00af}'),
                '\u{0301}' => Some('\u{00b4}'),
                '\u{0327}' => Some('\u{00b8}'),
                _ => None,
            } {
                out.push(prefix);
                out.push(cs[i]);
                i += 2;
                continue;
            }
        }
        let mapped = match cs[i] {
            '\u{0308}' => '\u{00a8}',
            '\u{0304}' => '\u{00af}',
            '\u{0301}' => '\u{00b4}',
            '\u{0327}' => '\u{00b8}',
            c => c,
        };
        out.push(mapped);
        i += 1;
    }
    out
}

pub fn decode_mylai_sri_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    // `Y` is a zero-width preposed ூ sign for the following consonant
    // (Tirukkural Mylai-Sri subset): YM/YR/YQ/Yv = மூ/ரூ/ளூ/வூ.
    let mut pre_y = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'Y' {
            match chars.peek() {
                Some('M') => {
                    chars.next();
                    pre_y.push_str("மூ");
                    continue;
                }
                Some('R') => {
                    chars.next();
                    pre_y.push_str("ரூ");
                    continue;
                }
                Some('Q') => {
                    chars.next();
                    pre_y.push_str("ளூ");
                    continue;
                }
                Some('v') => {
                    chars.next();
                    pre_y.push_str("வூ");
                    continue;
                }
                _ => {}
            }
        }
        pre_y.push(c);
    }
    let pre = pre_y
        .replace("W\\", "W")
        .replace("af", "rf")
        .replace("ai", "ri")
        .replace("aI", "rI");
    let mut s = translate_chars(&pre, tables::MYLAI_SRI_CHAR_MAP_CHARS)
        .replace("நூூ", "நூ")
        .replace("ுூ", "ூ");
    s = adhawin_prebase(&s);
    finish_sentinels(&s)
}

pub fn decode_adhawin_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let pre = unmangle_rawdict_diacritics(text);
    let mut s = translate_chars(&pre, tables::ADHAWIN_CHAR_MAP_CHARS)
        .replace("ுூ", "ூ")
        .replace("வவூ", "வூ");
    s = adhawin_prebase(&s);
    finish_sentinels(&s)
}

pub fn decode_tm_tt_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let pre = unmangle_rawdict_diacritics(text);
    let s = adhawin_prebase(&translate_chars(&pre, tables::TM_TT_CHAR_MAP_CHARS));
    finish_sentinels(&s)
}

pub fn decode_bamini_tamil(text: &str, divya_variant: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut pre = text.to_string();
    for (src, dst) in [
        ("xs", "ஔ"),
        ("h;", "ர்"),
        ("sp", "ளி"),
        ("sP", "ளீ"),
        ("hp", "ரி"),
        ("hP", "ரீ"),
    ] {
        pre = pre.replace(src, dst);
    }
    let mut table: Vec<(char, &str)> = tables::BAMINI_CHAR_MAP_CHARS.to_vec();
    let e_s = Box::leak(SENTINEL_TAM_E.to_string().into_boxed_str());
    let ee_s = Box::leak(SENTINEL_TAM_EE.to_string().into_boxed_str());
    let overrides: &[(char, &str)] = if divya_variant {
        &[('b', e_s), ('n', ee_s), ('N', ee_s)]
    } else {
        &[('b', "டி"), ('n', e_s), ('N', ee_s)]
    };
    for &(k, v) in overrides {
        if let Some(entry) = table.iter_mut().find(|(c, _)| *c == k) {
            entry.1 = v;
        } else {
            table.push((k, v));
        }
    }
    let s = adhawin_prebase(&translate_chars(&pre, &table));
    finish_sentinels(&s)
}

pub fn decode_vanavil_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let pre = text.replace("xs", "ஔ");
    let s = adhawin_prebase(&translate_chars(&pre, tables::VANAVIL_CHAR_MAP_CHARS));
    finish_sentinels(&s)
}

pub fn decode_suntommy_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let pre = text.replace("àø", "ஹ");
    let s = adhawin_prebase(&translate_chars(&pre, tables::SUNTOMMY_CHAR_MAP_CHARS));
    finish_sentinels(&s)
}

pub fn decode_shree_tam_tamil(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let s = adhawin_prebase(&translate_chars(text, tables::SHREE_TAM_CHAR_MAP_CHARS));
    finish_sentinels(&s)
}
