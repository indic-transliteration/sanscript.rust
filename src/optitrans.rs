//! OPTITRANS emission from Devanagari text.
//!
//! Adapted from curation_utils' `devanagari_to_optitrans`
//! (`curation_utils/src/transliteration.rs`, tables in its
//! `optitrans_tables.rs`, generated from indic_transliteration's
//! OptitransScheme(s) — the tables now live in this crate's
//! `tables.rs`).  The generic token emitter in `lib.rs` cannot emit
//! OPTITRANS from Devanagari input because the Devanagari parser
//! tokenizes conjuncts like क्ष as separate consonants, whereas the
//! Python Brahmic mapper emits the single OPTITRANS token `x`; this
//! direct char-based emitter (longest Devanagari key match per
//! position, inherent-`a` handling, shortcut application) is
//! byte-compatible with `sanscript.transliterate(x, DEVANAGARI,
//! OPTITRANS)`.

use crate::tables as t;

/// Longest table key matching at `chars[i..]`.
fn longest_match<'a>(
    chars: &[char],
    i: usize,
    table: &'a [(&'static str, &'static str)],
) -> Option<(usize, &'a str)> {
    let mut best: Option<(usize, &'a str)> = None;
    for (key, token) in table {
        let klen = key.chars().count();
        if i + klen <= chars.len() && chars[i..i + klen].iter().zip(key.chars()).all(|(a, b)| *a == b) {
            if best.map(|(bl, _)| klen > bl).unwrap_or(true) {
                best = Some((klen, token));
            }
        }
    }
    best
}

/// Swap adjacent `(first_set_char, second_set_char)` pairs, mirroring
/// the Python mappers' `regex.sub("([..])([..])", "\\2\\1", ...)`
/// accent/yogavāha reordering (non-overlapping, left to right).
pub(crate) fn swap_adjacent_pairs(text: &str, first_set: &[&str], second_set: &[&str]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let in_set = |c: char, set: &[&str]| set.iter().any(|s| s.chars().count() == 1 && s.chars().next() == Some(c));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len()
            && in_set(chars[i], first_set)
            && in_set(chars[i + 1], second_set)
        {
            out.push(chars[i + 1]);
            out.push(chars[i]);
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// `Scheme.apply_shortcuts` (single-string shortcut values).
pub(crate) fn apply_shortcuts(data_in: &str, shortcuts: &[(&str, &str)]) -> String {
    let mut data = data_in.to_string();
    for (key, alt) in shortcuts {
        if alt.contains(key) {
            data = data.replace(alt, key);
        }
        data = data.replace(key, alt);
    }
    data
}

/// `Scheme.unapply_shortcuts` (single-string shortcut values).
pub(crate) fn unapply_shortcuts(data_in: &str, shortcuts: &[(&str, &str)]) -> String {
    let mut data = data_in.to_string();
    for (key, alt) in shortcuts {
        if key.contains(alt) {
            data = data.replace(key, alt);
        }
        data = data.replace(alt, key);
    }
    data
}

struct OptitransTables {
    consonants: &'static [(&'static str, &'static str)],
    extra_consonants: &'static [(&'static str, &'static str)],
    vowels: &'static [(&'static str, &'static str)],
    vowel_marks: &'static [(&'static str, &'static str)],
    yogavaahas: &'static [(&'static str, &'static str)],
    symbols: &'static [(&'static str, &'static str)],
    accents: &'static [(&'static str, &'static str)],
    shortcuts: &'static [(&'static str, &'static str)],
}

fn optitrans_tables(dravidian: bool) -> OptitransTables {
    if dravidian {
        OptitransTables {
            consonants: t::OPTITRANS_DRAVIDIAN_CONSONANTS,
            extra_consonants: t::OPTITRANS_DRAVIDIAN_EXTRA_CONSONANTS,
            vowels: t::OPTITRANS_DRAVIDIAN_VOWELS,
            vowel_marks: t::OPTITRANS_DRAVIDIAN_VOWEL_MARKS,
            yogavaahas: t::OPTITRANS_DRAVIDIAN_YOGAVAAHAS,
            symbols: t::OPTITRANS_DRAVIDIAN_SYMBOLS,
            accents: t::OPTITRANS_DRAVIDIAN_ACCENTS,
            shortcuts: t::OPTITRANS_DRAVIDIAN_SHORTCUTS,
        }
    } else {
        OptitransTables {
            consonants: t::OPTITRANS_CONSONANTS,
            extra_consonants: t::OPTITRANS_EXTRA_CONSONANTS,
            vowels: t::OPTITRANS_VOWELS,
            vowel_marks: t::OPTITRANS_VOWEL_MARKS,
            yogavaahas: t::OPTITRANS_YOGAVAAHAS,
            symbols: t::OPTITRANS_SYMBOLS,
            accents: t::OPTITRANS_ACCENTS,
            shortcuts: t::OPTITRANS_SHORTCUTS,
        }
    }
}

/// Merge a decomposed nukta (◌़ U+093C) into the preceding consonant
/// when a precomposed form exists (क + ◌़ = क़, as in Python's mapper).
fn compose_nukta(chars: &[char]) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    for &c in chars {
        if c == '\u{93c}' {
            if let Some(&last) = out.last() {
                let last_s = last.to_string();
                if let Some(pre) = t::NUKTA_COMPOSE
                    .iter()
                    .find(|(base, _)| *base == last_s)
                    .map(|(_, p)| *p)
                {
                    if let Some(pc) = pre.chars().next() {
                        *out.last_mut().unwrap() = pc;
                        continue;
                    }
                }
            }
        }
        out.push(c);
    }
    out
}

/// Emit Devanagari text as OPTITRANS (or its Dravidian variant),
/// byte-compatible with
/// `sanscript.transliterate(text, DEVANAGARI, OPTITRANS[_DRAVIDIAN])`.
pub fn devanagari_to_optitrans(text: &str, dravidian: bool) -> String {
    let tables = optitrans_tables(dravidian);
    // Python brahmic mapper: when the target is roman with accents,
    // swap (yogavāha, accent) pairs in the input before mapping, so
    // the accent is emitted before the yogavāha (e.g. मनः॑ -> mana\'H).
    let accent_keys: Vec<&str> = tables
        .accents
        .iter()
        .map(|(d, _)| *d)
        .filter(|d| {
            t::DEVANAGARI_ACCENTS
                .iter()
                .any(|(dd, _)| dd == d)
        })
        .collect();
    let yoga_keys: Vec<&str> = t::DEVANAGARI_YOGAVAAHAS
        .iter()
        .map(|(d, _)| *d)
        .collect();
    let swapped = swap_adjacent_pairs(text, &yoga_keys, &accent_keys);
    let raw_chars: Vec<char> = swapped.chars().collect();
    let chars = compose_nukta(&raw_chars);
    // The Devanagari virama in the *input* (the scheme's virama token
    // is "" for roman schemes).
    let virama_chars: Vec<char> = "्".chars().collect();
    let mut out = String::new();
    let mut pending_inherent = false;
    let mut i = 0;
    while i < chars.len() {
        if chars[i..].starts_with(&virama_chars) {
            pending_inherent = false;
            i += virama_chars.len();
            continue;
        }
        if let Some((klen, token)) = longest_match(&chars, i, tables.consonants)
            .or_else(|| longest_match(&chars, i, tables.extra_consonants))
        {
            if pending_inherent {
                out.push('a');
            }
            out.push_str(token);
            pending_inherent = true;
            i += klen;
            continue;
        }
        if let Some((klen, token)) = longest_match(&chars, i, tables.vowel_marks) {
            pending_inherent = false;
            out.push_str(token);
            i += klen;
            continue;
        }
        if let Some((klen, token)) = longest_match(&chars, i, tables.vowels)
            .or_else(|| longest_match(&chars, i, tables.yogavaahas))
            .or_else(|| longest_match(&chars, i, tables.symbols))
            .or_else(|| longest_match(&chars, i, tables.accents))
        {
            if pending_inherent {
                out.push('a');
                pending_inherent = false;
            }
            out.push_str(token);
            i += klen;
            continue;
        }
        if pending_inherent {
            out.push('a');
            pending_inherent = false;
        }
        out.push(chars[i]);
        i += 1;
    }
    if pending_inherent {
        out.push('a');
    }
    apply_shortcuts(&out, tables.shortcuts)
}
