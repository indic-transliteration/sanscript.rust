//! Build script: generate `tables.rs` in OUT_DIR from the vendored
//! `common_maps` TOML scheme files in `common_maps/` (see
//! `common_maps/VENDORED.txt`; refresh with
//! `scripts/vendor_common_maps.py`).
//!
//! This is the Rust counterpart of the former
//! `scripts/generate_tables.py`: every brahmic/ and roman/ TOML becomes
//! one `RawScheme` entry, with Python's two load-time derivations
//! replicated here —
//!   1. RomanScheme: `vowel_marks` derived from `vowels` via
//!      `_devanagari_vowel_to_marks.toml` (excluding अ), overwriting
//!      any vowel_marks group in the TOML;
//!   2. CapitalizableScheme: capitalized/upper-cased synonyms added
//!      to `alternates` (sorted, for determinism).
//! The NFC composition table is not generated here (it is Unicode-data,
//! not TOML-data); see `src/nfc_compose.rs`.
//!
//! build.rs runs on the host even when the crate is compiled for
//! wasm32, so JS/WASM consumers get identical tables.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const CAPITALIZABLE_SCHEME_IDS: &[&str] = &[
    "iast", "iast_iso_m", "iso", "iso_vedic", "kolkata_v2", "titus",
];
const LEGACY_CONST_SCHEMES: &[&str] =
    &["devanagari", "optitrans", "optitrans_dravidian"];
const LEGACY_GROUPS: &[&str] = &[
    "consonants",
    "extra_consonants",
    "vowels",
    "vowel_marks",
    "yogavaahas",
    "symbols",
    "accents",
];
/// Devanagari nukta composition: base consonant -> precomposed char.
const NUKTA_COMPOSE: &[(&str, &str)] = &[
    ("क", "क़"),
    ("ख", "ख़"),
    ("ग", "ग़"),
    ("ज", "ज़"),
    ("ड", "ड़"),
    ("ढ", "ढ़"),
    ("फ", "फ़"),
    ("य", "य़"),
];

#[derive(Debug)]
struct Scheme {
    name: String,
    is_roman: bool,
    groups: Vec<(String, Vec<(String, String)>)>,
    alternates: Vec<(String, Vec<String>)>,
    accented: Vec<(String, Vec<String>)>,
    shortcuts: Vec<(String, Vec<String>)>,
}

fn rs(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) == 0x7F => {
                out.push_str(&format!("\\u{{{:X}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out: String = first.to_uppercase().collect();
            out.push_str(&chars.as_str().to_lowercase());
            out
        }
    }
}

fn value_list(path: &Path, group: &str, key: &str, v: &toml::Value) -> Vec<String> {
    match v {
        toml::Value::String(s) => vec![s.clone()],
        toml::Value::Array(arr) => arr
            .iter()
            .map(|item| {
                item.as_str().unwrap_or_else(|| {
                    panic!("{}: {group}.{key} array item is not a string: {item:?}", path.display())
                }).to_string()
            })
            .collect(),
        _ => panic!("{}: {group}.{key} is not a string or array of strings: {v:?}", path.display()),
    }
}

fn load_scheme(
    path: &Path,
    is_roman: bool,
    dev_vowel_to_mark: &HashMap<String, String>,
) -> Scheme {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let data: toml::Table = toml::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let name = path.file_stem().unwrap().to_string_lossy().into_owned();

    let mut scheme = Scheme {
        name: name.clone(),
        is_roman,
        groups: Vec::new(),
        alternates: Vec::new(),
        accented: Vec::new(),
        shortcuts: Vec::new(),
    };

    for (group, value) in &data {
        match group.as_str() {
            "alternates" | "accented_vowel_alternates" => {
                let table = value.as_table().unwrap_or_else(|| {
                    panic!("{}: {group} is not a table", path.display())
                });
                let entries: Vec<(String, Vec<String>)> = table
                    .iter()
                    .map(|(k, v)| (k.clone(), value_list(path, group, k, v)))
                    .collect();
                if group == "alternates" {
                    scheme.alternates = entries;
                } else {
                    scheme.accented = entries;
                }
            }
            "shortcuts" => {
                let table = value.as_table().unwrap_or_else(|| {
                    panic!("{}: shortcuts is not a table", path.display())
                });
                let mut singles = Vec::new();
                for (k, v) in table {
                    let alts = value_list(path, group, k, v);
                    if let toml::Value::String(s) = v {
                        singles.push((k.clone(), s.clone()));
                    }
                    scheme.shortcuts.push((k.clone(), alts));
                }
                scheme.groups.push((group.clone(), singles));
            }
            _ => {
                let Some(table) = value.as_table() else {
                    continue; // e.g. _vowel_comment annotations
                };
                let mut entries = Vec::new();
                for (k, v) in table {
                    let Some(s) = v.as_str() else {
                        panic!("{}: group {group:?} entry {k:?} is not a string: {v:?}", path.display());
                    };
                    entries.push((k.clone(), s.to_string()));
                }
                scheme.groups.push((group.clone(), entries));
            }
        }
    }

    if is_roman {
        // RomanScheme.__init__: derive vowel_marks from vowels.
        let vowels = scheme
            .groups
            .iter()
            .find(|(g, _)| g == "vowels")
            .map(|(_, pairs)| pairs.clone())
            .unwrap_or_default();
        let derived: Vec<(String, String)> = vowels
            .iter()
            .filter(|(k, _)| k != "अ")
            .map(|(k, v)| {
                let mark = dev_vowel_to_mark.get(k).unwrap_or_else(|| {
                    panic!("{}: vowel {k:?} not in _devanagari_vowel_to_marks.toml", path.display())
                });
                (mark.clone(), v.clone())
            })
            .collect();
        match scheme.groups.iter_mut().find(|(g, _)| g == "vowel_marks") {
            Some((_, entries)) => *entries = derived,
            None => scheme.groups.push(("vowel_marks".to_string(), derived)),
        }
    }

    if CAPITALIZABLE_SCHEME_IDS.contains(&name.as_str()) {
        // CapitalizableScheme.add_capitalized_synonyms, same order;
        // synonym lists sorted (Python's set() order is unspecified).
        let group_values = |scheme: &Scheme, g: &str| -> Vec<String> {
            scheme
                .groups
                .iter()
                .find(|(name, _)| name == g)
                .map(|(_, pairs)| pairs.iter().map(|(_, v)| v.clone()).collect())
                .unwrap_or_default()
        };
        let mut some_lists: Vec<Vec<String>> = vec![
            group_values(&scheme, "vowels"),
            group_values(&scheme, "consonants"),
        ];
        if scheme.groups.iter().any(|(g, _)| g == "extra_consonants") {
            some_lists.push(group_values(&scheme, "extra_consonants"));
        }
        if !scheme.accented.is_empty() {
            some_lists.push(scheme.accented.iter().map(|(k, _)| k.clone()).collect());
        }
        some_lists.push(vec!["oṃ".to_string()]);

        let mut alt_index: HashMap<String, usize> = scheme
            .alternates
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k.clone(), i))
            .collect();
        for some_list in &some_lists {
            for x in some_list {
                let mut synonyms = vec![capitalize(x), x.to_uppercase()];
                if let Some(&idx) = alt_index.get(x) {
                    let existing = scheme.alternates[idx].1.clone();
                    synonyms.extend(existing.iter().cloned());
                    synonyms.extend(existing.iter().map(|y| capitalize(y)));
                    synonyms.extend(existing.iter().map(|y| y.to_uppercase()));
                }
                synonyms.sort();
                synonyms.dedup();
                match alt_index.get(x) {
                    Some(&idx) => scheme.alternates[idx].1 = synonyms,
                    None => {
                        alt_index.insert(x.clone(), scheme.alternates.len());
                        scheme.alternates.push((x.clone(), synonyms));
                    }
                }
            }
        }
    }

    scheme
}

fn emit_pairs(out: &mut String, pairs: &[(String, String)], indent: &str) {
    for (k, v) in pairs {
        out.push_str(&format!("{indent}({}, {}),\n", rs(k), rs(v)));
    }
}

fn emit(schemes: &[Scheme], ta_sa_rules: &[(String, String)]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Scheme tables generated by build.rs from the vendored\n\
         // common_maps TOMLs in common_maps/ (see VENDORED.txt).\n\
         // DO NOT EDIT by hand.\n\n\
         /// One scheme from the common_maps TOMLs: `groups` are\n\
         /// (group name, [(canonical Devanagari char, scheme token)]) in\n\
         /// TOML order; `alternates`/`accented_vowel_alternates` map a\n\
         /// scheme token to its synonym tokens; `shortcuts` map a long\n\
         /// token to its shortcut alternatives.\n\
         pub struct RawScheme {\n\
         \x20   pub name: &'static str,\n\
         \x20   pub is_roman: bool,\n\
         \x20   pub groups: &'static [(&'static str, &'static [(&'static str, &'static str)])],\n\
         \x20   pub alternates: &'static [(&'static str, &'static [&'static str])],\n\
         \x20   pub accented_vowel_alternates: &'static [(&'static str, &'static [&'static str])],\n\
         \x20   pub shortcuts: &'static [(&'static str, &'static [&'static str])],\n\
         }\n\n\
         pub const RAW_SCHEMES: &[RawScheme] = &[\n",
    );

    let group_of = |scheme: &Scheme, g: &str| -> Vec<(String, String)> {
        scheme
            .groups
            .iter()
            .find(|(name, _)| name == g)
            .map(|(_, pairs)| pairs.clone())
            .unwrap_or_default()
    };

    for scheme in schemes {
        out.push_str(&format!(
            "    RawScheme {{\n        name: {},\n        is_roman: {},\n        groups: &[\n",
            rs(&scheme.name),
            scheme.is_roman
        ));
        for (gname, entries) in &scheme.groups {
            out.push_str(&format!("            ({}, &[\n", rs(gname)));
            emit_pairs(&mut out, entries, "                ");
            out.push_str("            ]),\n");
        }
        out.push_str("        ],\n");
        for (field, mapping) in [
            ("alternates", &scheme.alternates),
            ("accented_vowel_alternates", &scheme.accented),
            ("shortcuts", &scheme.shortcuts),
        ] {
            out.push_str(&format!("        {field}: &[\n"));
            for (k, vs) in mapping {
                let vals: Vec<String> = vs.iter().map(|v| rs(v)).collect();
                out.push_str(&format!("            ({}, &[{}]),\n", rs(k), vals.join(", ")));
            }
            out.push_str("        ],\n");
        }
        out.push_str("    },\n");
    }
    out.push_str("];\n\n");

    // Legacy consts for brahmic/accent/optitrans helper modules.
    out.push_str("// ---- Legacy per-scheme consts (helper modules) ----\n");
    for legacy in LEGACY_CONST_SCHEMES {
        let scheme = schemes
            .iter()
            .find(|s| &s.name == legacy)
            .unwrap_or_else(|| panic!("missing legacy scheme {legacy}"));
        let prefix = legacy.to_uppercase();
        for gname in LEGACY_GROUPS {
            let mut entries = group_of(scheme, gname);
            entries.sort();
            out.push_str(&format!(
                "pub const {prefix}_{}: &[(&str, &str)] = &[\n",
                gname.to_uppercase()
            ));
            emit_pairs(&mut out, &entries, "    ");
            out.push_str("];\n");
        }
        let virama_val = group_of(scheme, "virama")
            .first()
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "्".to_string());
        out.push_str(&format!(
            "pub const {prefix}_VIRAMA: &str = {};\n",
            rs(&virama_val)
        ));
        let mut single_shortcuts: Vec<(String, String)> = scheme
            .shortcuts
            .iter()
            .filter(|(_, vs)| vs.len() == 1)
            .map(|(k, vs)| (k.clone(), vs[0].clone()))
            .collect();
        single_shortcuts.sort();
        out.push_str(&format!(
            "pub const {prefix}_SHORTCUTS: &[(&str, &str)] = &[\n"
        ));
        emit_pairs(&mut out, &single_shortcuts, "    ");
        out.push_str("];\n");
    }

    // VOWEL_TO_MARK_DEV via hk token sharing, plus ऍ/ऑ marks hk lacks.
    let hk = schemes.iter().find(|s| s.name == "hk").expect("hk scheme");
    let mut mark_by_token: HashMap<String, String> = HashMap::new();
    for (mark, tok) in group_of(hk, "vowel_marks") {
        mark_by_token.insert(tok, mark);
    }
    let mut inv: Vec<(String, String)> = Vec::new();
    let mut hk_vowels = group_of(hk, "vowels");
    hk_vowels.sort();
    for (vow, tok) in &hk_vowels {
        if let Some(mark) = mark_by_token.get(tok) {
            inv.push((vow.clone(), mark.clone()));
        }
    }
    for pair in [("ऍ", "ॅ"), ("ऑ", "ॉ")] {
        let pair = (pair.0.to_string(), pair.1.to_string());
        if !inv.contains(&pair) {
            inv.push(pair);
        }
    }
    out.push_str("pub const VOWEL_TO_MARK_DEV: &[(&str, &str)] = &[\n");
    emit_pairs(&mut out, &inv, "    ");
    out.push_str("];\n");

    let mut nukta: Vec<(String, String)> = NUKTA_COMPOSE
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    nukta.sort();
    out.push_str("pub const NUKTA_COMPOSE: &[(&str, &str)] = &[\n");
    emit_pairs(&mut out, &nukta, "    ");
    out.push_str("];\n");

    out.push_str("pub const MANIPRAVAALA_RULES: &[(&str, &str)] = &[\n");
    emit_pairs(&mut out, ta_sa_rules, "    ");
    out.push_str("];\n");
    out
}

fn load_manipravaala_rules(tsv_path: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(tsv_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", tsv_path.display()));
    let mut rules = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if idx == 0 || line.trim().is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '\t');
        let sa = parts.next().unwrap_or("").trim();
        let ta_csv = parts.next().unwrap_or("").trim();
        if sa.is_empty() || ta_csv.is_empty() {
            continue;
        }
        for pat in ta_csv.split(',') {
            let p = pat.trim();
            if !p.is_empty() {
                rules.push((p.to_string(), sa.to_string()));
            }
        }
    }
    rules
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let data_dir = manifest.join("common_maps");
    println!("cargo:rerun-if-changed={}", data_dir.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("build.rs").display()
    );

    let dev_text = std::fs::read_to_string(
        data_dir.join("_devanagari_vowel_to_marks.toml"),
    )
    .unwrap_or_else(|e| panic!("cannot read dev vowel marks TOML: {e}"));
    let dev_table: toml::Table = toml::from_str(&dev_text)
        .unwrap_or_else(|e| panic!("dev vowel marks TOML: {e}"));
    let mut dev_map: HashMap<String, String> = HashMap::new();
    for (k, v) in &dev_table {
        dev_map.insert(
            k.clone(),
            v.as_str()
                .unwrap_or_else(|| panic!("dev vowel marks: {k:?} is not a string"))
                .to_string(),
        );
    }

    let mut schemes = Vec::new();
    for (kind, is_roman) in [("brahmic", false), ("roman", true)] {
        let dir = data_dir.join(kind);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
            .map(|entry| entry.unwrap().path())
            .filter(|p| p.extension().map(|e| e == "toml").unwrap_or(false))
            .collect();
        files.sort();
        for f in files {
            println!("cargo:rerun-if-changed={}", f.display());
            schemes.push(load_scheme(&f, is_roman, &dev_map));
        }
    }

    let ta_sa_path = data_dir.join("ta_sa").join("manual.tsv");
    println!("cargo:rerun-if-changed={}", ta_sa_path.display());
    let ta_sa_rules = load_manipravaala_rules(&ta_sa_path);

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let out_path = out_dir.join("tables.rs");
    std::fs::write(&out_path, emit(&schemes, &ta_sa_rules))
        .unwrap_or_else(|e| panic!("cannot write {}: {e}", out_path.display()));
}
