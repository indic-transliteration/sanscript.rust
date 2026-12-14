//! Converter for `Walkman-Chanakya-905` (and 901/902) Devanāgarī fonts.

use crate::common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, reorder_devanagari_repha,
    reorder_devanagari_short_i, to_devanagari_digits, SENTINEL_I, SENTINEL_I_ANUSVARA,
    SENTINEL_REPHA,
};
use crate::tables;

pub const WALKMAN_CHANAKYA_FONT_FAMILIES: &[&str] = tables::WALKMAN_CHANAKYA_FONT_FAMILIES;

pub fn decode_walkman_chanakya(text: &str, convert_digits: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    // 1. Remove stray space before dependent signs.
    let mut out = String::with_capacity(text.len());
    let cs: Vec<char> = text.chars().collect();
    let is_sp_drop = |c: char| {
        matches!(
            c,
            'k' | 'z' | 's' | 'S' | 'q' | 'w' | 'W' | 'a' | '¡' | '`' | '±' | 'Z' | 'Q' | '+'
                | '‚' | '¨' | '®' | '©' | 'h' | '¢' | 'ˇ' | '%' | '•' | '∙' | '·' | '~' | 'È'
                | 'Ê' | '›' | 'õ'
        )
    };
    for (i, &c) in cs.iter().enumerate() {
        if c == ' ' && i + 1 < cs.len() && is_sp_drop(cs[i + 1]) {
            continue;
        }
        out.push(c);
    }

    // 2. Pull Q, +, and ª before `[ZzsSqwa¡`~]+` / `[ZzsSqwa¡`]+`
    let pull = |input: &str, trigger: char, repl: &str, allow_tilde: bool| -> String {
        let chars: Vec<char> = input.chars().collect();
        let is_mid = |c: char| {
            matches!(c, 'Z' | 'z' | 's' | 'S' | 'q' | 'w' | 'a' | '¡' | '`')
                || (allow_tilde && c == '~')
        };
        let mut res = String::with_capacity(input.len());
        let mut i = 0;
        while i < chars.len() {
            if is_mid(chars[i]) {
                let mut j = i;
                while j < chars.len() && is_mid(chars[j]) {
                    j += 1;
                }
                if j < chars.len() && chars[j] == trigger {
                    res.push_str(repl);
                    res.extend(&chars[i..j]);
                    i = j + 1;
                    continue;
                }
            }
            res.push(chars[i]);
            i += 1;
        }
        res
    };
    out = pull(&out, 'Q', "Q", true);
    out = pull(&out, '+', "+", false);
    out = pull(&out, 'ª', "्र", false);

    out = apply_ordered_replacements(&out, tables::WALKMAN_CHANAKYA_REPLACEMENTS);
    out = out
        .replace('¯', &SENTINEL_I.to_string())
        .replace('f', &SENTINEL_I.to_string())
        .replace('Ł', &format!("र्{SENTINEL_I}"))
        .replace('Ż', &SENTINEL_I_ANUSVARA.to_string())
        .replace('Z', &SENTINEL_REPHA.to_string());

    out = reorder_devanagari_short_i(&out);
    out = cleanup_devanagari_sentinels(&reorder_devanagari_repha(&out, true));

    // `([ािीुूृेैोौ])(्र)` -> `\2\1`
    {
        let cs2: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs2.len() {
            if i + 2 < cs2.len()
                && matches!(cs2[i], 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ')
                && cs2[i + 1] == '्'
                && cs2[i + 2] == 'र'
            {
                s.push_str("्र");
                s.push(cs2[i]);
                i += 3;
            } else {
                s.push(cs2[i]);
                i += 1;
            }
        }
        out = s;
    }

    // `([ंँ॰])([ािीुूृेैोौ])` -> `\2\1`
    {
        let cs2: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs2.len() {
            if i + 1 < cs2.len()
                && matches!(cs2[i], 'ं' | 'ँ' | '॰')
                && matches!(cs2[i + 1], 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ')
            {
                s.push(cs2[i + 1]);
                s.push(cs2[i]);
                i += 2;
            } else {
                s.push(cs2[i]);
                i += 1;
            }
        }
        out = s;
    }

    // `([ािीुूृेैोौंँ])([ािीुूृेैोौ])` -> `\1`
    {
        let cs2: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs2.len() {
            if i + 1 < cs2.len()
                && matches!(cs2[i], 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ँ')
                && matches!(cs2[i + 1], 'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'े' | 'ै' | 'ो' | 'ौ')
            {
                s.push(cs2[i]);
                i += 2;
            } else {
                s.push(cs2[i]);
                i += 1;
            }
        }
        out = s;
    }

    // `([0-9])ण्` -> `\1.` and `ण्([0-9])` -> `.\1`
    {
        let cs2: Vec<char> = out.chars().collect();
        let mut s = String::with_capacity(out.len());
        let mut i = 0;
        while i < cs2.len() {
            if i + 2 < cs2.len()
                && cs2[i].is_ascii_digit()
                && cs2[i + 1] == 'ण'
                && cs2[i + 2] == '्'
            {
                s.push(cs2[i]);
                s.push('.');
                i += 3;
            } else if i + 2 < cs2.len()
                && cs2[i] == 'ण'
                && cs2[i + 1] == '्'
                && cs2[i + 2].is_ascii_digit()
            {
                s.push('.');
                s.push(cs2[i + 2]);
                i += 3;
            } else {
                s.push(cs2[i]);
                i += 1;
            }
        }
        out = s;
    }

    if convert_digits {
        out = to_devanagari_digits(&out);
    }
    out
}
