//! sanscript (Rust): a faithful port of the `indic-transliteration`
//! Python package's core transliterators (the sanscript.js/.java
//! family), for the schemes Harvard-Kyoto, Harvard-Kyoto-Dravidian,
//! ISO 15919, IAST, Devanagari and OPTITRANS(_Dravidian), plus the
//! Devanagari scheme helpers (`brahmic` module), the `accent` module
//! and scheme `detect`ion.
//!
//! Scheme tables (`src/tables.rs`, generated from the Python
//! package's SCHEMES definitions by `scripts/generate_tables.py`)
//! map each scheme's tokens to canonical Devanagari characters.
//! Transliteration parses the source into canonical tokens
//! (consonant / vowel / vowel-mark / yogavāha / symbol / accent),
//! then emits them in the target scheme — the same two-phase design
//! (and, on the test corpus, byte-identical output) as Python
//! sanscript, including its quirks: naive per-vowel handling of
//! English fragment strings, passthrough of non-token characters,
//! and precomposed nukta consonants (फ़, ज़, …) in Devanagari output.
//!
//! ```
//! use sanscript::{transliterate, Scheme};
//! assert_eq!(transliterate("saMskRtam", Scheme::HarvardKyoto, Scheme::Devanagari), "संस्कृतम्");
//! assert_eq!(transliterate("संस्कृतम्", Scheme::Devanagari, Scheme::Iso15919), "saṁskr̥tam");
//! ```

pub mod accent;
pub mod brahmic;
pub mod detect;
pub mod optitrans;
mod regexmini;
mod tables;

pub use accent::{
    add_accent_to_end, add_accent_to_previous_syllable, add_dependent_accents,
    add_dependent_accents_default, detect_fake_us_accents, fix_kathaka_notation,
    fix_kathaka_notation_default, from_us_to_kathaka_notation,
    from_us_to_kathaka_notation_default, set_diirgha_svaritas, strip_accents,
    to_shatapatha_svara, to_us_accents, to_us_accents_default, DependentAccentParams,
    UsAccentParams,
};
pub use brahmic::{
    fix_lazy_anusvaara, fix_lazy_anusvaara_except_padaantas, fix_lazy_anusvaara_for_scheme,
    fix_lazy_visarga, force_lazy_anusvaara, force_lazy_anusvaara_for_scheme,
    get_adjacent_syllable_index, get_consonant_letters, get_letters, get_numerals,
    join_post_viraama, join_strings, split_vyanjanas_and_svaras,
    split_vyanjanas_and_svaras_default,
};
pub use detect::{detect, DetectedScheme};
pub use optitrans::devanagari_to_optitrans;

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scheme {
    HarvardKyoto,
    /// Harvard-Kyoto as used for Dravidian languages (Tamil etc.):
    /// short e/o (ऎ/ॆ, ऒ/ॊ) distinguished from E/O (ए/े, ओ/ो) —
    /// indic_transliteration's `sanscript.roman.HK_DRAVIDIAN`,
    /// jyotisha's default roman source scheme.
    HarvardKyotoDravidian,
    Iso15919,
    Iast,
    Devanagari,
    /// OPTITRANS (`sanscript.OPTITRANS` in Python).
    Optitrans,
    /// OPTITRANS-Dravidian (`sanscript.OPTITRANS_DRAVIDIAN`).
    OptitransDravidian,
}

struct SchemeTables {
    consonants: &'static [(&'static str, &'static str)],
    extra_consonants: &'static [(&'static str, &'static str)],
    vowels: &'static [(&'static str, &'static str)],
    vowel_marks: &'static [(&'static str, &'static str)], // mark char (dev) -> token
    yogavaahas: &'static [(&'static str, &'static str)],
    symbols: &'static [(&'static str, &'static str)],
    accents: &'static [(&'static str, &'static str)],
    virama_token: &'static str,
    alternates: &'static [(&'static str, &'static str)], // alternate -> canonical
    shortcuts: &'static [(&'static str, &'static str)],  // long form -> shortcut
    is_devanagari: bool,
    parse_map: std::sync::OnceLock<HashMap<String, Tok>>,
}

fn tables(scheme: Scheme) -> &'static SchemeTables {
    // Leak-free statics: one instance per scheme via OnceLock.
    static HK: OnceLock<SchemeTables> = OnceLock::new();
    static HKD: OnceLock<SchemeTables> = OnceLock::new();
    static ISO: OnceLock<SchemeTables> = OnceLock::new();
    static IAST: OnceLock<SchemeTables> = OnceLock::new();
    static DEVA: OnceLock<SchemeTables> = OnceLock::new();
    static OPT: OnceLock<SchemeTables> = OnceLock::new();
    static OPTD: OnceLock<SchemeTables> = OnceLock::new();
    match scheme {
        Scheme::HarvardKyoto => HK.get_or_init(|| SchemeTables {
            consonants: tables::HK_CONSONANTS,
            extra_consonants: tables::HK_EXTRA_CONSONANTS,
            vowels: tables::HK_VOWELS,
            vowel_marks: tables::HK_VOWEL_MARKS,
            yogavaahas: tables::HK_YOGAVAAHAS,
            symbols: tables::HK_SYMBOLS,
            accents: &[],
            virama_token: tables::HK_VIRAMA,
            alternates: &[],
            shortcuts: &[],
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::HarvardKyotoDravidian => HKD.get_or_init(|| SchemeTables {
            consonants: tables::HKD_CONSONANTS,
            extra_consonants: tables::HKD_EXTRA_CONSONANTS,
            vowels: tables::HKD_VOWELS,
            vowel_marks: tables::HKD_VOWEL_MARKS,
            yogavaahas: tables::HKD_YOGAVAAHAS,
            symbols: tables::HKD_SYMBOLS,
            accents: &[],
            virama_token: tables::HKD_VIRAMA,
            alternates: &[],
            shortcuts: &[],
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::Iso15919 => ISO.get_or_init(|| SchemeTables {
            consonants: tables::ISO_CONSONANTS,
            extra_consonants: tables::ISO_EXTRA_CONSONANTS,
            vowels: tables::ISO_VOWELS,
            vowel_marks: tables::ISO_VOWEL_MARKS,
            yogavaahas: tables::ISO_YOGAVAAHAS,
            symbols: tables::ISO_SYMBOLS,
            accents: tables::ISO_ACCENTS,
            virama_token: tables::ISO_VIRAMA,
            alternates: tables::ISO_ALTERNATES,
            shortcuts: &[],
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::Iast => IAST.get_or_init(|| SchemeTables {
            consonants: tables::IAST_CONSONANTS,
            extra_consonants: tables::IAST_EXTRA_CONSONANTS,
            vowels: tables::IAST_VOWELS,
            vowel_marks: tables::IAST_VOWEL_MARKS,
            yogavaahas: tables::IAST_YOGAVAAHAS,
            symbols: tables::IAST_SYMBOLS,
            accents: tables::IAST_ACCENTS,
            virama_token: tables::IAST_VIRAMA,
            alternates: tables::IAST_ALTERNATES,
            shortcuts: &[],
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::Devanagari => DEVA.get_or_init(|| SchemeTables {
            consonants: tables::DEVANAGARI_CONSONANTS,
            extra_consonants: tables::DEVANAGARI_EXTRA_CONSONANTS,
            vowels: tables::DEVANAGARI_VOWELS,
            vowel_marks: tables::DEVANAGARI_VOWEL_MARKS,
            yogavaahas: tables::DEVANAGARI_YOGAVAAHAS,
            symbols: tables::DEVANAGARI_SYMBOLS,
            accents: tables::DEVANAGARI_ACCENTS,
            virama_token: tables::DEVANAGARI_VIRAMA,
            alternates: &[],
            shortcuts: &[],
            is_devanagari: true,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::Optitrans => OPT.get_or_init(|| SchemeTables {
            consonants: tables::OPTITRANS_CONSONANTS,
            extra_consonants: tables::OPTITRANS_EXTRA_CONSONANTS,
            vowels: tables::OPTITRANS_VOWELS,
            vowel_marks: tables::OPTITRANS_VOWEL_MARKS,
            yogavaahas: tables::OPTITRANS_YOGAVAAHAS,
            symbols: tables::OPTITRANS_SYMBOLS,
            accents: tables::OPTITRANS_ACCENTS,
            virama_token: tables::OPTITRANS_VIRAMA,
            alternates: tables::OPTITRANS_ALTERNATES,
            shortcuts: tables::OPTITRANS_SHORTCUTS,
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
        Scheme::OptitransDravidian => OPTD.get_or_init(|| SchemeTables {
            consonants: tables::OPTITRANS_DRAVIDIAN_CONSONANTS,
            extra_consonants: tables::OPTITRANS_DRAVIDIAN_EXTRA_CONSONANTS,
            vowels: tables::OPTITRANS_DRAVIDIAN_VOWELS,
            vowel_marks: tables::OPTITRANS_DRAVIDIAN_VOWEL_MARKS,
            yogavaahas: tables::OPTITRANS_DRAVIDIAN_YOGAVAAHAS,
            symbols: tables::OPTITRANS_DRAVIDIAN_SYMBOLS,
            accents: tables::OPTITRANS_DRAVIDIAN_ACCENTS,
            virama_token: tables::OPTITRANS_DRAVIDIAN_VIRAMA,
            alternates: tables::OPTITRANS_DRAVIDIAN_ALTERNATES,
            shortcuts: tables::OPTITRANS_DRAVIDIAN_SHORTCUTS,
            is_devanagari: false,
            parse_map: std::sync::OnceLock::new(),
        }),
    }
}

const INHERENT_VOWEL: &str = "अ";
const VIRAMA_DEV: &str = "्";
const NUKTA_DEV: char = '\u{93c}';

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Cons(&'static str),
    ConsDead(&'static str),
    Vowel(&'static str),
    Mark(&'static str), // keyed by dependent-sign char
    Yoga(&'static str),
    Symbol(&'static str),
    Accent(&'static str),
    Raw(char),
}

fn lookup<'a>(table: &'a [(&'static str, &'static str)], dev: &str) -> Option<&'static str> {
    table.iter().find(|(d, _)| *d == dev).map(|(_, t)| *t)
}

fn cons_token<'a>(t: &SchemeTables, dev: &'a str) -> &'a str {
    lookup(t.consonants, dev)
        .or_else(|| lookup(t.extra_consonants, dev))
        .unwrap_or(dev)
}

fn vowel_token<'a>(t: &SchemeTables, dev: &'a str) -> &'a str {
    lookup(t.vowels, dev).unwrap_or(dev)
}

/// Dependent-sign (mark) token for a vowel, in scheme `t`.
fn mark_token_for_vowel(t: &SchemeTables, vowel_dev: &str) -> Option<&'static str> {
    let mark_dev = tables::VOWEL_TO_MARK_DEV
        .iter()
        .find(|(v, _)| *v == vowel_dev)
        .map(|(_, m)| *m)?;
    lookup(t.vowel_marks, mark_dev).or(Some(mark_dev))
}

fn build_map(t: &SchemeTables) -> HashMap<String, Tok> {
    let mut m: HashMap<String, Tok> = HashMap::new();
    let add = |tok_str: &str, tok: Tok, m: &mut HashMap<String, Tok>| {
        if !tok_str.is_empty() {
            m.entry(tok_str.to_string()).or_insert(tok);
        }
    };
    for (dev, s_) in t.consonants {
        add(s_, Tok::Cons(dev), &mut m);
    }
    for (dev, s_) in t.extra_consonants {
        add(s_, Tok::Cons(dev), &mut m);
    }
    for (dev, s_) in t.vowels {
        add(s_, Tok::Vowel(dev), &mut m);
    }
    for (dev, s_) in t.yogavaahas {
        add(s_, Tok::Yoga(dev), &mut m);
    }
    for (dev, s_) in t.symbols {
        add(s_, Tok::Symbol(dev), &mut m);
    }
    for (dev, s_) in t.accents {
        add(s_, Tok::Accent(dev), &mut m);
    }
    // Alternates resolve through their canonical token.
    for (alt, canon) in t.alternates {
        if let Some(tok) = m.get(*canon).copied() {
            add(alt, tok, &mut m);
        }
    }
    m
}

fn parse_map(t: &SchemeTables) -> &HashMap<String, Tok> {
    t.parse_map.get_or_init(|| build_map(t))
}

fn parse_roman(text: &str, t: &SchemeTables) -> Vec<Tok> {
    let map = parse_map(t);
    let max_len = map.keys().map(|k| k.chars().count()).max().unwrap_or(1);
    let mut toks = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut matched: Option<(Tok, usize)> = None;
        let upper = max_len.min(chars.len() - i);
        for len in (1..=upper).rev() {
            let cand: String = chars[i..i + len].iter().collect();
            if let Some(tok) = map.get(&cand) {
                matched = Some((*tok, len));
                break;
            }
        }
        match matched {
            Some((tok, len)) => {
                toks.push(tok);
                i += len;
            }
            None => {
                toks.push(Tok::Raw(chars[i]));
                i += 1;
            }
        }
    }
    toks
}

fn dev_char_of<'a>(table: &'a [(&'static str, &'static str)], s: &str) -> Option<&'static str> {
    // table keyed dev -> tok; check membership of a dev string.
    table.iter().find(|(d, _)| *d == s).map(|(d, _)| *d)
}

fn parse_devanagari(text: &str, t: &SchemeTables) -> Vec<Tok> {
    let mut toks: Vec<Tok> = Vec::new();
    let mut buf = [0u8; 4];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let key = c.encode_utf8(&mut buf).to_string();
        if c == NUKTA_DEV {
            // Merge a following nukta into the precomposed consonant.
            let merged = match toks.last_mut() {
                Some(Tok::Cons(dev)) => tables::NUKTA_COMPOSE
                    .iter()
                    .find(|(base, _)| *base == *dev)
                    .map(|(_, pre)| *pre),
                _ => None,
            };
            match merged {
                Some(pre) => {
                    *toks.last_mut().unwrap() = Tok::Cons(pre);
                    // The merged consonant still needs its implicit
                    // inherent-vowel decision (decomposed nukta input
                    // like फ + ◌़ + ड = फ़ड... must read "faḍ...").
                    let implicit = match chars.peek() {
                        None => true,
                        Some(&nc) => {
                            let mut nbuf = [0u8; 4];
                            let nkey = nc.encode_utf8(&mut nbuf).to_string();
                            !(nkey == VIRAMA_DEV
                                || nc == NUKTA_DEV
                                || dev_char_of(t.vowel_marks, &nkey).is_some())
                        }
                    };
                    if implicit {
                        toks.push(Tok::Vowel(INHERENT_VOWEL));
                    }
                }
                None => toks.push(Tok::Raw(c)),
            }
            continue;
        }
        if key == VIRAMA_DEV {
            match toks.last_mut() {
                Some(Tok::Cons(dev)) => {
                    let d = *dev;
                    *toks.last_mut().unwrap() = Tok::ConsDead(d);
                }
                _ => toks.push(Tok::Raw(c)),
            }
            continue;
        }
        if let Some(dev) = dev_char_of(t.consonants, &key).or_else(|| dev_char_of(t.extra_consonants, &key)) {
            toks.push(Tok::Cons(dev));
            // Implicit inherent vowel: a consonant not followed by a
            // virama, vowel mark or nukta carries inherent अ.
            let implicit = match chars.peek() {
                None => true,
                Some(&nc) => {
                    let mut nbuf = [0u8; 4];
                    let nkey = nc.encode_utf8(&mut nbuf).to_string();
                    !(nkey == VIRAMA_DEV
                        || nc == NUKTA_DEV
                        || dev_char_of(t.vowel_marks, &nkey).is_some())
                }
            };
            if implicit {
                toks.push(Tok::Vowel(INHERENT_VOWEL));
            }
        } else if let Some(dev) = dev_char_of(t.vowels, &key) {
            toks.push(Tok::Vowel(dev));
        } else if let Some(dev) = dev_char_of(t.vowel_marks, &key) {
            toks.push(Tok::Mark(dev));
        } else if let Some(dev) = dev_char_of(t.yogavaahas, &key) {
            toks.push(Tok::Yoga(dev));
        } else if let Some(dev) = dev_char_of(t.symbols, &key) {
            toks.push(Tok::Symbol(dev));
        } else if let Some(dev) = dev_char_of(t.accents, &key) {
            toks.push(Tok::Accent(dev));
        } else {
            toks.push(Tok::Raw(c));
        }
    }
    toks
}

fn emit(toks: &[Tok], t: &SchemeTables, yoga_passthrough_dot_m: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < toks.len() {
        match toks[i] {
            Tok::Cons(dev) => {
                out.push_str(cons_token(t, dev));
                match toks.get(i + 1) {
                    Some(Tok::Vowel(v)) => {
                        if *v == INHERENT_VOWEL {
                            if !t.is_devanagari {
                                out.push_str(vowel_token(t, INHERENT_VOWEL));
                            }
                        } else if let Some(mt) = mark_token_for_vowel(t, v) {
                            out.push_str(mt);
                        } else {
                            // No dependent form: emit independent vowel.
                            out.push_str(vowel_token(t, v));
                        }
                        i += 1;
                    }
                    Some(Tok::Mark(m)) => {
                        if t.is_devanagari {
                            out.push_str(m);
                        } else {
                            out.push_str(lookup(t.vowel_marks, m).unwrap_or(m));
                        }
                        i += 1;
                    }
                    _ => {
                        out.push_str(t.virama_token);
                    }
                }
            }
            Tok::ConsDead(dev) => {
                out.push_str(cons_token(t, dev));
                out.push_str(t.virama_token);
            }
            Tok::Vowel(v) => out.push_str(vowel_token(t, v)),
            Tok::Mark(m) => {
                if t.is_devanagari {
                    out.push_str(m);
                } else {
                    out.push_str(lookup(t.vowel_marks, m).unwrap_or(m));
                }
            }
            Tok::Yoga(dev) => match lookup(t.yogavaahas, dev) {
                Some(tok) => out.push_str(tok),
                // Python SchemeMap pass-through emits the original source
                // token; for the IAST `ṁ` alternate (canonical ꣳ) with an
                // OPTITRANS target that is `ṁ` itself. (The decomposed
                // `ṁ` alternate canonicalizes identically and also
                // becomes `ṁ` here — a documented approximation.)
                None if yoga_passthrough_dot_m && *dev == *"\u{a8f3}" => out.push('\u{1e41}'),
                None => out.push_str(dev),
            },
            Tok::Symbol(dev) => out.push_str(lookup(t.symbols, dev).unwrap_or(dev)),
            Tok::Accent(dev) => out.push_str(lookup(t.accents, dev).unwrap_or(dev)),
            Tok::Raw(c) => out.push(c),
        }
        i += 1;
    }
    out
}

/// Transliterate `text` from `from` scheme to `to` scheme, mirroring
/// indic_transliteration's sanscript.transliterate.
pub fn transliterate(text: &str, from: Scheme, to: Scheme) -> String {
    // Devanagari -> OPTITRANS(_DRAVIDIAN) goes through the dedicated
    // char-based emitter (see `optitrans` module): the generic token
    // emitter would split conjunct tokens such as क्ष that Python's
    // Brahmic mapper emits as the single OPTITRANS token `x`.
    if from == Scheme::Devanagari
        && matches!(to, Scheme::Optitrans | Scheme::OptitransDravidian)
    {
        return optitrans::devanagari_to_optitrans(
            text,
            to == Scheme::OptitransDravidian,
        );
    }
    let src = tables(from);
    let dst = tables(to);
    // Accent symbols present in both schemes (Python's
    // `scheme_map.accents`, keyed by from-scheme symbols).
    let accent_keys: Vec<&'static str> = src
        .accents
        .iter()
        .map(|(d, _)| *d)
        .filter(|d| dst.accents.iter().any(|(dd, _)| dd == d))
        .collect();
    // Python: data = from_scheme.unapply_shortcuts(data)
    let data = optitrans::unapply_shortcuts(text, src.shortcuts);
    // Brahmic mapper: if to_roman and accents non-empty, swap
    // (yogavāha, accent) pairs in the input before mapping.
    let data = if src.is_devanagari && !dst.is_devanagari && !accent_keys.is_empty() {
        let yoga_keys: Vec<&'static str> =
            src.yogavaahas.iter().map(|(d, _)| *d).collect();
        optitrans::swap_adjacent_pairs(&data, &yoga_keys, &accent_keys)
    } else {
        data
    };
    let toks = if src.is_devanagari {
        parse_devanagari(&data, src)
    } else {
        parse_roman(&data, src)
    };
    let yoga_passthrough_dot_m = !src.is_devanagari
        && matches!(to, Scheme::Optitrans | Scheme::OptitransDravidian);
    let mut result = emit(&toks, dst, yoga_passthrough_dot_m);
    // Roman mapper: if not to_roman and accents non-empty, swap
    // (accent, yogavāha) pairs in the Devanagari result.
    if !src.is_devanagari && dst.is_devanagari && !accent_keys.is_empty() {
        let yoga_keys: Vec<&'static str> =
            dst.yogavaahas.iter().map(|(d, _)| *d).collect();
        result = optitrans::swap_adjacent_pairs(&result, &accent_keys, &yoga_keys);
    }
    // Python: result = to_scheme.apply_shortcuts(result)
    optitrans::apply_shortcuts(&result, dst.shortcuts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iast_dot_m_passthrough_to_optitrans() {
        // IAST `ṁ` (alternate of `m̐`, canonical ꣳ) has no OPTITRANS
        // token; Python's scheme-map pass-through emits the source text.
        assert_eq!(
            transliterate("saṁskṛtam", Scheme::Iast, Scheme::Optitrans),
            "saṁskRtam"
        );
        // Direct Devanagari input keeps ꣳ (brahmic passthrough).
        assert_eq!(
            transliterate("सꣳस्कृतम्", Scheme::Devanagari, Scheme::Optitrans),
            "saꣳskRtam"
        );
    }

    #[test]
    fn hk_to_devanagari_basics() {
        assert_eq!(
            transliterate("saMskRtam", Scheme::HarvardKyoto, Scheme::Devanagari),
            "संस्कृतम्"
        );
        assert_eq!(
            transliterate("rAma", Scheme::HarvardKyoto, Scheme::Devanagari),
            "राम"
        );
        // Dead consonants get explicit virama.
        assert_eq!(
            transliterate("kt", Scheme::HarvardKyoto, Scheme::Devanagari),
            "क्त्"
        );
        // English fragments: sanscript keeps every vowel separate.
        assert_eq!(
            transliterate("SpecialPuja", Scheme::HarvardKyoto, Scheme::Devanagari),
            "ष्पेचिअल्Pउज"
        );
        // Nukta extras come out precomposed (फ़ U+095E, not फ + ◌़).
        assert_eq!(
            transliterate("faDnavIs", Scheme::HarvardKyoto, Scheme::Devanagari),
            "फ़ड्नवीस्"
        );
        // '~' candrabindu yogavāha.
        assert_eq!(
            transliterate("giriH~ArAdhanA", Scheme::HarvardKyoto, Scheme::Devanagari),
            "गिरिःँआराधना"
        );
        // '.' passes through untouched.
        assert_eq!(
            transliterate(".md", Scheme::HarvardKyoto, Scheme::Devanagari),
            ".म्द्"
        );
    }

    #[test]
    fn devanagari_to_roman() {
        assert_eq!(
            transliterate("संस्कृतम्", Scheme::Devanagari, Scheme::Iso15919),
            "saṁskr̥tam"
        );
        assert_eq!(
            transliterate("संस्कृतम्", Scheme::Devanagari, Scheme::Iast),
            "saṃskṛtam"
        );
        assert_eq!(
            transliterate("कृष्णः", Scheme::Devanagari, Scheme::HarvardKyoto),
            "kRSNaH"
        );
        // Decomposed nukta in the source merges to the precomposed
        // consonant (ज + ◌़ = ज़), inherent vowel intact — matching
        // Python sanscript ("zaa" for a trailing Latin 'a' Raw).
        assert_eq!(
            transliterate("ज\u{93c}a", Scheme::Devanagari, Scheme::Iso15919),
            "zaa"
        );
        assert_eq!(
            transliterate("\u{92b}\u{93c}\u{921}", Scheme::Devanagari, Scheme::Iso15919),
            "faḍa"
        );
    }

    #[test]
    fn hk_to_iso_and_iast() {
        assert_eq!(
            transliterate("saMskRtam", Scheme::HarvardKyoto, Scheme::Iso15919),
            "saṁskr̥tam"
        );
        assert_eq!(
            transliterate("saMskRtam", Scheme::HarvardKyoto, Scheme::Iast),
            "saṃskṛtam"
        );
        assert_eq!(
            transliterate("zaniH", Scheme::HarvardKyoto, Scheme::Iso15919),
            "śaniḥ"
        );
    }

    #[test]
    fn hk_dravidian_short_vowels() {
        // HK-Dravidian distinguishes short e/o from E/O.
        assert_eq!(
            transliterate("toNDara", Scheme::HarvardKyotoDravidian, Scheme::Devanagari),
            "तॊण्डर"
        );
        assert_eq!(
            transliterate("kEka", Scheme::HarvardKyotoDravidian, Scheme::Devanagari),
            "केक"
        );
        assert_eq!(
            transliterate("Eka", Scheme::HarvardKyotoDravidian, Scheme::Devanagari),
            "एक"
        );
        // ...where plain Harvard-Kyoto leaves 'E' untouched (Python quirk).
        assert_eq!(
            transliterate("Eka", Scheme::HarvardKyoto, Scheme::Devanagari),
            "Eक"
        );
    }

    #[test]
    fn optitrans_emission_and_parsing() {
        // Expected values from Python sanscript.transliterate(..., OPTITRANS).
        for (deva, opt) in [
            ("संस्कृतम्", "saMskRtam"),
            ("क्षत्रिय", "xatriya"),
            ("ज्ञानी", "jnAnI"),
            ("कृष्णः", "kRShNaH"),
            ("रामायणम्", "rAmAyaNam"),
            ("भगवद्गीता", "bhagavadgItA"),
            ("अङ्कः", "ankaH"),
            ("अञ्चरः", "ancharaH"),
            ("सञ्चयः", "sanchayaH"),
            ("ङ्क्ष", "nxa"),
            ("ॐ नमः शिवाय", "OM namaH shivAya"),
            ("ऋषिः", "RShiH"),
            ("गमंऽस्ति", "gamaM.asti"),
            ("अग्निमी॑ळे", "agnimI\\'Le"),
            ("शङ्करः", "shankaraH"),
            ("सङ्गमः", "sangamaH"),
            ("पञ्च", "pancha"),
            ("१२३।", "123|"),
            ("रामःँ", "rAmaH.N"),
            ("कःᳵ पःᳶ", "kaHkH paHpH"),
            ("सङ्ख्या", "sankhyA"),
            ("मञ्जूषा", "manjUShA"),
            ("वाङ्मयम्", "vA~Nmayam"),
            ("ॠकारः", "RRkAraH"),
            ("ऍऑ", "eaoa"),
        ] {
            assert_eq!(
                transliterate(deva, Scheme::Devanagari, Scheme::Optitrans),
                opt,
                "dev->opt {deva}"
            );
        }
        for (deva, optd) in [
            ("ओम्", "Om"),
            ("ऌकारः", "L^ikAraH"),
            ("ऎऐओऔ", "eaiOau"),
            ("कॢ कॣ", "kL^i kL^I"),
            ("अग्निमी॑ळे", "agnimI\\'LE"),
            ("ऍऑ", "eaoa"),
        ] {
            assert_eq!(
                transliterate(deva, Scheme::Devanagari, Scheme::OptitransDravidian),
                optd,
                "dev->optd {deva}"
            );
        }
        // OPTITRANS -> Devanagari (incl. shortcut expansion `nc` -> `~nc`).
        for (opt, deva) in [
            ("saMskRtam", "संस्कृतम्"),
            ("xatriya", "क्षत्रिय"),
            ("jnAnI", "ज्ञानी"),
            ("kRShNaH", "कृष्णः"),
            ("a~ncara", "अञ्चर"),
            ("ancara", "अञ्चर"),
            ("a~Nka", "अङ्क"),
            (".aGa", "ऽGअ"),
            ("OM", "ॐ"),
            ("ea oa E O L^i LLI", "ऍ ऑ ऎ ऒ ऌ ॡ"),
            ("123|", "१२३।"),
            ("\\'a \\_i", "॑अ ॒इ"),
        ] {
            assert_eq!(
                transliterate(opt, Scheme::Optitrans, Scheme::Devanagari),
                deva,
                "opt->dev {opt}"
            );
        }
        // Roman -> OPTITRANS via canonical tokens.
        assert_eq!(
            transliterate("kSatriya", Scheme::HarvardKyoto, Scheme::Optitrans),
            "xatriya"
        );
        assert_eq!(
            transliterate("xatriya", Scheme::Optitrans, Scheme::HarvardKyoto),
            "kSatriya"
        );
        assert_eq!(
            transliterate("kṣatriya", Scheme::Iast, Scheme::Optitrans),
            "xatriya"
        );
        assert_eq!(
            transliterate("saṃskṛtam", Scheme::Iast, Scheme::Optitrans),
            "saMskRtam"
        );
        // Accent/yogavāha ordering (Python mappers swap the pair):
        // Devanagari -> roman emits accent before yogavāha when the
        // target scheme has accents; roman -> Devanagari swaps back.
        assert_eq!(
            transliterate("मनः॑", Scheme::Devanagari, Scheme::Iast),
            "mana̭ḥ"
        );
        assert_eq!(
            transliterate("mana̭ḥ", Scheme::Iast, Scheme::Devanagari),
            "मनः॑"
        );
        assert_eq!(
            transliterate("mana\\'H", Scheme::Optitrans, Scheme::Devanagari),
            "मनः॑"
        );
        assert_eq!(
            transliterate("रामं॒", Scheme::Devanagari, Scheme::Iso15919),
            "rāma\u{331}\u{1e41}"
        );
    }

    #[test]
    fn roundtrip() {
        for s in ["rAmAyaNa", "kRSNaH", "bhagavadgItA", "zaMkaraH"] {
            let deva = transliterate(s, Scheme::HarvardKyoto, Scheme::Devanagari);
            let back = transliterate(&deva, Scheme::Devanagari, Scheme::HarvardKyoto);
            assert_eq!(back, s, "roundtrip via {deva}");
        }
    }
}
