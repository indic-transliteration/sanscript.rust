# sanscript.rust

Rust port of [indic-transliteration](https://github.com/indic-transliteration)'s
`sanscript` — the transliterator family also implemented as
[sanscript.js](https://github.com/indic-transliteration/sanscript.js) and in
Java/Scala. Byte-compatible with the Python `indic_transliteration` package
on the schemes it covers: **Harvard-Kyoto, Harvard-Kyoto-Dravidian
(short e/o distinguished, as used for Tamil), ISO 15919, IAST, Devanagari,
OPTITRANS, OPTITRANS-Dravidian**, plus the Devanagari scheme helpers, the
Vedic accent converters and scheme detection.
Verified byte-identical to Python sanscript on a 3,826-string corpus
(festival rule ids, `[names]` values, description backtick terms) in all
scheme directions.

```rust
use sanscript::{transliterate, Scheme};

let deva = transliterate("saMskRtam", Scheme::HarvardKyoto, Scheme::Devanagari);
assert_eq!(deva, "संस्कृतम्");

let iso = transliterate("संस्कृतम्", Scheme::Devanagari, Scheme::Iso15919);
assert_eq!(iso, "saṁskr̥tam");
```

## Design

Scheme tables (`src/tables.rs`) are generated from the Python package's
`SCHEMES` definitions by `scripts/generate_tables.py`, mapping each scheme's
tokens to canonical Devanagari characters. Transliteration parses the source
into canonical tokens (consonant / vowel / vowel-mark / yogavāha / symbol /
accent), then emits them in the target scheme — the same two-phase design as
Python sanscript, including its quirks:

- naive per-vowel handling of English fragment strings
  (`SpecialPuja` → `ष्पेचिअल्Pउज`, matching Python exactly),
- passthrough of characters that are not scheme tokens,
- precomposed nukta consonants (फ़, ज़, क़, …) in Devanagari output, with
  decomposed nukta sequences in Devanagari *input* merged on parse.

Regenerating the tables:

```sh
python3 scripts/generate_tables.py   # needs indic_transliteration on sys.path
```

## Coverage / roadmap

- Schemes: Harvard-Kyoto, Harvard-Kyoto-Dravidian, ISO 15919, IAST,
  Devanagari, OPTITRANS, OPTITRANS-Dravidian.
- Devanagari scheme helpers (`sanscript::brahmic`): `split_vyanjanas_and_svaras`,
  `join_strings`, `get_adjacent_syllable_index`, `get_consonant_letters`,
  `join_post_viraama`, `do_vyanjana_svara_join`, `get_numerals`,
  `apply_roman_numerals`, `remove_svaras`, `remove_punctuation`,
  `remove_numerals`, `dot_for_numeric_ids`, `fix_lazy_visarga`,
  `fix_lazy_anusvaara` / `fix_lazy_anusvaara_except_padaantas` /
  `force_lazy_anusvaara` (plus `*_for_scheme` variants that transliterate
  via Devanagari like the Python base `Scheme`), `replace_terminal_anusvaara`,
  `get_letters`. Only the Devanagari scheme has tables here; other Brahmic
  scripts are not ported.
- Vedic accents (`sanscript::accent`): `to_us_accents` /
  `add_dependent_accents` (with `UsAccentParams` / `DependentAccentParams`
  mirroring the Python kwargs, incl. kampa/pluta decoding and the
  pre-avagraha abhinihita-svarita passes), `add_accent_to_previous_syllable`,
  `add_accent_to_end`, `set_diirgha_svaritas`, `to_shatapatha_svara`,
  `strip_accents`, `detect_fake_us_accents`, `fix_kathaka_notation`,
  `from_us_to_kathaka_notation` — Devanagari only.
- Detection (`sanscript::detect`): `detect(text) -> DetectedScheme`
  (all Python `detect.py` outputs, `.as_str()` giving the Python id) and
  `likely_dravidian(script_id)`.
- Accented-vowel alternates (e.g. ISO `á` as a single codepoint) parse via
  the schemes' alternate tables where defined; full accent-combination
  handling is future work.
- Planned: SLP1, Velthuis, ITRANS, WX and further Indic scripts as targets,
  following the Python scheme definitions.
- No external dependencies: regex needs are served by a small built-in
  engine (`src/regexmini.rs`) covering the pattern subset the Python code
  uses here; patterns outside that subset (conditionals, `\N{...}`) error
  (panic at the public API, like Python's `regex.error`).

## License

MIT (same as indic-transliteration).
