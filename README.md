# Hadron

**A native reimplementation of *Custom Robo Arena* (Nintendo DS, Noise / Nintendo, 2006) in Rust.**

Hadron runs the whole game on PC, with no emulator, by reading the data of your own copy of the cartridge. Its behavior is rebuilt from a study of the original game, then checked against it step by step until the two match.

The entire game is playable, from the boot logos to the post-game: combat, the 23-day story, the 181 maps of the adventure, the Garage, every side mode and the ending. I played the whole story myself, from day 1 to the post-game.

*Custom Robo Arena* is a game I hold dear, and I really wanted to make this project happen. I used AI to help me along the way.

![A battle from the title screen demo: the two DS screens, then the same moment in 16:9](docs/images/widescreen.webp)

## Found a bug?

I may have missed glitches or bugs. If you see one, please [open an issue](https://github.com/Glaeruina/hadron-releases/issues) and tell me:

- where it happens (the screen, the map, the arena);
- what you were doing just before;
- a screenshot, if you can.

I am happy to fix them.

## You bring the game

This repository contains **no data from the game**: no ROM, no extracted file, no disassembled or decompiled code. Hadron reads everything at launch from the ROM you dumped from your own cartridge, which is never modified or sent anywhere. The few screenshots on this page are the only pictures of the game here.

| Version | Needed for | SHA-1 |
|---|---|---|
| **USA** (required) | the game, in English | `E031BD8819E646354468DA1D778FAC3E335E3D04` |
| Europe (optional) | French, German, Spanish and Italian text | checked by the launcher |

## What works

### The whole game

- Boot sequence, opening movie (the game's VX video codec, decoded in Rust), title screen and demos.
- The adventure: all 181 maps, characters and doors, the game's script language, the full story, cutscenes, shops and rewards.
- The Garage: parts, *Random Select*, *Test Fire*, *Polish Robo*, dioramas and poses, saved Robo sets.
- Every offline side mode: missions, the cleaning contest, arcade courses, survival, free battles, rival battles and the post-game.
- Saves in the game's own format.

### Combat

- The full simulation: movement, jumps and air dashes, guns, bombs, pods, charge attacks, knockdowns, Soulboost, the launch from the cube, handicaps.
- All 274 parts and all 46 arenas, with their moving floors, ice, conveyor belts, lava and breakable crates.
- The original opponent AI: waypoints, threat checks, maneuvers and weapon choices.

### The console's hardware, in software

- **3D:** a rasterizer that follows the DS rendering rules, compared pixel by pixel with captures.
- **2D:** both 2D engines (backgrounds, sprites, windows, blending, brightness).
- **Sound:** the sound driver and the sound chip, playing the original sequences and instruments.

### Optional PC features

All of them are off by default: the first launch shows the game as on the DS, with its two screens. What you change in the settings is then kept.

**16:9 on the adventure map**: more of the town on each side, and the information of the bottom screen in one line.

![The adventure map on the DS, then in 16:9](docs/images/map.webp)

**16:9 in the Garage**: the Robo in the middle, its parts around it.

![The Garage on the DS, then in 16:9](docs/images/garage.webp)

And also:

- 16:9 for the shops, the menus and the movies too, each screen being optional.
- 3D at up to six times the DS resolution, antialiasing, smoother textures, more detailed Robos, higher frame rates.
- Five languages, three save slots, autosave, fast forward, *Skip intro* and *Quick start*.
- Keyboard and gamepad remapping, rumble, a stylus on the mouse or the right stick.
- Smoother sound, separate music and effects volumes.
- A world map of the adventure.

**An in-game settings menu** (F1), drawn with the game's own font and frames:

![The settings menu, page by page](docs/images/settings.webp)

## What may come next

I may add more features if time allows. The online and wireless features have not been worked on: they were not the goal of this project. I may do them one day, if I have the time and the motivation, as I am also working on other projects.

## Getting started

### Build and play

You need Windows 10 or 11, a graphics card that supports Direct3D 12 or Vulkan (most cards from 2012 on, such as GeForce 600, Radeon HD 7000, Intel HD 4000 and later, should work), the stable [Rust toolchain](https://rustup.rs) and your ROM.

```bash
git clone https://github.com/Glaeruina/hadron-releases.git hadron
cd hadron
cargo run --release -p hadron-client -- --game --slots save "path/to/your/rom.nds"
```

The first build takes a few minutes. `--slots save` keeps three saves, `save1.sav` to `save3.sav`, chosen at launch; a missing file is a new game.

### The launcher

A separate launcher finds and checks your ROM, installs the game, applies signed updates and starts it. It contains nothing from the game.

![The launcher, ready to play](docs/images/launcher.webp)

### Default controls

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

More in [Playing](docs/en/playing.md).

## Platform support

| System | Game | Launcher |
|---|---|---|
| **Windows 10 / 11** (64-bit) | supported, the only system it is built and tested on | supported |
| Linux, macOS | never built or tested; the libraries it uses support both systems | Windows only |

No Linux or macOS version is planned for now.

## How it was made

1. **Read.** The game's code was traced in [Ghidra](https://github.com/NationalSecurityAgency/ghidra) and in a disassembly annotated with my own names. What it does was written down in plain language, and the Rust was written from that description.
2. **Probe.** Scripts ran the original game in an emulator and recorded its live state: positions, random numbers, sound requests, memory, pictures.
3. **Replay.** Hadron receives the same inputs and must reach the same state at every step.
4. **Judge.** About 1,500 automated tests keep it that way, down to the bit or the pixel where a recording exists. Known differences are written down with their cause.

It is neither a decompilation nor a recompilation: no original code is included or translated automatically.

More about the method in [How it was made](docs/en/how-it-was-made.md).

## Architecture

The simulation knows nothing about windows, graphics or sound devices: it takes inputs and produces a state, step by step, like the console.

| Crate | Role |
|---|---|
| `hadron-rom` | the cartridge: header, file system, overlays, compression |
| `hadron-formats` | the game's file formats: models, animations, textures, 2D graphics, sound, scripts, messages, part data |
| `hadron-assets` | turns ROM data into ready-to-use assets, with no graphics dependency |
| `hadron-fx` | fixed-point arithmetic, trigonometry and lighting |
| `hadron-sim` | the deterministic simulation: combat, AI, adventure, menus |
| `hadron-raster` | the DS 3D chip and 2D engines in software |
| `hadron-audio` | the DS sound driver and sound chip in software |
| `hadron-client` | the window, input, audio output and every screen of the game |
| `hadron-launcher` | installs the game from the player's ROM, updates it, starts it |
| `hadron-difftest` | replays emulator recordings in the simulation and reports the first difference |
| `hadron-cli` | inspection tools: ROM listing, format dumps, model export, music rendering |

## Documentation

| In English | Contents |
|---|---|
| [Playing](docs/en/playing.md) | installing, controls, settings, saves, command line |
| [How it was made](docs/en/how-it-was-made.md) | the method, step by step |
| [Architecture](docs/en/architecture.md) | the crates, one frame from input to picture, the design decisions |
| [File formats](docs/en/formats.md) | what is inside the ROM and which code reads it |
| [Fidelity](docs/en/fidelity.md) | how close each part is to the original, and the known differences |

The code comments are in French.

## Third-party software

Hadron stands on the work of others.

**Studying the game**

| Tool | Used for |
|---|---|
| [Ghidra](https://github.com/NationalSecurityAgency/ghidra) (NSA) | reading the game's code |
| [dsd](https://github.com/AetiasHax/ds-decomp) and [ds-rom](https://github.com/AetiasHax/ds-rom) (AetiasHax) | splitting the ROM and disassembling it |
| [BizHawk](https://github.com/TASEmulators/BizHawk) (TASEmulators) | running the probes and recording the original game |
| [melonDS](https://github.com/melonDS-emu/melonDS) (melonDS team) | BizHawk's DS core, and the reference for the 3D and sound chips of Hadron |
| [DeSmuME](https://github.com/TASEmulators/desmume) (DeSmuME team) | the first memory probes |
| [GBATEK](https://problemkaputt.de/gbatek.htm) (Martin Korth) | the reference on the DS hardware |
| [apicula](https://github.com/scurest/apicula) (scurest) | checking the model and animation readers |
| [Tinke](https://github.com/pleonex/tinke) (pleonex) | a first look at the graphics and sound files |
| [ndstool](https://github.com/devkitPro/ndstool) (devkitPro) | checking the ROM reader |
| [ImHex](https://github.com/WerWolv/ImHex) (WerWolv) | reading binary files by hand |
| [Tracy](https://github.com/wolfpld/tracy) (Bartosz Taudul) | measuring performance |

**Inside the program**

[wgpu](https://github.com/gfx-rs/wgpu) (graphics), [winit](https://github.com/rust-windowing/winit) (window), [cpal](https://github.com/RustAudio/cpal) (sound output), [gilrs](https://gitlab.com/gilrs-project/gilrs) (gamepads), [egui](https://github.com/emilk/egui) (launcher), [binrw](https://github.com/jam1garner/binrw) (binary formats) and the [Barlow](https://github.com/jpt/barlow) font. The complete list, with every license, is in [licences.txt](crates/hadron-launcher/assets/licences.txt), which also comes with the program.

## License

Hadron is free software under the [GNU General Public License](LICENSE), version 3 or (at your option) any later version.

- The software rasterizer (`hadron-raster`) and the sound chip mixer (`hadron_audio::chip`) are derived from [melonDS](https://github.com/melonDS-emu/melonDS) (GPL v3 or later), rewritten in Rust.
- `crates/hadron-audio/tests/blip.rs`, used by the tests only, is adapted from `blip_buf` 1.1.0 by Shay Green (LGPL 2.1 or later).
- The Barlow fonts are under the [SIL Open Font License](crates/hadron-launcher/assets/OFL.txt).

The license covers the code and documentation of Hadron, not the game. *Custom Robo* is a trademark of Nintendo. Hadron is a non-commercial fan project, not affiliated with, endorsed or sponsored by Nintendo or Noise.
