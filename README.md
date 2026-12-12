# sanscript.rust

Rust port of [indic-transliteration](https://github.com/indic-transliteration)'s
`sanscript` — the transliterator family also implemented as
[sanscript.js](https://github.com/indic-transliteration/sanscript.js) and in
Java/Scala. Byte-compatible with the Python `indic_transliteration` package
on the schemes it covers: **Harvard-Kyoto, Harvard-Kyoto-Dravidian
(short e/o distinguished, as used for Tamil), ISO 15919, IAST, Devanagari**.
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

- Schemes: Harvard-Kyoto, ISO 15919, IAST, Devanagari.
- Accented-vowel alternates (e.g. ISO `á` as a single codepoint) parse via
  the schemes' alternate tables where defined; full accent-combination
  handling is future work.
- Planned: SLP1, Velthuis, ITRANS, WX and further Indic scripts as targets,
  following the Python scheme definitions; `detect()` source-scheme
  detection like vidyut-lipi's.

## License

MIT (same as indic-transliteration).
