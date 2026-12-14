//! Converter for Anu-family Telugu legacy fonts (`Priyaanka` et al.).

use std::collections::HashMap;

use crate::common::matches_font_family;
use crate::tables;

pub const ANU_TELUGU_FONT_FAMILIES: &[&str] = tables::ANU_TELUGU_FONT_FAMILIES;

const VIRAMA: char = '\u{0c4d}';
const RA: u32 = 3120;
const MATRA_VIRAMA: u32 = 0xFFFF;

const MAC_ROMAN_HI: [char; 128] = [
    '\u{00C4}', '\u{00C5}', '\u{00C7}', '\u{00C9}', '\u{00D1}', '\u{00D6}', '\u{00DC}', '\u{00E1}',
    '\u{00E0}', '\u{00E2}', '\u{00E4}', '\u{00E3}', '\u{00E5}', '\u{00E7}', '\u{00E9}', '\u{00E8}',
    '\u{00EA}', '\u{00EB}', '\u{00ED}', '\u{00EC}', '\u{00EE}', '\u{00EF}', '\u{00F1}', '\u{00F3}',
    '\u{00F2}', '\u{00F4}', '\u{00F6}', '\u{00F5}', '\u{00FA}', '\u{00F9}', '\u{00FB}', '\u{00FC}',
    '\u{2020}', '\u{00B0}', '\u{00A2}', '\u{00A3}', '\u{00A7}', '\u{2022}', '\u{00B6}', '\u{00DF}',
    '\u{00AE}', '\u{00A9}', '\u{2122}', '\u{00B4}', '\u{00A8}', '\u{2260}', '\u{00C6}', '\u{00D8}',
    '\u{221E}', '\u{00B1}', '\u{2264}', '\u{2265}', '\u{00A5}', '\u{00B5}', '\u{2202}', '\u{2211}',
    '\u{220F}', '\u{03C0}', '\u{222B}', '\u{00AA}', '\u{00BA}', '\u{03A9}', '\u{00E6}', '\u{00F8}',
    '\u{00BF}', '\u{00A1}', '\u{00AC}', '\u{221A}', '\u{0192}', '\u{2248}', '\u{2206}', '\u{00AB}',
    '\u{00BB}', '\u{2026}', '\u{00A0}', '\u{00C0}', '\u{00C3}', '\u{00D5}', '\u{0152}', '\u{0153}',
    '\u{2013}', '\u{2014}', '\u{201C}', '\u{201D}', '\u{2018}', '\u{2019}', '\u{00F7}', '\u{25CA}',
    '\u{00FF}', '\u{0178}', '\u{2044}', '\u{20AC}', '\u{2039}', '\u{203A}', '\u{FB01}', '\u{FB02}',
    '\u{2021}', '\u{00B7}', '\u{201A}', '\u{201E}', '\u{2030}', '\u{00C2}', '\u{00CA}', '\u{00C1}',
    '\u{00CB}', '\u{00C8}', '\u{00CD}', '\u{00CE}', '\u{00CF}', '\u{00CC}', '\u{00D3}', '\u{00D4}',
    '\u{F8FF}', '\u{00D2}', '\u{00DA}', '\u{00DB}', '\u{00D9}', '\u{0131}', '\u{02C6}', '\u{02DC}',
    '\u{00AF}', '\u{02D8}', '\u{02D9}', '\u{02DA}', '\u{00B8}', '\u{02DD}', '\u{02DB}', '\u{02C7}',
];

fn char_to_mac_roman_byte(ch: char) -> Option<u8> {
    if ch == '\u{00a4}' {
        return Some(0xDB);
    }
    if ch == '\u{2126}' {
        return Some(0xBD);
    }
    if (ch as u32) < 0x80 {
        return Some(ch as u8);
    }
    MAC_ROMAN_HI
        .iter()
        .position(|&c| c == ch)
        .map(|idx| (0x80 + idx) as u8)
}

#[derive(Clone, Copy)]
enum BaseTok {
    Vowel(u32),
    Base(u32, u32), // cons_cp, matra (0 = None, MATRA_VIRAMA = virama, else cp)
}

fn lookup_base(bytes: &[i16], i: usize, map: &HashMap<&'static [u8], BaseTok>) -> Option<(usize, BaseTok)> {
    for size in (1..=4).rev() {
        if i + size > bytes.len() {
            continue;
        }
        let mut buf = [0u8; 4];
        let mut valid = true;
        for (k, &v) in bytes[i..i + size].iter().enumerate() {
            if v < 0 {
                valid = false;
                break;
            }
            buf[k] = v as u8;
        }
        if valid {
            if let Some(&tok) = map.get(&buf[..size]) {
                return Some((size, tok));
            }
        }
    }
    None
}

fn lookup_ext(bytes: &[i16], i: usize, map: &HashMap<&'static [u8], u32>) -> Option<(usize, u32)> {
    for size in (1..=2).rev() {
        if i + size > bytes.len() {
            continue;
        }
        let mut buf = [0u8; 2];
        let mut valid = true;
        for (k, &v) in bytes[i..i + size].iter().enumerate() {
            if v < 0 {
                valid = false;
                break;
            }
            buf[k] = v as u8;
        }
        if valid {
            if let Some(&cp) = map.get(&buf[..size]) {
                return Some((size, cp));
            }
        }
    }
    None
}

fn render_cluster(conss: &[u32], matra: u32) -> String {
    let mut out = String::new();
    out.push(char::from_u32(conss[0]).unwrap());
    for &c in &conss[1..] {
        out.push(VIRAMA);
        out.push(char::from_u32(c).unwrap());
    }
    if matra == MATRA_VIRAMA {
        out.push(VIRAMA);
    } else if matra != 0 {
        out.push(char::from_u32(matra).unwrap());
    }
    out
}

fn decode_bytes(ints: &[i16], chars: &[char]) -> String {
    let base_map: HashMap<&'static [u8], BaseTok> = tables::ANU_BASE_TOKENS
        .iter()
        .map(|&(bs, kind, cp, matra)| {
            (
                bs,
                if kind == 0 {
                    BaseTok::Vowel(cp)
                } else {
                    BaseTok::Base(cp, matra)
                },
            )
        })
        .collect();
    let ext_map: HashMap<&'static [u8], u32> = tables::ANU_EXT_TOKENS.iter().copied().collect();
    let finalizer_map: HashMap<u8, &str> = tables::ANU_FINALIZERS.iter().copied().collect();
    let singles_map: HashMap<u8, &str> = tables::ANU_SINGLES.iter().copied().collect();

    let mut out = String::new();
    let mut pending: Option<(Vec<u32>, u32)> = None;
    let flush = |out: &mut String, pending: &mut Option<(Vec<u32>, u32)>| {
        if let Some((conss, matra)) = pending.take() {
            out.push_str(&render_cluster(&conss, matra));
        }
    };

    let n = ints.len();
    let mut i = 0;
    while i < n {
        let b = ints[i];
        if b < 0 {
            flush(&mut out, &mut pending);
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let bu = b as u8;

        // Visual-order specials
        let mut matched_special = false;
        for &(sb, st) in tables::ANU_SPECIALS {
            if i + sb.len() <= n
                && (0..sb.len()).all(|k| ints[i + k] == sb[k] as i16)
            {
                flush(&mut out, &mut pending);
                out.push_str(st);
                i += sb.len();
                matched_special = true;
                break;
            }
        }
        if matched_special {
            continue;
        }

        if bu == tables::ANU_TRIPLE_PREFIX {
            if let Some((size, BaseTok::Base(cons, matra))) = lookup_base(ints, i + 1, &base_map) {
                if let Some((esize, mid)) = lookup_ext(ints, i + 1 + size, &ext_map) {
                    flush(&mut out, &mut pending);
                    out.push_str(&render_cluster(&[cons, mid, RA], matra));
                    i += 1 + size + esize;
                    continue;
                }
            }
            flush(&mut out, &mut pending);
            out.push(VIRAMA);
            out.push(char::from_u32(RA).unwrap());
            i += 1;
            continue;
        }

        let ra_vattu = tables::ANU_RA_VATTU;
        if i + ra_vattu.len() <= n
            && (0..ra_vattu.len()).all(|k| ints[i + k] == ra_vattu[k] as i16)
        {
            if let Some((size, BaseTok::Base(cons, matra))) =
                lookup_base(ints, i + ra_vattu.len(), &base_map)
            {
                flush(&mut out, &mut pending);
                out.push_str(&render_cluster(&[cons, RA], matra));
                i += ra_vattu.len() + size;
                continue;
            }
            if let Some((esize, sub)) = lookup_ext(ints, i + ra_vattu.len(), &ext_map) {
                flush(&mut out, &mut pending);
                out.push_str(&render_cluster(&[RA, sub], 0));
                i += ra_vattu.len() + esize;
                continue;
            }
            flush(&mut out, &mut pending);
            out.push(VIRAMA);
            out.push(char::from_u32(RA).unwrap());
            i += ra_vattu.len();
            continue;
        }

        if let Some((size, tok)) = lookup_base(ints, i, &base_map) {
            match tok {
                BaseTok::Vowel(cp) => {
                    flush(&mut out, &mut pending);
                    out.push(char::from_u32(cp).unwrap());
                    i += size;
                    continue;
                }
                BaseTok::Base(cons, matra) => {
                    let is_no_compact = tables::ANU_NO_COMPACT.iter().any(|&bs| {
                        bs.len() == size && (0..size).all(|k| ints[i + k] == bs[k] as i16)
                    });
                    if is_no_compact && matra == 0 {
                        if let Some((conss, pmatra)) = pending.as_mut() {
                            if *pmatra == 0 {
                                conss.push(cons);
                                i += size;
                                continue;
                            }
                        }
                    }
                    flush(&mut out, &mut pending);
                    pending = Some((vec![cons], matra));
                    i += size;
                    continue;
                }
            }
        }

        if let Some((esize, ecp)) = lookup_ext(ints, i, &ext_map) {
            if esize == 1 && ints[i] == 118 {
                let can_attach = pending
                    .as_ref()
                    .map(|(_, pm)| *pm == 0 || *pm == 0x0C46 || *pm == 0x0C47)
                    .unwrap_or(false);
                if can_attach {
                    pending.as_mut().unwrap().0.push(3097);
                } else {
                    flush(&mut out, &mut pending);
                    pending = Some((vec![3097], 0));
                }
                i += esize;
                continue;
            }
            if let Some((conss, _)) = pending.as_mut() {
                conss.push(ecp);
            } else {
                out.push(VIRAMA);
                out.push(char::from_u32(ecp).unwrap());
            }
            i += esize;
            continue;
        }

        if bu == 161 {
            if let Some((_, pm)) = pending.as_mut() {
                if *pm == 0 {
                    *pm = MATRA_VIRAMA;
                    i += 1;
                    continue;
                }
            }
            flush(&mut out, &mut pending);
            out.push(VIRAMA);
            i += 1;
            continue;
        }

        if let Some(&role) = finalizer_map.get(&bu) {
            match role {
                "ssa-vattu" => {
                    if let Some((conss, _)) = pending.as_mut() {
                        conss.push(0x0C37);
                    } else {
                        out.push(VIRAMA);
                        out.push('\u{0c37}');
                    }
                    i += 1;
                    continue;
                }
                "cluster-matra" => {
                    if let Some((_, pm)) = pending.as_mut() {
                        if *pm == 0 {
                            *pm = 0x0C43;
                            i += 1;
                            continue;
                        }
                    }
                    flush(&mut out, &mut pending);
                    out.push('\u{0c43}');
                    i += 1;
                    continue;
                }
                "cluster-matra-ai" => {
                    if let Some((_, pm)) = pending.as_mut() {
                        if *pm == 0 || *pm == 0x0C46 || *pm == 0x0C47 {
                            *pm = 0x0C48;
                            i += 1;
                            continue;
                        }
                    }
                    flush(&mut out, &mut pending);
                    out.push('\u{0c48}');
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }

        if let Some(&s) = singles_map.get(&bu) {
            flush(&mut out, &mut pending);
            out.push_str(s);
            i += 1;
            continue;
        }
        if bu < 128 {
            flush(&mut out, &mut pending);
            out.push(bu as char);
            i += 1;
            continue;
        }
        flush(&mut out, &mut pending);
        out.push(chars[i]);
        i += 1;
    }
    flush(&mut out, &mut pending);
    out
}

pub fn decode_anu_telugu(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut data: Vec<i16> = Vec::new();
    let mut chars: Vec<char> = Vec::new();
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match char_to_mac_roman_byte(ch) {
            None => {
                if !data.is_empty() {
                    out.push_str(&decode_bytes(&data, &chars));
                    data.clear();
                    chars.clear();
                }
                out.push(ch);
            }
            Some(b) => {
                data.push(b as i16);
                chars.push(ch);
            }
        }
    }
    if !data.is_empty() {
        out.push_str(&decode_bytes(&data, &chars));
    }
    out
}

pub fn is_anu_telugu_font(font_name: &str) -> bool {
    matches_font_family(font_name, ANU_TELUGU_FONT_FAMILIES, &[])
}
