//! Converters for legacy IAST Roman-diacritic fonts (`Balaram`,
//! `TransIndicLS`, `MinionIndologist`/`TimesIndologist`, `URWPalladioSKT`,
//! LaTeX/dvips IAST, and Gaudiya cleanup).

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::common::translate_chars;
use crate::tables;

pub const BALARAM_FONT_FAMILIES: &[&str] = tables::BALARAM_FONT_FAMILIES;
pub const TRANSINDIC_FONT_FAMILIES: &[&str] = tables::TRANSINDIC_FONT_FAMILIES;
pub const INDOLOGIST_FONT_FAMILIES: &[&str] = tables::INDOLOGIST_FONT_FAMILIES;
pub const URWPALLADIOSKT_FONT_FAMILIES: &[&str] = tables::URWPALLADIOSKT_FONT_FAMILIES;

pub const BALARAM_CHAR_MAP: &[(&str, &str)] = tables::BALARAM_CHAR_MAP;
pub const URWPALLADIOSKT_CHAR_MAP: &[(&str, &str)] = tables::URWPALLADIOSKT_CHAR_MAP;
pub const GAUDIYA_WORD_FIXES: &[(&str, &str)] = tables::GAUDIYA_WORD_FIXES;
pub const UNDERDOT_MAP: &[(&str, &str)] = tables::UNDERDOT_MAP;
pub const OVERPRINT_MACRON_MAP: &[(&str, &str)] = tables::OVERPRINT_MACRON_MAP;
pub const OVERPRINT_ACUTE_MAP: &[(&str, &str)] = tables::OVERPRINT_ACUTE_MAP;
pub const INDOLOGIST_GLYPH_NAME_MAP: &[(&str, &str)] = tables::INDOLOGIST_GLYPH_NAME_MAP;

fn lookup<'a>(table: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    table.iter().find(|&&(k, _)| k == key).map(|&(_, v)| v)
}

pub fn decode_indologist_glyph_name(glyph_name: &str) -> Option<&'static str> {
    if glyph_name.is_empty() {
        return None;
    }
    lookup(tables::INDOLOGIST_GLYPH_NAME_MAP, glyph_name)
}

pub fn decode_urwpalladioskt(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    translate_chars(text, tables::URWPALLADIOSKT_CHAR_MAP_CHARS)
}

pub fn decode_balaram_iast(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    translate_chars(text, tables::BALARAM_CHAR_MAP_CHARS)
}

pub fn decode_latex_iast(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    // Map Adobe Expert PUA digits/small-caps
    let mut s: String = text
        .chars()
        .map(|c| {
            let cp = c as u32;
            if (0xF730..=0xF739).contains(&cp) || (0xF761..=0xF77A).contains(&cp) {
                char::from_u32(cp - 0xF700).unwrap_or(c)
            } else {
                c
            }
        })
        .collect();

    let sub_prefix_ws = |input: &str, prefix: char, table: &[(&str, &str)], combining: Option<char>| -> String {
        let cs: Vec<char> = input.chars().collect();
        let mut out = String::with_capacity(input.len());
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == prefix {
                let mut j = i + 1;
                while j < cs.len() && cs[j].is_whitespace() {
                    j += 1;
                }
                if j < cs.len() {
                    let ch_s = cs[j].to_string();
                    if let Some(comb) = combining {
                        let ok = match comb {
                            '\u{0308}' => matches!(cs[j], 'a' | 'A' | 'o' | 'O' | 'u' | 'U' | 'e' | 'E' | 'i' | 'I'),
                            '\u{0303}' => matches!(cs[j], 'n' | 'N' | 'a' | 'A' | 'o' | 'O'),
                            _ => false,
                        };
                        if ok {
                            let combined = format!("{}{comb}", cs[j]);
                            let nfc: String = combined.nfc().collect();
                            out.push_str(&nfc);
                            i = j + 1;
                            continue;
                        }
                    } else if let Some(val) = lookup(table, &ch_s) {
                        out.push_str(val);
                        i = j + 1;
                        continue;
                    }
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        out
    };

    s = sub_prefix_ws(&s, '¯', tables::LATEX_MACRON_MAP, None);
    s = sub_prefix_ws(&s, '˙', tables::LATEX_OVERDOT_MAP, None);
    s = sub_prefix_ws(&s, '´', tables::LATEX_ACUTE_MAP, None);
    s = sub_prefix_ws(&s, '¨', &[], Some('\u{0308}'));
    s = sub_prefix_ws(&s, '˜', &[], Some('\u{0303}'));

    // `([rRlL])\s*˚` and `˚\s*([rRlL])`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if matches!(cs[i], 'r' | 'R' | 'l' | 'L') {
                let mut j = i + 1;
                while j < cs.len() && cs[j].is_whitespace() {
                    j += 1;
                }
                if j < cs.len() && cs[j] == '˚' {
                    if let Some(v) = lookup(tables::UNDERDOT_MAP, &cs[i].to_string()) {
                        out.push_str(v);
                        i = j + 1;
                        continue;
                    }
                }
            } else if cs[i] == '˚' {
                let mut j = i + 1;
                while j < cs.len() && cs[j].is_whitespace() {
                    j += 1;
                }
                if j < cs.len() && matches!(cs[j], 'r' | 'R' | 'l' | 'L') {
                    if let Some(v) = lookup(tables::UNDERDOT_MAP, &cs[j].to_string()) {
                        out.push_str(v);
                        i = j + 1;
                        continue;
                    }
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    // Word-final `(?<=[aāiīuūeēoō])([hm])\.(?=\s|$|[,;:)\]’”\|∥])`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        let prev_ok = |c: char| matches!(c, 'a' | 'ā' | 'i' | 'ī' | 'u' | 'ū' | 'e' | 'ē' | 'o' | 'ō');
        let next_ok = |c: char| {
            c.is_whitespace() || matches!(c, ',' | ';' | ':' | ')' | ']' | '’' | '”' | '|' | '∥')
        };
        while i < cs.len() {
            if i > 0
                && prev_ok(cs[i - 1])
                && matches!(cs[i], 'h' | 'm')
                && cs.get(i + 1) == Some(&'.')
                && (i + 2 >= cs.len() || next_ok(cs[i + 2]))
            {
                if let Some(v) = lookup(tables::UNDERDOT_MAP, &cs[i].to_string()) {
                    out.push_str(v);
                    i += 2;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    let is_lower_iast = |c: char| {
        ('a'..='z').contains(&c)
            || matches!(c, 'ā' | 'ī' | 'ū' | 'ṛ' | 'ḷ' | 'ṅ' | 'ñ' | 'ṭ' | 'ḍ' | 'ṇ' | 'ś' | 'ṣ' | 'ḥ')
    };

    // `([stdnrl])\.\s*(?=[a-z...])`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if matches!(cs[i], 's' | 't' | 'd' | 'n' | 'r' | 'l') && cs.get(i + 1) == Some(&'.') {
                let mut j = i + 2;
                while j < cs.len() && cs[j].is_whitespace() {
                    j += 1;
                }
                if j < cs.len() && is_lower_iast(cs[j]) {
                    if let Some(v) = lookup(tables::UNDERDOT_MAP, &cs[i].to_string()) {
                        out.push_str(v);
                        i = j;
                        continue;
                    }
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    // `([STDNRLHM])\.(?=[a-z...])`
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if matches!(cs[i], 'S' | 'T' | 'D' | 'N' | 'R' | 'L' | 'H' | 'M')
                && cs.get(i + 1) == Some(&'.')
                && cs.get(i + 2).copied().map(is_lower_iast).unwrap_or(false)
            {
                if let Some(v) = lookup(tables::UNDERDOT_MAP, &cs[i].to_string()) {
                    out.push_str(v);
                    i += 2;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    // `\s+(?=[ṃṅ])` -> ""
    {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if cs[i].is_whitespace() {
                let mut j = i;
                while j < cs.len() && cs[j].is_whitespace() {
                    j += 1;
                }
                if j < cs.len() && matches!(cs[j], 'ṃ' | 'ṅ') {
                    i = j;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    s.nfc().collect()
}

pub fn decode_transindic_combining(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if i + 1 < cs.len() {
            let n = cs[i + 1];
            if matches!(c, 'n' | 'N' | 'r' | 'R' | 't' | 'T' | 'd' | 'D' | 's' | 'S' | 'h' | 'H' | 'l' | 'L' | 'm' | 'M')
                && matches!(n, '◊' | '¤' | 'ﬁ' | '»')
            {
                if let Some(v) = lookup(tables::UNDERDOT_MAP, &c.to_string()) {
                    out.push_str(v);
                    i += 2;
                    continue;
                }
            }
            if matches!(c, 'm' | 'M') && n == '≈' {
                out.push(if c == 'M' { 'Ṃ' } else { 'ṃ' });
                i += 2;
                continue;
            }
            if matches!(c, 'n' | 'N') && n == 'ƒ' {
                out.push(if c == 'N' { 'Ṅ' } else { 'ṅ' });
                i += 2;
                continue;
            }
            if matches!(c, 'l' | 'L') && n == '˜' {
                out.push(if c == 'L' { 'Ḻ' } else { 'ḻ' });
                i += 2;
                continue;
            }
            if matches!(c, 'n' | 'N') && n == '‰' {
                out.push(if c == 'N' { 'Ṉ' } else { 'ṉ' });
                i += 2;
                if i < cs.len() && matches!(cs[i], '\x04' | '\x06') {
                    i += 1;
                }
                continue;
            }
            if matches!(c, 'r' | 'R') && n == '\x06' {
                out.push(if c == 'R' { 'Ṟ' } else { 'ṟ' });
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out.replace("n≈", "ṅ")
        .replace("N≈", "Ṅ")
        .replace("mƒ", "ṃ")
        .replace("Mƒ", "Ṃ")
        .replace("o¥Ô", "ō")
        .replace("o¥", "ō")
        .replace("e¥", "ē")
        .replace('\x04', "")
        .replace('\x06', "")
}

/// Port of `gaudiya.to_iast`.
pub fn gaudiya_to_iast(text: &str) -> String {
    let mut t = text
        .replace('\u{0301}', "")
        .replace("\\-", "-")
        .replace("\\[", "[")
        .replace("\\]", "]");

    let map: HashMap<char, &str> = tables::BALARAM_CHAR_MAP_CHARS
        .iter()
        .copied()
        .filter(|&(c, _)| !matches!(c, 'ñ' | 'Ñ' | 'ÿ'))
        .collect();
    t = t
        .chars()
        .map(|c| map.get(&c).copied().map(str::to_string).unwrap_or_else(|| c.to_string()))
        .collect();

    for &(old, new) in tables::GAUDIYA_WORD_FIXES {
        if t.contains(old) {
            t = t.replace(old, new);
        }
    }
    t = t
        .replace("kṛṣñ", "kṛṣṇ")
        .replace("viṣñ", "viṣṇ")
        .replace("vaiṣñ", "vaiṣṇ")
        .replace("bhūñaṇa", "bhūṣaṇa");
    // `ñ(?=[ṭyṇmv])` -> `ṣ`
    {
        let cs: Vec<char> = t.chars().collect();
        let mut out = String::with_capacity(t.len());
        for (i, &c) in cs.iter().enumerate() {
            if c == 'ñ'
                && cs
                    .get(i + 1)
                    .map(|n| matches!(n, 'ṭ' | 'y' | 'ṇ' | 'm' | 'v'))
                    .unwrap_or(false)
            {
                out.push('ṣ');
            } else {
                out.push(c);
            }
        }
        t = out;
    }

    let nfc: String = t.nfc().collect();
    // `[ \t]+` -> `" "` and `\n{3,}` -> `\n\n`
    let mut spaced = String::with_capacity(nfc.len());
    let mut in_sp = false;
    let mut nl_count = 0usize;
    for c in nfc.chars() {
        if c == ' ' || c == '\t' {
            if !in_sp {
                spaced.push(' ');
                in_sp = true;
            }
            nl_count = 0;
        } else if c == '\n' {
            in_sp = false;
            nl_count += 1;
            if nl_count <= 2 {
                spaced.push('\n');
            }
        } else {
            in_sp = false;
            nl_count = 0;
            spaced.push(c);
        }
    }
    spaced
}
