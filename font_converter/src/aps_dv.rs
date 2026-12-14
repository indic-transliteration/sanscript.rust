//! Converter for `APS-DV-*` legacy Devanāgarī fonts.

use crate::common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, reorder_devanagari_repha,
    reorder_devanagari_short_i, to_devanagari_digits,
};
use crate::tables;

pub const APS_DV_FONT_FAMILIES: &[&str] = tables::APS_DV_FONT_FAMILIES;

pub fn decode_aps_dv(text: &str, convert_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    // `re.sub(r"([dgtbswW@&]+)â", r"â\1", text)`
    let chars: Vec<char> = text.chars().collect();
    let mut pre = String::with_capacity(text.len());
    let mut i = 0;
    let is_hook_mid = |c: char| matches!(c, 'd' | 'g' | 't' | 'b' | 's' | 'w' | 'W' | '@' | '&');
    while i < chars.len() {
        if is_hook_mid(chars[i]) {
            let mut j = i;
            while j < chars.len() && is_hook_mid(chars[j]) {
                j += 1;
            }
            if j < chars.len() && chars[j] == 'â' {
                pre.push('â');
                pre.extend(&chars[i..j]);
                i = j + 1;
                continue;
            }
        }
        pre.push(chars[i]);
        i += 1;
    }

    let mut out = apply_ordered_replacements(&pre, tables::APS_DV_REPLACEMENTS);
    // `(?<=[\u0900-\u0963]):` -> `ः`
    let ochars: Vec<char> = out.chars().collect();
    let mut colon_fixed = String::with_capacity(out.len());
    for (idx, &c) in ochars.iter().enumerate() {
        if c == ':' && idx > 0 && ('\u{0900}'..='\u{0963}').contains(&ochars[idx - 1]) {
            colon_fixed.push('ः');
        } else {
            colon_fixed.push(c);
        }
    }
    out = apply_ordered_replacements(&colon_fixed, tables::APS_DV_CLEANUP);
    out = reorder_devanagari_short_i(&out);
    out = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&out, true));
    out = apply_ordered_replacements(&out, tables::APS_DV_CLEANUP);
    if convert_digits {
        out = to_devanagari_digits(&out);
    }
    out
}
