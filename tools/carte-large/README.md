# The widescreen map (EXP-078)

What the adventure map shows outside the bounds of its camera, in widescreen (13.5), for maps narrower than the 342-pixel frame. The files produced come from the ROM: `out/` (never versioned).

```bash
mkdir -p out/exp078
cargo run -q -p hadron-cli -- ls rom/cra-usa.nds | grep -o " smap/[^ ]*\.lz$" | sed 's# smap/##;s#\.lz$##' | sort -u > out/exp078/names.txt
HADRON_MAP_NAMES="$(cygpath -aw out/exp078/names.txt)" cargo test -q -p hadron-client --bin hadron-client exp078_map_bounds -- --ignored --nocapture 2>&1 | grep "^B " > out/exp078/bounds.txt
awk '$5-$3<342 {print $2}' out/exp078/bounds.txt | while read name; do cargo run -q -p hadron-cli -- bg2d rom/cra-usa.nds "smap/$name.lz" --png "out/exp078/$name" >/dev/null; done
python -I tools/carte-large/margins.py out/exp078
```

One line per narrow map: its width, the number of ground colors in the added bands, the dominant color and its share, the opaque pixels of what passes in front of the characters (`high`).
