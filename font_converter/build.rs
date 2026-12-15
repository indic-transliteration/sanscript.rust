//! Build script: read the 13 TOML glyph/font tables in `data/` and
//! emit typed Rust constants into `$OUT_DIR/tables.rs`, resolving
//! sentinel placeholders (`{I}`, `{R}`, `{TAM_E}`, ...).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const SENTINELS: &[(&str, &str)] = &[
    ("{I}", "\u{e010}"),
    ("{I_M}", "\u{e011}"),
    ("{I_R}", "\u{e012}"),
    ("{I_RM}", "\u{e013}"),
    ("{R}", "\u{e014}"),
    ("{RM}", "\u{e015}"),
    ("{DOLLAR}", "\u{e016}"),
    ("{OT_REPH}", "\u{e000}"),
    ("{OT_VATTU}", "\u{e001}"),
    ("{TAM_E}", "\u{e101}"),
    ("{TAM_EE}", "\u{e102}"),
    ("{TAM_AI}", "\u{e103}"),
];

fn resolve_sentinels(mut s: String) -> String {
    if s.contains('{') {
        for &(tok, ch) in SENTINELS {
            if s.contains(tok) {
                s = s.replace(tok, ch);
            }
        }
    }
    s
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

fn load_toml(path: &Path) -> toml::Table {
    println!("cargo:rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn str_list(t: &toml::Table, key: &str) -> Vec<String> {
    t.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|v| resolve_sentinels(v.as_str().unwrap().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn pair_list(t: &toml::Table, key: &str) -> Vec<(String, String)> {
    t.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|item| {
                    if let Some(pair) = item.as_array() {
                        (
                            resolve_sentinels(pair[0].as_str().unwrap().to_string()),
                            resolve_sentinels(pair[1].as_str().unwrap().to_string()),
                        )
                    } else {
                        let tbl = item.as_table().unwrap();
                        (
                            resolve_sentinels(tbl["src"].as_str().unwrap().to_string()),
                            resolve_sentinels(tbl["dst"].as_str().unwrap().to_string()),
                        )
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn str_map(t: &toml::Table, key: &str) -> Vec<(String, String)> {
    t.get(key)
        .and_then(|v| v.as_table())
        .map(|tbl| {
            tbl.iter()
                .map(|(k, v)| {
                    (
                        resolve_sentinels(k.clone()),
                        resolve_sentinels(v.as_str().unwrap().to_string()),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn emit_str_slice(out: &mut String, name: &str, items: &[String]) {
    out.push_str(&format!("pub const {name}: &[&str] = &[\n"));
    for s in items {
        out.push_str(&format!("    {},\n", rs(s)));
    }
    out.push_str("];\n");
}

fn emit_pair_slice(out: &mut String, name: &str, items: &[(String, String)]) {
    out.push_str(&format!("pub const {name}: &[(&str, &str)] = &[\n"));
    for (k, v) in items {
        out.push_str(&format!("    ({}, {}),\n", rs(k), rs(v)));
    }
    out.push_str("];\n");
}

fn emit_char_pair_slice(out: &mut String, name: &str, items: &[(String, String)]) {
    // Emit (char, &str) slice when all keys are single chars.
    out.push_str(&format!("pub const {name}_CHARS: &[(char, &str)] = &[\n"));
    for (k, v) in items {
        let mut cs = k.chars();
        if let (Some(c), None) = (cs.next(), cs.next()) {
            out.push_str(&format!("    ('\\u{{{:X}}}', {}),\n", c as u32, rs(v)));
        }
    }
    out.push_str("];\n");
}

fn byte_vec(v: &toml::Value) -> Vec<u8> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_integer().unwrap() as u8)
        .collect()
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let data_dir = manifest.join("data");
    println!("cargo:rerun-if-changed={}", data_dir.display());
    println!("cargo:rerun-if-changed={}", manifest.join("build.rs").display());

    let mut out = String::new();

    // 1. aps_dv
    let t = load_toml(&data_dir.join("aps_dv.toml"));
    emit_str_slice(&mut out, "APS_DV_FONT_FAMILIES", &str_list(&t, "font_families"));
    emit_pair_slice(&mut out, "APS_DV_REPLACEMENTS", &pair_list(&t, "replacements"));
    emit_pair_slice(&mut out, "APS_DV_CLEANUP", &pair_list(&t, "cleanup_replacements"));

    // 2. arial_unicode_devanagari
    let t = load_toml(&data_dir.join("arial_unicode_devanagari.toml"));
    let gm = str_map(&t, "glyph_map");
    emit_pair_slice(&mut out, "ARIAL_DEV_GLYPH_MAP", &gm);
    emit_char_pair_slice(&mut out, "ARIAL_DEV_GLYPH_MAP", &gm);

    // 3. chanakya
    let t = load_toml(&data_dir.join("chanakya.toml"));
    emit_str_slice(&mut out, "CHANAKYA_FONT_FAMILIES", &str_list(&t, "font_families"));
    let cm = str_map(&t, "char_map");
    emit_pair_slice(&mut out, "CHANAKYA_CHAR_MAP", &cm);
    emit_char_pair_slice(&mut out, "CHANAKYA_CHAR_MAP", &cm);

    // 4. dv_tt
    let t = load_toml(&data_dir.join("dv_tt.toml"));
    emit_str_slice(&mut out, "DV_TT_FONT_FAMILIES", &str_list(&t, "dv_tt_font_families"));
    emit_str_slice(&mut out, "SD_TT_FONT_FAMILIES", &str_list(&t, "sd_tt_font_families"));
    emit_pair_slice(&mut out, "DV_TT_REPLACEMENTS", &pair_list(&t, "replacements"));
    emit_pair_slice(&mut out, "SD_TT_FULL_REPLACEMENTS", &pair_list(&t, "sd_tt_full_replacements"));
    let sd_cm = str_map(&t, "sd_tt_char_map");
    emit_pair_slice(&mut out, "SD_TT_CHAR_MAP", &sd_cm);
    emit_char_pair_slice(&mut out, "SD_TT_CHAR_MAP", &sd_cm);
    emit_pair_slice(&mut out, "DEVA_SUPP_MAP", &str_map(&t, "deva_supplemental_char_map"));

    // 5. iast_legacy
    let t = load_toml(&data_dir.join("iast_legacy.toml"));
    emit_str_slice(&mut out, "BALARAM_FONT_FAMILIES", &str_list(&t, "balaram_font_families"));
    emit_str_slice(&mut out, "TRANSINDIC_FONT_FAMILIES", &str_list(&t, "transindic_font_families"));
    emit_str_slice(&mut out, "INDOLOGIST_FONT_FAMILIES", &str_list(&t, "indologist_font_families"));
    emit_str_slice(&mut out, "URWPALLADIOSKT_FONT_FAMILIES", &str_list(&t, "urwpalladioskt_font_families"));
    for (k, name) in [
        ("balaram_char_map", "BALARAM_CHAR_MAP"),
        ("urwpalladioskt_char_map", "URWPALLADIOSKT_CHAR_MAP"),
        ("gaudiya_word_fixes", "GAUDIYA_WORD_FIXES"),
        ("underdot_map", "UNDERDOT_MAP"),
        ("overprint_macron_map", "OVERPRINT_MACRON_MAP"),
        ("overprint_acute_map", "OVERPRINT_ACUTE_MAP"),
        ("indologist_glyph_name_map", "INDOLOGIST_GLYPH_NAME_MAP"),
        ("latex_macron_map", "LATEX_MACRON_MAP"),
        ("latex_overdot_map", "LATEX_OVERDOT_MAP"),
        ("latex_acute_map", "LATEX_ACUTE_MAP"),
    ] {
        let m = str_map(&t, k);
        emit_pair_slice(&mut out, name, &m);
        if k.ends_with("char_map") {
            emit_char_pair_slice(&mut out, name, &m);
        }
    }

    // 6. krutidev
    let t = load_toml(&data_dir.join("krutidev.toml"));
    emit_str_slice(&mut out, "KRUTIDEV_FONT_FAMILIES", &str_list(&t, "font_families"));
    emit_pair_slice(&mut out, "KRUTIDEV_K2U", &pair_list(&t, "k2u"));
    emit_str_slice(&mut out, "KRUTIDEV_UNICODE_VOWEL_SIGNS", &str_list(&t, "unicode_vowel_signs"));
    emit_str_slice(&mut out, "KRUTIDEV_UNICODE_UNATTACHED_SIGNS", &str_list(&t, "unicode_unattached_vowel_signs"));
    emit_str_slice(&mut out, "KRUTIDEV_UNICODE_CONSONANTS", &str_list(&t, "unicode_consonants"));
    emit_str_slice(&mut out, "KRUTIDEV_CONSONANTS", &str_list(&t, "krutidev_consonants"));
    emit_str_slice(&mut out, "KRUTIDEV_UNATTACHED_SIGNS", &str_list(&t, "krutidev_unattached_vowel_signs"));

    // 7. sanskrit99
    let t = load_toml(&data_dir.join("sanskrit99.toml"));
    emit_str_slice(&mut out, "SANSKRIT99_FONT_FAMILIES", &str_list(&t, "sanskrit99_font_families"));
    emit_str_slice(&mut out, "SANSKRIT98_FONT_FAMILIES", &str_list(&t, "sanskrit98_font_families"));
    emit_pair_slice(&mut out, "SANSKRIT99_MULTI_SEQ", &pair_list(&t, "multi_seq"));
    let s99_cm = str_map(&t, "char_map");
    emit_pair_slice(&mut out, "SANSKRIT99_CHAR_MAP", &s99_cm);
    emit_char_pair_slice(&mut out, "SANSKRIT99_CHAR_MAP", &s99_cm);

    // 8. shree_dev7
    let t = load_toml(&data_dir.join("shree_dev7.toml"));
    emit_str_slice(&mut out, "SHREE_DEV7_FONT_FAMILIES", &str_list(&t, "font_families"));
    emit_pair_slice(&mut out, "SHREE_DEV7_MULTI", &pair_list(&t, "multi_replacements"));
    let s7_single = pair_list(&t, "single_replacements");
    emit_pair_slice(&mut out, "SHREE_DEV7_SINGLE", &s7_single);
    emit_char_pair_slice(&mut out, "SHREE_DEV7_SINGLE", &s7_single);

    // 9. shusha
    let t = load_toml(&data_dir.join("shusha.toml"));
    emit_str_slice(&mut out, "SHUSHA_FONT_FAMILIES", &str_list(&t, "shusha_font_families"));
    emit_pair_slice(&mut out, "SHUSHA_HALF_MAP", &str_map(&t, "half_map"));
    emit_pair_slice(&mut out, "SHUSHA_FULL_MAP", &str_map(&t, "full_map"));

    // 10. velthuis_dvng
    let t = load_toml(&data_dir.join("velthuis_dvng.toml"));
    emit_str_slice(&mut out, "VELTHUIS_DVNG_FONT_FAMILIES", &str_list(&t, "font_families"));
    emit_pair_slice(&mut out, "VELTHUIS_DVNG_GLYPH_MAP", &str_map(&t, "glyph_name_map"));

    // 11. walkman_chanakya
    let t = load_toml(&data_dir.join("walkman_chanakya.toml"));
    emit_str_slice(&mut out, "WALKMAN_CHANAKYA_FONT_FAMILIES", &str_list(&t, "font_families"));
    emit_pair_slice(&mut out, "WALKMAN_CHANAKYA_REPLACEMENTS", &pair_list(&t, "replacements"));

    // 12. tamil
    let t = load_toml(&data_dir.join("tamil.toml"));
    for (k, name) in [
        ("tam_font_families", "TAM_FONT_FAMILIES"),
        ("inai_font_families", "INAI_FONT_FAMILIES"),
        ("mylai_sri_font_families", "MYLAI_SRI_FONT_FAMILIES"),
        ("adhawin_font_families", "ADHAWIN_FONT_FAMILIES"),
        ("tm_tt_font_families", "TM_TT_FONT_FAMILIES"),
        ("bamini_font_families", "BAMINI_FONT_FAMILIES"),
        ("vanavil_font_families", "VANAVIL_FONT_FAMILIES"),
        ("suntommy_font_families", "SUNTOMMY_FONT_FAMILIES"),
        ("shree_tam_font_families", "SHREE_TAM_FONT_FAMILIES"),
    ] {
        emit_str_slice(&mut out, name, &str_list(&t, k));
    }
    let inai_base: HashMap<String, String> = str_map(&t, "inai_base_char_map").into_iter().collect();
    let mut inai_cid = inai_base.clone();
    for (k, v) in str_map(&t, "inai_cid_overrides") {
        inai_cid.insert(k, v);
    }
    let mut inai_win = inai_base.clone();
    for (k, v) in str_map(&t, "inai_winansi_overrides") {
        inai_win.insert(k, v);
    }
    let inai_cid_v: Vec<(String, String)> = inai_cid.into_iter().collect();
    let inai_win_v: Vec<(String, String)> = inai_win.into_iter().collect();
    emit_pair_slice(&mut out, "INAI_BASE_CHAR_MAP", &str_map(&t, "inai_base_char_map"));
    emit_pair_slice(&mut out, "INAI_CID_CHAR_MAP", &inai_cid_v);
    emit_pair_slice(&mut out, "INAI_WINANSI_CHAR_MAP", &inai_win_v);
    emit_char_pair_slice(&mut out, "INAI_CID_CHAR_MAP", &inai_cid_v);
    emit_char_pair_slice(&mut out, "INAI_WINANSI_CHAR_MAP", &inai_win_v);

    for (k, name, emit_chars) in [
        ("tam_char_map", "TAM_CHAR_MAP", true),
        ("mylai_sri_char_map", "MYLAI_SRI_CHAR_MAP", true),
        ("adhawin_char_map", "ADHAWIN_CHAR_MAP", true),
        ("tm_tt_char_map", "TM_TT_CHAR_MAP", true),
        ("bamini_char_map", "BAMINI_CHAR_MAP", true),
        ("vanavil_char_map", "VANAVIL_CHAR_MAP", true),
        ("suntommy_char_map", "SUNTOMMY_CHAR_MAP", true),
        ("shree_tam_char_map", "SHREE_TAM_CHAR_MAP", true),
        ("egrantamil_glyph_name_map", "EGRANTAMIL_GLYPH_NAME_MAP", false),
        ("latha_glyph_name_map", "LATHA_GLYPH_NAME_MAP", false),
        ("latha_pdf_ligature_map", "LATHA_PDF_LIGATURE_MAP", true),
        ("nirmala_tamil_glyph_map", "NIRMALA_TAMIL_GLYPH_MAP", false),
        ("arial_unicode_tamil_glyph_map", "ARIAL_UNICODE_TAMIL_GLYPH_MAP", true),
    ] {
        let m = str_map(&t, k);
        emit_pair_slice(&mut out, name, &m);
        if emit_chars {
            emit_char_pair_slice(&mut out, name, &m);
        }
    }

    // 13. anu_telugu
    let t = load_toml(&data_dir.join("anu_telugu.toml"));
    emit_str_slice(&mut out, "ANU_TELUGU_FONT_FAMILIES", &str_list(&t, "font_families"));
    let triple: Vec<u8> = byte_vec(&t["triple_ra_prefix"]);
    out.push_str(&format!("pub const ANU_TRIPLE_PREFIX: u8 = {};\n", triple[0]));

    let mut no_compact: Vec<Vec<u8>> = Vec::new();
    let consonants_tbl = t["consonants"].as_table().unwrap();
    for cp in t["no_compact_vattu"].as_array().unwrap() {
        let key = cp.as_integer().unwrap().to_string();
        let base_bytes = byte_vec(&consonants_tbl[&key]["base"]);
        no_compact.push(base_bytes);
    }
    out.push_str("pub const ANU_NO_COMPACT: &[&[u8]] = &[\n");
    for bs in &no_compact {
        out.push_str(&format!("    &{bs:?},\n"));
    }
    out.push_str("];\n");

    // Base tokens: (bytes, kind: 0=vowel, 1=base; cp: u32; matra: 0=None, 0xFFFF=virama, else cp)
    let mut base_tokens: Vec<(Vec<u8>, u8, u32, u32)> = Vec::new();
    let mut seen_bases: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    for (cp_s, entry_v) in consonants_tbl {
        let cp: u32 = cp_s.parse().unwrap();
        let entry = entry_v.as_table().unwrap();
        let base_b = byte_vec(&entry["base"]);
        seen_bases.insert(base_b.clone());
        base_tokens.push((base_b, 1, cp, 0));
        for (mk, mv) in entry {
            if mk == "base" {
                continue;
            }
            let mcp: u32 = mk.parse().unwrap();
            let mb = byte_vec(mv);
            seen_bases.insert(mb.clone());
            base_tokens.push((mb, 1, cp, if mcp == 3149 { 0xFFFF } else { mcp }));
        }
    }
    for (cp_s, v) in t["vowels"].as_table().unwrap() {
        let cp: u32 = cp_s.parse().unwrap();
        let vb = byte_vec(v);
        if !seen_bases.contains(&vb) {
            seen_bases.insert(vb.clone());
            base_tokens.push((vb, 0, cp, 0));
        }
    }
    out.push_str("pub const ANU_BASE_TOKENS: &[(&[u8], u8, u32, u32)] = &[\n");
    for (bs, kind, cp, matra) in &base_tokens {
        out.push_str(&format!("    (&{bs:?}, {kind}, {cp}, {matra}),\n"));
    }
    out.push_str("];\n");

    out.push_str("pub const ANU_EXT_TOKENS: &[(&[u8], u32)] = &[\n");
    let mut ra_vattu: Vec<u8> = Vec::new();
    for (cp_s, v) in t["extensions"].as_table().unwrap() {
        let cp: u32 = cp_s.parse().unwrap();
        let bs = byte_vec(v);
        if cp == 3120 {
            ra_vattu = bs.clone();
        }
        out.push_str(&format!("    (&{bs:?}, {cp}),\n"));
    }
    out.push_str("];\n");
    out.push_str(&format!("pub const ANU_RA_VATTU: &[u8] = &{ra_vattu:?};\n"));

    let mut specials: Vec<(Vec<u8>, String)> = t["specials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let tbl = v.as_table().unwrap();
            (byte_vec(&tbl["bytes"]), tbl["text"].as_str().unwrap().to_string())
        })
        .collect();
    specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    out.push_str("pub const ANU_SPECIALS: &[(&[u8], &str)] = &[\n");
    for (bs, txt) in &specials {
        out.push_str(&format!("    (&{bs:?}, {}),\n", rs(txt)));
    }
    out.push_str("];\n");

    out.push_str("pub const ANU_FINALIZERS: &[(u8, &str)] = &[\n");
    for (k, v) in t["finalizers"].as_table().unwrap() {
        let b: u8 = k.parse().unwrap();
        let role = v.as_table().unwrap()["role"].as_str().unwrap();
        out.push_str(&format!("    ({b}, {}),\n", rs(role)));
    }
    out.push_str("];\n");

    out.push_str("pub const ANU_SINGLES: &[(u8, &str)] = &[\n");
    for (k, v) in t["singles"].as_table().unwrap() {
        let b: u8 = k.parse().unwrap();
        out.push_str(&format!("    ({b}, {}),\n", rs(v.as_str().unwrap())));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out_dir.join("tables.rs"), out).unwrap();
}
