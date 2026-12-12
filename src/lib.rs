//! sanscript (Rust): a faithful port of the `indic-transliteration`
//! Python package's core transliterators (the sanscript.js/.java
//! family), for the schemes Harvard-Kyoto, Harvard-Kyoto-Dravidian,
//! ISO 15919, IAST and Devanagari.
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

mod tables;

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
            is_devanagari: true,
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
    let mut add = |tok_str: &str, tok: Tok, m: &mut HashMap<String, Tok>| {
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

fn emit(toks: &[Tok], t: &SchemeTables) -> String {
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
            Tok::Yoga(dev) => out.push_str(lookup(t.yogavaahas, dev).unwrap_or(dev)),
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
    let src = tables(from);
    let toks = if src.is_devanagari {
        parse_devanagari(text, src)
    } else {
        parse_roman(text, src)
    };
    emit(&toks, tables(to))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn roundtrip() {
        for s in ["rAmAyaNa", "kRSNaH", "bhagavadgItA", "zaMkaraH"] {
            let deva = transliterate(s, Scheme::HarvardKyoto, Scheme::Devanagari);
            let back = transliterate(&deva, Scheme::Devanagari, Scheme::HarvardKyoto);
            assert_eq!(back, s, "roundtrip via {deva}");
        }
    }
}
