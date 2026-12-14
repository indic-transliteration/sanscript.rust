# font_converter

Legacy Indic and Indological font converters (Devanagari, Tamil, Telugu,
IAST/LaTeX, OpenType visual reordering) in Rust, data-driven from TOML
tables (`data/*.toml`) compiled at build time via `build.rs`.

Covers: `aps_dv`, `chanakya`, `dv_tt` / `sd_tt` / `deva_supplemental`,
`iast_legacy` (`balaram`, `transindic`, `indologist`, `urwpalladioskt`,
`latex_iast`, `gaudiya`), `krutidev`, `sanskrit99` / `sanskrit98`,
`shree_dev7`, `shusha`, `velthuis_dvng`, `walkman_chanakya`,
`anu_telugu`, `tamil` (`tam`/`tscii`, `inai`, `mylai_sri`, `adhawin`,
`tm_tt`, `bamini`, `vanavil`, `suntommy`, `egrantamil`, `latha`, `nirmala`,
`arial_unicode_tamil`), and `opentype_devanagari` visual reordering /
`arial_unicode_devanagari`.
