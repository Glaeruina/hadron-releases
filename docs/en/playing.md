# Playing

## What you need

- Windows 10 or 11 (64-bit) and a graphics card that supports Direct3D 12 or Vulkan (most cards from 2012 on, such as GeForce 600, Radeon HD 7000, Intel HD 4000 and later, should work).
- A ROM dumped from your own **US** cartridge, SHA-1 `E031BD8819E646354468DA1D778FAC3E335E3D04`.
- Optional: a ROM dumped from your own **European** cartridge, for the French, German, Spanish and Italian text. Name it `cra-europe.nds` and put it next to the US one, or give its path as `europe_rom` in `reglages.toml`.

Hadron does not provide ROMs and will not help you find one.

## Starting the game

From the source, at the root of the repository:

```bash
cargo run --release -p hadron-client -- --game --slots save "path/to/your/rom.nds"
```

| Option | Effect |
|---|---|
| `--game` | the complete game, from the boot logos |
| `--slots <name>` | three saves, `<name>1.sav` to `<name>3.sav`, chosen at launch |
| `--slot <1 to 3>` | with `--slots`, opens that save directly |
| `--save <file>` | a single save file |
| `--no-title` | straight to the adventure map |

Saves are in the game's own format (64 KB). Keep a copy before you try anything with a save you care about.

## Controls

| DS | Keyboard | Gamepad |
|---|---|---|
| D-pad | W A S D (Z Q S D on AZERTY) | D-pad |
| A / B / X / Y | Space / J / K / U | A / B / X / Y |
| L / R | Q / E (A / E on AZERTY) | LB / RB |
| Start / Select | Enter / Tab | Menu / View |
| Touch screen | mouse, or T | right stick and RT |

| PC | Keyboard | Gamepad |
|---|---|---|
| Settings menu | F1 | Start |
| Fast forward, on and off | F5 | LT |
| Bottom screen enlarged, while held | Left Shift | L3 |
| Next screen layout | F4 | |
| Fullscreen | F11 | |

Everything can be remapped in the settings, tabs *Keys* and *Pad*.

## Settings

With every option at its default, the game looks and plays like the DS version. The choices are kept in `reglages.toml`, next to the program.

| Tab | Contents |
|---|---|
| **Game** | language, fast forward speed, autosave, *Skip intro*, *Quick start*, rumble, stylus speed |
| **Video** | window or fullscreen, 3D resolution (DS to x6), antialiasing, camera distance, smooth textures, detailed Robos, frame rate |
| **16:9** | widescreen, then screen by screen: adventure map, battles, shops, movies, menus |
| **HUD** | the 16:9 battle HUD (four layouts), what the adventure map shows |
| **Audio** | volumes of the music and the effects, smoother sound, output device |
| **Keys**, **Pad** | remapping |

Two options of the *Game* tab work together:

- **Quick start** skips the choice between the three saves and opens the latest one;
- **Skip intro** skips the logos, the opening movie and the title screen, straight to the main menu.

## Inspecting your ROM

`hadron-cli` reads the ROM without starting the game:

```bash
cargo run -p hadron-cli -- info your.nds       # header and identity
cargo run -p hadron-cli -- ls your.nds         # the file system
cargo run -p hadron-cli -- formats your.nds    # the formats found
cargo run -p hadron-cli -- maps your.nds       # the 181 maps
cargo run -p hadron-cli -- music your.nds 52 --wav out/title.wav
cargo run -p hadron-cli -- --help                     # everything else
```

What it exports comes from the game: keep it for yourself. The folders it is meant to go to (`out/`, `extracted/`) are ignored by git.

## Tests

```bash
cargo test --workspace                          # the fast tests
cargo test --workspace -- --include-ignored     # all of them, several minutes
```

Tests that need the ROM or a recording of the original game are skipped when it is missing. The recordings hold the game's memory and pictures, so they are not published.
