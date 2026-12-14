//! Ports of `roman_numerals.py`, `sacred_texts_scheme.py`, and
//! `tamil_tools.py`.

use crate::regexmini::Regex;

// ---- roman_numerals ----

pub mod roman_numerals {
    pub const MODE_STANDARD: i32 = 1;
    pub const MODE_LOWERCASE: i32 = 2;
    pub const MODE_ASCII: i32 = 3;

    const TABLE: &[(u32, &str)] = &[
        (1000, "Ⅿ"),
        (900, "ⅭⅯ"),
        (500, "Ⅾ"),
        (400, "ⅭⅮ"),
        (100, "Ⅽ"),
        (90, "ⅩⅭ"),
        (50, "Ⅼ"),
        (40, "ⅩⅬ"),
        (10, "Ⅹ"),
        (9, "Ⅸ"),
        (5, "Ⅴ"),
        (4, "Ⅳ"),
        (1, "Ⅰ"),
    ];

    const SHORTENINGS: &[(&str, &str)] = &[
        ("ⅩⅠⅠ", "Ⅻ"),
        ("ⅩⅠ", "Ⅺ"),
        ("ⅠⅩ", "Ⅸ"),
        ("ⅤⅠⅠⅠ", "Ⅷ"),
        ("ⅤⅠⅠ", "Ⅶ"),
        ("ⅤⅠ", "Ⅵ"),
        ("ⅠⅤ", "Ⅳ"),
        ("ⅠⅠⅠ", "Ⅲ"),
        ("ⅠⅠ", "Ⅱ"),
    ];

    const STANDARD_TRANS: &str = "ⅯⅮⅭⅬⅫⅪⅩⅨⅧⅦⅥⅤⅣⅢⅡⅠ";
    const LOWERCASE_TRANS: &str = "ⅿⅾⅽⅼⅻⅺⅹⅸⅷⅶⅵⅴⅳⅲⅱⅰ";

    pub fn use_shortenings(numeral_string: &str) -> String {
        let mut s = numeral_string.to_string();
        for &(full, short) in SHORTENINGS {
            if let Some(stem) = s.strip_suffix(full) {
                s = format!("{stem}{short}");
            }
        }
        s
    }

    pub fn remove_shortenings(partial_numeral: &str) -> String {
        let mut s = partial_numeral.to_string();
        for &(full, short) in SHORTENINGS {
            if let Some(stem) = s.strip_suffix(short) {
                s = format!("{stem}{full}");
            }
        }
        s
    }

    pub fn roman_to_ascii(numeral_string: &str) -> String {
        let mut s = remove_shortenings(numeral_string);
        for (rom, asc) in [
            ("Ⅰ", "I"),
            ("Ⅴ", "V"),
            ("Ⅹ", "X"),
            ("Ⅼ", "L"),
            ("Ⅽ", "C"),
            ("Ⅾ", "D"),
            ("Ⅿ", "M"),
        ] {
            s = s.replace(rom, asc);
        }
        s
    }

    pub fn ascii_to_roman(numeral_string: &str) -> String {
        let mut s = numeral_string.to_string();
        for (rom, asc) in [
            ("Ⅰ", "I"),
            ("Ⅴ", "V"),
            ("Ⅹ", "X"),
            ("Ⅼ", "L"),
            ("Ⅽ", "C"),
            ("Ⅾ", "D"),
            ("Ⅿ", "M"),
        ] {
            s = s.replace(asc, rom);
        }
        use_shortenings(&s)
    }

    pub fn convert_to_numeral(decimal_integer: i64, mode: i32) -> Result<String, String> {
        if decimal_integer < 0 {
            return Err("decimal_integer must be non-negative".to_string());
        }
        let mut rem = decimal_integer as u32;
        let mut out = String::new();
        for &(val, sym) in TABLE {
            let count = rem / val;
            rem %= val;
            for _ in 0..count {
                out.push_str(sym);
            }
        }
        let mut res = if mode == MODE_ASCII {
            roman_to_ascii(&out)
        } else {
            use_shortenings(&out)
        };
        if mode == MODE_LOWERCASE {
            let std_chars: Vec<char> = STANDARD_TRANS.chars().collect();
            let low_chars: Vec<char> = LOWERCASE_TRANS.chars().collect();
            res = res
                .chars()
                .map(|c| {
                    std_chars
                        .iter()
                        .position(|&sc| sc == c)
                        .map(|i| low_chars[i])
                        .unwrap_or(c)
                })
                .collect();
        }
        Ok(res)
    }

    pub fn convert_to_integer(roman_numeral: &str) -> Result<u32, String> {
        if roman_numeral.is_empty() {
            return Err("roman_numeral cannot be an empty string".to_string());
        }
        let std_chars: Vec<char> = STANDARD_TRANS.chars().collect();
        let low_chars: Vec<char> = LOWERCASE_TRANS.chars().collect();
        let upper: String = roman_numeral
            .chars()
            .map(|c| {
                low_chars
                    .iter()
                    .position(|&lc| lc == c)
                    .map(|i| std_chars[i])
                    .unwrap_or(c)
            })
            .collect();
        let expanded = remove_shortenings(&upper);
        let ascii = roman_to_ascii(&expanded);
        parse_strict_roman(&ascii)
    }

    fn parse_strict_roman(s: &str) -> Result<u32, String> {
        if s.is_empty() {
            return Err("empty roman numeral".to_string());
        }
        // Validate strict canonical form by scanning M*, then hundreds, tens, ones.
        let bytes = s.as_bytes();
        let mut i = 0usize;
        let mut total = 0u32;
        while i < bytes.len() && bytes[i] == b'M' {
            total += 1000;
            i += 1;
        }
        if total > 4000 {
            return Err(format!("invalid roman numeral: {s}"));
        }
        // Check hundreds: CM | CD | D? C{0..3}
        if s[i..].starts_with("CM") {
            total += 900;
            i += 2;
        } else if s[i..].starts_with("CD") {
            total += 400;
            i += 2;
        } else {
            if s[i..].starts_with('D') {
                total += 500;
                i += 1;
            }
            let mut c = 0;
            while i < bytes.len() && bytes[i] == b'C' && c < 3 {
                total += 100;
                i += 1;
                c += 1;
            }
        }
        // Check tens: XC | XL | L? X{0..3}
        if s[i..].starts_with("XC") {
            total += 90;
            i += 2;
        } else if s[i..].starts_with("XL") {
            total += 40;
            i += 2;
        } else {
            if s[i..].starts_with('L') {
                total += 50;
                i += 1;
            }
            let mut x = 0;
            while i < bytes.len() && bytes[i] == b'X' && x < 3 {
                total += 10;
                i += 1;
                x += 1;
            }
        }
        // Check ones: IX | IV | V? I{0..3}
        if s[i..].starts_with("IX") {
            total += 9;
            i += 2;
        } else if s[i..].starts_with("IV") {
            total += 4;
            i += 2;
        } else {
            if s[i..].starts_with('V') {
                total += 5;
                i += 1;
            }
            let mut ones = 0;
            while i < bytes.len() && bytes[i] == b'I' && ones < 3 {
                total += 1;
                i += 1;
                ones += 1;
            }
        }
        if i != bytes.len() {
            return Err(format!("Invalid Roman numeral: {s}"));
        }
        Ok(total)
    }
}

// ---- sacred_texts_scheme ----

pub mod sacred_texts_scheme {
    fn capitalize_first(s: &str) -> String {
        let mut chars = s.chars();
        match chars.next() {
            None => String::new(),
            Some(c) => {
                let mut out: String = c.to_uppercase().collect();
                out.push_str(chars.as_str());
                out
            }
        }
    }

    pub fn decode_italicized_text(text: &str) -> String {
        const REPLACEMENTS: &[(&str, &str)] = &[
            ("n", "ṇ"),
            ("t", "ṭ"),
            ("d", "ḍ"),
            ("m", "ṁ"),
            ("kh", "ch"),
            ("h", "ḥ"),
            ("ri", "r̥"),
            ("k", "c"),
            ("g", "j"),
            ("s", "ś"),
        ];
        let mut out = text.to_string();
        for &(x, y) in REPLACEMENTS {
            out = out.replace(x, y);
            out = out.replace(&capitalize_first(x), &capitalize_first(y));
        }
        out
    }

    pub fn decode_nonitalicized(text: &str) -> String {
        const REPLACEMENTS: &[(&str, &str)] = &[
            ("â", "ā"),
            ("î", "ī"),
            ("û", "ū"),
            ("’", "\\`"),
            ("—", " - "),
            ("\u{00a0}", " "),
        ];
        let mut out = text.to_string();
        for &(x, y) in REPLACEMENTS {
            out = out.replace(x, y);
            out = out.replace(&capitalize_first(x), &capitalize_first(y));
        }
        out
    }
}

// ---- tamil_tools ----

pub mod tamil_tools {
    use super::Regex;

    fn sub_lit(pattern: &str, text: &str, repl: &str) -> String {
        let re = Regex::new(pattern).unwrap_or_else(|e| panic!("bad pattern {pattern:?}: {e}"));
        let matches = re.find_iter(text);
        if matches.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        for m in matches {
            out.push_str(&text[last..m.start_byte()]);
            let mut r = String::new();
            let mut chars = repl.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(d) = chars.next() {
                        if let Some(idx) = d.to_digit(10) {
                            if let Some(g) = m.group_text(text, idx as usize) {
                                r.push_str(g);
                            }
                            continue;
                        }
                        r.push('\\');
                        r.push(d);
                        continue;
                    }
                }
                r.push(c);
            }
            out.push_str(&r);
            last = m.end_byte();
        }
        out.push_str(&text[last..]);
        out
    }

    pub fn soften(text: &str, pattern: &str) -> String {
        let mut t = text.to_string();
        for (src, dst) in [("क", "ग"), ("च", "ज"), ("ट", "ड"), ("त", "द"), ("प", "ब")] {
            let p = pattern.replace("{}", src);
            t = sub_lit(&p, &t, dst);
        }
        t
    }

    pub fn harden(text: &str, pattern: &str) -> String {
        let mut t = text.to_string();
        for (src, dst) in [("ग", "क"), ("ज", "च"), ("ड", "ट"), ("द", "त"), ("ब", "प")] {
            let p = pattern.replace("{}", src);
            t = sub_lit(&p, &t, dst);
        }
        t
    }

    pub fn set_tamil_soft_consonants(text: &str) -> String {
        let t = soften(text, "(?<=[ऩ][ा-्]?)({})(?!्)");
        soften(&t, "(?<=[ऱ][ा-ौ]?)({})(?!्)")
    }

    pub fn fix_naive_ta_transliterations(text: &str) -> String {
        let mut t = harden(text, "(?<=[ऩ][ा-्]?)({})(?=् )");
        t = harden(&t, "(?<=[ऱ][ा-ौ]?)({})(?=् )");
        t = sub_lit("म्([सव])", &t, "ं\\1");
        t = t.replace("ट्र", "ऱ्ऱ");
        t = t.replace("ण्ड्र", "ऩ्ऱ");
        t = t.replace("न्न", "ऩ्ऩ");
        t = sub_lit("न(्?)(?![ं-०])", &t, "ऩ\\1");
        t = sub_lit("ेऩ(?![ं-०])", &t, "ेन");
        t = sub_lit("न्ग(?!ळ)", &t, "ऩ्ग");
        sub_lit("दिक(?=ळ)", &t, "दिग")
    }
}
