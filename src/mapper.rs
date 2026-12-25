//! Generic transliteration engine: a faithful port of the Python
//! `sanscript` package's `SchemeMap` plus its Brahmic (`brahmic_mapper`)
//! and Roman (`roman_mapper`) scanners, operating purely on
//! [`SchemeDef`] data — with optional flags for `sanscript.js`
//! semantics (`syncope`, `skip_sgml`, `js_compat`, `preferred_alternates`).
//!
//! Hot-path matching uses a UTF-8 byte trie built once per [`SchemeMap`]
//! (256-entry root jump table + compact edge lists), eliminating per-token
//! allocations and hash lookups.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::nfc_compose::NFC_COMPOSE;
use crate::scheme::{
    scheme_by_name, SchemeDef, CAPITALIZABLE_SCHEME_IDS,
    FIRST_SOUND_WINS_SCHEMES,
};

/// Options mirroring Python `sanscript.transliterate(**kw)` and JS
/// `Sanscript.t(..., options)`. Default is Python-compatible.
#[derive(Debug, Clone, Default)]
pub struct TransliterateOptions {
    /// Tokens that toggle transliteration off/on (discarded). Python's
    /// roman mapper advances a fixed 2 characters past a toggler,
    /// whatever its length; that quirk is preserved.
    pub togglers: Vec<String>,
    /// Tokens that suspend transliteration (retained in the output).
    pub suspend_on: Vec<String>,
    /// Tokens that resume transliteration after a suspend token.
    pub suspend_off: Vec<String>,
    /// Python `maybe_use_dravidian_variant`: `"yes"` or `"force"`.
    pub maybe_use_dravidian_variant: Option<String>,
    /// JS `syncope`: Hindi-style word-final implicit-vowel suppression.
    pub syncope: bool,
    /// JS `skip_sgml`: pass `<...>` tags untouched in Roman input.
    pub skip_sgml: bool,
    /// JS `preferred_alternates`: target-specific post-pass replacements.
    pub preferred_alternates: Vec<(String, String)>,
    /// Enable `sanscript.js` behaviours that differ from Python:
    /// `##` toggle in both Roman and Brahmic scanners (with dangling-`#`
    /// handling in Brahmic), ITRANS `{\m+}`/`.h`/`\` escapes,
    /// `tamil_superscripted` post-mark digit move, `syncope`/`skip_sgml`
    /// support, and JS `makeMap` handling of `ॐ` in capitalizable schemes.
    pub js_compat: bool,
}

// ---- Compact UTF-8 byte trie ----

const NO_VAL: u32 = u32::MAX;

#[derive(Clone)]
struct TrieNode {
    edges: Vec<(u8, u32)>,
    val: u32,
}

struct ByteTrie<T> {
    root: [u32; 256], // 0 = no edge; otherwise node index (>= 1)
    nodes: Vec<TrieNode>,
    values: Vec<T>,
}

impl<T> ByteTrie<T> {
    fn new() -> Self {
        ByteTrie {
            root: [0; 256],
            nodes: vec![TrieNode {
                edges: Vec::new(),
                val: NO_VAL,
            }],
            values: Vec::new(),
        }
    }

    fn insert(&mut self, key: &str, val: T) {
        let bytes = key.as_bytes();
        if bytes.is_empty() {
            return;
        }
        let val_idx = self.values.len() as u32;
        self.values.push(val);

        let b0 = bytes[0] as usize;
        let mut cur = self.root[b0];
        if cur == 0 {
            cur = self.nodes.len() as u32;
            self.nodes.push(TrieNode {
                edges: Vec::new(),
                val: NO_VAL,
            });
            self.root[b0] = cur;
        }
        for &b in &bytes[1..] {
            let next = self.nodes[cur as usize]
                .edges
                .iter()
                .find(|&&(eb, _)| eb == b)
                .map(|&(_, idx)| idx);
            cur = match next {
                Some(idx) => idx,
                None => {
                    let idx = self.nodes.len() as u32;
                    self.nodes.push(TrieNode {
                        edges: Vec::new(),
                        val: NO_VAL,
                    });
                    self.nodes[cur as usize].edges.push((b, idx));
                    idx
                }
            };
        }
        self.nodes[cur as usize].val = val_idx;
    }

    /// Longest match starting at `bytes[0..]`: returns `(matched_bytes, &T)`.
    #[inline]
    fn longest_match(&self, bytes: &[u8]) -> Option<(usize, &T)> {
        let mut node_idx = *self.root.get(*bytes.first()? as usize)?;
        if node_idx == 0 {
            return None;
        }
        let mut best: Option<(usize, u32)> = None;
        let v0 = self.nodes[node_idx as usize].val;
        if v0 != NO_VAL {
            best = Some((1, v0));
        }
        for (offset, &b) in bytes[1..].iter().enumerate() {
            let next = self.nodes[node_idx as usize]
                .edges
                .iter()
                .find(|&&(eb, _)| eb == b)
                .map(|&(_, idx)| idx);
            match next {
                Some(idx) => {
                    node_idx = idx;
                    let v = self.nodes[idx as usize].val;
                    if v != NO_VAL {
                        best = Some((offset + 2, v));
                    }
                }
                None => break,
            }
        }
        best.map(|(len, vidx)| (len, &self.values[vidx as usize]))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BrahmicKind {
    VowelMark,
    Virama,
    NonMark,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IsoVowel {
    None,
    ShortA,
    IorU,
}

struct BrahmicEntry {
    kind: BrahmicKind,
    out: String,
    is_consonant: bool,
    /// When `is_vowel && !is_vowel_mark`: ISO classification of target vowel.
    iso_vowel: IsoVowel,
}

struct RomanEntry {
    is_vowel: bool,
    vowel_mark: String,
    non_mark: Option<String>,
    is_consonant: bool,
    is_ambiguous_om: bool,
    is_short_a_source: bool,
    /// For ambiguous_om: the longest shorter prefix (bytes, entry index)
    /// that matches when `had_consonant` suppresses ambiguous_om.
    shorter_non_om: Option<(usize, usize)>,
}

/// A precomputed mapping between two schemes (Python `SchemeMap`).
/// Build once and reuse via [`transliterate_with_map`] for bulk work;
/// [`transliterate_named`] caches maps for built-in schemes.
pub struct SchemeMap<'a> {
    from_scheme: &'a SchemeDef,
    to_scheme: &'a SchemeDef,
    vowel_marks: HashMap<String, String>,
    virama: HashMap<String, String>,
    virama_first_value: String,
    vowels: HashMap<String, String>,
    consonants: HashMap<String, String>,
    non_marks_viraama: HashMap<String, String>,
    accents: HashMap<String, String>,
    ambiguous_om: String,
    max_key_len: usize,
    // Fast byte-trie scanners built once per SchemeMap:
    brahmic_trie: ByteTrie<BrahmicEntry>,
    roman_trie: ByteTrie<RomanEntry>,
    // Precomputed accent/yogavāha swap char sets & syncope symbols:
    swap_pre_first: HashSet<char>,
    swap_pre_second: HashSet<char>,
    swap_post_first: HashSet<char>,
    swap_post_second: HashSet<char>,
    from_symbols: HashSet<String>,
    to_inherent_a: String,
    // JS-only precomputed patterns for tamil_superscripted:
    js_tamil_sup_marks: Vec<char>,
    js_tamil_sup_keeps: Vec<String>,
}

impl<'a> SchemeMap<'a> {
    pub fn new(from_scheme: &'a SchemeDef, to_scheme: &'a SchemeDef) -> Self {
        Self::new_with_mode(from_scheme, to_scheme, false)
    }

    pub fn new_js(from_scheme: &'a SchemeDef, to_scheme: &'a SchemeDef) -> Self {
        Self::new_with_mode(from_scheme, to_scheme, true)
    }

    fn new_with_mode(
        from_scheme: &'a SchemeDef,
        to_scheme: &'a SchemeDef,
        js_compat: bool,
    ) -> Self {
        let from = from_scheme;
        let to = to_scheme;
        let ambiguous_om = format!(
            "{}{}",
            from.get("vowels", "ओ").unwrap_or(""),
            from.get("yogavaahas", "ं").unwrap_or("")
        );
        let mut max_key_len = 0usize;
        for (_, pairs) in &from.groups {
            for (k, v) in pairs {
                max_key_len = max_key_len.max(k.chars().count()).max(v.chars().count());
            }
        }
        for (_, vs) in from
            .alternates
            .iter()
            .chain(from.accented_vowel_alternates.iter())
        {
            for v in vs {
                max_key_len = max_key_len.max(v.chars().count());
            }
        }
        for (k, vs) in &from.shortcuts {
            max_key_len = max_key_len.max(k.chars().count());
            for v in vs {
                max_key_len = max_key_len.max(v.chars().count());
            }
        }

        let skip_om = !js_compat
            && CAPITALIZABLE_SCHEME_IDS.contains(&from.name.as_str());
        let first_symbol_wins =
            FIRST_SOUND_WINS_SCHEMES.contains(&from.name.as_str());
        let alternates_of: HashMap<&str, &Vec<String>> = from
            .alternates
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .collect();

        let to_inherent_a = to.get("vowels", "अ").unwrap_or("").to_string();
        let from_symbols: HashSet<String> = from
            .group("symbols")
            .map(|pairs| pairs.iter().map(|(_, v)| v.clone()).collect())
            .unwrap_or_default();

        let mut map = SchemeMap {
            from_scheme: from,
            to_scheme: to,
            vowel_marks: HashMap::new(),
            virama: HashMap::new(),
            virama_first_value: String::new(),
            vowels: HashMap::new(),
            consonants: HashMap::new(),
            non_marks_viraama: HashMap::new(),
            accents: HashMap::new(),
            ambiguous_om,
            max_key_len,
            brahmic_trie: ByteTrie::new(),
            roman_trie: ByteTrie::new(),
            swap_pre_first: HashSet::new(),
            swap_pre_second: HashSet::new(),
            swap_post_first: HashSet::new(),
            swap_post_second: HashSet::new(),
            from_symbols,
            to_inherent_a,
            js_tamil_sup_marks: Vec::new(),
            js_tamil_sup_keeps: Vec::new(),
        };
        let mut seen_consonant_symbols: HashSet<String> = HashSet::new();

        for (group_name, from_pairs) in &from.groups {
            let Some(to_pairs) = to.group(group_name) else {
                continue;
            };
            let to_map: HashMap<&str, &str> = to_pairs
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let mut conjunct: HashMap<String, String> = HashMap::new();
            let mut first_key: Option<String> = None;
            for (canonical, from_symbol) in from_pairs {
                if skip_om && canonical == "ॐ" {
                    continue;
                }
                let Some(to_symbol_raw) = to_map.get(canonical.as_str()) else {
                    continue;
                };
                let mut to_symbol = (*to_symbol_raw).to_string();
                if to_symbol.is_empty()
                    && !matches!(group_name.as_str(), "virama" | "zwj" | "skip")
                {
                    to_symbol = from_symbol.clone();
                }
                if first_symbol_wins
                    && group_name.ends_with("consonants")
                    && (conjunct.contains_key(from_symbol)
                        || seen_consonant_symbols.contains(from_symbol))
                {
                    continue;
                }
                if first_key.is_none() {
                    first_key = Some(from_symbol.clone());
                }
                conjunct.insert(from_symbol.clone(), to_symbol.clone());
                if group_name.ends_with("consonants") {
                    seen_consonant_symbols.insert(from_symbol.clone());
                }
                if let Some(synonyms) = alternates_of.get(from_symbol.as_str())
                {
                    for k_syn in synonyms.iter() {
                        if first_key.is_none() {
                            first_key = Some(k_syn.clone());
                        }
                        conjunct.insert(k_syn.clone(), to_symbol.clone());
                    }
                }
            }
            if group_name.ends_with("vowel_marks") {
                map.vowel_marks.extend(conjunct);
            } else if group_name == "virama" {
                if let Some(fk) = &first_key {
                    map.virama_first_value =
                        conjunct.get(fk).cloned().unwrap_or_default();
                }
                map.virama = conjunct;
            } else {
                map.non_marks_viraama
                    .extend(conjunct.iter().map(|(k, v)| (k.clone(), v.clone())));
                if group_name.ends_with("consonants") {
                    map.consonants.extend(conjunct);
                } else if group_name.ends_with("vowels") {
                    map.vowels.extend(conjunct);
                } else if group_name == "accents" {
                    map.accents = conjunct;
                }
            }
        }

        for key in map
            .vowel_marks
            .keys()
            .chain(map.virama.keys())
            .chain(map.non_marks_viraama.keys())
        {
            map.max_key_len = map.max_key_len.max(key.chars().count());
        }

        for (base_accented_vowel, synonyms) in &from.accented_vowel_alternates
        {
            let base_chars: Vec<char> =
                base_accented_vowel.chars().collect();
            if base_chars.is_empty() {
                continue;
            }
            let base_vowel: String =
                base_chars[..base_chars.len() - 1].iter().collect();
            let source_accent = base_chars[base_chars.len() - 1].to_string();
            let target_accent = map
                .accents
                .get(&source_accent)
                .cloned()
                .unwrap_or(source_accent);
            for accented_vowel in synonyms {
                let mark = map
                    .vowel_marks
                    .get(&base_vowel)
                    .cloned()
                    .unwrap_or_default();
                map.vowel_marks
                    .insert(accented_vowel.clone(), format!("{mark}{target_accent}"));
                let vowel = map.vowels.get(&base_vowel).cloned().unwrap_or_default();
                map.vowels
                    .insert(accented_vowel.clone(), format!("{vowel}{target_accent}"));
            }
        }
        let vowels_snapshot: Vec<(String, String)> = map
            .vowels
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        map.non_marks_viraama.extend(vowels_snapshot);

        // Precompute swap char sets.
        map.swap_pre_first = yogavaaha_chars(from);
        map.swap_pre_second = char_set(map.accents.keys().map(|s| s.as_str()));
        map.swap_post_first = char_set(map.accents.values().map(|s| s.as_str()));
        map.swap_post_second = yogavaaha_chars(to);

        // Precompute JS tamil_superscripted helpers if relevant.
        if from.name == "tamil_superscripted" || to.name == "tamil_superscripted" {
            let tam = if from.name == "tamil_superscripted" { from } else { to };
            if let Some(vms) = tam.group("vowel_marks") {
                for (_, v) in vms {
                    if v.chars().count() == 1 {
                        map.js_tamil_sup_marks.extend(v.chars());
                    } else if v.ends_with(['²', '³', '⁴']) {
                        map.js_tamil_sup_keeps.push(v.clone());
                    }
                }
            }
            if let Some(vir) = tam.get("virama", "्") {
                map.js_tamil_sup_marks.extend(vir.chars());
            }
            map.js_tamil_sup_marks.extend(['\u{0952}', '\u{0951}']);
            for grp in ["vowels", "yogavaahas"] {
                if let Some(pairs) = tam.group(grp) {
                    for (_, v) in pairs {
                        if v.chars().count() > 1 && v.ends_with(['²', '³', '⁴']) {
                            map.js_tamil_sup_keeps.push(v.clone());
                        }
                    }
                }
            }
        }

        // Build the scanner trie for `from.is_roman`.
        if from.is_roman {
            map.build_roman_trie();
        } else {
            map.build_brahmic_trie();
        }
        map
    }

    fn build_brahmic_trie(&mut self) {
        let mut keys: HashSet<&String> = HashSet::new();
        keys.extend(self.vowel_marks.keys());
        keys.extend(self.virama.keys());
        keys.extend(self.non_marks_viraama.keys());
        for key in keys {
            if key.is_empty() {
                continue;
            }
            let char_len = key.chars().count();
            let (kind, out) = if let Some(v) = self.vowel_marks.get(key) {
                (BrahmicKind::VowelMark, v.clone())
            } else if char_len == 1 {
                if let Some(v) = self.virama.get(key) {
                    (BrahmicKind::Virama, v.clone())
                } else {
                    (
                        BrahmicKind::NonMark,
                        self.non_marks_viraama
                            .get(key)
                            .cloned()
                            .unwrap_or_else(|| key.clone()),
                    )
                }
            } else if let Some(v) = self.non_marks_viraama.get(key) {
                (BrahmicKind::NonMark, v.clone())
            } else {
                continue;
            };
            let is_consonant = self.consonants.contains_key(key);
            let iso_vowel = if kind == BrahmicKind::VowelMark {
                IsoVowel::None
            } else {
                match self.vowels.get(key).map(|s| s.as_str()) {
                    Some("a") => IsoVowel::ShortA,
                    Some("i") | Some("u") => IsoVowel::IorU,
                    _ => IsoVowel::None,
                }
            };
            self.brahmic_trie.insert(
                key,
                BrahmicEntry {
                    kind,
                    out,
                    is_consonant,
                    iso_vowel,
                },
            );
        }
    }

    fn build_roman_trie(&mut self) {
        let mut keys: Vec<String> = {
            let mut set: HashSet<String> = HashSet::new();
            set.extend(self.vowels.keys().cloned());
            set.extend(self.non_marks_viraama.keys().cloned());
            set.into_iter().collect()
        };
        // Insert shorter keys first so shorter prefixes exist before we
        // look up `ambiguous_om`'s fallback.
        keys.sort_by_key(|k| k.len());
        let mut inserted_vals: Vec<(String, usize)> = Vec::new();
        for key in &keys {
            if key.is_empty() {
                continue;
            }
            let is_vowel = self.vowels.contains_key(key);
            let vowel_mark = self
                .vowel_marks
                .get(key)
                .cloned()
                .unwrap_or_default();
            let non_mark = self.non_marks_viraama.get(key).cloned();
            let is_consonant = self.consonants.contains_key(key);
            let is_ambiguous_om =
                !self.ambiguous_om.is_empty() && key == &self.ambiguous_om;
            let is_short_a_source = key == "a" || key == "A";
            let shorter_non_om = if is_ambiguous_om {
                let b = key.as_bytes();
                let mut found = None;
                for l in (1..b.len()).rev() {
                    if let Ok(sub) = std::str::from_utf8(&b[..l]) {
                        if let Some((_, idx)) =
                            inserted_vals.iter().find(|(k, _)| k == sub)
                        {
                            found = Some((l, *idx));
                            break;
                        }
                    }
                }
                found
            } else {
                None
            };
            let val_idx = self.roman_trie.values.len();
            inserted_vals.push((key.clone(), val_idx));
            self.roman_trie.insert(
                key,
                RomanEntry {
                    is_vowel,
                    vowel_mark,
                    non_mark,
                    is_consonant,
                    is_ambiguous_om,
                    is_short_a_source,
                    shorter_non_om,
                },
            );
        }
    }

    pub fn from_scheme(&self) -> &SchemeDef {
        self.from_scheme
    }

    pub fn to_scheme(&self) -> &SchemeDef {
        self.to_scheme
    }
}

fn char_set<'a>(strings: impl Iterator<Item = &'a str>) -> HashSet<char> {
    let mut set = HashSet::new();
    for s in strings {
        set.extend(s.chars());
    }
    set
}

/// The yogavāhas as the scheme itself writes them (e.g. `ং` in Bengali).
/// Longer ones are left out: the Ahom visarga `𑜑𑜫` is also plain `ह्`, so
/// an accent next to it can't be placed safely.
fn yogavaaha_chars(scheme: &SchemeDef) -> HashSet<char> {
    let Some(pairs) = scheme.group("yogavaahas") else {
        return HashSet::new();
    };
    char_set(
        pairs
            .iter()
            .map(|(_, v)| v.as_str())
            .filter(|v| v.chars().count() == 1),
    )
}

fn swap_adjacent_char_sets(
    text: &str,
    first_set: &HashSet<char>,
    second_set: &HashSet<char>,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len()
            && first_set.contains(&chars[i])
            && second_set.contains(&chars[i + 1])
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

pub fn apply_shortcuts(data_in: &str, shortcuts: &[(String, Vec<String>)]) -> String {
    let mut data = data_in.to_string();
    for (key, alts) in shortcuts {
        for alt in alts {
            if alt.contains(key.as_str()) {
                data = data.replace(alt.as_str(), key.as_str());
            }
            data = data.replace(key.as_str(), alt.as_str());
        }
    }
    data
}

pub fn unapply_shortcuts(
    data_in: &str,
    shortcuts: &[(String, Vec<String>)],
) -> String {
    let mut data = data_in.to_string();
    for (key, alts) in shortcuts {
        for alt in alts {
            if key.contains(alt.as_str()) {
                data = data.replace(key.as_str(), alt.as_str());
            }
            data = data.replace(alt.as_str(), key.as_str());
        }
    }
    data
}

fn nfc_compose(s: &str) -> String {
    fn compose(base: char, mark: char) -> Option<char> {
        NFC_COMPOSE
            .binary_search_by_key(&(base, mark), |entry| entry.0)
            .ok()
            .map(|idx| NFC_COMPOSE[idx].1)
    }
    let mut out: Vec<char> = Vec::new();
    for c in s.chars() {
        match out.last().copied().and_then(|last| compose(last, c)) {
            Some(composed) => *out.last_mut().unwrap() = composed,
            None => out.push(c),
        }
    }
    out.into_iter().collect()
}

pub(crate) fn is_punct_char(c: char) -> bool {
    is_punct(c)
}

fn is_punct(c: char) -> bool {
    if c.is_ascii() {
        return matches!(
            c,
            '!' | '"' | '#' | '%' | '&' | '\'' | '(' | ')' | '*' | ',' | '-'
                | '.' | '/' | ':' | ';' | '?' | '@' | '[' | '\\' | ']' | '_'
                | '{' | '}'
        );
    }
    matches!(c,
        '\u{00A1}' | '\u{00A7}' | '\u{00AB}' | '\u{00B7}' | '\u{00BF}'
        | '\u{0964}' | '\u{0965}'
        | '\u{2000}'..='\u{206F}'
        | '\u{2E00}'..='\u{2E7F}'
        | '\u{3001}'..='\u{3003}'
        | '\u{3008}'..='\u{3011}'
        | '\u{3014}'..='\u{301F}'
        | '\u{3030}' | '\u{303D}' | '\u{30FB}'
        | '\u{FE10}'..='\u{FE19}'
        | '\u{FE30}'..='\u{FE52}'
        | '\u{FE54}'..='\u{FE61}'
        | '\u{FE63}' | '\u{FE68}' | '\u{FE6A}'..='\u{FE6B}'
        | '\u{FF01}'..='\u{FF0F}'
        | '\u{FF1A}'..='\u{FF20}'
        | '\u{FF3B}'..='\u{FF40}'
        | '\u{FF5B}'..='\u{FF65}'
        | '\u{10100}'..='\u{10102}'
        | '\u{1039F}'
        | '\u{104A}'..='\u{104F}'
        | '\u{10FB}'
        | '\u{1360}'..='\u{1368}'
        | '\u{1800}'..='\u{180A}'
    )
}

fn fix_om(to: &SchemeDef, data_in: &str) -> String {
    let Some(o) = to.get("vowels", "ओ") else {
        return data_in.to_string();
    };
    if o.is_empty() || !data_in.contains(o) {
        return data_in.to_string();
    }
    let Some(om) = to.get("symbols", "ॐ") else {
        return data_in.to_string();
    };
    let anusvara = to.get("yogavaahas", "ं").unwrap_or("");
    let ma_virama = format!(
        "{}{}",
        to.get("consonants", "म").unwrap_or(""),
        to.get("virama", "्").unwrap_or("")
    );
    let chars: Vec<char> = data_in.chars().collect();
    let o_chars: Vec<char> = o.chars().collect();
    let a_chars: Vec<char> = anusvara.chars().collect();
    let mv_chars: Vec<char> = ma_virama.chars().collect();
    let boundary_before = |i: usize| -> bool {
        i == 0 || chars[i - 1].is_whitespace() || is_punct(chars[i - 1])
    };
    let boundary_after = |end: usize| -> bool {
        end >= chars.len()
            || chars[end].is_whitespace()
            || is_punct(chars[end])
    };
    let mut out = String::with_capacity(data_in.len());
    let mut i = 0;
    while i < chars.len() {
        let mut matched: Option<usize> = None;
        if boundary_before(i)
            && chars.len() >= i + o_chars.len()
            && chars[i..i + o_chars.len()] == o_chars[..]
        {
            let after_o = i + o_chars.len();
            for alt in [&a_chars, &mv_chars] {
                if alt.is_empty() {
                    continue;
                }
                let end = after_o + alt.len();
                if chars.len() >= end && chars[after_o..end] == alt[..] && boundary_after(end) {
                    matched = Some(end);
                    break;
                }
            }
        }
        match matched {
            Some(end) => {
                out.push_str(om);
                i = end;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

// ---- Per-script pre/post fixes ----

fn replace_addak(text: &str) -> String {
    if !text.contains('\u{0A71}') {
        return text.to_string();
    }
    const ADDAK: char = '\u{0A71}';
    const VIRAMA: char = '\u{0A4D}';
    const PASSES: &[(char, &[char])] = &[
        ('\u{0A15}', &['\u{0A15}', '\u{0A16}']),
        ('\u{0A17}', &['\u{0A17}', '\u{0A18}']),
        ('\u{0A1A}', &['\u{0A1A}', '\u{0A1B}']),
        ('\u{0A1C}', &['\u{0A1C}', '\u{0A1D}']),
        ('\u{0A1F}', &['\u{0A1F}', '\u{0A20}']),
        ('\u{0A21}', &['\u{0A21}', '\u{0A22}']),
        ('\u{0A24}', &['\u{0A24}', '\u{0A25}']),
        ('\u{0A26}', &['\u{0A26}', '\u{0A27}']),
        ('\u{0A2A}', &['\u{0A2A}', '\u{0A2B}']),
        ('\u{0A2C}', &['\u{0A2C}', '\u{0A2D}']),
        (
            '\0',
            &[
                '\u{0A2F}', '\u{0A30}', '\u{0A32}', '\u{0A35}', '\u{0A36}',
                '\u{0A38}', '\u{0A39}', '\u{0A19}', '\u{0A1E}', '\u{0A23}',
                '\u{0A28}', '\u{0A2E}', '\u{0A5B}', '\u{0A5C}', '\u{0A5E}',
            ],
        ),
    ];
    let mut text = text.to_string();
    for &(head, class) in PASSES {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == ADDAK && i + 1 < chars.len() && class.contains(&chars[i + 1]) {
                out.push(if head == '\0' { chars[i + 1] } else { head });
                out.push(VIRAMA);
                out.push(chars[i + 1]);
                i += 2;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        text = out;
    }
    text
}

/// JS addak rule: `\u0A71([\u0A15-\u0A39\u0A59-\u0A5E])` -> `(unaspirated[c]||c)\u0A4Dc`.
fn replace_addak_js(text: &str) -> String {
    if !text.contains('\u{0A71}') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{0A71}' && i + 1 < chars.len() {
            let c = chars[i + 1];
            let cp = c as u32;
            if (0x0A15..=0x0A39).contains(&cp) || (0x0A59..=0x0A5E).contains(&cp) {
                let first = match c {
                    'ਖ' => 'ਕ',
                    'ਘ' => 'ਗ',
                    'ਛ' => 'ਚ',
                    'ਝ' => 'ਜ',
                    'ਠ' => 'ਟ',
                    'ਢ' => 'ਡ',
                    'ਥ' => 'ਤ',
                    'ਧ' => 'ਦ',
                    'ਫ' => 'ਪ',
                    'ਭ' => 'ਬ',
                    _ => c,
                };
                out.push(first);
                out.push('\u{0A4D}');
                out.push(c);
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn move_before_maatraa(text: &str, superscripted: bool) -> String {
    const STANDALONE_SUB: &[&str] = &[
        "\u{0BB0}\u{0BC1}\u{2082}", "\u{0BB0}\u{0BC2}\u{2082}",
        "\u{0BB2}\u{0BC1}\u{2082}", "\u{0BB2}\u{0BC2}\u{2082}",
        "\u{0BCD}\u{0BB0}\u{09C1}\u{2082}", "\u{0BCD}\u{0BB0}\u{0BC2}\u{2082}",
        "\u{0BCD}\u{0BB2}\u{09C1}\u{2082}", "\u{0BCD}\u{0BB2}\u{0BC2}\u{2082}",
        "\u{0BAE}\u{0BCD}\u{2082}", "\u{0BAE}\u{0BCD}\u{2083}",
    ];
    const STANDALONE_SUP: &[&str] = &[
        "\u{0BB0}\u{0BC1}\u{00B2}", "\u{0BB0}\u{0BC2}\u{00B2}",
        "\u{0BB2}\u{0BC1}\u{00B2}", "\u{0BB2}\u{0BC2}\u{00B2}",
        "\u{0BCD}\u{0BB0}\u{09C1}\u{00B2}", "\u{0BCD}\u{0BB0}\u{0BC2}\u{00B2}",
        "\u{09CD}\u{09B2}\u{09C1}\u{00B2}", "\u{0BCD}\u{0BB2}\u{0BC2}\u{00B2}",
        "\u{0BAE}\u{0BCD}\u{00B2}", "\u{0BAE}\u{0BCD}\u{00B3}",
    ];
    let (standalones, digits): (&[&str], &[char]) = if superscripted {
        (STANDALONE_SUP, &['\u{00B2}', '\u{00B3}', '\u{2074}'])
    } else {
        (STANDALONE_SUB, &['\u{2082}', '\u{2083}', '\u{2084}'])
    };
    if !text.chars().any(|c| digits.contains(&c)) {
        return text.to_string();
    }
    let is_sign = |c: char| {
        ('\u{0BBE}'..='\u{0BCC}').contains(&c) || c == '\u{0BAE}' || c == '\u{0BCD}'
    };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let standalone = standalones.iter().find(|s| {
            let sc: Vec<char> = s.chars().collect();
            chars.len() >= i + sc.len() && chars[i..i + sc.len()] == sc[..]
        });
        if let Some(s) = standalone {
            out.push_str(s);
            i += s.chars().count();
            continue;
        }
        let mut j = i;
        while j < chars.len() && is_sign(chars[j]) {
            j += 1;
        }
        if j > i && j < chars.len() && digits.contains(&chars[j]) {
            out.push(chars[j]);
            out.extend(&chars[i..j]);
            i = j + 1;
            continue;
        }
        if chars[i] == '\u{0B83}'
            && i + 1 < chars.len()
            && digits.contains(&chars[i + 1])
            && !(i + 2 < chars.len()
                && ('\u{0B95}'..='\u{0BB9}').contains(&chars[i + 2]))
        {
            out.push(chars[i + 1]);
            out.push(chars[i]);
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// JS `tamil_superscripted` input pre-pass: keep multi-char tokens ending
/// in `[²³⁴]`, else move `[²³⁴]` before a run of `js_tamil_sup_marks`.
fn move_before_maatraa_js(text: &str, map: &SchemeMap) -> String {
    let digits = ['\u{00B2}', '\u{00B3}', '\u{2074}'];
    if !text.chars().any(|c| digits.contains(&c)) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let kept = map.js_tamil_sup_keeps.iter().find(|s| {
            let sc: Vec<char> = s.chars().collect();
            chars.len() >= i + sc.len() && chars[i..i + sc.len()] == sc[..]
        });
        if let Some(s) = kept {
            out.push_str(s);
            i += s.chars().count();
            continue;
        }
        let mut j = i;
        while j < chars.len() && map.js_tamil_sup_marks.contains(&chars[j]) {
            j += 1;
        }
        if j > i && j < chars.len() && digits.contains(&chars[j]) {
            out.push(chars[j]);
            out.extend(&chars[i..j]);
            i = j + 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn move_after_virama(text: &str, superscripted: bool) -> String {
    let digits: &[char] = if superscripted {
        &['\u{00B2}', '\u{00B3}', '\u{2074}']
    } else {
        &['\u{2082}', '\u{2083}', '\u{2084}']
    };
    if !text.chars().any(|c| digits.contains(&c)) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if ('\u{0B95}'..='\u{0BB9}').contains(&chars[i])
            && i + 2 < chars.len()
            && digits.contains(&chars[i + 1])
            && chars[i + 2] == '\u{0BCD}'
        {
            out.push(chars[i]);
            out.push(chars[i + 2]);
            out.push(chars[i + 1]);
            i += 3;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// JS `tamil_superscripted` output post-pass: `([²³⁴])([marks]+)` -> `$2$1`.
fn move_after_marks_js(text: &str, marks: &[char]) -> String {
    let digits = ['\u{00B2}', '\u{00B3}', '\u{2074}'];
    if !text.chars().any(|c| digits.contains(&c)) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if digits.contains(&chars[i]) {
            let mut j = i + 1;
            while j < chars.len() && marks.contains(&chars[j]) {
                j += 1;
            }
            if j > i + 1 {
                out.extend(&chars[i + 1..j]);
                out.push(chars[i]);
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn itrans_js_pre(text: &str) -> String {
    // Easy way out for `{\m+}`, `.h`, and `\<char>`.
    let mut s = text.replace("{\\m+}", ".h.N").replace(".h", "");
    if !s.contains('\\') {
        return s;
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            if i + 1 >= chars.len() {
                out.push_str("####");
                i += 1;
                continue;
            }
            let nxt = chars[i + 1];
            if !matches!(nxt, '\'' | '`' | '_') {
                out.push_str("##");
                out.push(nxt);
                out.push_str("##");
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    s = out;
    s
}

fn replace_malayalam_chillu(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{0D7A}' => out.push_str("\u{0D23}\u{0D4D}"), // ൺ -> ണ്
            '\u{0D7B}' => out.push_str("\u{0D28}\u{0D4D}"), // ൻ -> ന്
            '\u{0D7C}' => out.push_str("\u{0D30}\u{0D4D}"), // ർ -> ര്
            '\u{0D7D}' => out.push_str("\u{0D32}\u{0D4D}"), // ൽ -> ല്
            '\u{0D7E}' => out.push_str("\u{0D33}\u{0D4D}"), // ൾ -> ള്
            '\u{0D7F}' => out.push_str("\u{0D15}\u{0D4D}"), // ൿ -> ക്
            '\u{0D54}' => out.push_str("\u{0D2E}\u{0D4D}"), // ൔ -> മ്
            '\u{0D55}' => out.push_str("\u{0D2F}\u{0D4D}"), // ൕ -> യ്
            '\u{0D56}' => out.push_str("\u{0D34}\u{0D4D}"), // ൖ -> ഴ്
            '\u{0D4D}' if chars.peek() == Some(&'\u{200D}') => {
                chars.next();
                out.push('\u{0D4D}');
            }
            _ => out.push(c),
        }
    }
    out
}

fn brahmic_pre_fix<'a>(
    map: &SchemeMap,
    data: &'a str,
    js_compat: bool,
) -> Cow<'a, str> {
    match map.from_scheme.name.as_str() {
        "gurmukhi" => Cow::Owned(if js_compat {
            replace_addak_js(data)
        } else {
            replace_addak(data)
        }),
        "bengali" if data.contains('\u{09CE}') => {
            Cow::Owned(data.replace('\u{09CE}', "\u{09A4}\u{09CD}"))
        }
        "malayalam"
            if data.chars().any(|c| {
                matches!(
                    c,
                    '\u{0D54}'..='\u{0D56}' | '\u{0D7A}'..='\u{0D7F}' | '\u{200D}'
                )
            }) =>
        {
            Cow::Owned(replace_malayalam_chillu(data))
        }
        "telugu" if data.contains('\u{0C5D}') => {
            Cow::Owned(data.replace('\u{0C5D}', "\u{0C28}\u{0C4D}"))
        }
        "kannada" if data.contains('\u{0CDD}') || data.contains('\u{0CDC}') => {
            Cow::Owned(
                data.replace('\u{0CDD}', "\u{0CA8}\u{0CCD}")
                    .replace('\u{0CDC}', "\u{0936}\u{094D}\u{0930}\u{0940}"),
            )
        }
        "tamil_subscripted" => Cow::Owned(move_before_maatraa(data, false)),
        "tamil_superscripted" => Cow::Owned(if js_compat {
            move_before_maatraa_js(data, map)
        } else {
            move_before_maatraa(data, true)
        }),
        _ => Cow::Borrowed(data),
    }
}

#[inline]
fn next_char_len(bytes: &[u8], pos: usize) -> usize {
    let b = bytes[pos];
    if b < 0x80 {
        1
    } else if b < 0xE0 {
        2
    } else if b < 0xF0 {
        3
    } else {
        4
    }
}

// ---- The two byte-trie scanners ----

fn brahmic_mapper(
    data_in: &str,
    map: &SchemeMap,
    options: &TransliterateOptions,
) -> String {
    let data_cow = brahmic_pre_fix(map, data_in, options.js_compat);
    let to_roman = map.to_scheme.is_roman;
    let to_iso = map.to_scheme.name == "iso";
    let inherent_a = map.to_inherent_a.as_str();
    let opt_syncope = options.syncope;
    let hash_toggle = options.js_compat;

    let swapped: String;
    let data: &str = if to_roman && !map.accents.is_empty() {
        if options.js_compat {
            // JS uses toScheme['yogavaahas'] (different bug/quirk vs Python)
            let js_first = match map.to_scheme.group("yogavaahas") {
                Some(pairs) => char_set(pairs.iter().map(|(_, v)| v.as_str())),
                None => HashSet::new(),
            };
            swapped = swap_adjacent_char_sets(&data_cow, &js_first, &map.swap_pre_second);
        } else {
            swapped = swap_adjacent_char_sets(
                &data_cow,
                &map.swap_pre_first,
                &map.swap_pre_second,
            );
        }
        &swapped
    } else {
        &data_cow
    };

    let bytes = data.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len * 2);
    let mut pos = 0usize;
    let mut had_consonant = false;
    let mut after_short_a = false;
    let mut dangling_hash = false;
    let mut skipping_trans = false;

    while pos < len {
        if hash_toggle {
            if bytes[pos] == b'#' {
                if dangling_hash {
                    skipping_trans = !skipping_trans;
                    dangling_hash = false;
                } else {
                    dangling_hash = true;
                }
                if had_consonant {
                    if !opt_syncope {
                        out.push_str(inherent_a);
                    }
                    had_consonant = false;
                }
                after_short_a = false;
                pos += 1;
                continue;
            } else if skipping_trans {
                let clen = next_char_len(bytes, pos);
                out.push_str(&data[pos..pos + clen]);
                after_short_a = false;
                pos += clen;
                continue;
            }
        }

        if let Some((mlen, entry)) = map.brahmic_trie.longest_match(&bytes[pos..]) {
            if hash_toggle && dangling_hash && entry.kind != BrahmicKind::VowelMark {
                out.push('#');
                dangling_hash = false;
            }
            match entry.kind {
                BrahmicKind::VowelMark => {
                    out.push_str(&entry.out);
                    if hash_toggle && dangling_hash {
                        out.push('#');
                        dangling_hash = false;
                    }
                    had_consonant = false;
                    after_short_a = false;
                }
                BrahmicKind::Virama => {
                    out.push_str(&entry.out);
                    had_consonant = false;
                    after_short_a = false;
                }
                BrahmicKind::NonMark => {
                    if had_consonant {
                        let tok = &data[pos..pos + mlen];
                        if !opt_syncope || !map.from_symbols.contains(tok) {
                            out.push_str(inherent_a);
                        }
                    }
                    if to_iso
                        && after_short_a
                        && entry.iso_vowel == IsoVowel::IorU
                    {
                        out.push(':');
                    }
                    out.push_str(&entry.out);
                    had_consonant = to_roman && entry.is_consonant;
                    if to_iso {
                        after_short_a =
                            had_consonant || entry.iso_vowel == IsoVowel::ShortA;
                    }
                }
            }
            pos += mlen;
        } else {
            if hash_toggle && dangling_hash {
                out.push('#');
                dangling_hash = false;
            }
            if had_consonant {
                if !opt_syncope {
                    out.push_str(inherent_a);
                }
                had_consonant = false;
            }
            let clen = next_char_len(bytes, pos);
            out.push_str(&data[pos..pos + clen]);
            after_short_a = false;
            pos += clen;
        }
    }

    if had_consonant && !opt_syncope {
        out.push_str(inherent_a);
    }
    if hash_toggle && map.to_scheme.name == "tamil_superscripted" {
        return move_after_marks_js(&out, &map.js_tamil_sup_marks);
    }
    match map.to_scheme.name.as_str() {
        "tamil_subscripted" => move_after_virama(&out, false),
        "tamil_superscripted" => move_after_virama(&out, true),
        _ => out,
    }
}

fn roman_mapper(
    data_in: &str,
    map: &SchemeMap,
    options: &TransliterateOptions,
) -> String {
    let to_roman = map.to_scheme.is_roman;
    let from_iso_to_brahmic = map.from_scheme.name == "iso" && !to_roman;
    let virama_empty = map
        .virama
        .get("")
        .map(|s| s.as_str())
        .unwrap_or_else(|| map.virama_first_value.as_str());
    let opt_syncope = options.syncope;
    let opt_skip_sgml = options.skip_sgml;

    // Fast path: no togglers, no suspend tokens, no `<` (when skip_sgml),
    // and no `#` (when js_compat).
    let has_custom_delims = !options.togglers.is_empty()
        || !options.suspend_on.is_empty()
        || !options.suspend_off.is_empty();

    let bytes = data_in.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len * 2);
    let mut pos = 0usize;
    let mut had_consonant = false;
    let mut short_a_end = usize::MAX;
    let mut hiatus_vowel_at = usize::MAX;
    let mut last_emit_start = 0usize;
    let mut toggled = false;
    let mut suspended = false;
    let mut skipping_sgml = false;

    while pos < len {
        // Handle SGML `<...>` (JS skip_sgml)
        if !has_custom_delims && opt_skip_sgml {
            if skipping_sgml {
                if bytes[pos] == b'>' {
                    skipping_sgml = false;
                }
                let clen = next_char_len(bytes, pos);
                if had_consonant {
                    if !opt_syncope {
                        out.push_str(virama_empty);
                    }
                    had_consonant = false;
                }
                out.push_str(&data_in[pos..pos + clen]);
                pos += clen;
                continue;
            } else if bytes[pos] == b'<' {
                skipping_sgml = true;
                if had_consonant {
                    if !opt_syncope {
                        out.push_str(virama_empty);
                    }
                    had_consonant = false;
                }
                out.push('<');
                pos += 1;
                continue;
            }
        }

        // JS default `##` toggle.
        if !has_custom_delims
            && options.js_compat
            && pos + 1 < len
            && bytes[pos] == b'#'
            && bytes[pos + 1] == b'#'
        {
            toggled = !toggled;
            pos += 2;
            continue;
        }

        // Custom Python togglers / suspend_on / suspend_off: slow check.
        if has_custom_delims {
            let mut matched_ctrl = false;
            // Try longest prefix up to max_key_len characters.
            let mut char_ends: Vec<usize> = Vec::with_capacity(map.max_key_len);
            let mut scan = pos;
            for _ in 0..map.max_key_len {
                if scan >= len {
                    break;
                }
                scan += next_char_len(bytes, scan);
                char_ends.push(scan);
            }
            for &end in char_ends.iter().rev() {
                let tok = &data_in[pos..end];
                if options.togglers.iter().any(|t| t == tok) {
                    toggled = !toggled;
                    // Python advances 2 characters regardless of toggler len.
                    let mut adv = pos;
                    for _ in 0..2 {
                        if adv < len {
                            adv += next_char_len(bytes, adv);
                        }
                    }
                    pos = adv;
                    matched_ctrl = true;
                    break;
                }
                if options.suspend_on.iter().any(|s| s == tok) {
                    suspended = true;
                } else if options.suspend_off.iter().any(|s| s == tok) {
                    suspended = false;
                }
            }
            if matched_ctrl {
                continue;
            }
        }

        if toggled || suspended {
            if had_consonant {
                if !opt_syncope {
                    out.push_str(virama_empty);
                }
                had_consonant = false;
            }
            let clen = next_char_len(bytes, pos);
            out.push_str(&data_in[pos..pos + clen]);
            pos += clen;
            continue;
        }

        // ISO 15919 rule 15 hiatus vowel resolution.
        if pos == hiatus_vowel_at {
            let mut char_ends: Vec<usize> = Vec::with_capacity(map.max_key_len);
            let mut scan = pos;
            for _ in 0..map.max_key_len {
                if scan >= len {
                    break;
                }
                scan += next_char_len(bytes, scan);
                char_ends.push(scan);
            }
            let mut resolved = None;
            for &end in char_ends.iter().rev() {
                let vowel = nfc_compose(&data_in[pos..end].to_lowercase());
                if let Some(target) = map.vowels.get(&vowel) {
                    hiatus_vowel_at = usize::MAX;
                    if matches!(
                        vowel.as_str(),
                        "i" | "u" | "í" | "ì" | "ú" | "ù"
                    ) {
                        resolved = Some((end, target.as_str()));
                    }
                    break;
                }
            }
            if let Some((end, target)) = resolved {
                out.truncate(last_emit_start);
                out.push_str(target);
                had_consonant = false;
                pos = end;
                continue;
            }
        }

        // Main trie lookup.
        if let Some((mut mlen, mut entry)) =
            map.roman_trie.longest_match(&bytes[pos..])
        {
            if had_consonant && entry.is_ambiguous_om {
                if let Some((slen, sidx)) = entry.shorter_non_om {
                    mlen = slen;
                    entry = &map.roman_trie.values[sidx];
                } else {
                    // No shorter token: treat as non-match.
                    if !opt_syncope {
                        out.push_str(virama_empty);
                    }
                    had_consonant = false;
                    let clen = next_char_len(bytes, pos);
                    out.push_str(&data_in[pos..pos + clen]);
                    pos += clen;
                    continue;
                }
            }

            if had_consonant && entry.is_vowel {
                if !entry.vowel_mark.is_empty() {
                    out.push_str(&entry.vowel_mark);
                } else if to_roman {
                    if let Some(nm) = &entry.non_mark {
                        out.push_str(nm);
                    }
                }
                had_consonant = entry.is_consonant;
                pos += mlen;
                if from_iso_to_brahmic && entry.is_short_a_source {
                    short_a_end = pos;
                }
                continue;
            }

            if let Some(nm) = &entry.non_mark {
                if had_consonant {
                    out.push_str(virama_empty);
                }
                last_emit_start = out.len();
                out.push_str(nm);
                had_consonant = entry.is_consonant;
                pos += mlen;
                if from_iso_to_brahmic && entry.is_short_a_source {
                    short_a_end = pos;
                }
                continue;
            }
        }

        // ISO hiatus colon right after short 'a'.
        if bytes[pos] == b':' && pos == short_a_end {
            last_emit_start = out.len();
            out.push(':');
            hiatus_vowel_at = pos + 1;
            had_consonant = false;
            pos += 1;
            continue;
        }

        // Unmatched character.
        if had_consonant {
            if !opt_syncope {
                out.push_str(virama_empty);
            }
            had_consonant = false;
        }
        let clen = next_char_len(bytes, pos);
        out.push_str(&data_in[pos..pos + clen]);
        pos += clen;
    }

    if had_consonant && !opt_syncope {
        out.push_str(virama_empty);
    }

    let mut result = out;
    if !to_roman && !map.accents.is_empty() {
        result = swap_adjacent_char_sets(
            &result,
            &map.swap_post_first,
            &map.swap_post_second,
        );
    }
    if !options.js_compat
        && CAPITALIZABLE_SCHEME_IDS.contains(&map.from_scheme.name.as_str())
    {
        result = fix_om(map.to_scheme, &result);
    }
    if options.js_compat && map.to_scheme.name == "tamil_superscripted" {
        result = move_after_marks_js(&result, &map.js_tamil_sup_marks);
    }
    result
}

// ---- Public entry points ----

pub fn transliterate_with_map(
    text: &str,
    map: &SchemeMap,
    options: &TransliterateOptions,
) -> String {
    let itrans_owned;
    let preprocessed: &str = if options.js_compat && map.from_scheme.name == "itrans" {
        itrans_owned = itrans_js_pre(text);
        &itrans_owned
    } else {
        text
    };
    let data: Cow<'_, str> = if map.from_scheme.shortcuts.is_empty() {
        Cow::Borrowed(preprocessed)
    } else {
        Cow::Owned(unapply_shortcuts(
            preprocessed,
            &map.from_scheme.shortcuts,
        ))
    };
    let mut result = if map.from_scheme.is_roman {
        roman_mapper(&data, map, options)
    } else {
        brahmic_mapper(&data, map, options)
    };
    if !map.to_scheme.shortcuts.is_empty() {
        result = apply_shortcuts(&result, &map.to_scheme.shortcuts);
    }
    for (k, v) in &options.preferred_alternates {
        if !k.is_empty() {
            result = result.replace(k.as_str(), v.as_str());
        }
    }
    result
}

pub fn transliterate_with(text: &str, from: &SchemeDef, to: &SchemeDef) -> String {
    transliterate_with_options(text, from, to, &TransliterateOptions::default())
}

pub fn transliterate_with_options(
    text: &str,
    from: &SchemeDef,
    to: &SchemeDef,
    options: &TransliterateOptions,
) -> String {
    let map = SchemeMap::new_with_mode(from, to, options.js_compat);
    transliterate_with_map(text, &map, options)
}

thread_local! {
    static MAP_CACHE: RefCell<HashMap<(&'static str, &'static str, bool), Rc<SchemeMap<'static>>>> =
        RefCell::new(HashMap::new());
}

fn cached_map(
    from: &'static SchemeDef,
    to: &'static SchemeDef,
    js_compat: bool,
) -> Rc<SchemeMap<'static>> {
    let key = (from.name.as_str(), to.name.as_str(), js_compat);
    MAP_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(map) = cache.get(&key) {
            return Rc::clone(map);
        }
        if cache.len() >= 32 {
            cache.clear();
        }
        let map = Rc::new(SchemeMap::new_with_mode(from, to, js_compat));
        cache.insert(key, Rc::clone(&map));
        map
    })
}

pub fn transliterate_named(text: &str, from: &str, to: &str) -> Option<String> {
    transliterate_named_with_options(
        text,
        from,
        to,
        &TransliterateOptions::default(),
    )
}

pub fn transliterate_named_with_options(
    text: &str,
    from: &str,
    to: &str,
    options: &TransliterateOptions,
) -> Option<String> {
    let mut from_name = from.to_string();
    let mut to_name = to.to_string();
    match options.maybe_use_dravidian_variant.as_deref() {
        Some("yes") => {
            if ["kannada", "tamil", "telugu", "malayalam"]
                .contains(&from_name.as_str())
            {
                let cand = format!("{to_name}_dravidian");
                if scheme_by_name(&cand).is_some() {
                    to_name = cand;
                }
            } else if ["optitrans", "itrans", "hk"]
                .contains(&from_name.as_str())
            {
                from_name = format!("{from_name}_dravidian");
            }
        }
        Some("force") => {
            let cand = format!("{to_name}_dravidian");
            if scheme_by_name(&cand).is_some() {
                to_name = cand;
            }
        }
        _ => {}
    }
    let from_def = scheme_by_name(&from_name)?;
    let to_def = scheme_by_name(&to_name)?;
    let map = cached_map(from_def, to_def, options.js_compat);
    Some(transliterate_with_map(text, &map, options))
}

pub fn transliterate_auto(text: &str, to: &str) -> Option<String> {
    let detected = crate::detect::detect(text);
    transliterate_named(text, detected.as_str(), to)
}

pub fn get_standard_form(text: &str, scheme_name: &str) -> Option<String> {
    let deva = transliterate_named(text, scheme_name, "devanagari")?;
    transliterate_named(&deva, "devanagari", scheme_name)
}
