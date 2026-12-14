//! OpenType Devanāgarī visual-order reordering & font lookup helpers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::common::{is_dev_cons, is_dev_matra, match_dev_cluster, SENTINEL_OT_REPH, SENTINEL_OT_VATTU};
use crate::tables;

pub const ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP: &[(&str, &str)] = tables::ARIAL_DEV_GLYPH_MAP;

pub fn strip_subset_prefix(font_name: &str) -> &str {
    if let Some((prefix, rest)) = font_name.split_once('+') {
        if prefix.chars().count() == 6 && prefix.chars().all(|c| c.is_alphabetic()) {
            return rest;
        }
    }
    font_name
}

pub fn normalize_font_family(font_name: &str) -> String {
    let mut base = strip_subset_prefix(font_name);
    for sep in [',', '-', '_'] {
        if let Some((head, tail)) = base.split_once(sep) {
            let low = tail.to_lowercase();
            if ["bold", "italic", "regular", "oblique", "mt", "ps"]
                .iter()
                .any(|s| low.contains(s))
            {
                base = head;
            }
        }
    }
    base.trim().to_string()
}

pub fn find_system_font(font_name: &str, extra_dirs: &[&str]) -> Option<String> {
    let norm: String = normalize_font_family(font_name)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if norm.is_empty() {
        return None;
    }
    let mut dirs: Vec<PathBuf> = extra_dirs
        .iter()
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .collect();
    for d in ["/usr/share/fonts", "/usr/local/share/fonts"] {
        let p = PathBuf::from(d);
        if p.is_dir() {
            dirs.push(p);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for sub in [".local/share/fonts", ".fonts"] {
            let p = Path::new(&home).join(sub);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    let mut partial: Option<String> = None;
    fn walk(
        dir: &Path,
        target: &str,
        exact: &mut Option<String>,
        partial: &mut Option<String>,
    ) {
        if exact.is_some() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, target, exact, partial);
                if exact.is_some() {
                    return;
                }
            } else if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                let low = fname.to_lowercase();
                if !(low.ends_with(".ttf") || low.ends_with(".otf")) {
                    continue;
                }
                let stem: String = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect();
                if stem == target {
                    *exact = Some(path.to_string_lossy().into_owned());
                    return;
                }
                if stem.contains(target) && partial.is_none() {
                    *partial = Some(path.to_string_lossy().into_owned());
                }
            }
        }
    }
    let mut exact = None;
    for d in dirs {
        walk(&d, &norm, &mut exact, &mut partial);
        if exact.is_some() {
            break;
        }
    }
    exact.or(partial)
}

/// Match `(?:DEVA_CONS \u094d)* DEVA_CONS` where `DEVA_CONS = [\u0915-\u0939\u0958-\u095f]\u093c?`.
fn match_ot_cluster(chars: &[char], i: usize) -> Option<usize> {
    let step_cons = |pos: usize| -> Option<usize> {
        if pos >= chars.len() || !is_dev_cons(chars[pos]) {
            return None;
        }
        Some(if chars.get(pos + 1) == Some(&'\u{093c}') {
            pos + 2
        } else {
            pos + 1
        })
    };
    let mut j = step_cons(i)?;
    while j < chars.len() && chars[j] == '\u{094d}' {
        if let Some(next_end) = step_cons(j + 1) {
            j = next_end;
        } else {
            break;
        }
    }
    Some(j)
}

pub fn decode_devanagari_visual(text: &str, pua_map: Option<&HashMap<char, String>>) -> String {
    let mut s: String = if let Some(map) = pua_map {
        text.chars()
            .map(|c| map.get(&c).map(String::as_str).map(str::to_string).unwrap_or_else(|| c.to_string()))
            .collect()
    } else {
        text.to_string()
    };
    if s.contains(SENTINEL_OT_VATTU) {
        s = s.replace(SENTINEL_OT_VATTU, "\u{094d}र");
    }

    // Reorder pre-base `\u093f (?P<reph>OT_REPH)? (?P<mark>[\u0901\u0902])? (?P<cluster>...)`
    if s.contains('\u{093f}') {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == '\u{093f}' {
                let mut k = i + 1;
                let has_reph = if k < cs.len() && cs[k] == SENTINEL_OT_REPH {
                    k += 1;
                    true
                } else {
                    false
                };
                let mark = if k < cs.len() && matches!(cs[k], '\u{0901}' | '\u{0902}') {
                    let m = Some(cs[k]);
                    k += 1;
                    m
                } else {
                    None
                };
                if let Some(cend) = match_ot_cluster(&cs, k) {
                    if has_reph {
                        out.push_str("र\u{094d}");
                    }
                    out.extend(&cs[k..cend]);
                    out.push('\u{093f}');
                    if let Some(m) = mark {
                        out.push(m);
                    }
                    i = cend;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    // Reorder `(DEVA_CLUSTER (?:\u094d|DEVA_MATRAS*)) OT_REPH`
    if s.contains(SENTINEL_OT_REPH) {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if let Some(cend) = match_ot_cluster(&cs, i) {
                let mut end = cend;
                if end < cs.len() && cs[end] == '\u{094d}' {
                    end += 1;
                } else {
                    while end < cs.len() && is_dev_matra(cs[end]) {
                        end += 1;
                    }
                }
                if end < cs.len() && cs[end] == SENTINEL_OT_REPH {
                    out.push_str("र\u{094d}");
                    out.extend(&cs[i..end]);
                    i = end + 1;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    let _ = match_dev_cluster;
    s
}

pub fn decode_arial_unicode_devanagari(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let map: HashMap<char, String> = tables::ARIAL_DEV_GLYPH_MAP_CHARS
        .iter()
        .map(|&(k, v)| (k, v.to_string()))
        .collect();
    decode_devanagari_visual(text, Some(&map))
}
