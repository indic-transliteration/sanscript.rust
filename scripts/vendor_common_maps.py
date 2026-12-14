#!/usr/bin/env python3
"""Refresh the vendored common_maps TOML files in ./common_maps.

Copies brahmic/*.toml, roman/*.toml and
_devanagari_vowel_to_marks.toml from a common_maps checkout (the
Python package's data submodule by default) into this repo, and
rewrites common_maps/VENDORED.txt with the source commit.

Usage:
    python3 scripts/vendor_common_maps.py [--common-maps DIR]

DIR defaults to $COMMON_MAPS_DIR, then (relative to this repo):
    ../common_maps
    ../indic_transliteration_py/indic_transliteration/sanscript/schemes/data
    ../sanscript.js/node_modules/@indic-transliteration/common_maps
"""
import argparse
import os
import pathlib
import shutil
import subprocess


def find_common_maps(explicit):
    candidates = []
    if explicit:
        candidates.append(pathlib.Path(explicit))
    if os.environ.get('COMMON_MAPS_DIR'):
        candidates.append(pathlib.Path(os.environ['COMMON_MAPS_DIR']))
    repo = pathlib.Path(__file__).resolve().parent.parent
    candidates += [
        repo.parent / 'common_maps',
        repo.parent / 'indic_transliteration_py' / 'indic_transliteration'
        / 'sanscript' / 'schemes' / 'data',
        repo.parent / 'sanscript.js' / 'node_modules'
        / '@indic-transliteration' / 'common_maps',
    ]
    for cand in candidates:
        if (cand / 'brahmic').is_dir() and (cand / 'roman').is_dir():
            return cand
    raise SystemExit(
        'common_maps TOML directory not found; searched:\n'
        + '\n'.join(f'  {c}' for c in candidates)
        + '\nPass --common-maps DIR or set COMMON_MAPS_DIR.')


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('--common-maps', default=None)
    args = ap.parse_args()

    src = find_common_maps(args.common_maps)
    repo = pathlib.Path(__file__).resolve().parent.parent
    dest = repo / 'common_maps'
    for kind in ('brahmic', 'roman'):
        target = dest / kind
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(src / kind, target)
    shutil.copy2(src / '_devanagari_vowel_to_marks.toml',
                 dest / '_devanagari_vowel_to_marks.toml')
    ta_sa_src = src / 'ta_sa' / 'manual.tsv'
    if ta_sa_src.is_file():
        (dest / 'ta_sa').mkdir(parents=True, exist_ok=True)
        shutil.copy2(ta_sa_src, dest / 'ta_sa' / 'manual.tsv')

    try:
        commit = subprocess.run(
            ['git', '-C', str(src), 'rev-parse', 'HEAD'],
            capture_output=True, text=True, timeout=30)
        commit_s = (commit.stdout.strip() if commit.returncode == 0
                    else 'unknown')
    except Exception:
        commit_s = 'unknown'

    n_brahmic = len(list((dest / 'brahmic').glob('*.toml')))
    n_roman = len(list((dest / 'roman').glob('*.toml')))
    (dest / 'VENDORED.txt').write_text(
        'Vendored copy of the `common_maps` TOML scheme files (schemes/data in\n'
        'indic_transliteration_py, a git submodule of\n'
        'https://github.com/indic-transliteration/common_maps).\n\n'
        f'Vendored from: {src}\n'
        f'Upstream common_maps commit: {commit_s}\n'
        f'Files: brahmic/*.toml ({n_brahmic}), roman/*.toml ({n_roman}), '
        '_devanagari_vowel_to_marks.toml\n\n'
        'Refresh with: python3 scripts/vendor_common_maps.py\n'
        'Do not edit these files by hand; edit upstream common_maps and '
        're-vendor.\n'
        'build.rs reads this directory at compile time and generates the '
        'scheme\ntables; no generated tables are committed.\n',
        encoding='utf-8')
    print(f'vendored {n_brahmic + n_roman} schemes from {src} '
          f'(commit {commit_s}) into {dest}')


if __name__ == '__main__':
    main()
