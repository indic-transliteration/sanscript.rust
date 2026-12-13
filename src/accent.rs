//! Port of indic_transliteration's
//! `sanscript.schemes.brahmic.accent` (all public functions), restricted
//! to the Devanagari scheme (the only Brahmic scheme with tables in this
//! crate).  Where the Python takes a `scheme` object, these functions
//! are Devanagari-only; scheme-generic behaviour that consults scheme
//! dicts (vowels, yogavaahas, numerals, symbols, consonants) uses the
//! Devanagari identity values.
//!
//! Patterns (`pauses`, `skip_pattern`) are matched with the crate's
//! small regex engine (`crate::regexmini`); a pattern it cannot compile
//! panics, mirroring Python raising `regex.error`.  Patterns outside
//! the supported subset (conditionals, `\N{...}`) are the main
//! limitation — all patterns used downstream are supported.

use crate::brahmic::{
    get_adjacent_syllable_index_compiled, get_letters, is_accent_char, join_strings,
    split_vyanjanas_and_svaras, DEFAULT_SKIP_PATTERN,
};
use crate::regexmini::Regex;
use crate::tables;
use std::collections::HashSet;

const SANNATARA: &str = "॒";
const SVARITA: &str = "॑";
const AV_SVARITA: &str = "᳡";

// Devanagari scheme constants used by the Python helpers (all identity).
const VIRAMA: &str = "्";
const AVAGRAHA: &str = "ऽ";
const YA_HALANT: &str = "य्";
const DA_HALANT: &str = "द्";
const RA_HALANT: &str = "र्";
const SA_HALANT: &str = "स्";
const KA_HALANT: &str = "क्";
const MA_HALANT: &str = "म्";
const A_VOWEL: &str = "अ";
const AA_VOWEL: &str = "आ";
const AI_VOWEL: &str = "ऐ";
const O_VOWEL: &str = "ओ";
const YO_YE_VOWELS: &[&str] = &["ओ", "ए"];
const NON_RU_VOWELS: &[&str] = &["अ", "आ", "ऊ", "औ"];
const PADA_END_NASALS: &[&str] = &["ल्ँ", "व्ँ", "य्ँ"];
const DEV_NUMERALS: &[&str] = &["०", "१", "२", "३", "४", "५", "६", "७", "८", "९"];
const LONG_VOWELS: &[&str] = &["आ", "ई", "ऊ", "ॠ", "ए", "ऐ", "ओ", "औ"];
const LONG_VOWEL_MARKS: &[&str] = &["ा", "ी", "ू", "ॄ", "े", "ै", "ो", "ौ"];

fn first_char(s: &str) -> Option<char> {
    s.chars().next()
}

/// True if `s`'s first character, as a one-character string, is in
/// `needles` (mirroring Python's `tok[0] in {...}`).
fn first_char_in_strs(s: &str, needles: &[&str]) -> bool {
    match first_char(s) {
        Some(c) => needles.iter().any(|n| {
            let mut it = n.chars();
            it.next() == Some(c) && it.next().is_none()
        }),
        None => false,
    }
}

fn char_in_strs(c: char, needles: &[&str]) -> bool {
    needles.iter().any(|n| {
        let mut it = n.chars();
        it.next() == Some(c) && it.next().is_none()
    })
}

fn dev_vowel_values() -> Vec<&'static str> {
    tables::DEVANAGARI_VOWELS.iter().map(|(_, v)| *v).collect()
}

fn dev_yogavaaha_values() -> Vec<&'static str> {
    tables::DEVANAGARI_YOGAVAAHAS.iter().map(|(_, v)| *v).collect()
}

/// `tok[0] in vowels.values()` (Devanagari).
fn is_vowel_first(s: &str) -> bool {
    let vowels = dev_vowel_values();
    match first_char(s) {
        Some(c) => char_in_strs(c, &vowels),
        None => false,
    }
}

/// `tok[0] in (vowels | yogavaahas | {"-"})`.
fn is_word_char_first(s: &str) -> bool {
    match first_char(s) {
        Some(c) => {
            is_vowel_first(s) || char_in_strs(c, &dev_yogavaaha_values()) || c == '-'
        }
        None => false,
    }
}

fn is_space_token(s: &str) -> bool {
    crate::regexmini::is_py_space(s)
}

fn re_fullmatch(re: &Regex, text: &str) -> bool {
    re.is_fullmatch(text)
}

fn compile(pat: &str) -> Regex {
    Regex::new(pat).unwrap_or_else(|e| panic!("bad pattern {pat:?}: {e}"))
}

fn compile_dotall(pat: &str) -> Regex {
    Regex::with_dotall(pat, true).unwrap_or_else(|e| panic!("bad pattern {pat:?}: {e}"))
}

/// Python `regex.sub(r"(?<=^|[^\\])\(", "(?:", skip_pattern)`: every `(`
/// at the start of the pattern or preceded by a non-backslash becomes
/// a non-capturing group opener.
fn skip_pattern_noncapture(skip_pattern: &str) -> String {
    let mut out = String::with_capacity(skip_pattern.len() + 4);
    let mut prev: Option<char> = None;
    for c in skip_pattern.chars() {
        if c == '(' && prev != Some('\\') {
            out.push_str("(?:");
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

/// Port of `_decode_kampa`.  Returns `(rebuilt_letters, kampa_anchor_indices)`.
#[allow(clippy::too_many_arguments)]
fn decode_kampa(
    mut out_letters: Vec<String>,
    pauses_pattern: &Regex,
    skip_pattern: &Regex,
    sannatara: &str,
    svarita: &str,
    svarita_new: &str,
    udatta: &str,
    av_svarita: &str,
) -> (Vec<String>, HashSet<usize>) {
    let numerals: Vec<&str> = DEV_NUMERALS.to_vec();
    let num_1: &str = if numerals.len() > 1 { numerals[1] } else { "१" };
    let num_3: &str = if numerals.len() > 3 { numerals[3] } else { "३" };
    let kampa_digits: [&str; 2] = [num_1, num_3];
    let mut all_digits: HashSet<String> = numerals.iter().map(|s| s.to_string()).collect();
    for d in "0123456789".chars() {
        all_digits.insert(d.to_string());
    }
    let mut accents_and_yogavaahas: HashSet<String> = HashSet::new();
    for a in [svarita, sannatara, av_svarita, svarita_new, udatta] {
        accents_and_yogavaahas.insert(a.to_string());
    }
    let yogavaahas = dev_yogavaaha_values();
    for y in &yogavaahas {
        accents_and_yogavaahas.insert(y.to_string());
    }

    let mut remove_indices: HashSet<usize> = HashSet::new();
    let mut orig_anchors: HashSet<usize> = HashSet::new();

    for idx in 0..out_letters.len() {
        let tok = out_letters[idx].clone();
        if tok.is_empty()
            || re_fullmatch(skip_pattern, &tok)
            || !first_char_in_strs(&tok, &kampa_digits)
        {
            continue;
        }
        if tok
            .chars()
            .skip(1)
            .any(|ch| !accents_and_yogavaahas.contains(&ch.to_string()))
        {
            continue;
        }
        if idx + 1 < out_letters.len()
            && !out_letters[idx + 1].is_empty()
            && first_char(&out_letters[idx + 1])
                .map(|c| all_digits.contains(&c.to_string()))
                .unwrap_or(false)
        {
            continue;
        }
        let prev_syl =
            get_adjacent_syllable_index_compiled(idx as i64, &out_letters, -1, pauses_pattern);
        if prev_syl.map(|p| p as i64) != Some(idx as i64 - 1) {
            continue;
        }
        let prev_syl = prev_syl.unwrap();
        if re_fullmatch(skip_pattern, &out_letters[prev_syl]) {
            continue;
        }
        let next_syl =
            get_adjacent_syllable_index_compiled(idx as i64, &out_letters, 1, pauses_pattern);
        let has_kampa_marks = tok.contains(sannatara) || tok.contains(svarita);
        if !first_char_in_strs(&tok, &[num_1]) && !has_kampa_marks {
            // Bare pluta ३ marks kampa only when preceded by SVARITA and
            // followed by an unmarked/non-sannatara syllable.
            let is_kampa = out_letters[prev_syl].contains(svarita)
                && match next_syl {
                    Some(nx) => {
                        !re_fullmatch(skip_pattern, &out_letters[nx])
                            && !out_letters[nx].contains(sannatara)
                    }
                    None => false,
                };
            if !is_kampa {
                continue;
            }
        }

        let trailing_yogavaahas: String = tok
            .chars()
            .skip(1)
            .filter(|ch| char_in_strs(*ch, &yogavaahas))
            .collect();
        out_letters[prev_syl] = out_letters[prev_syl]
            .replace(sannatara, "")
            .replace(svarita, "")
            .replace(av_svarita, "");
        for yv in trailing_yogavaahas.chars() {
            let yv_str = yv.to_string();
            if !out_letters[prev_syl].contains(&yv_str) {
                out_letters[prev_syl].push(yv);
            }
        }
        if !out_letters[prev_syl].contains(svarita_new) {
            out_letters[prev_syl].push_str(svarita_new);
        }
        if let Some(next_idx) = next_syl {
            if !re_fullmatch(skip_pattern, &out_letters[next_idx]) {
                let nxt_tok = out_letters[next_idx].clone();
                if nxt_tok.contains(svarita)
                    && !nxt_tok.contains(sannatara)
                    && !nxt_tok.contains(av_svarita)
                    && !nxt_tok.contains(svarita_new)
                {
                    out_letters[next_idx] = nxt_tok.replace(svarita, "");
                }
            }
        }
        remove_indices.insert(idx);
        orig_anchors.insert(prev_syl);
    }

    if remove_indices.is_empty() {
        return (out_letters, HashSet::new());
    }
    let mut rebuilt: Vec<String> = Vec::new();
    let mut kampa_anchors: HashSet<usize> = HashSet::new();
    for (idx, tok) in out_letters.into_iter().enumerate() {
        if remove_indices.contains(&idx) {
            continue;
        }
        if orig_anchors.contains(&idx) {
            kampa_anchors.insert(rebuilt.len());
        }
        rebuilt.push(tok);
    }
    (rebuilt, kampa_anchors)
}

/// Port of `_decode_av_svarita`.
#[allow(clippy::too_many_arguments)]
fn decode_av_svarita(
    out_letters: &mut [String],
    pauses_pattern: &Regex,
    skip_pattern: &Regex,
    sannatara: &str,
    svarita: &str,
    svarita_new: &str,
    av_svarita: &str,
) {
    let av_indices: Vec<usize> = (0..out_letters.len())
        .filter(|&idx| {
            let tok = &out_letters[idx];
            tok.contains(av_svarita)
                && !first_char_in_strs(tok, &[svarita, sannatara, av_svarita])
                && !re_fullmatch(skip_pattern, tok)
        })
        .collect();
    for &idx in &av_indices {
        let nxt =
            get_adjacent_syllable_index_compiled(idx as i64, out_letters, 1, pauses_pattern);
        if let Some(nxt_idx) = nxt {
            if !re_fullmatch(skip_pattern, &out_letters[nxt_idx]) {
                let nxt_tok = out_letters[nxt_idx].clone();
                if nxt_tok.contains(svarita)
                    && !nxt_tok.contains(sannatara)
                    && !nxt_tok.contains(av_svarita)
                    && !nxt_tok.contains(svarita_new)
                {
                    out_letters[nxt_idx] = nxt_tok.replace(svarita, "");
                }
            }
        }
    }
    for &idx in &av_indices {
        let mut tok = out_letters[idx]
            .replace(av_svarita, "")
            .replace(svarita, "")
            .replace(sannatara, "");
        if !tok.contains(svarita_new) {
            tok.push_str(svarita_new);
        }
        out_letters[idx] = tok;
    }
}

/// Port of the nested `_paint_forward_udatta` helper.
#[allow(clippy::too_many_arguments)]
fn paint_forward_udatta(
    out_letters: &mut [String],
    start_index: i64,
    pauses_pattern: &Regex,
    svarita: &str,
    svarita_new: &str,
    sannatara: &str,
    udatta: &str,
) {
    let mut curr_fwd_index =
        get_adjacent_syllable_index_compiled(start_index, out_letters, 1, pauses_pattern);
    while let Some(curr_idx) = curr_fwd_index {
        if [svarita_new, svarita, sannatara]
            .iter()
            .any(|x| out_letters[curr_idx].contains(x))
        {
            break;
        }
        if !out_letters[curr_idx].contains(udatta) {
            out_letters[curr_idx].push_str(udatta);
        }
        curr_fwd_index =
            get_adjacent_syllable_index_compiled(curr_idx as i64, out_letters, 1, pauses_pattern);
    }
}

/// Port of the nested `_is_unaccented_enclitic_after_avagraha` helper.
fn is_unaccented_enclitic_after_avagraha(
    out_letters: &[String],
    av_index: usize,
    pauses_pattern: &Regex,
    skip_pattern: &Regex,
) -> bool {
    let mut k = av_index + 1;
    while k < out_letters.len() && is_space_token(&out_letters[k]) {
        k += 1;
    }
    if k + 2 >= out_letters.len() || SA_HALANT.is_empty() || out_letters[k] != SA_HALANT {
        return false;
    }
    let c2 = &out_letters[k + 1];
    let v = &out_letters[k + 2];
    let is_sya = !YA_HALANT.is_empty() && !A_VOWEL.is_empty() && c2 == YA_HALANT && v == A_VOWEL;
    let is_smai =
        !MA_HALANT.is_empty() && !AI_VOWEL.is_empty() && c2 == MA_HALANT && v == AI_VOWEL;
    if !is_sya && !is_smai {
        return false;
    }
    let nxt = k + 3;
    nxt >= out_letters.len()
        || is_space_token(&out_letters[nxt])
        || re_fullmatch(pauses_pattern, &out_letters[nxt])
        || re_fullmatch(skip_pattern, &out_letters[nxt])
}

/// Port of the nested `_succeeding_word_has_udatta` helper.
#[allow(clippy::too_many_arguments)]
fn succeeding_word_has_udatta(
    out_letters: &[String],
    av_index: usize,
    pauses_pattern: &Regex,
    skip_pattern: &Regex,
    sannatara: &str,
    svarita: &str,
    svarita_new: &str,
    udatta: &str,
) -> bool {
    let mut word_syl_indices: Vec<usize> = Vec::new();
    let mut seen_word_char = false;
    for k in (av_index + 1)..out_letters.len() {
        let tok = out_letters[k].clone();
        if tok.is_empty() || re_fullmatch(pauses_pattern, &tok) || re_fullmatch(skip_pattern, &tok)
        {
            break;
        }
        if is_space_token(&tok) {
            if !seen_word_char {
                continue;
            }
            break;
        }
        if tok == AVAGRAHA {
            if !word_syl_indices.is_empty() {
                let last_syl = out_letters[*word_syl_indices.last().unwrap()].clone();
                if [sannatara, udatta, svarita_new, svarita]
                    .iter()
                    .any(|x| last_syl.contains(x))
                {
                    break;
                }
            }
            seen_word_char = true;
            continue;
        }
        if is_vowel_first(&tok) {
            seen_word_char = true;
            word_syl_indices.push(k);
            if !PADA_END_NASALS.is_empty() && PADA_END_NASALS.iter().any(|p| tok.contains(p)) {
                break;
            }
        } else if tok.ends_with(VIRAMA) || is_word_char_first(&tok) {
            seen_word_char = true;
            if !RA_HALANT.is_empty()
                && tok == RA_HALANT
                && !word_syl_indices.is_empty()
                && *word_syl_indices.last().unwrap() == k - 1
                && first_char_in_strs(&out_letters[k - 1], YO_YE_VOWELS)
            {
                break;
            }
        } else {
            break;
        }
    }
    if word_syl_indices.is_empty() {
        return false;
    }
    if word_syl_indices
        .iter()
        .any(|&k| out_letters[k].contains(udatta) || out_letters[k].contains(svarita_new))
    {
        return true;
    }
    word_syl_indices[..word_syl_indices.len() - 1]
        .iter()
        .any(|&k| out_letters[k].contains(sannatara))
}

/// Port of the nested `_find_yo_ye_vowel_before_avagraha` helper.
fn find_yo_ye_vowel_before_avagraha(
    out_letters: &[String],
    av_index: usize,
    skip_pattern: &Regex,
    svarita: &str,
    sannatara: &str,
    svarita_new: &str,
) -> Option<usize> {
    if out_letters[av_index] != AVAGRAHA || YA_HALANT.is_empty() || YO_YE_VOWELS.is_empty() {
        return None;
    }
    let mut vi: i64 = av_index as i64 - 1;
    while vi >= 1
        && (is_space_token(&out_letters[vi as usize])
            || re_fullmatch(skip_pattern, &out_letters[vi as usize]))
    {
        vi -= 1;
    }
    if vi < 1
        || !out_letters[vi as usize].contains(svarita)
        || out_letters[vi as usize].contains(sannatara)
        || !first_char_in_strs(&out_letters[vi as usize], YO_YE_VOWELS)
        || out_letters[(vi - 1) as usize] != YA_HALANT
    {
        return None;
    }
    let vi_us = vi as usize;
    if vi_us - 1 == 0 {
        return Some(vi_us);
    }
    let prev_tok = out_letters[vi_us - 2].clone();
    if prev_tok.is_empty() || prev_tok == AVAGRAHA {
        return None;
    }
    if !is_vowel_first(&prev_tok) && !prev_tok.ends_with(VIRAMA) {
        return Some(vi_us);
    }
    let yogavaahas = dev_yogavaaha_values();
    if is_vowel_first(&prev_tok) && yogavaahas.iter().any(|y| prev_tok.contains(y)) {
        return Some(vi_us);
    }
    if !DA_HALANT.is_empty()
        && prev_tok == DA_HALANT
        && vi_us >= 3
        && is_vowel_first(&out_letters[vi_us - 3])
    {
        if out_letters[vi_us].contains(svarita_new) {
            return Some(vi_us);
        }
        if !AA_VOWEL.is_empty()
            && !YA_HALANT.is_empty()
            && vi_us >= 4
            && first_char_in_strs(&out_letters[vi_us - 3], &[AA_VOWEL])
            && out_letters[vi_us - 4] == YA_HALANT
        {
            return Some(vi_us);
        }
    }
    if out_letters[vi_us].contains(svarita_new)
        && vi_us >= 3
        && is_vowel_first(&out_letters[vi_us - 3])
        && !RA_HALANT.is_empty()
        && prev_tok == RA_HALANT
        && first_char_in_strs(&out_letters[vi_us], &[O_VOWEL])
        && !first_char_in_strs(&out_letters[vi_us - 3], NON_RU_VOWELS)
    {
        return Some(vi_us);
    }
    None
}

/// Port of the nested `_find_so_ko_vowel_before_avagraha` helper.
fn find_so_ko_vowel_before_avagraha(
    out_letters: &[String],
    av_index: usize,
    skip_pattern: &Regex,
    svarita: &str,
    sannatara: &str,
) -> Option<usize> {
    if out_letters[av_index] != AVAGRAHA || O_VOWEL.is_empty() {
        return None;
    }
    let mut vi: i64 = av_index as i64 - 1;
    while vi >= 1
        && (is_space_token(&out_letters[vi as usize])
            || re_fullmatch(skip_pattern, &out_letters[vi as usize]))
    {
        vi -= 1;
    }
    if vi < 1
        || !out_letters[vi as usize].contains(svarita)
        || out_letters[vi as usize].contains(sannatara)
        || !first_char_in_strs(&out_letters[vi as usize], &[O_VOWEL])
        || !(out_letters[(vi - 1) as usize] == SA_HALANT
            || out_letters[(vi - 1) as usize] == KA_HALANT)
    {
        return None;
    }
    let vi_us = vi as usize;
    if vi_us - 1 == 0 {
        return Some(vi_us);
    }
    let prev_tok = out_letters[vi_us - 2].clone();
    if !prev_tok.is_empty()
        && prev_tok != AVAGRAHA
        && !is_vowel_first(&prev_tok)
        && !prev_tok.ends_with(VIRAMA)
    {
        return Some(vi_us);
    }
    None
}

/// Parameters for [`to_us_accents`], mirroring the Python keyword
/// arguments of `to_US_accents`.
#[derive(Debug, Clone)]
pub struct UsAccentParams {
    pub udatta: String,
    pub svarita_new: String,
    pub pauses: String,
    pub skip_pattern: String,
    pub sannatara_new: String,
    pub dep_svarita_new: String,
}

impl Default for UsAccentParams {
    fn default() -> Self {
        UsAccentParams {
            udatta: "᳓".to_string(),
            svarita_new: "᳙".to_string(),
            pauses: "[।॥\n,;]+".to_string(),
            skip_pattern: r"\+\+\+\((.+?)\)\+\+\+".to_string(),
            sannatara_new: String::new(),
            dep_svarita_new: String::new(),
        }
    }
}

/// Port of `to_US_accents` (Devanagari scheme).
///
/// Panics if `pauses`/`skip_pattern` cannot be compiled by the crate's
/// regex subset, or if `skip_pattern` matches without a capture group 1
/// (Python raises `IndexError` there).
pub fn to_us_accents(text: &str, params: &UsAccentParams) -> String {
    let udatta = params.udatta.as_str();
    let svarita_new = params.svarita_new.as_str();
    let sannatara = SANNATARA;
    let svarita = SVARITA;
    let av_svarita = AV_SVARITA;

    if ![svarita, sannatara, "᳚", "᳛", av_svarita]
        .iter()
        .any(|x| text.contains(x))
    {
        return text.to_string();
    }
    if [svarita_new, udatta].iter().any(|x| text.contains(x)) {
        return text.to_string();
    }
    // text = regex.sub("[᳖᳚᳛]", SVARITA, text)
    let text_owned: String = text
        .chars()
        .map(|c| if matches!(c, '᳚' | '᳛' | '᳖') { '॑' } else { c })
        .collect();
    let text = text_owned.as_str();

    let pauses_pattern = compile(&params.pauses);
    let skip_re = compile(&params.skip_pattern);

    let skip_noncapture = skip_pattern_noncapture(&params.skip_pattern);
    let mut out_letters = split_vyanjanas_and_svaras(text, Some(&skip_noncapture));

    // Unattached orphan accent marks carry no valid accent pattern.
    let source_marks: [&str; 3] = [svarita, sannatara, av_svarita];
    let has_valid_mark = out_letters.iter().any(|tok| {
        if tok.is_empty() {
            false
        } else if re_fullmatch(&skip_re, tok) {
            source_marks.iter().any(|m| tok.contains(m))
        } else {
            !first_char_in_strs(tok, &source_marks) && source_marks.iter().any(|m| tok.contains(m))
        }
    });
    if !has_valid_mark {
        return text.to_string();
    }

    let (letters, kampa_anchors) = decode_kampa(
        out_letters,
        &pauses_pattern,
        &skip_re,
        sannatara,
        svarita,
        svarita_new,
        udatta,
        av_svarita,
    );
    out_letters = letters;
    decode_av_svarita(
        &mut out_letters,
        &pauses_pattern,
        &skip_re,
        sannatara,
        svarita,
        svarita_new,
        av_svarita,
    );

    // Phrase-initial udAtta marking.  Python's `mark_udAtta` persists
    // across iterations and is (re)assigned only at a phrase start;
    // index 0 always assigns it before first use.
    let mut mark_udatta = false;
    for index in 0..out_letters.len() {
        if index == 0 || re_fullmatch(&pauses_pattern, &out_letters[index - 1]) {
            let first_vowel_index = get_adjacent_syllable_index_compiled(
                index as i64 - 1,
                &out_letters,
                1,
                &pauses_pattern,
            );
            let has_svarita = match first_vowel_index {
                Some(fvi) => [svarita, svarita_new]
                    .iter()
                    .any(|x| out_letters[fvi].contains(x)),
                None => false,
            };
            if has_svarita {
                let fvi = first_vowel_index.unwrap();
                if !out_letters[fvi].contains(sannatara)
                    && !out_letters[fvi].contains(svarita_new)
                {
                    out_letters[fvi].push_str(svarita_new);
                }
                mark_udatta = false;
            } else {
                mark_udatta = true;
            }
        }
        if mark_udatta {
            let mut curr_fwd_index = get_adjacent_syllable_index_compiled(
                index as i64 - 1,
                &out_letters,
                1,
                &pauses_pattern,
            );
            while let Some(curr_idx) = curr_fwd_index {
                let syllable_to_check = out_letters[curr_idx].clone();
                if [svarita_new, svarita, sannatara]
                    .iter()
                    .any(|x| syllable_to_check.contains(x))
                {
                    mark_udatta = false;
                    break;
                }
                if !out_letters[curr_idx].contains(udatta) {
                    out_letters[curr_idx].push_str(udatta);
                }
                curr_fwd_index = get_adjacent_syllable_index_compiled(
                    curr_idx as i64,
                    &out_letters,
                    1,
                    &pauses_pattern,
                );
            }
        }
    }

    // --- PASS 1: Handle dependent Svarita (Rule 2) ---
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if re_fullmatch(&skip_re, &letter) {
            continue;
        }
        if letter.contains(svarita)
            && !first_char_in_strs(&letter, &[svarita, sannatara, av_svarita])
            && !letter.contains(sannatara)
            && !letter.contains(svarita_new)
        {
            let prev_index = get_adjacent_syllable_index_compiled(
                index as i64,
                &out_letters,
                -1,
                &pauses_pattern,
            );
            let cond = match prev_index {
                None => true,
                Some(p) => {
                    out_letters[p].contains(sannatara)
                        || (out_letters[p].contains(svarita)
                            && !out_letters[p].contains(sannatara))
                }
            };
            if cond {
                out_letters[index].push_str(svarita_new);
            }
        }
    }

    // (Python `pass` placeholder loop)
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        let is_kampa = letter.contains(svarita) && letter.contains(sannatara);
        if re_fullmatch(&skip_re, &letter) {
            continue;
        }
        if is_kampa {
            if !out_letters[index].contains(udatta) {
                out_letters[index].push_str(udatta);
            }
            let prev_index = get_adjacent_syllable_index_compiled(
                index as i64,
                &out_letters,
                -1,
                &pauses_pattern,
            );
            if let Some(p) = prev_index {
                if out_letters[p].contains(sannatara) {
                    out_letters[index] = out_letters[index].replace(svarita, "");
                }
            }
        }
    }

    // Backward "painting" from a Svarita.
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if re_fullmatch(&skip_re, &letter) {
            continue;
        }
        if !letter.contains(svarita) {
            continue;
        }
        let mut curr_back_index = get_adjacent_syllable_index_compiled(
            index as i64,
            &out_letters,
            -1,
            &pauses_pattern,
        );
        while let Some(curr_idx) = curr_back_index {
            let syllable_to_check = out_letters[curr_idx].clone();
            if [svarita, svarita_new, sannatara]
                .iter()
                .any(|x| syllable_to_check.contains(x))
            {
                break;
            }
            if !out_letters[curr_idx].contains(udatta) {
                out_letters[curr_idx].push_str(udatta);
            }
            curr_back_index = get_adjacent_syllable_index_compiled(
                curr_idx as i64,
                &out_letters,
                -1,
                &pauses_pattern,
            );
        }
    }

    // --- PASS 4A: pre-avagraha abhinihita svarita ---
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if re_fullmatch(&skip_re, &letter) {
            continue;
        }
        if let Some(vi) = find_yo_ye_vowel_before_avagraha(
            &out_letters,
            index,
            &skip_re,
            svarita,
            sannatara,
            svarita_new,
        ) {
            if !out_letters[vi].contains(svarita_new) {
                let replaced = out_letters[vi].replace(udatta, "");
                out_letters[vi] = format!("{replaced}{svarita_new}");
            }
            if !succeeding_word_has_udatta(
                &out_letters,
                index,
                &pauses_pattern,
                &skip_re,
                sannatara,
                svarita,
                svarita_new,
                udatta,
            ) && !is_unaccented_enclitic_after_avagraha(
                &out_letters,
                index,
                &pauses_pattern,
                &skip_re,
            ) {
                paint_forward_udatta(
                    &mut out_letters,
                    index as i64,
                    &pauses_pattern,
                    svarita,
                    svarita_new,
                    sannatara,
                    udatta,
                );
            }
            continue;
        }
        if let Some(vi) =
            find_so_ko_vowel_before_avagraha(&out_letters, index, &skip_re, svarita, sannatara)
        {
            if !out_letters[vi].contains(svarita_new) {
                let replaced = out_letters[vi].replace(udatta, "");
                out_letters[vi] = format!("{replaced}{svarita_new}");
            }
        }
    }

    // --- PASS 4B: Forward "painting" from a Sannatara ---
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if re_fullmatch(&skip_re, &letter) {
            continue;
        }
        if letter.contains(sannatara) || kampa_anchors.contains(&index) {
            if letter.contains(sannatara) {
                out_letters[index] = letter.replace(sannatara, "");
            }
            paint_forward_udatta(
                &mut out_letters,
                index as i64,
                &pauses_pattern,
                svarita,
                svarita_new,
                sannatara,
                udatta,
            );
        }
    }

    // Accent skip-pattern annotations separately.  Python quirk:
    // `SANNATARA_NEW` and `DEP_SVARITA_NEW` are NOT forwarded.
    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if let Some(mt) = skip_re.captures_at(&letter, 0) {
            let inner = mt
                .group_text(&letter, 1)
                .unwrap_or_else(|| {
                    panic!("skip_pattern matched but has no capture group 1")
                })
                .to_string();
            let inner_params = UsAccentParams {
                sannatara_new: String::new(),
                dep_svarita_new: String::new(),
                ..params.clone()
            };
            let replacement = to_us_accents(&inner, &inner_params);
            out_letters[index] = letter.replace(inner.as_str(), &replacement);
        }
    }

    let text = join_strings(&out_letters);
    text.replace(svarita, params.dep_svarita_new.as_str())
        .replace(sannatara, params.sannatara_new.as_str())
}

/// `to_us_accents` with the Python defaults.
pub fn to_us_accents_default(text: &str) -> String {
    to_us_accents(text, &UsAccentParams::default())
}

/// Parameters for [`add_dependent_accents`], mirroring the Python
/// keyword arguments.  `udatta_new: None` means "same as `udatta`"
/// (Python's `UDATTA_NEW=None`).
#[derive(Debug, Clone)]
pub struct DependentAccentParams {
    pub udatta: String,
    pub svarita: String,
    pub pauses: String,
    pub skip_pattern: String,
    pub sannatara: String,
    pub dep_svarita: String,
    pub udatta_new: Option<String>,
}

impl Default for DependentAccentParams {
    fn default() -> Self {
        DependentAccentParams {
            udatta: "᳓".to_string(),
            svarita: "᳙".to_string(),
            pauses: "[।॥\n,;]+".to_string(),
            skip_pattern: r"\+\+\+\((.+?)\)\+\+\+".to_string(),
            sannatara: "॒".to_string(),
            dep_svarita: "᳜".to_string(),
            udatta_new: None,
        }
    }
}

/// Port of `add_dependent_accents` (Devanagari scheme).
pub fn add_dependent_accents(text: &str, params: &DependentAccentParams) -> String {
    let udatta_new = params
        .udatta_new
        .clone()
        .unwrap_or_else(|| params.udatta.clone());
    if !text.contains(params.udatta.as_str()) && !text.contains(params.svarita.as_str()) {
        return text.to_string();
    }
    if [params.sannatara.as_str(), params.dep_svarita.as_str()]
        .iter()
        .any(|x| !x.is_empty() && text.contains(x))
    {
        return text.to_string();
    }
    let pauses_pattern = compile(&params.pauses);
    let skip_re = compile(&params.skip_pattern);
    let skip_noncapture = skip_pattern_noncapture(&params.skip_pattern);
    let letters = split_vyanjanas_and_svaras(text, Some(&skip_noncapture));
    let mut out_letters = letters.clone();

    let udatta_indices: HashSet<usize> = letters
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(params.udatta.as_str()))
        .map(|(i, _)| i)
        .collect();
    let svarita_indices: HashSet<usize> = letters
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(params.svarita.as_str()))
        .map(|(i, _)| i)
        .collect();
    let accented_indices: HashSet<usize> =
        udatta_indices.union(&svarita_indices).copied().collect();

    for &index in &udatta_indices {
        out_letters[index] = out_letters[index].replace(params.udatta.as_str(), &udatta_new);
    }

    for (index, letter) in letters.iter().enumerate() {
        if re_fullmatch(&skip_re, letter) {
            continue;
        }
        if accented_indices.contains(&index) || !is_vowel_first(letter) {
            continue;
        }
        let next_index =
            get_adjacent_syllable_index_compiled(index as i64, &letters, 1, &pauses_pattern);
        let prev_index =
            get_adjacent_syllable_index_compiled(index as i64, &letters, -1, &pauses_pattern);
        if let Some(nx) = next_index {
            if accented_indices.contains(&nx) {
                out_letters[index].push_str(&params.sannatara);
                continue;
            }
        }
        if let Some(pv) = prev_index {
            if udatta_indices.contains(&pv) {
                out_letters[index].push_str(&params.dep_svarita);
            }
        }
    }

    for index in 0..out_letters.len() {
        let letter = out_letters[index].clone();
        if let Some(mt) = skip_re.captures_at(&letter, 0) {
            let inner = mt
                .group_text(&letter, 1)
                .unwrap_or_else(|| panic!("skip_pattern matched but has no capture group 1"))
                .to_string();
            let inner_params = DependentAccentParams {
                udatta_new: Some(udatta_new.clone()),
                ..params.clone()
            };
            let replacement = add_dependent_accents(&inner, &inner_params);
            out_letters[index] = letter.replace(inner.as_str(), &replacement);
        }
    }

    join_strings(&out_letters)
}

/// `add_dependent_accents` with the Python defaults.
pub fn add_dependent_accents_default(text: &str) -> String {
    add_dependent_accents(text, &DependentAccentParams::default())
}

/// Port of `add_accent_to_previous_syllable` (Devanagari scheme).
/// `new_accent: None` means "same as `old_accent`" (Python default).
/// Note Python drops exactly one trailing character when not retaining
/// the old accent, regardless of `old_accent`'s length; kept here.
pub fn add_accent_to_previous_syllable(
    text: &str,
    old_accent: &str,
    new_accent: Option<&str>,
    drop_at_first_syllable: bool,
    retain_old_accent: bool,
) -> String {
    let new_accent = new_accent.unwrap_or(old_accent);
    let letters = split_vyanjanas_and_svaras(text, Some(DEFAULT_SKIP_PATTERN));
    let vowels = dev_vowel_values();
    let yogavaahas = dev_yogavaaha_values();
    let vowels_yogavaahas: Vec<&str> = vowels.iter().chain(yogavaahas.iter()).copied().collect();
    let mut out_letters: Vec<String> = Vec::new();
    let mut accent_carryover = String::new();
    for letter in &letters {
        if letter.ends_with(old_accent) {
            let mut vowel_position: Option<usize> = None;
            for i in (0..out_letters.len()).rev() {
                if first_char_in_strs(&out_letters[i], &vowels_yogavaahas) {
                    vowel_position = Some(i);
                    break;
                }
            }
            match vowel_position {
                None => {
                    if !drop_at_first_syllable {
                        accent_carryover.push_str(new_accent);
                    }
                }
                Some(p) => {
                    out_letters[p].push_str(new_accent);
                }
            }
            if !retain_old_accent {
                // letter[:-1] — drop one char.
                let trimmed: String = letter.chars().take(letter.chars().count().saturating_sub(1)).collect();
                out_letters.push(trimmed);
            } else {
                out_letters.push(letter.clone());
            }
        } else {
            out_letters.push(letter.clone());
        }
    }
    format!("{}{}", accent_carryover, join_strings(&out_letters))
}

/// Port of `to_shatapatha_svara` (Devanagari scheme).
pub fn to_shatapatha_svara(text: &str) -> String {
    let text = text.replace("꣡", "᳘");
    // regex.sub("᳘([ंःँ])", "\\1᳘", text)
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '᳘' && i + 1 < chars.len() && matches!(chars[i + 1], 'ं' | 'ः' | 'ँ') {
            out.push(chars[i + 1]);
            out.push('᳘');
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    // regex.sub("[ँꣳ]", "ᳫं", ...)
    let text: String = out
        .chars()
        .map(|c| if matches!(c, 'ँ' | 'ꣳ') { "ᳫं".to_string() } else { c.to_string() })
        .collect();
    add_accent_to_previous_syllable(&text, "᳡", Some("ॗ"), false, false)
}

/// Port of `add_accent_to_end` (Devanagari scheme).  The replacement is
/// inserted literally (Python's `regex.sub` replacement would interpret
/// backslash/group references in `accent`; the default "᳟" is literal).
pub fn add_accent_to_end(text: &str, accent: &str) -> String {
    let letters: String = get_letters().concat();
    let pattern = format!("([{letters}])([^{letters}]+)$");
    let re = compile(&pattern);
    match re.captures(text) {
        Some(mt) => {
            let (s, e) = (mt.start_byte(), mt.end_byte());
            let g1 = mt.group_text(text, 1).unwrap_or("");
            let g2 = mt.group_text(text, 2).unwrap_or("");
            format!("{}{}{}{}{}", &text[..s], g1, accent, g2, &text[e..])
        }
        None => text.to_string(),
    }
}

/// Port of `set_diirgha_svaritas` (Devanagari scheme).
/// Equivalent to the Python lookbehind: a `॑` is replaced iff the
/// immediately preceding character is a long vowel, long vowel mark or
/// yogavāha in the scheme.
pub fn set_diirgha_svaritas(text: &str, accent: &str) -> String {
    let mut vowel_chars: Vec<char> = Vec::new();
    for v in LONG_VOWELS.iter().chain(LONG_VOWEL_MARKS.iter()) {
        vowel_chars.extend(v.chars());
    }
    for y in dev_yogavaaha_values() {
        vowel_chars.extend(y.chars());
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '॑' && i > 0 && vowel_chars.contains(&chars[i - 1]) {
            out.push_str(accent);
        } else {
            out.push(c);
        }
    }
    out
}

/// Port of `strip_accents`.
pub fn strip_accents(text: &str) -> String {
    text.chars().filter(|&c| !is_accent_char(c)).collect()
}

/// Port of `detect_fake_US_accents` (Devanagari scheme).
pub fn detect_fake_us_accents(text: &str, max_udaatta_seq: usize) -> Vec<String> {
    if !text.contains('᳓') {
        return Vec::new();
    }
    // Remove +++.*?+++ spans (DOTALL, non-greedy), scanning the original.
    let stripped = {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '+' && chars.get(i + 1) == Some(&'+') && chars.get(i + 2) == Some(&'+') {
                // Find the next +++ at or after i+3.
                let mut j = i + 3;
                let mut found: Option<usize> = None;
                while j + 2 < chars.len() {
                    if chars[j] == '+' && chars[j + 1] == '+' && chars[j + 2] == '+' {
                        found = Some(j);
                        break;
                    }
                    j += 1;
                }
                match found {
                    Some(k) => {
                        i = k + 3;
                        continue;
                    }
                    None => {
                        out.extend(&chars[i..]);
                        break;
                    }
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    };
    let vowels = dev_vowel_values();
    let letters = split_vyanjanas_and_svaras(&stripped, Some(DEFAULT_SKIP_PATTERN));
    let mut runs: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for letter in &letters {
        if !letter.is_empty() && first_char_in_strs(letter, &vowels) {
            if letter.contains('᳓') {
                current.push(letter.clone());
            } else {
                if current.len() > max_udaatta_seq {
                    runs.push(current.concat());
                }
                current = Vec::new();
            }
        } else if matches!(letter.as_str(), "।" | "॥" | "," | ";" | "\n") {
            if current.len() > max_udaatta_seq {
                runs.push(current.concat());
            }
            current = Vec::new();
        }
    }
    if current.len() > max_udaatta_seq {
        runs.push(current.concat());
    }
    runs
}

/// Shared engine for `fix_kAThaka_notation` / `from_US_to_kAThaka_notation`.
fn kathaka_convert(
    text: &str,
    udatta: &str,
    svarita: &str,
    skip_pattern: &str,
    to_us: bool,
    depth: usize,
) -> String {
    fn replace_fix(t: &str, udatta: &str, svarita: &str) -> String {
        let t: String = t
            .chars()
            .map(|c| if matches!(c, '᳖' | '᳗' | '᳙' | '᳚') { svarita.to_string() } else { c.to_string() })
            .collect();
        t.replace('॑', udatta)
    }
    fn replace_from(t: &str, udatta: &str, svarita: &str) -> String {
        t.replace('᳓', udatta).replace('᳙', svarita)
    }
    let replace = |t: &str| -> String {
        if to_us {
            replace_fix(t, udatta, svarita)
        } else {
            replace_from(t, udatta, svarita)
        }
    };
    if skip_pattern.is_empty() {
        return replace(text);
    }
    let _ = depth;
    let re = compile_dotall(skip_pattern);
    let mut parts: Vec<String> = Vec::new();
    let mut last_end = 0usize;
    for mt in re.find_iter(text) {
        let (s, e) = (mt.start_byte(), mt.end_byte());
        parts.push(replace(&text[last_end..s]));
        let matched = &text[s..e];
        let inner = mt
            .group_text(text, 1)
            .unwrap_or_else(|| panic!("skip_pattern matched but has no capture group 1"))
            .to_string();
        let inner_replaced = kathaka_convert(&inner, udatta, svarita, skip_pattern, to_us, depth + 1);
        parts.push(matched.replace(inner.as_str(), &inner_replaced));
        last_end = e;
    }
    parts.push(replace(&text[last_end..]));
    parts.concat()
}

/// Port of `fix_kAThaka_notation` (see Python docstring there).
pub fn fix_kathaka_notation(text: &str, udatta: &str, svarita: &str, skip_pattern: &str) -> String {
    kathaka_convert(text, udatta, svarita, skip_pattern, true, 0)
}

/// `fix_kAThaka_notation` with Python defaults (UDATTA "᳓", SVARITA "᳙",
/// skip pattern `\+\+\+\((.+?)\)\+\+\+`).
pub fn fix_kathaka_notation_default(text: &str) -> String {
    fix_kathaka_notation(text, "᳓", "᳙", r"\+\+\+\((.+?)\)\+\+\+")
}

/// Port of `from_US_to_kAThaka_notation`.
pub fn from_us_to_kathaka_notation(
    text: &str,
    udatta: &str,
    svarita: &str,
    skip_pattern: &str,
) -> String {
    kathaka_convert(text, udatta, svarita, skip_pattern, false, 0)
}

/// `from_US_to_kAThaka_notation` with Python defaults (UDATTA "॑",
/// SVARITA "᳙", skip pattern `\+\+\+\((.+?)\)\+\+\+`).
pub fn from_us_to_kathaka_notation_default(text: &str) -> String {
    from_us_to_kathaka_notation(text, "॑", "᳙", r"\+\+\+\((.+?)\)\+\+\+")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(input: &str, expected: &str) {
        assert_eq!(to_us_accents_default(input), expected, "input: {input:?}");
    }

    // Expected outputs generated with the Python reference implementation
    // (upstream tests/sanscript/accent_test.py cases plus invented ones).

    #[test]
    fn upstream_basic_cases() {
        check(
            "ग्रहो॑ भवति दर्शपूर्णमा॒सयो॑स्सृ॒ष्टयो॒र्धृत्यै॑  ।    \n\nसो॑ऽकामयत चातुर्मा॒स्यानि॑ सृजे॒येति॑ ।",
            "ग्र᳓हो भवति दर्शपूर्णमास᳓योस्सृष्ट᳓योर्धृ᳓त्यै  ।    \n\nसो᳙ऽकामयत चातुर्मास्या᳓नि सृजेये᳓ति ।",
        );
        check("न्यू॑नया जुहोति", "न्यू᳙नया जुहोति");
        check("स्वा॑ग्रयणो॒ जिन्व॑", "स्वा᳙ग्रयणो जि᳓न्व");
        check("ध्रु॒वो॑ न्यू॑नया जुहोति", "ध्रुवो᳙ न्यू᳙नया जुहोति");
        check(
            "स मे॑ ददातु प्र॒जां प॒शून् पुष्टिय्ँ॒ यशः॑",
            "स᳓ मे ददातु प्रजां᳓ पशू᳓न् पु᳓ष्टिय्ँ य᳓शः",
        );
        check("ते नो॑ऽवन्तु", "ते᳓ नोऽवन्तु");
        check("ए॒व सो॑ऽब्रवीत्", "एव᳓ सो᳙ऽब्रवीत्");
        check("सो॑ ऽनाधृ॒ष्यः ।(9)", "सो᳙ ऽनाधृष्यः᳓ ।(9)");
        check("॑सोऽकामयत", "॑सोऽकामयत");
    }

    #[test]
    fn upstream_yo_ye_avagraha_cases() {
        check("यो॑ऽपां पुष्पव्ँ॒ वेद॑", "यो᳙ऽपां᳓ पु᳓ष्पव्ँ वे᳓द");
        check(
            "यो॑ऽप्सु नावं॒ प्रति॑ष्ठिताव्ँ॒ वेद॑",
            "यो᳙ऽप्सु᳓ ना᳓वं प्र᳓तिष्ठिताव्ँ वे᳓द",
        );
        check(
            "ये॑ऽर्द्धमा॒साश्च॒ मासा॑श्च॒ ते चा॑तुर्मा॒स्यानि॑",
            "ये᳙ऽर्द्धमासा᳓श्च मा᳓साश्च ते᳓ चातुर्मास्या᳓नि",
        );
        check(
            "यो॑ऽस्मान्द्वेष्टि॒ यञ्च॑ व॒यन्द्वि॒ष्मः",
            "यो᳙ऽस्मा᳓न्द्वे᳓ष्टि य᳓ञ्च वय᳓न्द्विष्मः᳓",
        );
        check("ये॑ऽस्मिल्ँ लो॒के", "ये᳙ऽस्मिल्ँ᳓ लोके᳓");
        check(
            "तस्मि॑न्हीयताय्ँ॒ यो॑ऽस्मान् द्वेष्टि॒",
            "त᳓स्मिन्हीयताय्ँ यो᳙ऽस्मा᳓न् द्वे᳓ष्टि",
        );
        check(
            "दु॒र्मि॒त्रास्तस्मै॑ भूयासु॒र्यो॑ऽस्मान्द्वेष्टि॒ यञ्च॑ व॒यन्द्वि॒ष्मः",
            "दुर्मित्रा᳓स्त᳓स्मै भूयासुर्यो᳙ऽस्मा᳓न्द्वे᳓ष्टि य᳓ञ्च वय᳓न्द्विष्मः᳓",
        );
        check(
            "स भू॑या॒द्यो॑ऽस्मान्द्वेष्टि॒ यञ्च॑ व॒यन्द्वि॒ष्मः",
            "स᳓ भूयाद्यो᳙ऽस्मा᳓न्द्वे᳓ष्टि य᳓ञ्च वय᳓न्द्विष्मः᳓",
        );
        check(
            "व्य॑सौ यो॑ऽस्मान्द्वेष्टि॒ यञ्च॑ व॒यन्द्वि॒ष्म इत्या॑ह",
            "व्य᳙सौ᳓ यो᳙ऽस्मा᳓न्द्वे᳓ष्टि य᳓ञ्च वय᳓न्द्विष्म᳓ इ᳓त्याह",
        );
        check("अ॒सौ यो॑ऽस्त॒मेति॑", "असौ᳓ यो᳙ऽस्तमे᳓ति");
        check(
            "माऽऽचा॒र्यो॑ऽब्रवी॒दिति॑ होवाच",
            "मा᳓ऽऽचार्यो᳙ऽब्रवीदि᳓ति होवाच",
        );
        check("परि॒षद्यो॑ऽसि॒ पव॑मानः", "प᳓रिष᳓द्योऽसि प᳓वमानः");
        check(
            "यद्ब्रू॒याद्यो॑ऽग्निँ होता॑र॒मवृ॑था॒ इति॑",
            "य᳓द्ब्रूया᳓द्यो᳙ऽग्निँ᳓ हो᳓तारम᳓वृथा इ᳓ति",
        );
        check(
            "अथ॒ ये॑ऽमुतो॒ऽर्वाञ्च॑मुप॒यन्ति॑",
            "अ᳓थ ये᳙ऽमु᳓तोऽर्वा᳓ञ्चमुपय᳓न्ति",
        );
        check(
            "यो॑ऽरण्येऽनुवा॒क्यो॑ ग॒णः",
            "यो᳙ऽरण्येऽनुवाक्यो᳙ गणः᳓",
        );
        check("यो॑ऽग्नेर्दे॒वता॑या॒ एति॑", "यो᳙ऽग्ने᳓र्देव᳓ताया ए᳓ति");
        check(
            "यो॑ऽस्य प्र॒जाया॒मृध्या॑ता",
            "यो᳙ऽस्य प्रजा᳓यामृ᳓ध्याता",
        );
        check("यो॑ऽस्मै प्र॒जाम्प॒शून्", "यो᳙ऽस्मै प्रजा᳓म्पशू᳓न्");
        check("सो॒॑ऽग्नये॑ऽध्रियत", "सो᳓ऽग्न᳓येऽध्रियत");
        check("यो॑ऽसि॒ सोऽसि॑", "यो᳙ऽसि सो᳓ऽसि");
        check("म॒ही॒नाम्पयो॑ऽसि", "महीना᳓म्प᳓योऽसि");
    }

    #[test]
    fn upstream_kampa_pluta_and_av_cases() {
        check("अ॒न्यत्रा॒स्मन्न्यु᳡च्यतु", "अन्य᳓त्रास्म᳓न्न्यु᳙च्यतु");
        check(
            "दे॒वाना॑ममृतग॒र्भो᳡ऽसि॑ स्वप्न",
            "देवा᳓नाममृतगर्भो᳙ऽसि स्वप्न",
        );
        check(
            "अ॒प्स्व॑१न्तर॒मृत॑म॒प्सु भे॑ष॒जम्।",
            "अप्स्व᳙न्त᳓रमृ᳓तमप्सु᳓ भेषज᳓म्।",
        );
        check(
            "शं न॒ आपो॑ धन्व॒न्या॑३॒॑ शमु॑ सन्त्वनू॒प्याः॑।",
            "शं᳓ न आ᳓पो धन्वन्या᳙ श᳓मु सन्त्वनूप्याः᳙।",
        );
        check("तेना॑ ते त॒न्वे॑३ शं क॑रम्", "ते᳓ना ते तन्वे᳙ शं᳓ करम्");
        check(
            "यो व॑ आपो॒ऽपां भा॒गो॒३॒॑प्स्व॒न्तर्य॑जु॒ष्यो᳡",
            "यो᳓ व आपोऽपां᳓ भागो᳙प्स्वन्त᳓र्यजुष्यो᳙",
        );
        check(
            "स ए॒व मृ॒त्युः सो॒३॒॑मृतं॒ सो॒३॒॑भ्वं१॒॑ स रक्षः॑ ॥",
            "स᳓ एव᳓ मृत्युः᳓ सो᳙मृ᳓तं सो᳙भ्वं᳙ स᳓ र᳓क्षः ॥",
        );
        check(
            "अग॑न्म॒ स्वः१॒॑स्व᳡रगन्म॒ सं",
            "अ᳓गन्म स्वः᳙स्व᳙रगन्म सं᳓",
        );
        check("आ॒रे॑३ ऽसा॑व॒स्मद॑स्तु", "आरे᳙ ऽसा᳓वस्म᳓दस्तु");
        check("त॒न्व१॑ः॒ सुजा॑ताः", "तन्वः᳙ सु᳓जाताः");
        check(
            "न त्वा॒ भीरि॑व विन्दती३ँ ॥",
            "न᳓ त्वा भी᳓रिव विन्दती३ँ ॥",
        );
        check(
            "क्षि॒प्रं वै तस्य॑ पृच्छन्ति॒ यत्तदासी॑३दि॒दं नु ता३दिति॑ ॥",
            "क्षिप्रं᳓ वै᳓ त᳓स्य पृच्छन्ति य᳓त्त᳓दा᳓सी३दिदं᳓ नु᳓ ता᳓३दि᳓ति ॥",
        );
    }

    #[test]
    fn invented_cases() {
        check("ध्रु॒वो॑ऽसि ।  ", "ध्रुवो᳙ऽसि ।  ");
        check(
            "ध्रु॒वो॒॑ऽहँ स॑जा॒तेषु॑ भूयास॒न्  ",
            "ध्रुवो᳓ऽहँ᳓ सजाते᳓षु भूयासन्  ",
        );
        check("धीर॒श् चेत्ता॑ वसु॒वित्।", "धी᳓रश् चे᳓त्ता वसुवि᳓त्।");
        check("अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।", "अग्नि᳓मीळे पुरो᳓हितम् ।");
        check(
            "शं नो॑ दे॒वीर॒भिष्ट॑य॒ आपो॑ भवन्तु पी॒तये॑ ।",
            "शं᳓ नो देवी᳓रभि᳓ष्टय आ᳓पो भवन्तु पीत᳓ये ।",
        );
        check(
            "य॒ज्ञं या᳡मा॑हु॒र्भुव॑नस्य ।",
            "यज्ञं᳓ या᳙माहुर्भु᳓वनस्य ।",
        );
        check(
            "अ॒भि प्रेहि॑१॒ वाजि॑नि ओ३म् ।",
            "अभि᳓ प्रे᳓हि᳙ वा᳓जिनि ओ३म् ।",
        );
        check(
            "\"स त्वा+++(←तु + वै)+++ इडा॒म् उप॑ह्वयेत॒,",
            "\"स᳓ त्वा᳓+++(←तु + वै)+++ इ᳓डाम् उ᳓पह्वयेत,",
        );
        check(
            "अ॒ग्निमी॑ळे, पु॒रोहि॑तम्; यज॑मानः ।",
            "अग्नि᳓मीळे, पुरो᳓हितम्; य᳓जमानः ।",
        );
        check(
            "अ॒ग्निमी॑ळे\nपु॒रोहि॑तम् ।",
            "अग्नि᳓मीळे\nपुरो᳓हितम् ।",
        );
        check("ग्रहो᳓ भवति", "ग्रहो᳓ भवति");
        check("नमो भगवते ॥", "नमो भगवते ॥");
        check(
            "त॑स्माद्वा᳚ अप॑ उ॑पस्पृशति॥",
            "त᳙स्मा᳓द्वा अ᳓प उ᳙पस्पृशति॥",
        );
        check("सो॑ऽकामयत", "सो᳙ऽकामयत");
        check("को॑ऽपां वेद॑", "को᳙ऽपां᳓ वे᳓द");
        check(
            "न्यू॑नया +++(ध्रु॒वो॑ऽसि)+++ जुहोति",
            "न्यू᳙नया +++(ध्रुवो᳙ऽसि)+++ जुहोति",
        );
        check("", "");
        check("॑", "॑");
        check("+++ (ध्रु॒वो॑)+++", "+++ (ध्रुवो᳙)+++");
        check(
            "ध्रु॒वो॑+++(दु॒श्चरि॑तं॒)+++ न्यू॑नया",
            "ध्रुवो᳙+++(दुश्च᳓रितं)+++ न्यू᳙नया",
        );
    }

    #[test]
    fn custom_param_cases() {
        let mut p = UsAccentParams::default();
        p.pauses = "[।॥,;]+".to_string();
        assert_eq!(
            to_us_accents("ख॑ण्व॒खा३इ॑ खैम॒खा३इ॒ मध्ये॑", &p),
            "ख᳙ण्वखा᳓३इ खैमखा᳓३इ म᳓ध्ये"
        );
        assert_eq!(
            to_us_accents(
                "भ॒द्रा ह्य् अ᳡स्याः॒ प्रम॑तिर् ब॒भूव॒\nसेमं य॒ज्ञम् **अ॑वतु** दे॒व-गो॑पा ॥",
                &p
            ),
            "भद्रा᳓ ह्य् अ᳙स्याः प्र᳓मतिर् बभू᳓व\nसे᳓मं᳓ यज्ञ᳓म् **अवतु** देव᳓-गोपा ॥"
        );
        assert_eq!(
            to_us_accents("इषे त्वा\nऊर्जे त्वा॑ ।", &p),
            "इ᳓षे᳓ त्वा᳓\nऊ᳓र्जे᳓ त्वा ।"
        );
        let mut p2 = UsAccentParams::default();
        p2.udatta = "꣡".to_string();
        p2.svarita_new = "᳕".to_string();
        assert_eq!(
            to_us_accents(
                "ध्रु॒वो॑ऽसि ।  \nध्रु॒वो॒॑ऽहँ स॑जा॒तेषु॑+++(=haya)+++ भूयास॒न्  \nधीर॒श् चेत्ता॑ वसु॒वित्।",
                &p2
            ),
            "ध्रुवो᳕ऽसि ।  \nध्रुवो꣡ऽहँ꣡ सजाते꣡षु+++(=haya)+++ भूयासन्  \nधी꣡रश् चे꣡त्ता वसुवि꣡त्।"
        );
        let mut p3 = UsAccentParams::default();
        p3.sannatara_new = "॒".to_string();
        p3.dep_svarita_new = "᳜".to_string();
        assert_eq!(
            to_us_accents("ध्रु॒वो॑ न्यू॑नया जुहोति", &p3),
            "ध्रुवो᳜᳙ न्यू᳜᳙नया जुहोति"
        );
        assert_eq!(to_us_accents("ग्रहो॑ भवति", &p3), "ग्र᳓हो᳜ भवति");
    }

    #[test]
    fn dependent_accents_cases() {
        // Python upstream add_dependent_accents expectations.  Note:
        // the upstream test strings use "n" as a placeholder in the
        // older test file; the actual marks are ᳓ (udatta) / ᳙ (svarita).
        let p = DependentAccentParams::default();
        assert_eq!(
            add_dependent_accents(
                "ग्र᳓हो भवति दर्शपूर्णमास᳓योस्सृष्ट᳓योर्धृ᳓त्यै  ।",
                &p
            ),
            "ग्र᳓हो᳜ भवति दर्शपूर्णमा॒स᳓यो᳜स्सृ॒ष्ट᳓यो॒र्धृ᳓त्यै᳜  ।"
        );
        let mut p2 = p.clone();
        p2.dep_svarita = "॑".to_string();
        p2.udatta_new = Some(String::new());
        assert_eq!(
            add_dependent_accents(
                "ग्र᳓हो भवति दर्शपूर्णमास᳓योस्सृष्ट᳓योर्धृ᳓त्यै  ।",
                &p2
            ),
            "ग्रहो॑ भवति दर्शपूर्णमा॒सयो॑स्सृ॒ष्टयो॒र्धृत्यै॑  ।"
        );
        assert_eq!(add_dependent_accents("न्यू᳙नया जुहोति", &p), "न्यू᳙नया जुहोति");
        assert_eq!(add_dependent_accents("ग्रहो᳜ भवति", &p), "ग्रहो᳜ भवति");
        // Round trip: classical -> US -> classical (DEP=॑, no udatta marks).
        for text in [
            "स मे॑ ददातु प्र॒जां प॒शून् पुष्टिय्ँ॒ यशः॑",
            "दर्शपूर्णमा॒सयो॑स्सृ॒ष्टयो॒र्धृत्यै॑  ।",
            "चातुर्मा॒स्यानि॑ सृजे॒येति॑ ।",
            "ए॒तत्प्रति॒ वा असु॑राणाय्ँ य॒ज्ञो व्य॑च्छिद्यत ।  ",
        ] {
            let us = to_us_accents_default(text);
            assert_eq!(
                add_dependent_accents(&us, &p2),
                text,
                "round trip via {us:?}"
            );
        }
    }

    #[test]
    fn other_accent_functions() {
        assert_eq!(
            add_accent_to_previous_syllable("सैॗषा᳘ निदा᳘नेना यदि᳘डा॥", "ॗ", Some("ॗ"), false, false),
            "ॗसैषा᳘ निदा᳘नेना यदि᳘डा॥"
        );
        assert_eq!(
            add_accent_to_previous_syllable(
                "त॑स्माद्वा॑ अप॑ उ॑पस्पृशति॥ सो᳕ऽग्नि॑मेवा᳕भी॑क्षमाणः।",
                "᳕",
                Some("ॗ"),
                false,
                false
            ),
            "त॑स्माद्वा॑ अप॑ उ॑पस्पृशतिॗ॥ सोऽग्नि॑मेॗवाभी॑क्षमाणः।"
        );
        assert_eq!(
            add_accent_to_previous_syllable("सैॗषा᳘", "ॗ", Some("ॗ"), true, false),
            "सैषा᳘"
        );
        assert_eq!(
            add_accent_to_previous_syllable("त॑स्माद्वा॑", "॑", Some("᳓"), false, true),
            "᳓त॑स्मा᳓द्वा॑"
        );
        assert_eq!(
            to_shatapatha_svara("सैॗषा᳘ निदा᳘नेना यदि᳘डा॥"),
            "सैॗषा᳘ निदा᳘नेना यदि᳘डा॥"
        );
        assert_eq!(add_accent_to_end("रामः", "᳟"), "रामः");
        assert_eq!(add_accent_to_end("रामः!", "᳟"), "रामः᳟!");
        assert_eq!(add_accent_to_end("रामः\n", "᳟"), "रामः᳟\n");
        assert_eq!(
            set_diirgha_svaritas(
                "त॑स्माद्वा॑ अप॑ उ॑पस्पृशति॥ सो᳕ऽग्नि॑मेवा᳕भी॑क्षमाणः।",
                "᳚"
            ),
            "त॑स्माद्वा᳚ अप॑ उ॑पस्पृशति॥ सो᳕ऽग्नि॑मेवा᳕भी᳚क्षमाणः।"
        );
        assert_eq!(strip_accents("अ॒ग्निमी॑ळे᳓᳙꣡ॗ"), "अग्निमीळे");
        assert_eq!(
            detect_fake_us_accents("क᳓ख᳓ग᳓घ᳓ङ᳓च᳓छ᳓", 5),
            vec!["अ᳓अ᳓अ᳓अ᳓अ᳓अ᳓अ᳓".to_string()]
        );
        assert_eq!(
            detect_fake_us_accents("क᳓ख᳓ग॑घ᳓", 5),
            Vec::<String>::new()
        );
        assert_eq!(
            detect_fake_us_accents("क᳓ +++(ख᳓ग᳓घ᳓ङ᳓च᳓छ᳓)+++", 5),
            Vec::<String>::new()
        );
        assert_eq!(
            fix_kathaka_notation_default(
                "य॑त्प्राण॑द्वायु॑रक्षितम् प्रसवे᳙ऽश्वि॑नोर् वीर्या᳗वन्तं +++(कुहू᳚र्देवा॑नाम्)+++"
            ),
            "य᳓त्प्राण᳓द्वायु᳓रक्षितम् प्रसवे᳙ऽश्वि᳓नोर् वीर्या᳙वन्तं +++(कुहू᳙र्देवा᳓नाम्)+++"
        );
        assert_eq!(
            from_us_to_kathaka_notation_default(
                "य᳓त्प्राण᳓द्वायु᳓रक्षितम् प्रसवे᳙ऽश्वि᳓नोर् वीर्या᳙वन्तं +++(कुहू᳙र्देवा᳓नाम्)+++"
            ),
            "य॑त्प्राण॑द्वायु॑रक्षितम् प्रसवे᳙ऽश्वि॑नोर् वीर्या᳙वन्तं +++(कुहू᳙र्देवा॑नाम्)+++"
        );
    }
}
