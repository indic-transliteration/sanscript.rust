//! Converter for Modular Infotech `SHREE-DEV7` legacy Devanāgarī fonts.

use crate::common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, is_dev_cons,
    reorder_devanagari_repha, reorder_devanagari_short_i, to_devanagari_digits, translate_chars,
    SENTINEL_DOLLAR_STEM, SENTINEL_REPHA, SENTINEL_REPHA_ANUSVARA,
};
use crate::tables;

pub const SHREE_DEV7_FONT_FAMILIES: &[&str] = tables::SHREE_DEV7_FONT_FAMILIES;

pub fn decode_shree_dev7(text: &str, convert_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let s = apply_ordered_replacements(text, tables::SHREE_DEV7_MULTI);
    let mut s = translate_chars(&s, tables::SHREE_DEV7_SINGLE_CHARS);

    // Resolve '$' right-stem completions: `([कफ]्|क्त्|क्व्|क्क्)([matras]*){DOLLAR}`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        let is_stem_mid = |c: char| {
            matches!(
                c,
                'ु' | 'ू' | 'ृ' | 'ॄ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ँ'
            ) || c == SENTINEL_REPHA
                || c == SENTINEL_REPHA_ANUSVARA
        };
        while i < cs.len() {
            let prefix_len: Option<usize> = if i + 3 <= cs.len()
                && cs[i] == 'क'
                && cs[i + 1] == '्'
                && matches!(cs[i + 2], 'त' | 'व' | 'क')
                && cs.get(i + 3) == Some(&'्')
            {
                Some(4)
            } else if i + 2 <= cs.len() && matches!(cs[i], 'क' | 'फ') && cs[i + 1] == '्' {
                Some(2)
            } else {
                None
            };
            if let Some(plen) = prefix_len {
                let mut j = i + plen;
                while j < cs.len() {
                    if is_stem_mid(cs[j]) {
                        j += 1;
                    } else if cs[j] == '्' && cs.get(j + 1) == Some(&'र') {
                        j += 2;
                    } else {
                        break;
                    }
                }
                if j < cs.len() && cs[j] == SENTINEL_DOLLAR_STEM {
                    out.extend(&cs[i..i + plen - 1]);
                    out.extend(&cs[i + plen..j]);
                    i = j + 1;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    s = s.replace(SENTINEL_DOLLAR_STEM, "");

    // `([कफ]्|क्त्|क्व्|क्क्)(?=[ुूृॄेैोौ])` -> drop trailing virama
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        let is_u_matra = |c: char| matches!(c, 'ु' | 'ू' | 'ृ' | 'ॄ' | 'े' | 'ै' | 'ो' | 'ौ');
        while i < cs.len() {
            let prefix_len: Option<usize> = if i + 4 <= cs.len()
                && cs[i] == 'क'
                && cs[i + 1] == '्'
                && matches!(cs[i + 2], 'त' | 'व' | 'क')
                && cs[i + 3] == '्'
                && i + 4 < cs.len()
                && is_u_matra(cs[i + 4])
            {
                Some(4)
            } else if i + 2 < cs.len()
                && matches!(cs[i], 'क' | 'फ')
                && cs[i + 1] == '्'
                && is_u_matra(cs[i + 2])
            {
                Some(2)
            } else {
                None
            };
            if let Some(plen) = prefix_len {
                out.extend(&cs[i..i + plen - 1]);
                i += plen;
            } else {
                out.push(cs[i]);
                i += 1;
            }
        }
        s = out;
    }

    // `़({DEV_CONS})` -> `\1़`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if i + 1 < cs.len() && cs[i] == '़' && is_dev_cons(cs[i + 1]) {
                out.push(cs[i + 1]);
                out.push('़');
                i += 2;
            } else {
                out.push(cs[i]);
                i += 1;
            }
        }
        s = out;
    }

    s = s
        .replace("्ा", "")
        .replace("ाॅ", "ॉ")
        .replace("ांे", "ों")
        .replace("ांै", "ौं")
        .replace("ाे", "ो")
        .replace("ाै", "ौ")
        .replace("ाें", "ों")
        .replace("ाैं", "ौं")
        .replace("््", "्");

    s = reorder_devanagari_short_i(&s);
    s = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&s, true));

    // `([ंँ]+)([ािीुूृॄॅेैोौ]+)` -> `\2\1`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        let is_m = |c: char| matches!(c, 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'ॅ' | 'े' | 'ै' | 'ो' | 'ौ');
        while i < cs.len() {
            if matches!(cs[i], 'ं' | 'ँ') {
                let mut j = i;
                while j < cs.len() && matches!(cs[j], 'ं' | 'ँ') {
                    j += 1;
                }
                if j < cs.len() && is_m(cs[j]) {
                    let mut k = j;
                    while k < cs.len() && is_m(cs[k]) {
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
        s = out;
    }

    if convert_digits {
        s = to_devanagari_digits(&s);
    }
    s
}
