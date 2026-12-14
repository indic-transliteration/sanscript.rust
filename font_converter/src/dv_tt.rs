//! Converter for C-DAC ISM `DV-TT*` / `SD-TT*` legacy Devanāgarī fonts.

use std::collections::HashMap;

use crate::common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, reorder_devanagari_repha,
    reorder_devanagari_short_i, translate_chars, SENTINEL_I, SENTINEL_I_ANUSVARA, SENTINEL_I_REPHA,
    SENTINEL_I_REPHA_ANUSVARA, SENTINEL_REPHA,
};
use crate::tables;

pub const DV_TT_FONT_FAMILIES: &[&str] = tables::DV_TT_FONT_FAMILIES;
pub const SD_TT_FONT_FAMILIES: &[&str] = tables::SD_TT_FONT_FAMILIES;
pub const SD_TT_CHAR_MAP: &[(&str, &str)] = tables::SD_TT_CHAR_MAP;
pub const DEVA_SUPPLEMENTAL_CHAR_MAP: &[(&str, &str)] = tables::DEVA_SUPP_MAP;

fn swap_runs(text: &str, first: impl Fn(char) -> bool, second: impl Fn(char) -> bool) -> String {
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < cs.len() {
        if first(cs[i]) {
            let mut j = i;
            while j < cs.len() && first(cs[j]) {
                j += 1;
            }
            if j < cs.len() && second(cs[j]) {
                let mut k = j;
                while k < cs.len() && second(cs[k]) {
                    k += 1;
                }
                out.extend(&cs[j..k]);
                out.extend(&cs[i..j]);
                i = k;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

pub fn decode_dv_tt(text: &str, vedic: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut s = if vedic {
        text.replace("ÉS", "॒")
            .replace("ÉM", "॑")
            .replace('«', "ꣳ")
    } else {
        text.to_string()
    };

    s = apply_ordered_replacements(&s, tables::DV_TT_REPLACEMENTS);
    s = reorder_devanagari_short_i(&s);
    s = s
        .replace(SENTINEL_I, "ि")
        .replace(SENTINEL_I_ANUSVARA, "िं")
        .replace(SENTINEL_I_REPHA, &format!("ि{SENTINEL_REPHA}"))
        .replace(SENTINEL_I_REPHA_ANUSVARA, &format!("िं{SENTINEL_REPHA}"));
    s = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&s, true));

    if vedic {
        s = swap_runs(
            &s,
            |c| matches!(c, '॒' | '॑'),
            |c| matches!(c, 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ः' | 'ँ'),
        );
        // `([॒॑]+)(्र|्य)` -> `\2\1`
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if matches!(cs[i], '॒' | '॑') {
                let mut j = i;
                while j < cs.len() && matches!(cs[j], '॒' | '॑') {
                    j += 1;
                }
                if j + 1 < cs.len() && cs[j] == '्' && matches!(cs[j + 1], 'र' | 'य') {
                    out.push(cs[j]);
                    out.push(cs[j + 1]);
                    out.extend(&cs[i..j]);
                    i = j + 2;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    swap_runs(
        &s,
        |c| matches!(c, 'ं' | 'ँ'),
        |c| matches!(c, 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'ॅ' | 'े' | 'ै' | 'ो' | 'ौ'),
    )
}

pub fn decode_sd_tt(text: &str, full: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    if !full {
        return translate_chars(text, tables::SD_TT_CHAR_MAP_CHARS);
    }
    let pre = apply_ordered_replacements(text, tables::SD_TT_FULL_REPLACEMENTS);
    decode_dv_tt(&pre, false)
}

pub fn decode_deva_supplemental(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let map: HashMap<&str, &str> = tables::DEVA_SUPP_MAP.iter().copied().collect();
    if let Some(&val) = map.get(text) {
        return val.to_string();
    }
    let st = text.trim();
    if let Some(&val) = map.get(st) {
        return text.replace(st, val);
    }
    text.to_string()
}
