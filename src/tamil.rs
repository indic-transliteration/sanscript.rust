//! Phonetic Tamil -> Devanāgarī / Indic transliteration and Maṇipravāḷa
//! lexical repair (ported from `indic_transliteration.aksharamukha_helper`
//! and `aksharamukha`'s `TamilTranscribe` / `TamilTranscribeDialect` rules).

use std::sync::OnceLock;

use crate::extras::tamil_tools;
use crate::mapper::transliterate_named;
use crate::regexmini::Regex;
use crate::tables::MANIPRAVAALA_RULES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TamilTranscribeMode {
    /// Literal Tamil -> Devanāgarī mapping without contextual voicing.
    Raw,
    /// `TamilTranscribe`: contextual stop voicing, initial/intervocalic `ச` -> `स`, `ஃ` -> `ह्`.
    Transcribe,
    /// `TamilTranscribeDialect`: same as `Transcribe`, with initial/intervocalic `ச` -> `श`.
    TranscribeDialect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TamilTransliterateOptions {
    pub source_script: String,
    pub dest_script: String,
    pub mode: TamilTranscribeMode,
    /// Preserve Tamil `ற` -> `ऱ` and `ன` -> `ऩ` (as `aksharamukha_helper.transliterate_tamil` does)
    /// instead of mapping `ன்ற` -> `ण्ड्र`, `ற்ற` -> `ट्र`, `ன` -> `न`.
    pub preserve_alveolar_na_ra: bool,
    /// Apply `aksharamukha_helper` Devanāgarī post-processing (`fix_mistransliterations`,
    /// `\u200c` strip, `म्([सव])` -> `ं\1`, and softening after `ऩ`/`ऱ`).
    pub apply_helper_postprocess: bool,
}

impl Default for TamilTransliterateOptions {
    fn default() -> Self {
        Self {
            source_script: "tamil".to_string(),
            dest_script: "devanagari".to_string(),
            mode: TamilTranscribeMode::Transcribe,
            preserve_alveolar_na_ra: true,
            apply_helper_postprocess: true,
        }
    }
}

fn sub_lit(re: &Regex, text: &str, repl: &str) -> String {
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

fn pre_normalize_tamil(text: &str) -> String {
    let mut s = text
        .replace("ஸ்ரீ", "ஶ்ரீ")
        .replace("க்\u{200c}ஷ", "க்ஷ")
        .replace("ர\u{200c}ி", "ரி")
        .replace("ர\u{200c}ீ", "ரீ");
    s = s.replace(['\u{200c}', '\u{200d}'], "");
    s = s
        .replace('¹', "")
        .replace('₁', "")
        .replace('₂', "²")
        .replace('₃', "³")
        .replace('₄', "⁴");
    s = s
        .replace("ரு\u{02bc}", "ரு²")
        .replace("ரூ\u{02bc}", "ரூ²")
        .replace("லு\u{02bc}", "லு²")
        .replace("லூ\u{02bc}", "லூ²")
        .replace("ம்\u{02ee}", "ம்²")
        .replace("ம்\u{02bc}", "ம்²");
    s = s
        .replace("ொ", "ொ")
        .replace("ாெ", "ொ")
        .replace("ோ", "ோ")
        .replace("ாே", "ோ")
        .replace("ௌ", "ௌ")
        .replace("ௗெ", "ௌ");
    s = s.replace("ஸ²", "ஶ").replace("ஷ²", "ஶ").replace('꞉', "ஃ");
    static SUP34_MATRA_RE: OnceLock<Regex> = OnceLock::new();
    static SUP2_NON_RL_MATRA_RE: OnceLock<Regex> = OnceLock::new();
    static SUP2_RL_NON_U_MATRA_RE: OnceLock<Regex> = OnceLock::new();
    let sup34_re = SUP34_MATRA_RE
        .get_or_init(|| Regex::new("([ாிீுூெேைொோௌ])([³⁴])").expect("sup34 matra regex"));
    let sup2_re = SUP2_NON_RL_MATRA_RE.get_or_init(|| {
        Regex::new("(?<![ரல])([ாிீுூெேைொோௌ])(²)").expect("sup2 matra regex")
    });
    let sup2_rl_re = SUP2_RL_NON_U_MATRA_RE.get_or_init(|| {
        Regex::new("(?<=[ரல])([ாிீெேைொோௌ])(²)").expect("sup2 rl matra regex")
    });
    s = sub_lit(sup34_re, &s, "\\2\\1");
    s = sub_lit(sup2_re, &s, "\\2\\1");
    s = sub_lit(sup2_rl_re, &s, "\\2\\1");
    s.replace(['\u{02bc}', 'ˇ', 'ˆ', '˘', '\u{00b7}'], "")
}

struct TranscribeRegexes {
    voicing_post_vowel_or_cons: [Regex; 5],
    voicing_post_sup3: [Regex; 5],
    sup3_run: Regex,
    voicing_post_nasal: [Regex; 5],
    voicing_post_medial: [Regex; 5],
    intervocalic_ca: Regex,
    punct_ca: Regex,
    punct_nja: Regex,
    punct_nga: Regex,
    punct_nna: Regex,
    punct_na: Regex,
    post_rra_ca: Regex,
}

fn compile_transcribe_regexes(c_char: &str) -> TranscribeRegexes {
    let con_unvoiced = ["க", "ச", "ட", "த", "ப"];
    let vowels = "அ|ஆ|இ|ஈ|உ|ஊ|ரு²|ரூ²|லு²|லூ²|எ|ஏ|ஐ|ஒ|ஓ|ஔ|ா|ி|ீ|ு|ூ|ெ|ே|ை|ொ|ோ|ௌ";
    let consonants = "(?:[கஙசஜஞடணதநபமயரலவஶஷஸஹளழறன][²³⁴]?)";
    let aytham = "ஃ";
    let vir = "்";
    let nasals_all = "ங|ஞ|ண|ந|ம";
    let nasals_group = [nasals_all, "ஞ", nasals_all, nasals_all, nasals_all];
    let medials = "ய|ர|ல|ள|ழ|ன";
    let punct = r##"[!"#$%&'()*+,\-/:;<=>@\[\\\]\^_`{|}~\s]"##;

    let make_re = |pat: String| Regex::new(&pat).unwrap_or_else(|e| panic!("tamil regex {pat}: {e}"));

    let voicing_post_vowel_or_cons = std::array::from_fn(|i| {
        make_re(format!(
            "({vowels}|{consonants}|{aytham}){}(?!{vir}|[²³⁴])",
            con_unvoiced[i]
        ))
    });
    let voicing_post_sup3 =
        std::array::from_fn(|i| make_re(format!("(³){}(?!{vir}|[²³⁴])", con_unvoiced[i])));
    let voicing_post_nasal = std::array::from_fn(|i| {
        make_re(format!("({}){vir}{}(?![²³⁴])", nasals_group[i], con_unvoiced[i]))
    });
    let voicing_post_medial = std::array::from_fn(|i| {
        make_re(format!("({medials}){vir}{}(?!{vir}|[²³⁴])", con_unvoiced[i]))
    });

    TranscribeRegexes {
        voicing_post_vowel_or_cons,
        voicing_post_sup3,
        sup3_run: make_re("³+".to_string()),
        voicing_post_nasal,
        voicing_post_medial,
        intervocalic_ca: make_re(format!("(?<!(?:ச|ற|ட){vir})ச(?!{vir}|[²³⁴])")),
        punct_ca: make_re(format!("(ச்)((?:{punct})+)({c_char})(?![²³⁴])")),
        punct_nja: make_re(format!("(ஞ்)((?:{punct})+)({c_char})(?![²³⁴])")),
        punct_nga: make_re(format!("(ங்)((?:{punct})+)(க)(?![²³⁴])")),
        punct_nna: make_re(format!("(ண்)((?:{punct})+)(ட)(?![²³⁴])")),
        punct_na: make_re(format!("(ந்)((?:{punct})+)(த)(?![²³⁴])")),
        post_rra_ca: make_re(format!("([டற]்)(\\s)({c_char})(?![²³⁴])")),
    }
}

fn transcribe_regexes(dialect: bool) -> &'static TranscribeRegexes {
    if dialect {
        static R: OnceLock<TranscribeRegexes> = OnceLock::new();
        R.get_or_init(|| compile_transcribe_regexes("ஶ"))
    } else {
        static R: OnceLock<TranscribeRegexes> = OnceLock::new();
        R.get_or_init(|| compile_transcribe_regexes("ஸ"))
    }
}

/// Apply Aksharamukha's `TamilTranscribe` (`dialect=false`) or
/// `TamilTranscribeDialect` (`dialect=true`) preprocessing to Tamil text.
pub fn tamil_transcribe_preprocess(text: &str, dialect: bool) -> String {
    let re = transcribe_regexes(dialect);
    let con_voiced_j = ["க³", "ஜ", "ட³", "த³", "ப³"];
    let con_voiced_s = ["க³", "ஸ", "ட³", "த³", "ப³"];
    let c_char = if dialect { "ஶ" } else { "ஸ" };

    let mut s = text.to_string();
    for i in 0..5 {
        let r1 = format!("\\1{}", con_voiced_s[i]);
        s = sub_lit(&re.voicing_post_vowel_or_cons[i], &s, &r1);
        s = sub_lit(&re.voicing_post_sup3[i], &s, &r1);
        s = sub_lit(&re.sup3_run, &s, "³");
        let rj = format!("\\1்{}", con_voiced_j[i]);
        s = sub_lit(&re.voicing_post_nasal[i], &s, &rj);
        let rs = format!("\\1்{}", con_voiced_s[i]);
        s = sub_lit(&re.voicing_post_medial[i], &s, &rs);
    }

    s = s.replace("ன்ற", "ண்ட³்ர");
    s = sub_lit(&re.intervocalic_ca, &s, c_char);

    s = sub_lit(&re.punct_ca, &s, "\\1\\2ச");
    s = sub_lit(&re.punct_nja, &s, "\\1\\2ஜ");
    s = sub_lit(&re.punct_nga, &s, "\\1\\2க³");
    s = sub_lit(&re.punct_nna, &s, "\\1\\2ட³");
    s = sub_lit(&re.punct_na, &s, "\\1\\2த³");

    s = s.replace("ஃக", "ஹ்ஹ");
    s = s.replace('ஃ', "ஹ்");
    s = s.replace("ற்ற", "ட்ர");
    s = sub_lit(&re.post_rra_ca, &s, "\\1\\2ச");
    s = s.replace('ன', "ந");
    s
}

/// Port of `aksharamukha_helper.fix_mistransliterations`.
pub fn fix_mistransliterations(text: &str) -> String {
    static LONE_DANDA_RE: OnceLock<Regex> = OnceLock::new();
    static HTTP_RE: OnceLock<Regex> = OnceLock::new();
    let danda_re = LONE_DANDA_RE
        .get_or_init(|| Regex::new("(?<![ँ-०] *)।").expect("lone danda regex"));
    let http_re = HTTP_RE.get_or_init(|| Regex::new(r"http\S+").expect("http regex"));

    let t = sub_lit(danda_re, text, ".");
    let matches = http_re.find_iter(&t);
    if matches.is_empty() {
        return t;
    }
    let mut out = String::with_capacity(t.len());
    let mut last = 0usize;
    for m in matches {
        out.push_str(&t[last..m.start_byte()]);
        let url_dev = m.whole_text(&t);
        let url_iast = transliterate_named(url_dev, "devanagari", "iast")
            .unwrap_or_else(|| url_dev.to_string());
        out.push_str(&url_iast);
        last = m.end_byte();
    }
    out.push_str(&t[last..]);
    out
}

/// Transliterate Tamil (or another source script via Tamil) with phonetic Tamil rules.
pub fn transliterate_tamil_with_options(
    text: &str,
    opts: &TamilTransliterateOptions,
) -> Result<String, String> {
    static M_BEFORE_SV_RE: OnceLock<Regex> = OnceLock::new();
    let m_sv_re = M_BEFORE_SV_RE
        .get_or_init(|| Regex::new("म्([सव])").expect("m before sv regex"));

    let src_lower = opts.source_script.trim().to_ascii_lowercase();
    let dst_lower = opts.dest_script.trim().to_ascii_lowercase();

    let mut s = match src_lower.as_str() {
        "tamil" | "tamil_superscripted" => text.to_string(),
        other => transliterate_named(text, other, "tamil_superscripted")
            .ok_or_else(|| format!("Unknown source script: {}", opts.source_script))?,
    };

    s = pre_normalize_tamil(&s);
    if opts.preserve_alveolar_na_ra {
        s = s.replace('ற', "ऱ").replace('ன', "ऩ");
    }

    s = match opts.mode {
        TamilTranscribeMode::Raw => s,
        TamilTranscribeMode::Transcribe => tamil_transcribe_preprocess(&s, false),
        TamilTranscribeMode::TranscribeDialect => tamil_transcribe_preprocess(&s, true),
    };

    let mut dev = transliterate_named(&s, "tamil_superscripted", "devanagari")
        .ok_or_else(|| "Unknown scheme: tamil_superscripted/devanagari".to_string())?;

    if opts.apply_helper_postprocess {
        dev = fix_mistransliterations(&dev);
        dev = dev.replace(['\u{200c}', '\u{200d}'], "");
        dev = sub_lit(m_sv_re, &dev, "ं\\1");
        dev = tamil_tools::soften(&dev, "(?<=[ऩ][ा-्]?)({})(?!्)");
        dev = tamil_tools::soften(&dev, "(?<=[ऱ][ा-ौ]?)({})(?!्)");
    }

    if dst_lower != "devanagari" {
        transliterate_named(&dev, "devanagari", &dst_lower)
            .ok_or_else(|| format!("Unknown destination script: {}", opts.dest_script))
    } else {
        Ok(dev)
    }
}

/// Default `aksharamukha_helper.transliterate_tamil(text, dest_script)` entrypoint.
pub fn transliterate_tamil(text: &str, dest_script: &str) -> Result<String, String> {
    let opts = TamilTransliterateOptions {
        dest_script: dest_script.to_string(),
        ..Default::default()
    };
    transliterate_tamil_with_options(text, &opts)
}

fn manipravaala_compiled_rules() -> &'static Vec<(Regex, &'static str)> {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        MANIPRAVAALA_RULES
            .iter()
            .map(|&(pat, repl)| {
                let re = Regex::new(pat)
                    .unwrap_or_else(|e| panic!("invalid ta_sa/manual.tsv regex {pat:?}: {e}"));
                (re, repl)
            })
            .collect()
    })
}

/// Apply `common_maps/ta_sa/manual.tsv` Maṇipravāḷa Tamil-to-Sanskrit phonetic
/// typo repairs to Devanāgarī text (`aksharamukha_helper.manipravaalify`).
pub fn manipravaalify(text: &str) -> String {
    let mut out = text.to_string();
    for (re, repl) in manipravaala_compiled_rules() {
        out = sub_lit(re, &out, repl);
    }
    out
}

fn transliterate_marked_tamil_words(text: &str, from_scheme: &str, dest_script: &str, markers: &[char]) -> Option<String> {
    if crate::scheme_by_name(dest_script).is_none() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut word_start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(ws) = word_start.take() {
                let token = &text[ws..idx];
                if token.chars().any(|c| markers.contains(&c)) {
                    let conv = transliterate_named(token, from_scheme, dest_script)?;
                    out.push_str(&conv);
                } else {
                    out.push_str(token);
                }
            }
            out.push(ch);
        } else if word_start.is_none() {
            word_start = Some(idx);
        }
    }
    if let Some(ws) = word_start {
        let token = &text[ws..];
        if token.chars().any(|c| markers.contains(&c)) {
            let conv = transliterate_named(token, from_scheme, dest_script)?;
            out.push_str(&conv);
        } else {
            out.push_str(token);
        }
    }
    Some(out)
}

/// Port of `TamilScheme.transliterate_subscripted`: transliterate whitespace-delimited
/// words containing `₂`/`₃`/`₄` using `tamil_subscripted` -> `dest_script`.
pub fn transliterate_tamil_subscripted(text: &str, dest_script: &str) -> Option<String> {
    transliterate_marked_tamil_words(text, "tamil_subscripted", dest_script, &['₂', '₃', '₄'])
}

/// Port of `TamilScheme.transliterate_supercripted`: transliterate whitespace-delimited
/// words containing `²`/`³`/`⁴` using `tamil_superscripted` -> `dest_script`.
pub fn transliterate_tamil_superscripted(text: &str, dest_script: &str) -> Option<String> {
    transliterate_marked_tamil_words(text, "tamil_superscripted", dest_script, &['²', '³', '⁴'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transliterate_tamil_helper_parity() {
        let cases = [
            ("அற்று", "अऱ्ऱु"),
            ("முதல்", "मुदल्"),
            ("நமஸ்காரம்", "नमस्कारम्"),
            ("அங்கம்", "अङ्गम्"),
            ("பஞ்ச", "पञ्ज"),
            ("கண்ட", "कण्ड"),
            ("பந்த", "पन्द"),
            ("அம்பா", "अम्बा"),
            ("சங்கர", "सङ्गर"),
            ("சந்திரன்", "सन्दिरऩ्"),
            ("கச்ச", "कच्च"),
            ("ஸ்ரீ", "श्री"),
            ("ஶ்ரீ", "श्री"),
            ("க்ஷ", "क्ष"),
            ("க்\u{200c}ஷ", "क्ष"),
            ("அஃது", "अह्दु"),
            ("அக்னி", "अक्ऩि"),
            ("ஸம்ஸ்க்ருதம்", "संस्क्रुदम्"),
            ("சிவ", "सिव"),
            ("விஷ்ணு", "विष्णु"),
            ("பக்தி", "पक्ति"),
            ("மஹாபாரதம்", "महाबारदम्"),
            ("என்னுடைய", "ऎऩ्ऩुडैय"),
            ("அன்று", "अऩ्ऱु"),
            ("நன்றி", "नऩ्ऱि"),
            ("தெய்வம்", "तॆय्वम्"),
            ("திவ்யப்ரபந்தம்", "तिव्यप्रबन्दम्"),
            ("பபப", "पबब"),
            ("அகக", "अगग"),
            ("சுக²", "सुख"),
            ("மது⁴", "मधु"),
            ("ரகு⁴", "रघु"),
            ("ப⁴க³வத்", "भगवत्"),
            ("ஸம்ப³ந்த⁴", "सम्बन्ध"),
            ("1. முதல் 2. இரண்டாம்.", "1. मुदल् 2. इरण्डाम्।"),
            (
                "https://example.com/a.b?x=1",
                "https://example.com/a.b?x=1",
            ),
        ];
        for (src, expected) in cases {
            assert_eq!(
                transliterate_tamil(src, "devanagari").unwrap(),
                expected,
                "failed for {src:?}"
            );
        }
    }

    #[test]
    fn test_transliterate_tamil_modes() {
        // Pure TamilTranscribe (without preserving alveolar ற/ன)
        let tt_opts = TamilTransliterateOptions {
            preserve_alveolar_na_ra: false,
            apply_helper_postprocess: false,
            ..Default::default()
        };
        assert_eq!(
            transliterate_tamil_with_options("அற்று", &tt_opts).unwrap(),
            "अट्रु"
        );
        assert_eq!(
            transliterate_tamil_with_options("அன்று", &tt_opts).unwrap(),
            "अण्ड्रु"
        );
        assert_eq!(
            transliterate_tamil_with_options("சந்திரன்", &tt_opts).unwrap(),
            "सन्दिरन्"
        );

        // TamilTranscribeDialect
        let ttd_opts = TamilTransliterateOptions {
            mode: TamilTranscribeMode::TranscribeDialect,
            preserve_alveolar_na_ra: false,
            apply_helper_postprocess: false,
            ..Default::default()
        };
        assert_eq!(
            transliterate_tamil_with_options("சந்திரன்", &ttd_opts).unwrap(),
            "शन्दिरन्"
        );

        // Raw Tamil -> Devanagari
        let raw_opts = TamilTransliterateOptions {
            mode: TamilTranscribeMode::Raw,
            preserve_alveolar_na_ra: false,
            apply_helper_postprocess: false,
            ..Default::default()
        };
        assert_eq!(
            transliterate_tamil_with_options("முதல்", &raw_opts).unwrap(),
            "मुतल्"
        );

        // ISO -> Devanagari via Tamil
        let iso_opts = TamilTransliterateOptions {
            source_script: "iso".to_string(),
            ..Default::default()
        };
        assert_eq!(
            transliterate_tamil_with_options("mutal", &iso_opts).unwrap(),
            "मुदल्"
        );
        assert_eq!(
            transliterate_tamil_with_options("saṁskr̥tam", &iso_opts).unwrap(),
            "संस्कृदम्"
        );
    }

    #[test]
    fn test_manipravaalify() {
        assert_eq!(manipravaalify("तर्म अर्त्त"), "धर्म अर्थ");
        assert_eq!(manipravaalify("मात्रु पित"), "मातृ पित");
        assert_eq!(manipravaalify("त्र्यम्बग"), "त्र्यम्बक");
    }

    #[test]
    fn test_tamil_marked_word_transliteration() {
        assert_eq!(
            transliterate_tamil_subscripted("hello மது₄ world", "devanagari").unwrap(),
            "hello मधु world"
        );
        assert_eq!(
            transliterate_tamil_superscripted("hello மது⁴ world", "devanagari").unwrap(),
            "hello मधु world"
        );
    }

    #[test]
    fn test_large_tamil_manipravaalify_linear_time() {
        let sample = "ஸ்ரீ ஆதிவண்சடகோபயதீந்த்ரமகாதேசிகன் तिरुववतारம் வருடம் 512க்கு கலி 4982-வதான விக்கிரம வருடம் புரட்டாசி மாதம் 25 தேதி. धर्म अर्थ काम मोक्ष। ";
        let big = sample.repeat(600); // ~125 KB mixed Tamil + Devanagari
        let t0 = std::time::Instant::now();
        let dev = transliterate_tamil(&big, "devanagari").unwrap();
        let out = manipravaalify(&dev);
        let elapsed = t0.elapsed();
        assert!(out.contains("तिरुववतारम्"));
        let limit = if cfg!(debug_assertions) { 15.0 } else { 5.0 };
        assert!(
            elapsed.as_secs_f64() < limit,
            "125 KB transliterate_tamil + manipravaalify took {:?} (expected < {}s)",
            elapsed,
            limit
        );
    }
}
