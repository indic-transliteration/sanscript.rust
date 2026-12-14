//! Converter for legacy 7-bit `Shusha` Devanāgarī fonts.

use std::collections::HashMap;

use crate::common::{
    cleanup_devanagari_sentinels, reorder_devanagari_repha, reorder_devanagari_short_i,
    to_devanagari_digits, SENTINEL_I, SENTINEL_REPHA,
};
use crate::tables;

pub const SHUSHA_FONT_FAMILIES: &[&str] = tables::SHUSHA_FONT_FAMILIES;
pub const SHUSHA_HALF_MAP: &[(&str, &str)] = tables::SHUSHA_HALF_MAP;
pub const SHUSHA_FULL_MAP: &[(&str, &str)] = tables::SHUSHA_FULL_MAP;

pub fn decode_shusha(text: &str, devanagari_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let half: HashMap<char, &str> = tables::SHUSHA_HALF_MAP
        .iter()
        .filter_map(|&(k, v)| k.chars().next().map(|c| (c, v)))
        .collect();
    let full: HashMap<char, &str> = tables::SHUSHA_FULL_MAP
        .iter()
        .filter_map(|&(k, v)| k.chars().next().map(|c| (c, v)))
        .collect();

    let cs: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0;
    while i < cs.len() {
        let ch = cs[i];
        if ch == 'i' {
            out.push(SENTINEL_I);
            i += 1;
            continue;
        }
        if ch == '-' {
            out.push(SENTINEL_REPHA);
            i += 1;
            continue;
        }
        if ch == '.' && i + 1 < cs.len() && cs[i + 1] == '.' {
            out.push('॥');
            i += 2;
            continue;
        }
        if ch == '.' {
            out.push('।');
            i += 1;
            continue;
        }
        if let Some(&base) = half.get(&ch) {
            if i + 1 < cs.len() && cs[i + 1] == 'a' {
                let stem: String = base.chars().take(base.chars().count().saturating_sub(1)).collect();
                out.push_str(&stem);
                i += 2;
            } else {
                out.push_str(base);
                i += 1;
            }
            continue;
        }
        if let Some(&rep) = full.get(&ch) {
            out.push_str(rep);
        } else {
            out.push(ch);
        }
        i += 1;
    }

    let mut s = out
        .replace("अाे", "ओ")
        .replace("अाै", "औ")
        .replace("अा", "आ")
        .replace("ाे", "ो")
        .replace("ाै", "ौ")
        .replace("््र", "्र");
    s = reorder_devanagari_short_i(&s);
    s = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&s, false));
    s = s.replace("इर्", "ई");
    if devanagari_digits {
        s = to_devanagari_digits(&s);
    }
    s
}
