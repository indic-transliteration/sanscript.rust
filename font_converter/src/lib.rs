//! Legacy Indic & Indological PDF/text font converters, data-driven from
//! `data/*.toml` at compile time via `build.rs`.

pub mod anu_telugu;
pub mod aps_dv;
pub mod chanakya;
pub mod common;
pub mod dv_tt;
pub mod iast_legacy;
pub mod krutidev;
pub mod opentype_devanagari;
pub mod sanskrit99;
pub mod shree_dev7;
pub mod shusha;
#[allow(dead_code)]
mod tables {
    include!(concat!(env!("OUT_DIR"), "/tables.rs"));
}
pub mod tamil;
pub mod velthuis_dvng;
pub mod walkman_chanakya;

pub use anu_telugu::{decode_anu_telugu, is_anu_telugu_font, ANU_TELUGU_FONT_FAMILIES};
pub use aps_dv::{decode_aps_dv, APS_DV_FONT_FAMILIES};
pub use chanakya::{decode_chanakya, CHANAKYA_CHAR_MAP, CHANAKYA_FONT_FAMILIES};
pub use common::{
    apply_ordered_replacements, cleanup_devanagari_sentinels, compose_devanagari_vowels,
    matches_font_family, reorder_devanagari_repha, reorder_devanagari_short_i, SENTINEL_DOLLAR_STEM,
    SENTINEL_I, SENTINEL_I_ANUSVARA, SENTINEL_I_REPHA, SENTINEL_I_REPHA_ANUSVARA,
    SENTINEL_OT_REPH, SENTINEL_OT_VATTU, SENTINEL_REPHA, SENTINEL_REPHA_ANUSVARA,
    SENTINEL_TAM_AI, SENTINEL_TAM_E, SENTINEL_TAM_EE,
};
pub use dv_tt::{
    decode_deva_supplemental, decode_dv_tt, decode_sd_tt, DEVA_SUPPLEMENTAL_CHAR_MAP,
    DV_TT_FONT_FAMILIES, SD_TT_CHAR_MAP, SD_TT_FONT_FAMILIES,
};
pub use iast_legacy::{
    decode_balaram_iast, decode_indologist_glyph_name, decode_latex_iast,
    decode_transindic_combining, decode_urwpalladioskt, gaudiya_to_iast, BALARAM_CHAR_MAP,
    BALARAM_FONT_FAMILIES, GAUDIYA_WORD_FIXES, INDOLOGIST_FONT_FAMILIES,
    INDOLOGIST_GLYPH_NAME_MAP, OVERPRINT_ACUTE_MAP, OVERPRINT_MACRON_MAP, TRANSINDIC_FONT_FAMILIES,
    UNDERDOT_MAP, URWPALLADIOSKT_CHAR_MAP, URWPALLADIOSKT_FONT_FAMILIES,
};
pub use krutidev::{kru2uni, KRUTIDEV_FONT_FAMILIES};
pub use opentype_devanagari::{
    decode_arial_unicode_devanagari, decode_devanagari_visual, find_system_font,
    normalize_font_family, strip_subset_prefix, ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP,
};
pub use sanskrit99::{
    decode_sanskrit99, SANSKRIT98_FONT_FAMILIES, SANSKRIT99_CHAR_MAP, SANSKRIT99_FONT_FAMILIES,
};
pub use shree_dev7::{decode_shree_dev7, SHREE_DEV7_FONT_FAMILIES};
pub use shusha::{decode_shusha, SHUSHA_FONT_FAMILIES, SHUSHA_FULL_MAP, SHUSHA_HALF_MAP};
pub use tamil::{
    decode_adhawin_tamil, decode_arial_unicode_tamil, decode_bamini_tamil, decode_egrantamil,
    decode_inai_tamil, decode_inai_tamil_runs, decode_latha_glyph_name, decode_latha_pdf_tamil,
    decode_mylai_sri_tamil, decode_shree_tam_tamil, decode_suntommy_tamil, decode_tam_tamil,
    decode_tm_tt_tamil, decode_tscii_tamil, decode_vanavil_tamil, reorder_inai_tamil_sentinels,
    reorder_tamil_visual, ADHAWIN_CHAR_MAP, ADHAWIN_FONT_FAMILIES, ARIAL_UNICODE_TAMIL_GLYPH_MAP,
    BAMINI_CHAR_MAP, BAMINI_FONT_FAMILIES, EGRANTAMIL_GLYPH_NAME_MAP, INAI_BASE_CHAR_MAP,
    INAI_CID_CHAR_MAP, INAI_FONT_FAMILIES, INAI_WINANSI_CHAR_MAP, LATHA_GLYPH_NAME_MAP,
    LATHA_PDF_LIGATURE_MAP, MYLAI_SRI_CHAR_MAP, MYLAI_SRI_FONT_FAMILIES, NIRMALA_TAMIL_GLYPH_MAP,
    SHREE_TAM_CHAR_MAP, SHREE_TAM_FONT_FAMILIES, SUNTOMMY_CHAR_MAP, SUNTOMMY_FONT_FAMILIES,
    TAM_CHAR_MAP, TAM_FONT_FAMILIES, TM_TT_CHAR_MAP, TM_TT_FONT_FAMILIES, VANAVIL_CHAR_MAP,
    VANAVIL_FONT_FAMILIES,
};
pub use velthuis_dvng::{
    decode_velthuis_dvng_glyph_name, decode_velthuis_dvng_glyph_names, finalize_velthuis_dvng_text,
    VELTHUIS_DVNG_FONT_FAMILIES, VELTHUIS_DVNG_GLYPH_NAME_MAP,
};
pub use walkman_chanakya::{decode_walkman_chanakya, WALKMAN_CHANAKYA_FONT_FAMILIES};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_all_font_decoders() {
        assert_eq!(strip_subset_prefix("BCLJQA+Sanskrit2003"), "Sanskrit2003");
        assert_eq!(normalize_font_family("BCLJQW+Sanskrit2003,Bold"), "Sanskrit2003");

        let mut pua = HashMap::new();
        pua.insert('\u{e397}', "श्र".to_string());
        pua.insert('\u{e0aa}', "ञ्च".to_string());
        pua.insert('\u{e389}', "त्र".to_string());
        pua.insert('\u{e303}', SENTINEL_OT_REPH.to_string());
        pua.insert('\u{e302}', SENTINEL_OT_VATTU.to_string());
        assert_eq!(decode_devanagari_visual("\u{e397}ीपा\u{e0aa}रा\u{e389}े", Some(&pua)), "श्रीपाञ्चरात्रे");
        assert_eq!(decode_devanagari_visual("ट\u{e302}", Some(&pua)), "ट्र");

        assert_eq!(decode_tam_tamil("ÓýÛ¨Ã"), "முன்னுரை");
        assert_eq!(reorder_tamil_visual("ேதா"), "தோ");
        assert_eq!(decode_latha_glyph_name("uni0BB8_uni0BCD_uni0BB0_uni0BC0").as_deref(), Some("ஸ்ரீ"));
        assert_eq!(decode_anu_telugu("y˚<ës¡údü+Á>∑Vü≤eTT"), "వేదార్థసంగ్రహము");
        assert_eq!(decode_anu_telugu("l'"), "శ్రీః");
        assert_eq!(kru2uni("egkfuns'kky;"), "महानिदेशालय");
        assert_eq!(decode_dv_tt("|ÉºiÉÉ´ÉxÉÉ", false), "प्रस्तावना");
        assert_eq!(decode_sd_tt("ºÉ´ÉÇ¨Éƒó³ý¨ÉÉƒó²ªÉÆ", true), "सर्वमङ्गळमाङ्गळ्यं");
        assert_eq!(decode_shree_dev7("Jmoñdm{_-lrnwéfmoÎm_-J«ÝW_mbm`m§ MVwWª àgyZ§", false), "गोस्वामि-श्रीपुरुषोत्तम-ग्रन्थमालायां चतुर्थं प्रसूनं");
        assert_eq!(decode_aps_dv("~~ vecees jeIeJeeÙe ~~", false), "॥ नमो राघवाय ॥");
        assert_eq!(decode_walkman_chanakya("ph”ksa ”k:j", false), "चीज़ें ज़रूर");
        assert_eq!(decode_sanskrit99(". ïI>.", false, true), "॥ श्रीः॥");
        assert_eq!(decode_sanskrit99(". ïImte vk…¦-U;[ mha deizkay nm>.", true, true), "॥ श्रीमते वकुळभूषण महा देशिकाय नमः॥");
        assert_eq!(decode_chanakya("SﬂÃ—Á‚h— üÊË◊ÊŸÁ◊ÃªÈáÊ÷Í◊Ê ∑§L§áÊÿÊ", true), "स्वतःसिद्धः श्रीमानमितगुणभूमा करुणया");
        assert_eq!(decode_shusha("EaI: SlaoYayamakcaËvait- AstaokaQvair Aa~oyakulaitlak", false), "श्रीः श्लेषयमकचक्रवर्ति अस्तोकाध्वरि आत्रेयकुलतिलक");
        assert_eq!(decode_arial_unicode_devanagari("नमस्ते पᲱकालज्ञ पᲱकाल परायण"), "नमस्ते पञ्चकालज्ञ पञ्चकाल परायण");
        assert_eq!(decode_arial_unicode_tamil("சிறப்ᾗப்பாயிரம்"), "சிறப்புப்பாயிரம்");
        assert_eq!(decode_latha_pdf_tamil("சிறப்© பாயிரம்"), "சிறப்பு பாயிரம்");
        assert_eq!(decode_balaram_iast("Çré Kåñëa Viñëu"), "Śrī Kṛṣṇa Viṣṇu");
        assert_eq!(gaudiya_to_iast("Çréla Kåñëa paëòita"), "Śrīla Kṛṣṇa paṇḍita");
        assert_eq!(decode_transindic_combining("Rāmānujan¤ Vedārthasan≈graha"), "Rāmānujaṇ Vedārthasaṅgraha");
        assert_eq!(decode_latex_iast("M¯ım¯a ˙ms¯as¯utra .. Ks.etra"), "Mīmāṃsāsūtra 2.4.8 Kṣetra");
        assert_eq!(decode_urwpalladioskt("±×U 36,000 PA×I"), "ĪḌU 36,000 PAḌI");
        assert_eq!(
            decode_velthuis_dvng_glyph_names(&["e", "ka", "aamatra", "da", "sha", "omatra", "avagraha", "halfdha", "ya", "aamatra", "ya", "visarga"]),
            "एकादशोऽध्यायः"
        );
        assert_eq!(decode_inai_tamil("£b»bµ\u{0097}iß", false, true), "நாராயணனே");
        assert_eq!(decode_inai_tamil_runs(&[("e", true), ("©¼µ£", false), ("m", true), ("π", false)]), "பெரியநம்பி");
        assert_eq!(decode_mylai_sri_tamil("!mEt ramaNjay nm@"), "ஸ்ரீமதே ராமாநுஜாய நம:");
        // Tirukkural (Sivaya Subramuniyaswami) Mylai-Sri subset: `<`=ு, `P`=கூ, `V`=சூ, `{`=னு, `N`=நு, `Y`+மு/ரு/ளு=மூ/ரூ/ளூ.
        assert_eq!(decode_mylai_sri_tamil("kdv<qf vazftfT"), "கடவுள் வாழ்த்து");
        assert_eq!(decode_mylai_sri_tamil("'[f{mf"), "என்னும்");
        assert_eq!(decode_mylai_sri_tamil("p<bmf PbaAm"), "புறம் கூறாமை");
        assert_eq!(decode_mylai_sri_tamil("YM[fB"), "மூன்று");
        assert_eq!(decode_adhawin_tamil("ó¡\u{0304}½²!"), "அழகனே!");
        assert_eq!(decode_tm_tt_tamil("c B[YkRô¬u"), "ஸ்ரீ ஆளவந்தாரின்");
        assert_eq!(decode_bamini_tamil("fy;g ]_j;uk; MFk;.", false), "கல்ப ஸூத்ரம் ஆகும்.");
        assert_eq!(decode_bamini_tamil("bghUslf;fk;", true), "பொருளடக்கம்");
        assert_eq!(decode_vanavil_tamil("$kJgant kAhÉ¤th‹ Éšÿ® elhö®"), "ஸ்ரீமதுபயவே மஹாவித்வான் வில்லூர் நடாதூர்");
        assert_eq!(decode_suntommy_tamil("ðô¡èÀ‹ âOò ðKè£óƒèÀ‹"), "பலன்களும் எளிய பரிகாரங்களும்");
        assert_eq!(decode_shree_tam_tamil("ö£õ¸ÍhUP® Az¯õ¯® ‚ ƒ † ‡†ú"), "பொருளடக்கம் அத்யாயம் ஶீ ஶ் ஶ ஶிஶு");
        assert_eq!(reorder_tamil_visual("ெபாிதும்"), "பெரிதும்");
        assert_eq!(decode_shree_dev7("bÈz> JÉ>o BÝâboÄOm BÝâbwEÄOm èhñd mÖþø nT‹>Zo", false), "लड्डू गड्ढे इन्फ्लेञ्जा इन्फ्लुएञ्जा ह्रस्व ाद्गुह्य पढ़ने");
    }
}
