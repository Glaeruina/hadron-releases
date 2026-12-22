# File formats

What the ROM contains and which code reads it. Every reader was run on all the files of its kind in the US version.

## The cartridge (`hadron-rom`)

| Part | Notes |
|---|---|
| Header, file table, name table | 5,498 files, checked against ndstool |
| Overlays | pieces of code loaded on demand; battles live in overlay 2 |
| LZ10 | the usual DS compression, 4,081 files |
| NARC | archives of files, 1,242 of them |

## Standard DS formats (`hadron-formats`)

| Format | Contents |
|---|---|
| NSBMD | 3D models and their textures, 1,555 files |
| NSBCA | bone animations |
| NSBTA, NSBMA, NSBVA | animations of textures, materials and visibility |
| NCLR, NCGR, NSCR, NCER, NANR | 2D palettes, tiles, maps, sprites and their animations, 4,304 files |
| SDAT | the sound archive: sequences, banks, samples |
| VX | the movies |

## Formats of this game (`hadron-formats`)

| Format | Contents |
|---|---|
| `perform/*` | the statistics of each part, opponent and arena |
| GSEM | messages and dialogue |
| NSF0 | the scripts of the adventure, 2,262 of them |
| Save data | four blocks in two copies, each with a CRC-32 |
