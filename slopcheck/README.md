# slopcheck

`slopcheck` flags configured writing patterns mechanically. The POS additions
are in [`rules/rules-pos.toml`](rules/rules-pos.toml), separate from the wiki
owned [`rules/rules.toml`](rules/rules.toml).

When the built-in default rules path is selected, slopcheck also loads an
optional sibling named `rules-pos.toml`. An explicit `--rules` path is used
exactly as supplied; selecting `rules/rules-pos.toml` directly runs the two
POS-assisted rules without the legacy set.

POS tagging uses the embedded averaged-perceptron model in
`vendor/ewt-tagger/model.bin`. It is trained from the XPOS/PTB column of
[UD English-EWT](https://github.com/UniversalDependencies/UD_English-EWT) by
the stdlib-only `training/train_tagger.py` script:

```sh
python3 training/train_tagger.py
```

The downloaded corpus lives under `training/ud-english-ewt/` and is ignored by
git. The model is a little-endian binary: a magic header, a UTF-8 PTB tag
table, then sorted FNV-1a feature-hash records containing sparse `(tag id,
f32 weight)` pairs. Rust embeds and decodes it directly, so no runtime model
crate or Python package is required. The corpus annotations are licensed
CC BY-SA 4.0; see the upstream corpus README for the underlying-text notices.
