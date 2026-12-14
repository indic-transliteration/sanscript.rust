//! KrutiDev legacy Devanāgarī to Unicode converter.

use crate::common::apply_ordered_replacements;
use crate::tables;

pub const KRUTIDEV_FONT_FAMILIES: &[&str] = tables::KRUTIDEV_FONT_FAMILIES;

pub fn kru2uni(text: &str) -> String {
    let mut s = text
        .replace(" \u{aa}", "\u{aa}")
        .replace(" ~j", "~j")
        .replace(" z", "z");

    // Replace `–`/`—` before non-krutidev follower with `&`.
    {
        let chars: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        for (idx, &c) in chars.iter().enumerate() {
            if matches!(c, '\u{2014}' | '\u{2013}') && idx + 1 < chars.len() {
                let nxt = chars[idx + 1].to_string();
                let is_follower = tables::KRUTIDEV_CONSONANTS.contains(&nxt.as_str())
                    || tables::KRUTIDEV_UNATTACHED_SIGNS.contains(&nxt.as_str());
                if !is_follower {
                    out.push('&');
                    continue;
                }
            }
            out.push(c);
        }
        s = out;
    }

    s = apply_ordered_replacements(&s, tables::KRUTIDEV_K2U);
    s = s.replace('\u{b1}', "Z\u{0902}");
    s = s.replace('\u{c6}', "\u{0930}\u{094d}f");

    // `f(.?)` -> `\1ि`
    while let Some(pos) = s.find('f') {
        let after = &s[pos + 1..];
        let mut cs = after.chars();
        if let Some(ch) = cs.next() {
            let pat = format!("f{ch}");
            let rep = format!("{ch}\u{093f}");
            s = s.replace(&pat, &rep);
        } else {
            s = s.replace('f', "\u{093f}");
        }
    }

    s = s.replace('\u{c7}', "fa").replace('\u{af}', "fa");
    s = s.replace('\u{c9}', "\u{0930}\u{094d}fa");

    // `fa(.?)` -> `\1िं`
    while let Some(pos) = s.find("fa") {
        let after = &s[pos + 2..];
        let mut cs = after.chars();
        if let Some(ch) = cs.next() {
            let pat = format!("fa{ch}");
            let rep = format!("{ch}\u{093f}\u{0902}");
            s = s.replace(&pat, &rep);
        } else {
            s = s.replace("fa", "\u{093f}\u{0902}");
        }
    }

    s = s.replace('\u{ca}', "\u{0940}Z");

    // `ि्(.?)` -> `्\1ि`
    while let Some(pos) = s.find("\u{093f}\u{094d}") {
        let plen = "\u{093f}\u{094d}".len();
        let after = &s[pos + plen..];
        let mut cs = after.chars();
        if let Some(ch) = cs.next() {
            let pat = format!("\u{093f}\u{094d}{ch}");
            let rep = format!("\u{094d}{ch}\u{093f}");
            s = s.replace(&pat, &rep);
        } else {
            s = s.replace("\u{093f}\u{094d}", "\u{094d}\u{093f}");
        }
    }

    s = s.replace("\u{094d}Z", "Z");

    // `(.?)Z` with vowel-sign walk back -> `र्<cluster>`
    while let Some(z_byte) = s.find('Z') {
        let before: Vec<char> = s[..z_byte].chars().collect();
        let mut chunk = String::new();
        if !before.is_empty() {
            let mut idx = before.len() - 1;
            chunk.push(before[idx]);
            // Python checks `kru_text[index_r_halant] in unicode_vowel_signs`
            // (after stepping back, starting from `ch` position).
            while idx > 0 && tables::KRUTIDEV_UNICODE_VOWEL_SIGNS.contains(&before[idx].to_string().as_str()) {
                idx -= 1;
                chunk.insert(0, before[idx]);
            }
        }
        let pat = format!("{chunk}Z");
        let rep = format!("\u{0930}\u{094d}{chunk}");
        s = s.replace(&pat, &rep);
    }

    for &matra in tables::KRUTIDEV_UNICODE_UNATTACHED_SIGNS {
        s = s.replace(&format!(" {matra}"), matra);
        s = s.replace(&format!(",{matra}"), &format!("{matra},"));
        s = s.replace(&format!("\u{094d}{matra}"), matra);
    }

    s = s
        .replace("\u{094d}\u{094d}\u{0930}", "\u{094d}\u{0930}")
        .replace("\u{094d}\u{0930}\u{094d}", "\u{0930}\u{094d}")
        .replace("\u{094d}\u{094d}", "\u{094d}")
        .replace("\u{094d} ", " ");
    s
}
