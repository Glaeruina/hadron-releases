# Comparing the USA and Europe ROMs (EXP-076)

The scripts of experiment EXP-076. They read two extracted trees (never versioned):

```bash
cargo run -p hadron-cli -- extract rom/cra-europe.nds rom/extracted-eu   # rom/extracted: the USA ROM, already extracted
python -I tools/europe/cmp_roms.py rom/extracted rom/extracted-eu       # 1. the tree: identical, different, suffixes per file
python -I tools/europe/cmp_msg.py rom/extracted rom/extracted-eu        # 2. the messages of msg/*.cbmg, language by language
python -I tools/europe/align.py rom/extracted rom/extracted-eu msg_system ""   # 2. where the inserted messages are (USA → Europe)
python -I tools/europe/cmp_mlz.py rom/extracted rom/extracted-eu        # 3. the script messages (.mlz)
python -I tools/europe/font_codes.py rom/extracted rom/extracted-eu     # 4. the characters of the fonts and those of the texts
python -I tools/europe/glyph_diff.py rom/extracted rom/extracted-eu     # 4. the glyphs that differ
python -I tools/europe/narc_cmp.py rom/extracted rom/extracted-eu       # 5. the structure of the localized image packs
```

`cmp_msg_lib.py` (reading the messages) and `cmp_mlz.py` (LZ10 decompression) are used by the others.
