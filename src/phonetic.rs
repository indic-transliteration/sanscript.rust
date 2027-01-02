//! Indic phonetic / fuzzy token normalization for name search and cross-script matching.
//!
//! Normalizes Brahmic scripts, IAST/ISO diacritics, Optitrans/Harvard-Kyoto
//! markers (`prakRti`, `harIsha`, `kRShNa`), and common Indian-English spelling
//! variants (`Prakruthi`/`Prakruti`, `Hareesh`/`Harish`, `Srinivas`/`Shrinivas`,
//! `Seetha`/`Sita`, `Murthy`/`Murti`, `Koushik`/`Kaushik`, `Aiyengar`/`Iyengar`)
//! into a compact ASCII phonetic key.

use crate::detect::detect;
use crate::nfc_compose::NFC_COMPOSE;
use crate::transliterate_named;

fn is_brahmic_char(c: char) -> bool {
    let cp = c as u32;
    (0x0900..=0x0D7F).contains(&cp)
}

fn is_ascii_vowel_ci(b: u8) -> bool {
    matches!(b.to_ascii_lowercase(), b'a' | b'e' | b'i' | b'o' | b'u')
}

fn is_ascii_consonant_ci(b: u8) -> bool {
    b.is_ascii_alphabetic() && !is_ascii_vowel_ci(b)
}

fn decompose_to_ascii_base(ch: char) -> char {
    let mut cur = ch;
    for _ in 0..4 {
        if cur.is_ascii() {
            return cur;
        }
        if let Some(&((base, _), _)) = NFC_COMPOSE.iter().find(|&&(_, comp)| comp == cur) {
            cur = base;
        } else {
            break;
        }
    }
    cur
}

/// Fold Latin diacritics and common Indic IAST/ISO letters into plain ASCII.
pub fn fold_latin_diacritics(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        // Handle decomposed r̥/ṛ/l̥/ś/ṣ before stripping combining marks
        if matches!(ch, 'r' | 'R') && matches!(next, Some('\u{0325}' | '\u{0323}')) {
            out.push_str(if ch == 'R' { "Ri" } else { "ri" });
            i += 2;
            while i < chars.len() && ('\u{0300}'..='\u{036f}').contains(&chars[i]) {
                i += 1;
            }
            continue;
        }
        if matches!(ch, 'l' | 'L') && matches!(next, Some('\u{0325}' | '\u{0323}')) {
            out.push_str("lri");
            i += 2;
            while i < chars.len() && ('\u{0300}'..='\u{036f}').contains(&chars[i]) {
                i += 1;
            }
            continue;
        }
        if matches!(ch, 's' | 'S') && matches!(next, Some('\u{0301}' | '\u{0323}')) {
            out.push_str(if ch == 'S' { "Sh" } else { "sh" });
            i += 2;
            while i < chars.len() && ('\u{0300}'..='\u{036f}').contains(&chars[i]) {
                i += 1;
            }
            continue;
        }
        match ch {
            '\u{0300}'..='\u{036f}' => {}
            'ṛ' | 'ṝ' | 'Ṛ' | 'Ṝ' => out.push_str("ri"),
            'ḷ' | 'ḹ' | 'Ḷ' | 'Ḹ' => out.push_str("lri"),
            'ś' | 'ṣ' | 'Ś' | 'Ṣ' => out.push_str("sh"),
            'ṅ' | 'ñ' | 'ṇ' | 'ṃ' | 'ṁ' | 'Ṅ' | 'Ñ' | 'Ṇ' | 'Ṃ' | 'Ṁ' => {
                out.push('n')
            }
            'ṭ' | 'Ṭ' => out.push('t'),
            'ḍ' | 'Ḍ' => out.push('d'),
            'ḥ' | 'Ḥ' => out.push('h'),
            'æ' | 'Æ' => out.push_str("ae"),
            'ø' | 'Ø' => out.push('o'),
            'ð' | 'Ð' => out.push('d'),
            'þ' | 'Þ' => out.push_str("th"),
            'ß' => out.push_str("ss"),
            'ł' => out.push('l'),
            'Ł' => out.push('L'),
            c if c.is_ascii() => out.push(c),
            c => {
                let base = decompose_to_ascii_base(c);
                if base.is_ascii() {
                    out.push(base);
                }
            }
        }
        i += 1;
    }
    out
}

fn apply_optitrans_case_markers(s: &str) -> String {
    let b = s.as_bytes();
    if !b.iter().any(|c| c.is_ascii_lowercase()) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 4);
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        let prev = if i > 0 { Some(b[i - 1]) } else { None };
        let next = b.get(i + 1).copied();
        if ch == b'R' {
            let after_cons = prev.is_some_and(is_ascii_consonant_ci)
                && !next.is_some_and(is_ascii_vowel_ci);
            let lead_before_cons =
                prev.is_none() && next.is_some_and(|c| c.is_ascii_lowercase() && is_ascii_consonant_ci(c));
            if after_cons || lead_before_cons {
                out.push_str("ri");
                i += 1;
                continue;
            }
        } else if ch == b'M' && prev.is_some_and(is_ascii_vowel_ci) {
            if matches!(next, Some(b'p' | b'P' | b'b' | b'B' | b'm' | b'M')) {
                out.push('m');
            } else {
                out.push('n');
            }
            i += 1;
            continue;
        } else if ch == b'j' && next == Some(b'J') {
            out.push_str("gn");
            i += 2;
            continue;
        } else if ch == b'J' && prev.is_some_and(is_ascii_vowel_ci) {
            out.push_str("ny");
            i += 1;
            continue;
        } else if ch == b'G' && prev.is_some_and(is_ascii_vowel_ci) {
            out.push('n');
            i += 1;
            continue;
        }
        out.push(ch as char);
        i += 1;
    }
    out
}

/// Spell out ऋ / ृ, which OPTITRANS writes as `R`. Only for text we
/// transliterated ourselves: in typed text, `RSh` may also be `RSharma`.
/// `RR` (ॠ) and `.Rh` (ऱ) are left alone.
fn spell_out_vocalic_r(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, c) in s.char_indices() {
        let prev = if i > 0 { Some(b[i - 1]) } else { None };
        let next = b.get(i + 1).copied();
        if c == 'R' && prev != Some(b'R') && !matches!(next, Some(b'R' | b'h')) {
            out.push_str("ri");
        } else {
            out.push(c);
        }
    }
    out
}

/// Normalize a single name/word token into a canonical Indic phonetic key.
///
/// Examples:
/// - `"prakRti"`, `"Prakruthi"`, `"Prakruti"`, `"प्रकृति"` -> `"prakriti"`
/// - `"harIsha"`, `"Hareesh"`, `"Harish"` -> `"haris"`
/// - `"kRShNa"`, `"Krishna"` -> `"krisn"`
pub fn normalize_indic_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let latin = if trimmed.chars().any(is_brahmic_char) {
        let det = detect(trimmed);
        let scheme = det.as_str();
        if matches!(
            scheme,
            "devanagari"
                | "bengali"
                | "gujarati"
                | "gurmukhi"
                | "kannada"
                | "malayalam"
                | "oriya"
                | "tamil"
                | "telugu"
        ) {
            transliterate_named(trimmed, scheme, "optitrans")
                .map(|t| spell_out_vocalic_r(&t))
                .unwrap_or_else(|| trimmed.to_string())
        } else {
            trimmed.to_string()
        }
    } else {
        trimmed.to_string()
    };

    let folded = fold_latin_diacritics(&latin);
    let marked = apply_optitrans_case_markers(&folded);
    let low = marked.to_ascii_lowercase();

    // Step 1: consonant / ru normalizations
    let lb = low.as_bytes();
    let mut step1 = String::with_capacity(lb.len() + 4);
    let mut i = 0;
    while i < lb.len() {
        let rest = &low[i..];
        if rest.starts_with("chh") {
            step1.push('c');
            i += 3;
        } else if rest.starts_with("ch") {
            step1.push('c');
            i += 2;
        } else if rest.starts_with("sh") {
            step1.push('s');
            i += 2;
        } else if rest.starts_with("ph") {
            step1.push('p');
            i += 2;
        } else if rest.starts_with("bh") {
            step1.push('b');
            i += 2;
        } else if rest.starts_with("dh") {
            step1.push('d');
            i += 2;
        } else if rest.starts_with("th") {
            step1.push('t');
            i += 2;
        } else if rest.starts_with("kh") {
            step1.push('k');
            i += 2;
        } else if rest.starts_with("gh") {
            step1.push('g');
            i += 2;
        } else if rest.starts_with("jh") {
            step1.push('j');
            i += 2;
        } else if rest.starts_with("jn") || rest.starts_with("gy") {
            step1.push_str("gn");
            i += 2;
        } else {
            match lb[i] {
                b'x' => step1.push_str("ks"),
                b'f' => step1.push('p'),
                b'w' => step1.push('v'),
                c => step1.push(c as char),
            }
            i += 1;
        }
    }

    // Consonant + "ru" -> Consonant + "ri" (prakruthi -> prakriti, krushna -> krisna)
    let sb = step1.as_bytes();
    let mut step1b = String::with_capacity(sb.len());
    let mut j = 0;
    while j < sb.len() {
        if j + 2 < sb.len()
            && is_ascii_consonant_ci(sb[j])
            && sb[j + 1] == b'r'
            && sb[j + 2] == b'u'
        {
            step1b.push(sb[j] as char);
            step1b.push_str("ri");
            j += 3;
        } else {
            step1b.push(sb[j] as char);
            j += 1;
        }
    }

    // Step 2: vowel normalizations
    let vb = step1b.as_bytes();
    let mut step2 = String::with_capacity(vb.len());
    let mut k = 0;
    while k < vb.len() {
        let rest = &step1b[k..];
        if rest.starts_with("aiy") || rest.starts_with("aye") {
            step2.push_str("ai");
            k += 3;
        } else if k == 0 && rest.starts_with("iy") {
            step2.push_str("ai");
            k += 2;
        } else if rest.starts_with("ee")
            || rest.starts_with("ii")
            || rest.starts_with("ea")
            || rest.starts_with("ie")
        {
            step2.push('i');
            k += 2;
        } else if rest.starts_with("oo") || rest.starts_with("uu") {
            step2.push('u');
            k += 2;
        } else if rest.starts_with("aa") {
            step2.push('a');
            k += 2;
        } else if rest.starts_with("ay")
            || rest.starts_with("ai")
        {
            step2.push_str("ai");
            k += 2;
        } else if rest.starts_with("ou") || rest.starts_with("ow") {
            step2.push_str("au");
            k += 2;
        } else if vb[k] == b'y'
            && !vb.get(k + 1).is_some_and(|c| c.is_ascii_alphanumeric())
        {
            step2.push('i');
            k += 1;
        } else {
            step2.push(vb[k] as char);
            k += 1;
        }
    }

    // Step 3: collapse repeated ASCII letters and strip non-alphanumerics
    let mut out = String::with_capacity(step2.len());
    let mut prev: Option<u8> = None;
    for &b in step2.as_bytes() {
        if !b.is_ascii_alphanumeric() {
            prev = None;
            continue;
        }
        if b.is_ascii_alphabetic() && prev == Some(b) {
            continue;
        }
        out.push(b as char);
        prev = Some(b);
    }

    // Step 4: word-final schwa deletion when stem >= 4 chars
    if out.len() >= 4 && out.ends_with('a') {
        out.pop();
    }
    out
}

/// Consonant skeleton (keeps leading char, strips medial vowels `[aeiou]`)
/// for matching dropped-vowel spellings like `prakrthi` <-> `prakruthi`
/// or `rangrajan` <-> `rangarajan`.
pub fn consonant_skeleton(norm_tok: &str) -> String {
    let mut chars = norm_tok.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(norm_tok.len());
    out.push(first);
    for c in chars {
        if !matches!(c, 'a' | 'e' | 'i' | 'o' | 'u') {
            out.push(c);
        }
    }
    out
}

/// Optimal string alignment (Damerau-Levenshtein) bounded by `max_dist`.
/// Returns `max_dist + 1` early if edit distance exceeds `max_dist`.
pub fn damerau_levenshtein_max(a: &str, b: &str, max_dist: usize) -> usize {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > max_dist {
        return max_dist + 1;
    }
    if a == b {
        return 0;
    }
    let cols = lb + 1;
    let mut dp = vec![0usize; (la + 1) * cols];
    for i in 0..=la {
        dp[i * cols] = i;
    }
    for j in 0..=lb {
        dp[j] = j;
    }
    for i in 1..=la {
        let mut row_min = max_dist + 1;
        for j in 1..=lb {
            let cost = usize::from(ab[i - 1] != bb[j - 1]);
            let mut val = (dp[(i - 1) * cols + j] + 1)
                .min(dp[i * cols + (j - 1)] + 1)
                .min(dp[(i - 1) * cols + (j - 1)] + cost);
            if i > 1 && j > 1 && ab[i - 1] == bb[j - 2] && ab[i - 2] == bb[j - 1] {
                val = val.min(dp[(i - 2) * cols + (j - 2)] + cost);
            }
            dp[i * cols + j] = val;
            if val < row_min {
                row_min = val;
            }
        }
        if row_min > max_dist {
            return max_dist + 1;
        }
    }
    dp[la * cols + lb]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_indic_name_variants() {
        assert_eq!(normalize_indic_token("prakRti"), normalize_indic_token("Prakruthi"));
        assert_eq!(normalize_indic_token("prakRti"), normalize_indic_token("Prakruti"));
        assert_eq!(normalize_indic_token("prakRti"), normalize_indic_token("प्रकृति"));
        assert_eq!(normalize_indic_token("harIsha"), normalize_indic_token("Hareesh"));
        assert_eq!(normalize_indic_token("harIsha"), normalize_indic_token("Harish"));
        assert_eq!(normalize_indic_token("harIsha"), normalize_indic_token("हरीश"));
        assert_eq!(normalize_indic_token("kRShNa"), normalize_indic_token("Krishna"));
        assert_eq!(normalize_indic_token("KRISHNASWAMY"), normalize_indic_token("Krishnaswamy"));
        assert_eq!(normalize_indic_token("Manjunath"), "manjunat");
        assert_eq!(normalize_indic_token("Ganesh"), "ganes");
        assert_eq!(normalize_indic_token("Aiyengar"), normalize_indic_token("Iyengar"));
        assert_eq!(normalize_indic_token("Parānkushan"), "parankusan");
        assert_eq!(normalize_indic_token("mUrti"), normalize_indic_token("Murthy"));
        assert_eq!(normalize_indic_token("Koushik"), normalize_indic_token("Kaushik"));
    }

    #[test]
    fn vocalic_r_in_brahmic_names() {
        for (name, latin) in [
            ("ऋषि", "Rishi"),
            ("ఋషి", "Rishi"),
            ("ঋষভ", "Rishabh"),
            ("ऋणा", "Rina"),
            ("नैऋत्य", "Nairitya"),
            ("पितृआदेश", "pitṛādeśa"),
            ("कृंतन", "Krintan"),
            ("श्री.ऋषि", "Sri.Rishi"),
            // ॠ and ऋ next to ऋ still work
            ("पितृऋण", "pitṛṛṇa"),
            ("ॠकार", "ṝkāra"),
        ] {
            assert_eq!(normalize_indic_token(name), normalize_indic_token(latin), "{name}");
        }
        // ऱ (`.Rh`) is not ऋ
        assert_eq!(normalize_indic_token("அறிவு"), "arhivu");
        // typed initials stay as they are
        assert_eq!(normalize_indic_token("RSharma"), "rsarm");
    }

    #[test]
    fn consonant_skeleton_and_edit_distance() {
        assert_eq!(
            consonant_skeleton(&normalize_indic_token("prakrthi")),
            consonant_skeleton(&normalize_indic_token("Prakruthi"))
        );
        assert_eq!(
            consonant_skeleton(&normalize_indic_token("rangrajan")),
            consonant_skeleton(&normalize_indic_token("Rangarajan"))
        );
        assert_eq!(damerau_levenshtein_max("krisnasvami", "krisansvami", 2), 1);
        assert_eq!(damerau_levenshtein_max("cadab", "kadab", 1), 1);
        assert_eq!(damerau_levenshtein_max("abc", "uvwxyz", 1), 2);
    }
}
