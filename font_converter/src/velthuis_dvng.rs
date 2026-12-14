//! Decoder for TeX Velthuis `dvng` Type1 Devanāgarī fonts.

use std::collections::HashMap;

use crate::common::{
    cleanup_devanagari_sentinels, compose_devanagari_vowels, reorder_devanagari_repha,
    reorder_devanagari_short_i,
};
use crate::tables;

pub const VELTHUIS_DVNG_FONT_FAMILIES: &[&str] = tables::VELTHUIS_DVNG_FONT_FAMILIES;
pub const VELTHUIS_DVNG_GLYPH_NAME_MAP: &[(&str, &str)] = tables::VELTHUIS_DVNG_GLYPH_MAP;

pub fn decode_velthuis_dvng_glyph_name(glyph_name: &str) -> Option<&'static str> {
    if glyph_name.is_empty() {
        return None;
    }
    tables::VELTHUIS_DVNG_GLYPH_MAP
        .iter()
        .find(|&&(k, _)| k == glyph_name)
        .map(|&(_, v)| v)
}

pub fn finalize_velthuis_dvng_text(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    // ` +([ाीुूृॄेैोौंँः्]|्र)` -> `\1`
    let cs: Vec<char> = raw.chars().collect();
    let mut s = String::with_capacity(raw.len());
    let mut i = 0;
    let is_sp_follow = |c: char| matches!(c, 'ा' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ँ' | 'ः' | '्');
    while i < cs.len() {
        if cs[i] == ' ' {
            let mut j = i;
            while j < cs.len() && cs[j] == ' ' {
                j += 1;
            }
            if j < cs.len()
                && (is_sp_follow(cs[j])
                    || (cs[j] == '्' && cs.get(j + 1) == Some(&'र')))
            {
                i = j;
                continue;
            }
        }
        s.push(cs[i]);
        i += 1;
    }

    s = compose_devanagari_vowels(&s);
    s = reorder_devanagari_short_i(&s);
    s = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&s, true));

    // `([ािीुूृेैोौ])(्र)` -> `\2\1`
    let cs2: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut k = 0;
    while k < cs2.len() {
        if k + 2 < cs2.len()
            && matches!(cs2[k], 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ')
            && cs2[k + 1] == '्'
            && cs2[k + 2] == 'र'
        {
            out.push_str("्र");
            out.push(cs2[k]);
            k += 3;
        } else {
            out.push(cs2[k]);
            k += 1;
        }
    }
    out
}

pub fn decode_velthuis_dvng_glyph_names<S: AsRef<str>>(glyph_names: &[S]) -> String {
    let map: HashMap<&str, &str> = tables::VELTHUIS_DVNG_GLYPH_MAP.iter().copied().collect();
    let mut parts = String::new();
    for g in glyph_names {
        let gn = g.as_ref();
        if gn == " " {
            parts.push(' ');
        } else if let Some(&v) = map.get(gn) {
            parts.push_str(v);
        } else {
            parts.push_str(gn);
        }
    }
    finalize_velthuis_dvng_text(&parts)
}
