//! Ports of the Devanagari-scheme helpers from indic_transliteration's
//! `BrahmicScheme` / `DevanagariScheme` (`schemes/brahmic/__init__.py`)
//! and the base `Scheme` methods they rely on
//! (`schemes/__init__.py`).
//!
//! Only the Devanagari scheme is supported (the crate has no tables for
//! other Brahmic scripts); the Python methods are generic over Brahmic
//! schemes, but every value they consult (vowels, consonants, vowel
//! marks, yogavāhas, numerals, virama) is a Devanagari identity string
//! here. Where the Python takes a `scheme` object, the functions below
//! are Devanagari-only, except [`fix_lazy_anusvaara_for_scheme`],
//! [`force_lazy_anusvaara_for_scheme`] and
//! [`replace_terminal_anusvaara_for_scheme`], which transliterate via
//! Devanagari exactly like `Scheme`'s base-class methods (for the
//! schemes this crate supports).
//!
//! Patterns are matched with the crate's small regex engine
//! (`crate::regexmini`); functions taking a user pattern panic on a
//! pattern it cannot compile, mirroring Python raising `regex.error`.

use std::collections::HashMap;

use crate::regexmini::{py_isspace, Regex};
use crate::scheme::{scheme_by_name, SchemeDef};
use crate::tables;
use crate::Scheme;

/// Is `c` in the svara/accent class
/// `[\u1CD0-\u1CE8\u1CF9\u1CFA\uA8E0-\uA8F1\u0951-\u0954\u0957]`?
pub fn is_accent_char(c: char) -> bool {
    let cp = c as u32;
    (0x1cd0..=0x1ce8).contains(&cp)
        || (0x1cf9..=0x1cfa).contains(&cp)
        || (0xa8e0..=0xa8f1).contains(&cp)
        || (0x0951..=0x0954).contains(&cp)
        || cp == 0x0957
}

const VIRAMA: &str = "्";

/// Full Devanagari vowel -> dependent-mark map (including ऍ/ऑ, which
/// `tables::VOWEL_TO_MARK_DEV` omits).
const VOWEL_TO_MARK: &[(&str, &str)] = &[
    ("आ", "ा"),
    ("इ", "ि"),
    ("ई", "ी"),
    ("उ", "ु"),
    ("ऊ", "ू"),
    ("ऋ", "ृ"),
    ("ॠ", "ॄ"),
    ("ऌ", "ॢ"),
    ("ॡ", "ॣ"),
    ("ऎ", "ॆ"),
    ("ए", "े"),
    ("ऐ", "ै"),
    ("ऒ", "ॊ"),
    ("ओ", "ो"),
    ("औ", "ौ"),
    ("ऍ", "ॅ"),
    ("ऑ", "ॉ"),
];

fn mark_to_vowel(mark: &str) -> Option<&'static str> {
    VOWEL_TO_MARK
        .iter()
        .find(|(_, m)| *m == mark)
        .map(|(v, _)| *v)
}

fn vowel_to_mark(vowel: &str) -> &'static str {
    VOWEL_TO_MARK
        .iter()
        .find(|(v, _)| *v == vowel)
        .map(|(_, m)| *m)
        .unwrap_or("")
}

fn dev_value(table: &[(&'static str, &'static str)], dev: &str) -> Option<&'static str> {
    table.iter().find(|(d, _)| *d == dev).map(|(_, t)| *t)
}

fn is_dev_vowel(s: &str) -> bool {
    dev_value(tables::DEVANAGARI_VOWELS, s).is_some()
}

fn is_dev_consonant_str(s: &str) -> bool {
    dev_value(tables::DEVANAGARI_CONSONANTS, s).is_some()
        || dev_value(tables::DEVANAGARI_EXTRA_CONSONANTS, s).is_some()
}

fn is_yogavaaha_or_accent(letter: &str) -> bool {
    // Python: letter in yogavaahas.values() / accents.values() /
    // candra.values(), or regex.match(YOGAVAAHAS/ACCENTS, letter)
    // (anchored at the start, so the first character decides for
    // multi-character letters).
    if dev_value(tables::DEVANAGARI_YOGAVAAHAS, letter).is_some()
        || dev_value(tables::DEVANAGARI_ACCENTS, letter).is_some()
        || letter == "ॅ"
    {
        return true;
    }
    if let Some(c) = letter.chars().next() {
        let cp = c as u32;
        if (0x0900..=0x0903).contains(&cp)
            || (0xa8f2..=0xa8f7).contains(&cp)
            || (0x1ce9..=0x1cf6).contains(&cp)
        {
            return true;
        }
        if is_accent_char(c) {
            return true;
        }
    }
    false
}

/// The Python `split_vyanjanas_and_svaras` default skip pattern.
pub const DEFAULT_SKIP_PATTERN: &str = r"\+\+\+\(.+?\)\+\+\+";

fn split_no_skip(text: &str) -> Vec<String> {
    let mut letters: Vec<String> = Vec::new();
    for ch in text.chars() {
        let letter = ch.to_string();
        if let Some(vowel) = mark_to_vowel(&letter) {
            if !letters.is_empty() {
                letters.last_mut().unwrap().push_str(VIRAMA);
            }
            letters.push(vowel.to_string());
        } else if is_yogavaaha_or_accent(&letter) || letter == VIRAMA {
            if !letters.is_empty() {
                letters.last_mut().unwrap().push_str(&letter);
            } else {
                letters.push(letter);
            }
        } else {
            letters.push(letter);
        }
    }
    let candrabindu_tail = format!("{VIRAMA}{}", "ँ");
    let mut out_letters: Vec<String> = Vec::new();
    for letter in &letters {
        let letter_chars: Vec<char> = letter.chars().collect();
        if is_dev_consonant_str(letter) {
            out_letters.push(letter.clone());
            out_letters.last_mut().unwrap().push_str(VIRAMA);
            out_letters.push("अ".to_string());
        } else if is_yogavaaha_or_accent(letter) || letter.contains(&candrabindu_tail) {
            if !out_letters.is_empty() {
                out_letters.last_mut().unwrap().push_str(letter);
            } else {
                out_letters.push(letter.clone());
            }
        } else if letter_chars.len() >= 2
            && is_dev_consonant_str(&letter_chars[0].to_string())
            && (is_yogavaaha_or_accent(&letter_chars[1].to_string())
                || is_yogavaaha_or_accent(&letter_chars[letter_chars.len() - 1].to_string()))
            && !letter.ends_with(&candrabindu_tail)
        {
            // Cases like kaH.  (Python requires the last two chars to
            // differ from virama+candrabindu; `ends_with` is the exact
            // `letter[-2:] != ...` test for len >= 2.)
            out_letters.push(letter_chars[0].to_string());
            out_letters.last_mut().unwrap().push_str(VIRAMA);
            let rest: String = letter_chars[1..].iter().collect();
            out_letters.push(format!("अ{rest}"));
        } else {
            out_letters.push(letter.clone());
        }
    }
    out_letters
}

/// Port of `BrahmicScheme.split_vyanjanas_and_svaras` (Devanagari).
///
/// `skip_pattern`: `Some(p)` splits `text` on `p` first (keeping matched
/// segments as single letters), like Python; `None` is Python's
/// `skip_pattern=None`.  Note Python's `regex.split` with a capturing
/// wrapper keeps only the whole match as a segment for the patterns
/// used here, which is what is replicated.
pub fn split_vyanjanas_and_svaras(text: &str, skip_pattern: Option<&str>) -> Vec<String> {
    if let Some(pattern) = skip_pattern {
        let re = Regex::new(&format!("({pattern})"))
            .unwrap_or_else(|e| panic!("bad skip_pattern {pattern:?}: {e}"));
        let matches = re.find_iter(text);
        if !matches.is_empty() {
            let mut segments: Vec<String> = Vec::new();
            let mut last = 0usize;
            for m in &matches {
                segments.push(text[last..m.start_byte()].to_string());
                segments.push(text[m.start_byte()..m.end_byte()].to_string());
                last = m.end_byte();
            }
            segments.push(text[last..].to_string());
            if segments.len() > 1 {
                let whole_re = Regex::new(pattern)
                    .unwrap_or_else(|e| panic!("bad skip_pattern {pattern:?}: {e}"));
                let mut letters: Vec<String> = Vec::new();
                for segment in &segments {
                    if whole_re.captures_at(segment, 0).is_some() {
                        letters.push(segment.clone());
                    } else {
                        letters.extend(split_no_skip(segment));
                    }
                }
                return letters;
            }
        }
    }
    split_no_skip(text)
}

/// `split_vyanjanas_and_svaras` with the Python default skip pattern.
pub fn split_vyanjanas_and_svaras_default(text: &str) -> Vec<String> {
    split_vyanjanas_and_svaras(text, Some(DEFAULT_SKIP_PATTERN))
}

/// `BrahmicScheme.get_consonant_letters` (Devanagari).
pub fn get_consonant_letters(text: &str) -> Vec<String> {
    split_vyanjanas_and_svaras_default(text)
        .iter()
        .map(|letter| letter.replace(VIRAMA, ""))
        .filter(|letter| is_dev_consonant_str(letter))
        .collect()
}

/// Port of `BrahmicScheme.get_adjacent_syllable_index` (Devanagari) with
/// a pre-compiled pauses pattern.
pub(crate) fn get_adjacent_syllable_index_compiled(
    start_index: i64,
    letters: &[String],
    direction: i64,
    pauses_pattern: &Regex,
) -> Option<usize> {
    let mut current_index = start_index + direction;
    while current_index >= 0 && (current_index as usize) < letters.len() {
        let idx = current_index as usize;
        if pauses_pattern.is_fullmatch(&letters[idx]) {
            return None;
        } else if letters[idx]
            .chars()
            .next()
            .map(|c| is_dev_vowel(&c.to_string()))
            .unwrap_or(false)
        {
            return Some(idx);
        }
        current_index += direction;
    }
    None
}

/// `BrahmicScheme.get_adjacent_syllable_index` (Devanagari); `pauses` is
/// a pattern string (Python also accepts a compiled pattern).
pub fn get_adjacent_syllable_index(
    start_index: i64,
    letters: &[String],
    direction: i64,
    pauses: &str,
) -> Option<usize> {
    let re = Regex::new(pauses).unwrap_or_else(|e| panic!("bad pauses pattern {pauses:?}: {e}"));
    get_adjacent_syllable_index_compiled(start_index, letters, direction, &re)
}

/// Port of `BrahmicScheme.join_strings` (Devanagari, `do_sandhi=False`).
pub fn join_strings(strings: &[String]) -> String {
    join_strings_with_sandhi(strings, false)
}

/// `BrahmicScheme.join_strings` with the `do_sandhi` flag.  When
/// `do_sandhi` is true the Python implementation calls the external
/// `sandhi` package and falls back to plain concatenation when it is
/// unavailable; this port always uses that fallback (documented
/// deviation: no sandhi package is available here).
pub fn join_strings_with_sandhi(strings: &[String], do_sandhi: bool) -> String {
    let _ = do_sandhi;
    let mut out_text = String::new();
    for letter in strings {
        let first = letter.chars().next();
        let joins = first
            .map(|c| is_dev_vowel(&c.to_string()))
            .unwrap_or(false)
            && out_text.ends_with(VIRAMA);
        if joins {
            out_text.pop();
            let fc = first.unwrap().to_string();
            out_text.push_str(vowel_to_mark(&fc));
            let rest: String = letter.chars().skip(1).collect();
            if !rest.is_empty() {
                out_text.push_str(&rest);
            }
        } else {
            out_text.push_str(letter);
        }
    }
    out_text
}

/// Port of `BrahmicScheme.join_post_viraama` (Devanagari).
pub fn join_post_viraama(text: &str) -> String {
    let mut text_out = text.to_string();
    // regex.finditer(rf"(.{VIRAMA})[\s-]*(\S)", overlapped=True)
    let chars: Vec<char> = text.chars().collect();
    let mut matches: Vec<(String, String, String)> = Vec::new(); // (whole, g1, g2)
    for start in 0..chars.len() {
        if start + 1 < chars.len() && chars[start + 1] == '्' {
            let g1: String = chars[start..=start + 1].iter().collect();
            let mut j = start + 2;
            while j < chars.len() && (py_isspace(chars[j]) || chars[j] == '-') {
                j += 1;
            }
            if j < chars.len() && !py_isspace(chars[j]) {
                let whole: String = chars[start..=j].iter().collect();
                matches.push((whole, g1, chars[j].to_string()));
            }
        }
    }
    for (whole, g1, g2) in &matches {
        let replacement = join_strings(&[g1.clone(), g2.clone()]);
        text_out = text_out.replace(whole, &replacement);
    }
    // regex.sub(r"[\s-]*ऽ", "ऽ", text_out)
    let mut out = String::with_capacity(text_out.len());
    let mut pending = String::new();
    for c in text_out.chars() {
        if py_isspace(c) || c == '-' {
            pending.push(c);
        } else if c == 'ऽ' {
            pending.clear();
            out.push(c);
        } else {
            out.push_str(&pending);
            pending.clear();
            out.push(c);
        }
    }
    out.push_str(&pending);
    // regex.sub("-", "", ...)
    out.retain(|c| c != '-');
    out
}

/// Port of `BrahmicScheme.do_vyanjana_svara_join` (Devanagari).
/// Panics (like Python's `ValueError`) if `svaraadi` does not start
/// with a vowel.
pub fn do_vyanjana_svara_join(vyanjanaanta: &str, svaraadi: &str) -> String {
    let first = svaraadi.chars().next();
    match first {
        Some(c) if is_dev_vowel(&c.to_string()) => {
            let stem: String = vyanjanaanta.chars().take(vyanjanaanta.chars().count().saturating_sub(1)).collect();
            let rest: String = svaraadi.chars().skip(1).collect();
            format!("{}{}{}", stem, vowel_to_mark(&c.to_string()), rest)
        }
        _ => panic!("{svaraadi} is not svaraadi."),
    }
}

/// `BrahmicScheme.get_numerals` (Devanagari): the Devanagari digits.
pub fn get_numerals() -> Vec<String> {
    ("०१२३४५६७८९").chars().map(|c| c.to_string()).collect()
}

/// `BrahmicScheme.apply_roman_numerals` (Devanagari).
pub fn apply_roman_numerals(in_string: &str) -> String {
    let mut out = in_string.to_string();
    for (numeral, native) in get_numerals().iter().enumerate() {
        out = out.replace(native.as_str(), &numeral.to_string());
    }
    out
}

/// Is `c` a Unicode decimal digit (Python regex `\d`)?
pub(crate) fn is_decimal_digit(c: char) -> bool {
    crate::regexmini::is_nd_pub(c)
}

/// `BrahmicScheme.remove_numerals` (Devanagari).
pub fn remove_numerals(in_string: &str) -> String {
    in_string
        .chars()
        .filter(|c| !is_decimal_digit(*c))
        .collect()
}

/// `BrahmicScheme.dot_for_numeric_ids` (Devanagari).
pub fn dot_for_numeric_ids(in_string: &str) -> String {
    let chars: Vec<char> = in_string.chars().collect();
    let mut out = String::with_capacity(in_string.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '।'
            && i > 0
            && is_decimal_digit(chars[i - 1])
            && i + 1 < chars.len()
            && is_decimal_digit(chars[i + 1])
        {
            out.push('.');
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

/// `BrahmicScheme.remove_svaras` (Devanagari).
pub fn remove_svaras(in_string: &str) -> String {
    let chars: Vec<char> = in_string.chars().collect();
    let mut out = String::with_capacity(in_string.len());
    let mut i = 0;
    while i < chars.len() {
        if (chars[i] == '१' || chars[i] == '३')
            && i + 1 < chars.len()
            && is_accent_char(chars[i + 1])
        {
            i += 2;
            while i < chars.len() && is_accent_char(chars[i]) {
                i += 1;
            }
            continue;
        }
        if !is_accent_char(chars[i]) {
            out.push(chars[i]);
        }
        i += 1;
    }
    out.replace('\u{a8f3}', "ं")
}

/// `BrahmicScheme.remove_punctuation` (Devanagari).
pub fn remove_punctuation(in_string: &str) -> String {
    in_string
        .chars()
        .filter(|c| !matches!(c, '.' | '।' | '॥' | ':' | '-'))
        .collect()
}

/// Strip Vedic svara marks in any named scheme (via Devanagari when needed).
pub fn remove_svaras_for_scheme_name(scheme_name: &str, in_string: &str) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(remove_svaras(in_string));
    }
    let _ = scheme_by_name(scheme_name)?;
    let dev = crate::transliterate_named(in_string, scheme_name, "devanagari")?;
    let stripped = remove_svaras(&dev);
    crate::transliterate_named(&stripped, "devanagari", scheme_name)
}

/// Strip sentence/verse punctuation (`.`, `।`, `॥`, `:`, `-`, plus the scheme's
/// own danda/double-danda if any) in any named scheme.
pub fn remove_punctuation_for_scheme_name(scheme_name: &str, in_string: &str) -> Option<String> {
    let def = scheme_by_name(scheme_name)?;
    let mut extras: Vec<char> = Vec::new();
    for canonical in ["।", "॥"] {
        if let Some(tok) = def.get("symbols", canonical) {
            for c in tok.chars() {
                if !extras.contains(&c) {
                    extras.push(c);
                }
            }
        }
    }
    Some(
        in_string
            .chars()
            .filter(|c| !matches!(c, '.' | '।' | '॥' | ':' | '-') && !extras.contains(c))
            .collect(),
    )
}

/// `DevanagariScheme.fix_lazy_visarga`.
pub fn fix_lazy_visarga(data_in: &str) -> String {
    // regex.sub(r'ः( *)([क-ङ])', r'ᳵ\1\2') then
    // regex.sub(r'ः( *)([प-म])', r'ᳶ\1\2')
    let apply = |text: &str, repl: char, lo: char, hi: char| -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == 'ः' {
                let mut j = i + 1;
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && (lo..=hi).contains(&chars[j]) {
                    out.push(repl);
                    for sp in &chars[i + 1..j] {
                        out.push(*sp);
                    }
                    out.push(chars[j]);
                    i = j + 1;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    };
    let out = apply(data_in, 'ᳵ', 'क', 'ङ');
    apply(&out, 'ᳶ', 'प', 'म')
}

/// `DevanagariScheme.fix_lazy_anusvaara` with `ignore_padaanta=False`
/// (the direct regex version; `omit_sam` adds a `(?<!स)` guard).
fn fix_lazy_anusvaara_direct(data_in: &str, omit_sam: bool, omit_yrl: bool) -> String {
    let mut out = data_in.replace("ंऽ", "ऽं");
    // Each pass: pattern `ं( *)(class)`, replacement nasal + spaces +
    // consonant (or, for the yrl pass, consonant+virama+candrabindu +
    // spaces + consonant).  `omit_sam` guards on the character before
    // the ं in the pass's input.
    let apply = |text: &str,
                 nasal_for: &dyn Fn(char) -> String,
                 class: &dyn Fn(char) -> bool|
     -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut res = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == 'ं' && (!omit_sam || i == 0 || chars[i - 1] != 'स') {
                let mut j = i + 1;
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && class(chars[j]) {
                    res.push_str(&nasal_for(chars[j]));
                    for _ in i + 1..j {
                        res.push(' ');
                    }
                    res.push(chars[j]);
                    i = j + 1;
                    continue;
                }
            }
            res.push(chars[i]);
            i += 1;
        }
        res
    };
    out = apply(&out, &|_| "ङ्".to_string(), &|c| ('क'..='ङ').contains(&c));
    out = apply(&out, &|_| "ञ्".to_string(), &|c| ('च'..='ञ').contains(&c));
    out = apply(&out, &|_| "न्".to_string(), &|c| ('त'..='न').contains(&c));
    out = apply(&out, &|_| "ण्".to_string(), &|c| ('ट'..='ण').contains(&c));
    out = apply(&out, &|_| "म्".to_string(), &|c| ('प'..='म').contains(&c));
    // regex.sub('ं$', 'म्'): at end of string or before a final newline.
    if out.ends_with('ं') {
        out.pop();
        out.push_str("म्");
    } else if out.ends_with("ं\n") {
        let stem = out[..out.len() - "ं\n".len()].to_string();
        out = format!("{stem}म्\n");
    }
    if !omit_yrl {
        out = apply(
            &out,
            &|c| format!("{}्ँ", c),
            &|c| matches!(c, 'य' | 'ल' | 'व'),
        );
    }
    out
}

/// `Scheme.fix_lazy_anusvaara_except_padaantas`, with per-word fixing by
/// the given named scheme.
fn fix_lazy_anusvaara_except_padaantas_for_name(
    scheme_name: &str,
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
) -> Option<String> {
    if crate::scheme_by_name(scheme_name).is_none() {
        return None;
    }
    let mut lines_out: Vec<String> = Vec::new();
    for line in data_in.split('\n') {
        let initial_space: String = line.chars().take_while(|&c| py_isspace(c)).collect();
        let final_space: String = line.chars().rev().take_while(|&c| py_isspace(c)).collect();
        let words: Vec<&str> = line.split(|c: char| py_isspace(c)).filter(|w| !w.is_empty()).collect();
        let mut fixed_words: Vec<String> = Vec::new();
        for word in words {
            if word.ends_with('ं') {
                let stem = &word[..word.len() - 'ं'.len_utf8()];
                let mut fixed = fix_lazy_anusvaara_for_scheme_name(
                    scheme_name,
                    stem,
                    omit_sam,
                    omit_yrl,
                    false,
                )?;
                fixed.push('ं');
                fixed_words.push(fixed);
            } else {
                fixed_words.push(fix_lazy_anusvaara_for_scheme_name(
                    scheme_name,
                    word,
                    omit_sam,
                    omit_yrl,
                    false,
                )?);
            }
        }
        lines_out.push(format!("{}{}{}", initial_space, fixed_words.join(" "), final_space));
    }
    Some(lines_out.join("\n"))
}

/// `Scheme.fix_lazy_anusvaara_except_padaantas`, with per-word fixing by
/// the given scheme (via [`fix_lazy_anusvaara_for_scheme`] with
/// `ignore_padaanta=false`, exactly as the Python base class does).
fn fix_lazy_anusvaara_except_padaantas_for(
    scheme: Scheme,
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
) -> String {
    fix_lazy_anusvaara_except_padaantas_for_name(scheme.name(), data_in, omit_sam, omit_yrl)
        .expect("enum scheme names are built in")
}

/// `Scheme.fix_lazy_anusvaara_except_padaantas` for Devanagari text.
pub fn fix_lazy_anusvaara_except_padaantas(
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
) -> String {
    fix_lazy_anusvaara_except_padaantas_for(Scheme::Devanagari, data_in, omit_sam, omit_yrl)
}

/// `DevanagariScheme.fix_lazy_anusvaara`.
pub fn fix_lazy_anusvaara(
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
    ignore_padaanta: bool,
) -> String {
    if ignore_padaanta {
        fix_lazy_anusvaara_except_padaantas(data_in, omit_sam, omit_yrl)
    } else {
        fix_lazy_anusvaara_direct(data_in, omit_sam, omit_yrl)
    }
}

/// `Scheme.fix_lazy_anusvaara` for any named scheme (`None` if unknown).
pub fn fix_lazy_anusvaara_for_scheme_name(
    scheme_name: &str,
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
    ignore_padaanta: bool,
) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(fix_lazy_anusvaara(data_in, omit_sam, omit_yrl, ignore_padaanta));
    }
    if ignore_padaanta {
        return fix_lazy_anusvaara_except_padaantas_for_name(
            scheme_name,
            data_in,
            omit_sam,
            omit_yrl,
        );
    }
    let deva = crate::transliterate_named(data_in, scheme_name, "devanagari")?;
    let fixed = fix_lazy_anusvaara(&deva, omit_sam, omit_yrl, true);
    crate::transliterate_named(&fixed, "devanagari", scheme_name)
}

/// `Scheme.fix_lazy_anusvaara` for any scheme this crate supports,
/// mirroring the Python dispatch (base class transliterates to
/// Devanagari; `DevanagariScheme` overrides with the direct version).
pub fn fix_lazy_anusvaara_for_scheme(
    scheme: Scheme,
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
    ignore_padaanta: bool,
) -> String {
    fix_lazy_anusvaara_for_scheme_name(scheme.name(), data_in, omit_sam, omit_yrl, ignore_padaanta)
        .expect("enum scheme names are built in")
}

/// `DevanagariScheme.force_lazy_anusvaara`.
pub fn force_lazy_anusvaara(data_in: &str) -> String {
    // Sequential regex passes, mirroring the Python substitutions.
    let apply_nasal = |text: &str, nasal_prefix: &str, lo: char, hi: char| -> String {
        // pattern: `<nasal_prefix>( *)([lo-hi])` -> `ं` + spaces + consonant
        let chars: Vec<char> = text.chars().collect();
        let prefix: Vec<char> = nasal_prefix.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i..].starts_with(&prefix) {
                let mut j = i + prefix.len();
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && (lo..=hi).contains(&chars[j]) {
                    out.push('ं');
                    for _ in i + prefix.len()..j {
                        out.push(' ');
                    }
                    out.push(chars[j]);
                    i = j + 1;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    };
    let mut out = data_in.to_string();
    out = apply_nasal(&out, "ङ्", 'क', 'ङ');
    out = apply_nasal(&out, "ञ्", 'च', 'ञ');
    out = apply_nasal(&out, "न्", 'त', 'न');
    out = apply_nasal(&out, "ण्", 'ट', 'ण');
    out = apply_nasal(&out, "म्", 'प', 'म');
    if out.ends_with('ं') {
        out.pop();
        out.push_str("म्");
    } else if out.ends_with("ं\n") {
        let stem = out[..out.len() - "ं\n".len()].to_string();
        out = format!("{stem}म्\n");
    }
    // '[यलव]्ँ( *)([यलव])' -> 'ं' + spaces + consonant
    {
        let chars: Vec<char> = out.chars().collect();
        let mut res = String::with_capacity(out.len());
        let mut i = 0;
        while i < chars.len() {
            if matches!(chars[i], 'य' | 'ल' | 'व')
                && chars.get(i + 1) == Some(&'्')
                && chars.get(i + 2) == Some(&'ँ')
            {
                let mut j = i + 3;
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && matches!(chars[j], 'य' | 'ल' | 'व') {
                    res.push('ं');
                    for _ in i + 3..j {
                        res.push(' ');
                    }
                    res.push(chars[j]);
                    i = j + 1;
                    continue;
                }
            }
            res.push(chars[i]);
            i += 1;
        }
        out = res;
    }
    out
}

/// `Scheme.force_lazy_anusvaara` for any named scheme (`None` if unknown).
pub fn force_lazy_anusvaara_for_scheme_name(scheme_name: &str, data_in: &str) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(force_lazy_anusvaara(data_in));
    }
    let deva = crate::transliterate_named(data_in, scheme_name, "devanagari")?;
    let fixed = force_lazy_anusvaara(&deva);
    crate::transliterate_named(&fixed, "devanagari", scheme_name)
}

/// `Scheme.force_lazy_anusvaara` for any supported scheme (the Python
/// base class transliterates via Devanagari; `DevanagariScheme`
/// overrides with the direct version).
pub fn force_lazy_anusvaara_for_scheme(scheme: Scheme, data_in: &str) -> String {
    force_lazy_anusvaara_for_scheme_name(scheme.name(), data_in)
        .expect("enum scheme names are built in")
}

/// `Scheme.replace_terminal_anusvaara` for any named scheme (`None` if unknown).
pub fn replace_terminal_anusvaara_for_scheme_name(
    scheme_name: &str,
    data_in: &str,
) -> Option<String> {
    let deva = crate::transliterate_named(data_in, scheme_name, "devanagari")?;
    if let Some(stem) = deva.strip_suffix('ं') {
        let replaced = format!("{stem}म्");
        crate::transliterate_named(&replaced, "devanagari", scheme_name)
    } else {
        Some(data_in.to_string())
    }
}

/// `Scheme.replace_terminal_anusvaara` for any supported scheme.
pub fn replace_terminal_anusvaara_for_scheme(scheme: Scheme, data_in: &str) -> String {
    replace_terminal_anusvaara_for_scheme_name(scheme.name(), data_in)
        .expect("enum scheme names are built in")
}

/// `Scheme.replace_terminal_anusvaara` for Devanagari text.
pub fn replace_terminal_anusvaara(data_in: &str) -> String {
    replace_terminal_anusvaara_for_scheme(Scheme::Devanagari, data_in)
}

/// Devanagari `alternates` values, flattened (for `get_letters`).
const DEV_ALTERNATES_FLAT: &[&str] = &[
    "᳡", "क़", "ख़", "फ़", "ज़", "ऩ", "ड़", "ग़", "ढ़", "य़", "ऱ", "ऴ",
];

/// `BrahmicScheme.get_letters` (Devanagari).  Member order follows the
/// crate's tables (the Python order differs slightly; only set
/// membership is observable, e.g. in `add_accent_to_end`).
pub fn get_letters() -> Vec<String> {
    let mut letters: Vec<String> = Vec::new();
    fn push_values(letters: &mut Vec<String>, table: &[(&str, &str)]) {
        for (_, v) in table {
            letters.push(v.to_string());
        }
    }
    push_values(&mut letters, tables::DEVANAGARI_VOWELS);
    push_values(&mut letters, tables::DEVANAGARI_CONSONANTS);
    push_values(&mut letters, tables::DEVANAGARI_VOWEL_MARKS);
    push_values(&mut letters, tables::DEVANAGARI_YOGAVAAHAS);
    letters.push(VIRAMA.to_string());
    push_values(&mut letters, tables::DEVANAGARI_EXTRA_CONSONANTS);
    letters.push("ॐ".to_string());
    for a in DEV_ALTERNATES_FLAT {
        letters.push(a.to_string());
    }
    letters
}

// ---- Generic Brahmic helpers over any SchemeDef ----

struct BrahmicInfo<'a> {
    def: &'a SchemeDef,
    virama: String,
    inherent_a: String,
    candrabindu: String,
    vowels: Vec<String>,
    consonants: Vec<String>,
    extra_consonants: Vec<String>,
    yogavaahas: Vec<String>,
    accents: Vec<String>,
    candra: Vec<String>,
    vowel_to_mark: HashMap<String, String>,
    mark_to_vowel: HashMap<String, String>,
}

impl<'a> BrahmicInfo<'a> {
    fn from_def(def: &'a SchemeDef) -> Self {
        let vals = |g: &str| -> Vec<String> {
            def.group(g)
                .map(|ps| ps.iter().map(|(_, v)| v.clone()).collect())
                .unwrap_or_default()
        };
        let mut vowel_to_mark = HashMap::new();
        let mut mark_to_vowel = HashMap::new();
        for &(v_dev, m_dev) in crate::tables::VOWEL_TO_MARK_DEV {
            if let (Some(v), Some(m)) = (def.get("vowels", v_dev), def.get("vowel_marks", m_dev)) {
                vowel_to_mark.insert(v.to_string(), m.to_string());
                mark_to_vowel.insert(m.to_string(), v.to_string());
            }
        }
        BrahmicInfo {
            def,
            virama: def.get("virama", "्").unwrap_or("").to_string(),
            inherent_a: def.get("vowels", "अ").unwrap_or("").to_string(),
            candrabindu: def.get("yogavaahas", "ँ").unwrap_or("").to_string(),
            vowels: vals("vowels"),
            consonants: vals("consonants"),
            extra_consonants: vals("extra_consonants"),
            yogavaahas: vals("yogavaahas"),
            accents: vals("accents"),
            candra: vals("candra"),
            vowel_to_mark,
            mark_to_vowel,
        }
    }

    fn is_yogavaaha_or_accent(&self, letter: &str) -> bool {
        if self.yogavaahas.iter().any(|s| s == letter)
            || self.accents.iter().any(|s| s == letter)
            || self.candra.iter().any(|s| s == letter)
        {
            return true;
        }
        if let Some(c) = letter.chars().next() {
            let cp = c as u32;
            if (0x0900..=0x0903).contains(&cp)
                || (0xa8f2..=0xa8f7).contains(&cp)
                || (0x1ce9..=0x1cf6).contains(&cp)
                || is_accent_char(c)
            {
                return true;
            }
        }
        false
    }

    fn is_consonant(&self, s: &str) -> bool {
        self.consonants.iter().any(|c| c == s) || self.extra_consonants.iter().any(|c| c == s)
    }

    fn split_no_skip(&self, text: &str) -> Vec<String> {
        let mut letters: Vec<String> = Vec::new();
        for ch in text.chars() {
            let letter = ch.to_string();
            if let Some(vowel) = self.mark_to_vowel.get(&letter) {
                if let Some(last) = letters.last_mut() {
                    last.push_str(&self.virama);
                }
                letters.push(vowel.clone());
            } else if self.is_yogavaaha_or_accent(&letter) || letter == self.virama {
                if let Some(last) = letters.last_mut() {
                    last.push_str(&letter);
                } else {
                    letters.push(letter);
                }
            } else {
                letters.push(letter);
            }
        }
        let candrabindu_tail = format!("{}{}", self.virama, self.candrabindu);
        let mut out_letters: Vec<String> = Vec::new();
        for letter in &letters {
            let letter_chars: Vec<char> = letter.chars().collect();
            if self.is_consonant(letter) {
                out_letters.push(format!("{letter}{}", self.virama));
                out_letters.push(self.inherent_a.clone());
            } else if self.is_yogavaaha_or_accent(letter)
                || (!candrabindu_tail.is_empty() && letter.contains(&candrabindu_tail))
            {
                if let Some(last) = out_letters.last_mut() {
                    last.push_str(letter);
                } else {
                    out_letters.push(letter.clone());
                }
            } else if letter_chars.len() >= 2
                && self.is_consonant(&letter_chars[0].to_string())
                && (self.is_yogavaaha_or_accent(&letter_chars[1].to_string())
                    || self.is_yogavaaha_or_accent(&letter_chars[letter_chars.len() - 1].to_string()))
                && !letter.ends_with(&candrabindu_tail)
            {
                out_letters.push(format!("{}{}", letter_chars[0], self.virama));
                let rest: String = letter_chars[1..].iter().collect();
                out_letters.push(format!("{}{rest}", self.inherent_a));
            } else {
                out_letters.push(letter.clone());
            }
        }
        out_letters
    }

    fn split_vyanjanas_and_svaras(&self, text: &str, skip_pattern: Option<&str>) -> Vec<String> {
        if let Some(pattern) = skip_pattern {
            let re = Regex::new(&format!("({pattern})"))
                .unwrap_or_else(|e| panic!("bad skip_pattern {pattern:?}: {e}"));
            let matches = re.find_iter(text);
            if !matches.is_empty() {
                let mut segments = Vec::new();
                let mut last = 0usize;
                for m in &matches {
                    segments.push(text[last..m.start_byte()].to_string());
                    segments.push(text[m.start_byte()..m.end_byte()].to_string());
                    last = m.end_byte();
                }
                segments.push(text[last..].to_string());
                if segments.len() > 1 {
                    let whole_re = Regex::new(pattern)
                        .unwrap_or_else(|e| panic!("bad skip_pattern {pattern:?}: {e}"));
                    let mut out = Vec::new();
                    for seg in &segments {
                        if whole_re.captures_at(seg, 0).is_some() {
                            out.push(seg.clone());
                        } else {
                            out.extend(self.split_no_skip(seg));
                        }
                    }
                    return out;
                }
            }
        }
        self.split_no_skip(text)
    }

    fn join_strings(&self, strings: &[String]) -> String {
        let mut out_text = String::new();
        for letter in strings {
            let first = letter.chars().next();
            let joins = first
                .map(|c| {
                    let s = c.to_string();
                    self.vowels.iter().any(|v| v == &s)
                })
                .unwrap_or(false)
                && !self.virama.is_empty()
                && out_text.ends_with(&self.virama);
            if joins {
                for _ in 0..self.virama.chars().count() {
                    out_text.pop();
                }
                let fc = first.unwrap().to_string();
                if let Some(m) = self.vowel_to_mark.get(&fc) {
                    out_text.push_str(m);
                }
                let rest: String = letter.chars().skip(1).collect();
                out_text.push_str(&rest);
            } else {
                out_text.push_str(letter);
            }
        }
        out_text
    }

    fn do_vyanjana_svara_join(&self, vyanjanaanta: &str, svaraadi: &str) -> String {
        let first = svaraadi.chars().next();
        match first {
            Some(c) if self.vowels.iter().any(|v| v == &c.to_string()) => {
                let stem: String = vyanjanaanta
                    .chars()
                    .take(vyanjanaanta.chars().count().saturating_sub(1))
                    .collect();
                let mark = self
                    .vowel_to_mark
                    .get(&c.to_string())
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let rest: String = svaraadi.chars().skip(1).collect();
                format!("{stem}{mark}{rest}")
            }
            _ => panic!("{svaraadi} is not svaraadi."),
        }
    }

    fn get_numerals(&self) -> Vec<String> {
        "० १ २ ३ ४ ५ ६ ७ ८ ९"
            .split(' ')
            .filter_map(|d| self.def.get("symbols", d).map(|s| s.to_string()))
            .collect()
    }

    fn get_letters(&self) -> Vec<String> {
        let mut out = Vec::new();
        for g in [
            "vowels",
            "consonants",
            "vowel_marks",
            "yogavaahas",
            "virama",
            "extra_consonants",
        ] {
            if let Some(ps) = self.def.group(g) {
                out.extend(ps.iter().map(|(_, v)| v.clone()));
            }
        }
        if let Some(om) = self.def.get("symbols", "ॐ") {
            out.push(om.to_string());
        }
        for (_, vs) in &self.def.alternates {
            out.extend(vs.iter().cloned());
        }
        out
    }
}

pub fn split_vyanjanas_and_svaras_for_scheme_name(
    scheme_name: &str,
    text: &str,
    skip_pattern: Option<&str>,
) -> Option<Vec<String>> {
    if scheme_name == "devanagari" {
        return Some(split_vyanjanas_and_svaras(text, skip_pattern));
    }
    let def = scheme_by_name(scheme_name)?;
    Some(BrahmicInfo::from_def(def).split_vyanjanas_and_svaras(text, skip_pattern))
}

pub fn get_consonant_letters_for_scheme_name(
    scheme_name: &str,
    text: &str,
) -> Option<Vec<String>> {
    if scheme_name == "devanagari" {
        return Some(get_consonant_letters(text));
    }
    let def = scheme_by_name(scheme_name)?;
    let info = BrahmicInfo::from_def(def);
    let letters = info.split_vyanjanas_and_svaras(text, Some(DEFAULT_SKIP_PATTERN));
    Some(
        letters
            .into_iter()
            .map(|l| l.replace(&info.virama, ""))
            .filter(|l| info.consonants.iter().any(|c| c == l))
            .collect(),
    )
}

pub fn get_adjacent_syllable_index_for_scheme_name(
    scheme_name: &str,
    start_index: i64,
    letters: &[String],
    direction: i64,
    pauses: &str,
) -> Option<Option<usize>> {
    if scheme_name == "devanagari" {
        return Some(get_adjacent_syllable_index(start_index, letters, direction, pauses));
    }
    let def = scheme_by_name(scheme_name)?;
    let info = BrahmicInfo::from_def(def);
    let re = Regex::new(pauses).unwrap_or_else(|e| panic!("bad pauses pattern {pauses:?}: {e}"));
    let mut cur = start_index + direction;
    while cur >= 0 && (cur as usize) < letters.len() {
        let idx = cur as usize;
        if re.is_fullmatch(&letters[idx]) {
            return Some(None);
        }
        if letters[idx]
            .chars()
            .next()
            .map(|c| info.vowels.iter().any(|v| v == &c.to_string()))
            .unwrap_or(false)
        {
            return Some(Some(idx));
        }
        cur += direction;
    }
    Some(None)
}

pub fn join_strings_for_scheme_name(
    scheme_name: &str,
    strings: &[String],
) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(join_strings(strings));
    }
    let def = scheme_by_name(scheme_name)?;
    Some(BrahmicInfo::from_def(def).join_strings(strings))
}

pub fn join_post_viraama_for_scheme_name(
    scheme_name: &str,
    text: &str,
) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(join_post_viraama(text));
    }
    let def = scheme_by_name(scheme_name)?;
    let info = BrahmicInfo::from_def(def);
    let virama_ch = info.virama.chars().next()?;
    let mut text_out = text.to_string();
    let chars: Vec<char> = text.chars().collect();
    let mut matches: Vec<(String, String, String)> = Vec::new();
    for start in 0..chars.len() {
        if start + 1 < chars.len() && chars[start + 1] == virama_ch {
            let g1: String = chars[start..=start + 1].iter().collect();
            let mut j = start + 2;
            while j < chars.len() && (py_isspace(chars[j]) || chars[j] == '-') {
                j += 1;
            }
            if j < chars.len() && !py_isspace(chars[j]) {
                let whole: String = chars[start..=j].iter().collect();
                matches.push((whole, g1, chars[j].to_string()));
            }
        }
    }
    for (whole, g1, g2) in &matches {
        let replacement = info.join_strings(&[g1.clone(), g2.clone()]);
        text_out = text_out.replace(whole, &replacement);
    }
    let mut out = String::with_capacity(text_out.len());
    let mut pending = String::new();
    for c in text_out.chars() {
        if py_isspace(c) || c == '-' {
            pending.push(c);
        } else if c == 'ऽ' {
            pending.clear();
            out.push(c);
        } else {
            out.push_str(&pending);
            pending.clear();
            out.push(c);
        }
    }
    out.push_str(&pending);
    out.retain(|c| c != '-');
    Some(out)
}

pub fn do_vyanjana_svara_join_for_scheme_name(
    scheme_name: &str,
    vyanjanaanta: &str,
    svaraadi: &str,
) -> Option<String> {
    if scheme_name == "devanagari" {
        return Some(do_vyanjana_svara_join(vyanjanaanta, svaraadi));
    }
    let def = scheme_by_name(scheme_name)?;
    Some(BrahmicInfo::from_def(def).do_vyanjana_svara_join(vyanjanaanta, svaraadi))
}

pub fn get_numerals_for_scheme_name(scheme_name: &str) -> Option<Vec<String>> {
    let def = scheme_by_name(scheme_name)?;
    Some(BrahmicInfo::from_def(def).get_numerals())
}

pub fn apply_roman_numerals_for_scheme_name(
    scheme_name: &str,
    in_string: &str,
) -> Option<String> {
    let numerals = get_numerals_for_scheme_name(scheme_name)?;
    let mut out = in_string.to_string();
    for (i, n) in numerals.iter().enumerate() {
        if !n.is_empty() {
            out = out.replace(n.as_str(), &i.to_string());
        }
    }
    Some(out)
}

pub fn remove_numerals_for_scheme_name(
    scheme_name: &str,
    in_string: &str,
) -> Option<String> {
    let numerals = get_numerals_for_scheme_name(scheme_name)?;
    let native_chars: Vec<char> = numerals.iter().flat_map(|s| s.chars()).collect();
    Some(
        in_string
            .chars()
            .filter(|c| !is_decimal_digit(*c) && !native_chars.contains(c))
            .collect(),
    )
}

pub fn dot_for_numeric_ids_for_scheme_name(
    scheme_name: &str,
    in_string: &str,
) -> Option<String> {
    let numerals = get_numerals_for_scheme_name(scheme_name)?;
    let native_chars: Vec<char> = numerals.iter().flat_map(|s| s.chars()).collect();
    let is_num = |c: char| is_decimal_digit(c) || native_chars.contains(&c);
    let chars: Vec<char> = in_string.chars().collect();
    let mut out = String::with_capacity(in_string.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '।'
            && i > 0
            && is_num(chars[i - 1])
            && i + 1 < chars.len()
            && is_num(chars[i + 1])
        {
            out.push('.');
        } else {
            out.push(c);
        }
    }
    Some(out)
}

pub fn get_letters_for_scheme_name(scheme_name: &str) -> Option<Vec<String>> {
    if scheme_name == "devanagari" {
        return Some(get_letters());
    }
    let def = scheme_by_name(scheme_name)?;
    Some(BrahmicInfo::from_def(def).get_letters())
}

/// `DevanagariScheme.fix_numbered_vargiiya_vyanjanas`.
pub fn fix_numbered_vargiiya_vyanjanas(data_in: &str) -> String {
    const DEP_VOWEL: &str = r"\u093A-\u093B\u093E-\u094C \u094E-\u094F\u0955-\u0957\u0962-\u0963\uA8FF";
    const VIRAMA: &str = "्";
    let mut data_out = data_in.to_string();
    let sub_pat = |pat: &str, text: &str, f: &dyn Fn(&crate::regexmini::Match) -> String| -> String {
        let re = Regex::new(pat).unwrap();
        let ms = re.find_iter(text);
        if ms.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        for m in ms {
            out.push_str(&text[last..m.start_byte()]);
            out.push_str(&f(&m));
            last = m.end_byte();
        }
        out.push_str(&text[last..]);
        out
    };
    for (index, sup) in ['¹', '²', '³', '⁴', '⁵'].iter().enumerate() {
        for (from, to) in [("ग", "क"), ("ज", "च"), ("ड", "ट"), ("द", "त"), ("ब", "प")] {
            let pat = format!("{from}(?=[{VIRAMA}{DEP_VOWEL}]?{sup})");
            data_out = sub_pat(&pat, &data_out, &|_| to.to_string());
        }
        let pat = format!("([कचटतप])([{VIRAMA}{DEP_VOWEL}]?){sup}");
        data_out = sub_pat(&pat, &data_out, &|m| {
            let c = m.group_text(&data_out, 1).unwrap().chars().next().unwrap();
            let shifted = char::from_u32(c as u32 + index as u32).unwrap();
            let mid = m.group_text(&data_out, 2).unwrap_or("");
            format!("{shifted}{mid}")
        });
    }
    data_out
}

/// Apply Hindi schwa deletion (Ohala 1983): insert virama (`्`) where the
/// inherent `a` of a Devanagari consonant is silent.
///
/// Rules, per word:
/// 1. Word-final inherent schwa is dropped (`कमल` -> `कमल्`), unless the word
///    has only one vowel or the final consonant follows a conjunct (`चन्द्र`).
/// 2. Medial inherent schwa in context `V C _ C V` is dropped right-to-left
///    (`कदमताला` -> `कदम्ताला`). Consonants carrying anusvāra, visarga or
///    candrabindu are left untouched.
///
/// This rule is morphology-blind and must not be applied to Sanskrit text.
pub fn delete_schwa(text: &str) -> String {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Consonant,
        Vowel,
        Other,
    }
    struct Unit {
        kind: Kind,
        base: String,
        sign: String,
        yogavaaha: String,
    }

    let is_consonant = |c: char| {
        ('\u{0915}'..='\u{0939}').contains(&c) || ('\u{0958}'..='\u{095F}').contains(&c)
    };
    let is_vowel_sign_or_virama = |c: char| {
        c == '\u{094D}'
            || ('\u{093E}'..='\u{094C}').contains(&c)
            || ('\u{0962}'..='\u{0963}').contains(&c)
            || ('\u{093A}'..='\u{093B}').contains(&c)
            || ('\u{094E}'..='\u{094F}').contains(&c)
            || ('\u{0955}'..='\u{0957}').contains(&c)
    };
    let is_indep_vowel = |c: char| {
        ('\u{0904}'..='\u{0914}').contains(&c)
            || ('\u{0960}'..='\u{0961}').contains(&c)
            || ('\u{0972}'..='\u{0977}').contains(&c)
    };
    let is_yogavaaha = |c: char| ('\u{0900}'..='\u{0903}').contains(&c);

    let mut units: Vec<Unit> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if is_consonant(c) {
            let mut base = c.to_string();
            if chars.peek() == Some(&'\u{093C}') {
                base.push(chars.next().unwrap());
            }
            let sign = if chars.peek().is_some_and(|&n| is_vowel_sign_or_virama(n)) {
                chars.next().unwrap().to_string()
            } else {
                String::new()
            };
            let yogavaaha = if chars.peek().is_some_and(|&n| is_yogavaaha(n)) {
                chars.next().unwrap().to_string()
            } else {
                String::new()
            };
            units.push(Unit {
                kind: Kind::Consonant,
                base,
                sign,
                yogavaaha,
            });
        } else if is_indep_vowel(c) {
            let yogavaaha = if chars.peek().is_some_and(|&n| is_yogavaaha(n)) {
                chars.next().unwrap().to_string()
            } else {
                String::new()
            };
            units.push(Unit {
                kind: Kind::Vowel,
                base: c.to_string(),
                sign: String::new(),
                yogavaaha,
            });
        } else {
            units.push(Unit {
                kind: Kind::Other,
                base: c.to_string(),
                sign: String::new(),
                yogavaaha: String::new(),
            });
        }
    }

    let is_inherent = |u: &Unit| {
        u.kind == Kind::Consonant && u.sign.is_empty() && u.yogavaaha.is_empty()
    };
    let has_vowel = |u: &Unit| {
        u.kind == Kind::Vowel || (u.kind == Kind::Consonant && u.sign != VIRAMA)
    };

    let apply_word = |w: &mut [Unit]| {
        let n = w.len();
        if n >= 2
            && is_inherent(&w[n - 1])
            && w[n - 2].sign != VIRAMA
            && w.iter().filter(|u| has_vowel(u)).count() >= 2
        {
            w[n - 1].sign = VIRAMA.to_string();
        }
        if n >= 3 {
            for i in (1..=(n - 2)).rev() {
                if is_inherent(&w[i])
                    && has_vowel(&w[i - 1])
                    && w[i + 1].kind == Kind::Consonant
                    && has_vowel(&w[i + 1])
                {
                    w[i].sign = VIRAMA.to_string();
                }
            }
        }
    };

    let mut word_start: Option<usize> = None;
    for idx in 0..=units.len() {
        let is_break = idx == units.len() || units[idx].kind == Kind::Other;
        if is_break {
            if let Some(start) = word_start.take() {
                apply_word(&mut units[start..idx]);
            }
        } else if word_start.is_none() {
            word_start = Some(idx);
        }
    }

    let mut out = String::with_capacity(text.len());
    for u in &units {
        out.push_str(&u.base);
        out.push_str(&u.sign);
        out.push_str(&u.yogavaaha);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_join_basics() {
        assert_eq!(
            split_vyanjanas_and_svaras_default("सव्ँवसानः"),
            vec!["स्", "अव्ँ", "व्", "अ", "स्", "आ", "न्", "अः"]
        );
        assert_eq!(
            split_vyanjanas_and_svaras("सव्ँवसानः", None),
            split_vyanjanas_and_svaras_default("सव्ँवसानः")
        );
        assert_eq!(
            split_vyanjanas_and_svaras_default("स् ओ+++(=tick)+++ग्"),
            vec!["स्", " ", "ओ", "+++(=tick)+++", "ग्"]
        );
        let letters = split_vyanjanas_and_svaras_default("संस्कृतम्");
        assert_eq!(join_strings(&letters), "संस्कृतम्");
        assert_eq!(
            get_consonant_letters("संस्कृतम्"),
            vec!["स", "स", "क", "त", "म"]
        );
        assert_eq!(join_post_viraama("क् षत्रियः -ऽस्ति"), "क्षत्रियःऽस्ति");
        assert_eq!(do_vyanjana_svara_join("क्", "आ"), "का");
    }

    #[test]
    fn adjacent_syllable() {
        let letters = split_vyanjanas_and_svaras_default("अग्निमीळे । पुत्रः");
        assert_eq!(
            get_adjacent_syllable_index(0, &letters, 1, r"[।॥\n,;]+"),
            Some(3)
        );
        assert_eq!(
            get_adjacent_syllable_index(5, &letters, -1, r"[।॥\n,;]+"),
            Some(3)
        );
        // Pause blocks the search (from ए at 7: next is space, then ।).
        assert_eq!(
            get_adjacent_syllable_index(7, &letters, 1, r"[।॥\n,;]+"),
            None
        );
        assert_eq!(
            get_adjacent_syllable_index(4, &letters, 1, r"[।॥\n,;]+"),
            Some(5)
        );
    }

    #[test]
    fn lazy_anusvaara_cases() {
        // ignore_padaanta=False (direct)
        assert_eq!(
            fix_lazy_anusvaara("ग्रामं गच्छति संयोगः", false, false, false),
            "ग्रामङ् गच्छति सय्ँयोगः"
        );
        assert_eq!(
            fix_lazy_anusvaara("ग्रामं", false, false, false),
            "ग्रामम्"
        );
        assert_eq!(
            fix_lazy_anusvaara("ग्रामं\n", false, false, false),
            "ग्रामम्\n"
        );
        assert_eq!(
            fix_lazy_anusvaara("गमंऽस्ति", false, false, false),
            "गमऽंस्ति"
        );
        assert_eq!(
            fix_lazy_anusvaara("सङ्गमः", true, false, false),
            "सङ्गमः"
        );
        // omit_sam: स before ं blocks conversion of a following ग.
        assert_eq!(
            fix_lazy_anusvaara("संगमः", true, false, false),
            "संगमः"
        );
        assert_eq!(
            fix_lazy_anusvaara("संगमः", false, false, false),
            "सङ्गमः"
        );
        assert_eq!(
            fix_lazy_anusvaara("संयमं यच्छति", false, true, false),
            "संयमं यच्छति"
        );
        // ignore_padaanta=True: padaanta ं preserved; note the Python
        // reversed-trailing-whitespace quirk (\t and space swap).
        assert_eq!(
            fix_lazy_anusvaara("ग्रामं गच्छति संयोगः", false, false, true),
            "ग्रामं गच्छति सय्ँयोगः"
        );
        assert_eq!(
            fix_lazy_anusvaara("  ग्रामं गच्छ  \nसंयमं यच्छ\t ", false, false, true),
            "  ग्रामं गच्छ  \nसय्ँयमं यच्छ \t"
        );
        // Roman scheme via the base-class transliteration path.
        assert_eq!(
            fix_lazy_anusvaara_for_scheme(
                Scheme::HarvardKyoto,
                "saMgacchati saMyamaH",
                false,
                false,
                false
            ),
            "saGgacchati say~yamaH"
        );
    }

    #[test]
    fn force_and_visarga() {
        assert_eq!(
            force_lazy_anusvaara("ग्रामङ् गच्छति सङ्कटम्"),
            "ग्रामं गच्छति संकटम्"
        );
        assert_eq!(force_lazy_anusvaara("ग्रामम्"), "ग्रामम्");
        assert_eq!(
            fix_lazy_visarga("रामः करोति हरिः पठति"),
            "रामᳵ करोति हरिᳶ पठति"
        );
        assert_eq!(
            fix_lazy_visarga("रामः  कः खः"),
            "रामᳵ  कᳵ खः"
        );
    }

    #[test]
    fn misc_helpers() {
        assert_eq!(
            remove_svaras("अ॒ग्निमी॑ळे १॑३॒ꣳ"),
            "अग्निमीळे ं"
        );
        assert_eq!(remove_punctuation("रामः।-:,।"), "रामः,");
        assert_eq!(remove_numerals("क०१२३45६"), "क");
        assert_eq!(apply_roman_numerals("अध्याय१२३"), "अध्याय123");
        assert_eq!(dot_for_numeric_ids("१।२ ३।४ ।५ ६।"), "१.२ ३.४ ।५ ६।");
        assert_eq!(replace_terminal_anusvaara("ग्रामं"), "ग्रामम्");
        assert_eq!(replace_terminal_anusvaara("रामः"), "रामः");
        assert_eq!(
            replace_terminal_anusvaara_for_scheme(Scheme::HarvardKyoto, "grAmaM"),
            "grAmam"
        );
        assert_eq!(get_numerals().join(""), "०१२३४५६७८९");
        assert_eq!(
            remove_svaras_for_scheme_name("kannada", "ಅಗ್ನಿಮೀೞೇ").unwrap(),
            "ಅಗ್ನಿಮೀೞೇ"
        );
        assert_eq!(
            remove_svaras_for_scheme_name("devanagari", "अ॒ग्निमी॑ळे").unwrap(),
            "अग्निमीळे"
        );
        assert_eq!(
            remove_punctuation_for_scheme_name("telugu", "రామః। సీతా॥").unwrap(),
            "రామః సీతా"
        );
    }

    #[test]
    fn delete_schwa_cases() {
        assert_eq!(delete_schwa("कमल"), "कमल्");
        assert_eq!(delete_schwa("कदमताला"), "कदम्ताला");
        assert_eq!(delete_schwa("नमकीन"), "नम्कीन्");
        assert_eq!(delete_schwa("कमला"), "कम्ला");
        assert_eq!(delete_schwa("हंस"), "हंस्");
        assert_eq!(delete_schwa("लखनऊ"), "लख्नऊ");
        for word in ["बालाजी", "न", "क्ष", "चन्द्र", "कमल्"] {
            assert_eq!(delete_schwa(word), word);
        }
        assert_eq!(delete_schwa("राम कमल! 12"), "राम् कमल्! 12");
    }
}
