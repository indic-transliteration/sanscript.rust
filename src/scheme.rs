//! Scheme definitions: the data-driven registry behind transliteration.
//!
//! Every scheme is an owned [`SchemeDef`] built once from the generated
//! `tables::RAW_SCHEMES` (see `scripts/generate_tables.py`, which reads
//! the `common_maps` TOML files — the same source of truth as the Python
//! and JS implementations). Custom schemes can be built with
//! [`SchemeDef::new`] and the `with_*` builders, mirroring how Python
//! callers construct or mutate a `Scheme` dict.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::tables::{RawScheme, RAW_SCHEMES};

/// Roman schemes whose alternates include capitalized forms and whose
/// input gets the `fix_om` treatment (Python
/// `roman.CAPITALIZABLE_SCHEME_IDS`).
pub(crate) const CAPITALIZABLE_SCHEME_IDS: &[&str] = &[
    "iast", "iast_iso_m", "iso", "iso_vedic", "kolkata_v2", "titus",
];

/// Brahmic source schemes whose shared consonant letter resolves to the
/// first (unvoiced/unaspirated) sound (Python `SchemeMap`).
pub(crate) const FIRST_SOUND_WINS_SCHEMES: &[&str] =
    &["tamil", "brahmi_tamil", "vattelutu"];

/// A transliteration scheme: named groups mapping canonical
/// Devanagari characters to this scheme's tokens, plus alternates,
/// accented-vowel alternates and shortcuts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeDef {
    pub name: String,
    pub is_roman: bool,
    /// (group name, [(canonical char, token)]) in definition order.
    /// Group names follow the TOML files: `vowels`, `vowel_marks`,
    /// `consonants`, `extra_consonants`, `yogavaahas`, `symbols`,
    /// `virama`, `accents`, `candra`, `zwj`, `zwnj`, `skip`, ...
    pub groups: Vec<(String, Vec<(String, String)>)>,
    /// Scheme token -> synonymous tokens (e.g. IAST `ṃ` -> `ṃ`).
    pub alternates: Vec<(String, Vec<String>)>,
    /// Accented-vowel token (e.g. `á`) -> synonym tokens (e.g. `á`).
    pub accented_vowel_alternates: Vec<(String, Vec<String>)>,
    /// Long token -> shortcut alternatives (e.g. optitrans `~nc` -> `nc`).
    pub shortcuts: Vec<(String, Vec<String>)>,
}

impl SchemeDef {
    /// An empty scheme; add data with the `with_*` builders.
    pub fn new(name: impl Into<String>, is_roman: bool) -> Self {
        SchemeDef {
            name: name.into(),
            is_roman,
            groups: Vec::new(),
            alternates: Vec::new(),
            accented_vowel_alternates: Vec::new(),
            shortcuts: Vec::new(),
        }
    }

    pub fn with_group(
        mut self,
        group: impl Into<String>,
        pairs: Vec<(String, String)>,
    ) -> Self {
        self.groups.push((group.into(), pairs));
        self
    }

    pub fn with_alternates(
        mut self,
        alternates: Vec<(String, Vec<String>)>,
    ) -> Self {
        self.alternates = alternates;
        self
    }

    pub fn with_accented_vowel_alternates(
        mut self,
        accented: Vec<(String, Vec<String>)>,
    ) -> Self {
        self.accented_vowel_alternates = accented;
        self
    }

    pub fn with_shortcuts(
        mut self,
        shortcuts: Vec<(String, Vec<String>)>,
    ) -> Self {
        self.shortcuts = shortcuts;
        self
    }

    /// All `(group_name, pairs)` entries in this scheme.
    pub fn groups(&self) -> &[(String, Vec<(String, String)>)] {
        &self.groups
    }

    /// The `group` table, if this scheme defines it.
    pub fn group(&self, group: &str) -> Option<&[(String, String)]> {
        self.groups
            .iter()
            .find(|(name, _)| name == group)
            .map(|(_, pairs)| pairs.as_slice())
    }

    /// This scheme's token for the canonical Devanagari character
    /// `canonical` in `group`.
    pub fn get(&self, group: &str, canonical: &str) -> Option<&str> {
        self.group(group)?
            .iter()
            .find(|(key, _)| key == canonical)
            .map(|(_, token)| token.as_str())
    }

    fn from_raw(raw: &RawScheme) -> Self {
        let to_pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let to_synonyms =
            |pairs: &[(&str, &[&str])]| -> Vec<(String, Vec<String>)> {
                pairs
                    .iter()
                    .map(|(k, vs)| {
                        (k.to_string(), vs.iter().map(|v| v.to_string()).collect())
                    })
                    .collect()
            };
        SchemeDef {
            name: raw.name.to_string(),
            is_roman: raw.is_roman,
            groups: raw
                .groups
                .iter()
                .map(|(name, pairs)| (name.to_string(), to_pairs(pairs)))
                .collect(),
            alternates: to_synonyms(raw.alternates),
            accented_vowel_alternates: to_synonyms(
                raw.accented_vowel_alternates,
            ),
            shortcuts: to_synonyms(raw.shortcuts),
        }
    }
}

fn registry() -> &'static [SchemeDef] {
    static REGISTRY: OnceLock<Vec<SchemeDef>> = OnceLock::new();
    REGISTRY.get_or_init(|| RAW_SCHEMES.iter().map(SchemeDef::from_raw).collect())
}

fn registry_index() -> &'static HashMap<&'static str, &'static SchemeDef> {
    static INDEX: OnceLock<HashMap<&'static str, &'static SchemeDef>> =
        OnceLock::new();
    INDEX.get_or_init(|| {
        registry()
            .iter()
            .map(|scheme| (scheme.name.as_str(), scheme))
            .collect()
    })
}

/// Look up a built-in scheme by its `common_maps` id (e.g. `"hk"`,
/// `"devanagari"`, `"tamil_subscripted"`), as used by the Python
/// `sanscript.SCHEMES` dict keys.
pub fn scheme_by_name(name: &str) -> Option<&'static SchemeDef> {
    registry_index().get(name).copied()
}

/// All built-in [`SchemeDef`]s in generation order (brahmic sorted,
/// then roman sorted).
pub fn all_schemes() -> &'static [SchemeDef] {
    registry()
}

/// All built-in scheme ids, in generation order (brahmic files sorted,
/// then roman sorted).
pub fn scheme_names() -> impl Iterator<Item = &'static str> {
    registry().iter().map(|scheme| scheme.name.as_str())
}

/// Canonical Devanagari vowel -> dependent-mark map
/// (`_devanagari_vowel_to_marks.toml`).
pub fn dev_vowel_to_mark() -> &'static [(&'static str, &'static str)] {
    crate::tables::VOWEL_TO_MARK_DEV
}

/// Roman scheme ids whose alternates include capitalized forms and whose
/// Python `SchemeMap` gets `fix_om`.
pub fn capitalizable_scheme_ids() -> &'static [&'static str] {
    CAPITALIZABLE_SCHEME_IDS
}
