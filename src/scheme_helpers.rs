//! Ports of the remaining `Scheme`, `RomanScheme`, `ItransScheme`,
//! `OptitransScheme`, and `CapitalizableScheme` methods from
//! `indic_transliteration/sanscript/schemes/__init__.py` and `roman.py`.

use std::collections::{HashMap, HashSet};

use crate::detect::detect;
use crate::mapper::{apply_shortcuts, unapply_shortcuts};
use crate::regexmini::Regex;
use crate::scheme::{scheme_by_name, SchemeDef, CAPITALIZABLE_SCHEME_IDS};
use crate::tables::VOWEL_TO_MARK_DEV;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisargaApproximation {
    Aha,
    H,
}

pub fn apply_shortcuts_for_scheme(scheme_name: &str, data_in: &str) -> Option<String> {
    let def = scheme_by_name(scheme_name)?;
    Some(apply_shortcuts(data_in, &def.shortcuts))
}

pub fn unapply_shortcuts_for_scheme(scheme_name: &str, data_in: &str) -> Option<String> {
    let def = scheme_by_name(scheme_name)?;
    Some(unapply_shortcuts(data_in, &def.shortcuts))
}

pub fn approximate_visargas_for_scheme_def(
    def: &SchemeDef,
    data: &str,
    mode: Option<VisargaApproximation>,
) -> String {
    match mode {
        None => data.to_string(),
        Some(VisargaApproximation::H) => {
            let visarga = def.get("yogavaahas", "ः").unwrap_or("");
            let ha = def.get("consonants", "ह").unwrap_or("");
            let virama = def.get("virama", "्").unwrap_or("");
            data.replace(visarga, &format!("{ha}{virama}"))
        }
        Some(VisargaApproximation::Aha) => {
            const REPLACEMENTS: &[(&str, &str)] = &[
                ("आः", "आह"),
                ("इः", "इहि"),
                ("ईः", "ईहि"),
                ("उः", "उहु"),
                ("ऊः", "ऊहु"),
                ("ॠः", "ॠहि"),
                ("एः", "एहे"),
                ("ऐः", "एहि"),
                ("ओः", "ओहो"),
                ("औः", "औहु"),
                ("अः", "अह"),
            ];
            let mut out = if def.name == "devanagari" {
                data.to_string()
            } else {
                crate::transliterate_with(
                    data,
                    def,
                    scheme_by_name("devanagari").expect("devanagari"),
                )
            };
            let v2m: HashMap<&str, &str> = VOWEL_TO_MARK_DEV.iter().copied().collect();
            for &(old, new) in REPLACEMENTS {
                out = out.replace(old, new);
                let first = old.chars().next().unwrap();
                if first != 'अ' {
                    let first_s = first.to_string();
                    if let Some(&mark) = v2m.get(first_s.as_str()) {
                        let old_m = old.replacen(&first_s, mark, 1);
                        let new_m = new.replacen(&first_s, mark, 1);
                        out = out.replace(&old_m, &new_m);
                    }
                }
            }
            out = out.replace("ः", "ह");
            if def.name == "devanagari" {
                out
            } else {
                crate::transliterate_with(
                    &out,
                    scheme_by_name("devanagari").expect("devanagari"),
                    def,
                )
            }
        }
    }
}

pub fn approximate_visargas_for_scheme_name(
    scheme_name: &str,
    data: &str,
    mode: Option<VisargaApproximation>,
) -> Option<String> {
    let def = scheme_by_name(scheme_name)?;
    Some(approximate_visargas_for_scheme_def(def, data, mode))
}

fn regex_sub_all(pattern: &str, text: &str, repl: impl Fn(&crate::regexmini::Match) -> String) -> String {
    let re = Regex::new(pattern).unwrap_or_else(|e| panic!("bad pattern {pattern:?}: {e}"));
    let matches = re.find_iter(text);
    if matches.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for m in matches {
        out.push_str(&text[last..m.start_byte()]);
        out.push_str(&repl(&m));
        last = m.end_byte();
    }
    out.push_str(&text[last..]);
    out
}

/// `ItransScheme.fix_lazy_anusvaara` (works for `itrans`, `itrans_dravidian`,
/// `itrans_lowercase`).
pub fn fix_itrans_lazy_anusvaara(
    scheme_name: &str,
    data_in: &str,
    omit_sam: bool,
    omit_yrl: bool,
    ignore_padaanta: bool,
) -> String {
    if ignore_padaanta {
        let mut lines_out = Vec::new();
        for line in data_in.split('\n') {
            let initial_space: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            let final_space: String = line.chars().rev().take_while(|c| c.is_whitespace()).collect();
            let words: Vec<&str> = line.split_whitespace().collect();
            let fixed: Vec<String> = words
                .into_iter()
                .map(|w| fix_itrans_lazy_anusvaara(scheme_name, w, omit_sam, omit_yrl, false))
                .collect();
            lines_out.push(format!("{initial_space}{}{final_space}", fixed.join(" ")));
        }
        return lines_out.join("\n");
    }
    let prefix = if omit_sam { "(?<!sa)" } else { "" };
    let mut out = data_in.to_string();
    for (cls, nasal) in [
        ("[kgx]", "~N"),
        ("[cCj]", "~n"),
        ("[tdn]", "n"),
        ("[TDN]", "N"),
        ("[pb]", "m"),
    ] {
        let pat = format!("{prefix}M( *)({cls})");
        out = regex_sub_all(&pat, &out, |m| {
            format!(
                "{nasal}{}{}",
                m.group_text(&out, 1).unwrap_or(""),
                m.group_text(&out, 2).unwrap_or("")
            )
        });
    }
    if !omit_yrl {
        let pat = format!("{prefix}M( *)([yvl])");
        out = regex_sub_all(&pat, &out, |m| {
            let sp = m.group_text(&out, 1).unwrap_or("");
            let c = m.group_text(&out, 2).unwrap_or("");
            format!("{c}.N{sp}{c}")
        });
    }
    out
}

/// `OptitransScheme.to_lay_indian`.
pub fn optitrans_to_lay_indian(
    scheme_name: &str,
    text: &str,
    jn_replacement: &str,
    t_replacement: &str,
) -> String {
    let mut t = crate::get_standard_form(text, scheme_name)
        .unwrap_or_else(|| text.to_string());
    t = t
        .replace("RR", "ri")
        .replace('R', "ri")
        .replace("LLi", "lri")
        .replace("LLI", "lri")
        .replace("jn", jn_replacement);
    t = t.replace('x', "ksh");
    if t_replacement != "t" {
        t = t.replace('t', t_replacement);
    }
    t.to_lowercase()
}

/// `OptitransScheme.approximate_from_iso_urdu`.
pub fn approximate_from_iso_urdu(text: &str, add_terminal_a: bool) -> String {
    const REPLACEMENTS: &[(&str, &str)] = &[
        ("‘", ""),
        ("ʼ", "{}"),
        ("’", "{}"),
        ("oo", "uu"),
        ("ee", "ii"),
        ("ë", "E"),
        ("ě", "E"),
        ("e", "ē"),
        ("o", "ō"),
        ("ā", "aa"),
        ("ī", "ii"),
        ("ū", "uu"),
        ("w", "v"),
        ("ẕ", "z"),
        ("ż", "z"),
        ("ẓ", "z"),
        ("ž", "z"),
        ("̌", ""),
        ("c̱ẖ", "ć"),
        ("chh", "ćh"),
        ("ch", "c"),
        ("ć", "c"),
        ("ḳ", "q"),
        ("ṣ", "s"),
        ("s̱ẖ", "sh"),
        ("s̱", "t"),
        ("ẖ", "h"),
        ("ḥ", "h"),
        ("̱", ""),
        ("̠", ""),
        ("r̤i", "r̥"),
        ("̤", ""),
    ];
    let mut t = text.to_string();
    for &(k, v) in REPLACEMENTS {
        t = t.replace(k, v);
    }
    let vp = "[aāeēiīoōuū]";
    t = regex_sub_all(&format!("({vp})'"), &t, |m| {
        m.group_text(&t, 1).unwrap_or("").to_string()
    });
    t = regex_sub_all(&format!("'({vp})"), &t, |m| {
        m.group_text(&t, 1).unwrap_or("").to_string()
    });
    t = regex_sub_all(r"'(?=\s|$|-)", &t, |_| String::new());
    t = t.replace("'h", "{}h").replace('\'', "");
    t = regex_sub_all(r"ṅ(?=[^kgq]|$)", &t, |_| "m̐".to_string());
    if add_terminal_a {
        t = regex_sub_all(
            r"([kghncjzftdTDpbmyrlvsq])(?=\s|$|-)",
            &t,
            |m| format!("{}a", m.group_text(&t, 1).unwrap_or("")),
        );
    }
    crate::transliterate_named(&t, "iso", "optitrans").unwrap_or(t)
}

/// `RomanScheme.get_double_lettered`.
pub fn get_double_lettered(scheme_name: &str, text: &str) -> Option<String> {
    let std = capitalizable_get_standard_form(scheme_name, text)?;
    Some(
        std.replace('A', "aa")
            .replace('I', "ii")
            .replace('U', "uu"),
    )
}

/// `RomanScheme.mark_off_non_indic_in_line`.
pub fn mark_off_non_indic_in_line(scheme_name: &str, text: &str) -> String {
    text.split_whitespace()
        .map(|w| {
            if !detect(w).as_str().eq_ignore_ascii_case(scheme_name) {
                format!("<{w}>")
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `CapitalizableScheme.get_standard_form` / `RomanScheme.get_standard_form`.
pub fn capitalizable_get_standard_form(scheme_name: &str, text: &str) -> Option<String> {
    let def = scheme_by_name(scheme_name)?;
    let mut data = text.to_string();
    if CAPITALIZABLE_SCHEME_IDS.contains(&def.name.as_str()) {
        if let Some(accents) = def.group("accents") {
            let acc_chars: HashSet<char> =
                accents.iter().flat_map(|(_, v)| v.chars()).collect();
            let diacritics = ['\u{0325}', '\u{0307}', '\u{0304}', '\u{0304}'];
            let chars: Vec<char> = data.chars().collect();
            let mut out = String::with_capacity(data.len());
            let mut i = 0;
            while i < chars.len() {
                if acc_chars.contains(&chars[i]) {
                    let mut j = i + 1;
                    while j < chars.len() && diacritics.contains(&chars[j]) {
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
            data = out;
        }
    }
    crate::get_standard_form(&data, scheme_name)
}
