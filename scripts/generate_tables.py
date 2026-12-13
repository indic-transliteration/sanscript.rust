"""Generate src/tables.rs for sanscript.rust from indic_transliteration SCHEMES."""
import pathlib
from indic_transliteration.sanscript import SCHEMES

OUT = pathlib.Path(__file__).resolve().parent.parent / 'src' / 'tables.rs'

def rs(s):
    return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'

def table(name, items, indent='        '):
    lines = [f"    ({rs(k)}, {rs(v)})," for k, v in items]
    return f"pub const {name}: &[(&str, &str)] = &[\n" + "\n".join(lines) + "\n];\n"

header = '''//! Scheme tables generated from indic_transliteration's
//! sanscript SCHEMES (hk / iso / iast / devanagari / optitrans): each entry maps
//! a canonical Devanagari character to the scheme's token for it.
//! Regenerate with the generator script in the repo root
//! (scripts/generate_tables.py) against a pinned
//! indic_transliteration release.

'''

parts = [header]
for scheme in ['hk', 'hk_dravidian', 'iso', 'iast', 'devanagari', 'optitrans', 'optitrans_dravidian']:
    sch = SCHEMES[scheme]
    up = {'hk_dravidian': 'HKD'}.get(scheme, scheme.upper())
    parts.append(f"// ---- {scheme} ----\n")
    parts.append(table(f"{up}_CONSONANTS", sorted(sch['consonants'].items())))
    parts.append(table(f"{up}_EXTRA_CONSONANTS", sorted(sch.get('extra_consonants', {}).items())))
    parts.append(table(f"{up}_VOWELS", sorted(sch['vowels'].items())))
    parts.append(table(f"{up}_VOWEL_MARKS", sorted(sch['vowel_marks'].items())))
    parts.append(table(f"{up}_YOGAVAAHAS", sorted(sch.get('yogavaahas', {}).items())))
    parts.append(table(f"{up}_SYMBOLS", sorted(sch.get('symbols', {}).items())))
    if sch.get('accents'):
        parts.append(table(f"{up}_ACCENTS", sorted(sch['accents'].items())))
    # virama token (usually "" for roman schemes, the virama char itself for devanagari)
    vir = list(sch.get('virama', {'\u094d': ''}).values())[0]
    parts.append(f'pub const {up}_VIRAMA: &str = {rs(vir)};\n')
    if sch.get('shortcuts'):
        parts.append(table(f"{up}_SHORTCUTS", sorted(sch['shortcuts'].items())))

# Cross-scheme canonical helpers: vowel (independent dev char) -> its
# dependent sign (mark) char. Derived via a roman scheme (hk), where
# vowels and vowel_marks share token strings (आ/A and ा/A). The
# inherent vowel अ has no mark and is absent (by construction: no
# mark carries the token "a").
hk = SCHEMES['hk']
mark_by_token = {tok: mark for mark, tok in hk['vowel_marks'].items()}
inv = []
for vow_dev, tok in sorted({**hk['vowels'], **hk.get('extra_vowels', {})}.items()):
    if tok in mark_by_token:
        inv.append((vow_dev, mark_by_token[tok]))
# ऍ/ऑ have no HK tokens; include their marks explicitly (used by
# brahmic join_strings and by dependent-sign emission).
for pair in [('ऍ', 'ॅ'), ('ऑ', 'ॉ')]:
    if pair not in inv:
        inv.append(pair)
parts.append("// ---- canonical helpers ----\n")
parts.append(table("VOWEL_TO_MARK_DEV", inv))

# Nukta composition: base consonant char -> precomposed char (for
# Devanagari-source parsing and Devanagari-target emission parity
# with sanscript, whose DEVA output is precomposed).
nukta = {'क': 'क़', 'ख': 'ख़', 'ग': 'ग़', 'ज': 'ज़', 'ड': 'ड़', 'ढ': 'ढ़', 'फ': 'फ़', 'य': 'य़'}
parts.append(table("NUKTA_COMPOSE", sorted(nukta.items())))

# Parser alternates for roman schemes: canonical token -> alternates,
# emitted as (alternate, canonical) pairs for the tokenizer.
for scheme in ['hk', 'hk_dravidian', 'iso', 'iast', 'optitrans', 'optitrans_dravidian']:
    sch = SCHEMES[scheme]
    alt = sch.get('alternates', {})
    pairs = []
    for canon, alts in sorted(alt.items()):
        for a in alts:
            pairs.append((a, canon))
    if pairs:
        parts.append(f"// ---- {scheme} parser alternates (alternate -> canonical) ----\n")
        up = {'hk_dravidian': 'HKD'}.get(scheme, scheme.upper())
        parts.append(table(f"{up}_ALTERNATES", pairs))

OUT.write_text("\n".join(parts), encoding='utf-8')
print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")
