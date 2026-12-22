# Architecture

## Layers

```
hadron-launcher     hadron-client      hadron-cli       programs
                         |
        hadron-raster  hadron-audio                     the console's chips, in software
                         |
                    hadron-assets                       ROM data made ready to use
                         |
          hadron-sim          hadron-formats            the rules   |   the file formats
              |                     |
          hadron-fx            hadron-rom               arithmetic  |   the cartridge
```

`hadron-sim` depends on no graphics, sound, window or file: only on numbers. That is what makes it possible to replay a recording and compare every step. `hadron-difftest` does exactly that.

## One step, from the button to the picture

1. `hadron-client` reads the keyboard, the gamepad and the mouse, and turns them into DS buttons and a stylus position.
2. `hadron-sim` advances by one step. The game runs one step every two DS frames in battle, about 30 per second. The step returns the new state and a list of sound requests.
3. The client builds the same lists of polygons and sprites the DS would receive.
4. `hadron-raster` draws both screens in software, pixel by pixel. With a higher resolution chosen in the settings, the graphics card draws the 3D again, finer, from the same list, and the 2D is laid around it.
5. `hadron-audio` plays the sound requests: the sequencer reads the score, the chip mixes sixteen voices, and the result is resampled for the sound card.

The game runs on its own thread, so a slow window never slows the simulation down.

## Decisions worth knowing

| Decision | Why |
|---|---|
| Simulation strictly apart from rendering (ADR-0001) | it can be tested against recordings without a window |
| No entity-component system in the simulation (ADR-0002) | the original updates its objects in a fixed order, which matters |
| Fixed-point arithmetic, as on the DS (ADR-0009, ADR-0010) | same rounding, same results; floats only where the game uses them |
| A small engine on `winit` and `wgpu` (ADR-0007) | the needs are narrow, and the DS picture is drawn by Hadron's own rasterizer |
| Assets decoded from the ROM at launch, nothing written to disk (ADR-0008) | no copy of the game's data is ever made |
| A software rasterizer and a software sound chip (ADR-0012, ADR-0013) | the only way to compare pixels and samples |
| PC features as options of one program, off by default (ADR-0015) | the faithful game stays the reference |
| Code under GPL v3 (ADR-0018) | parts are derived from melonDS |

`unsafe` code is forbidden in the whole workspace.

## Conventions

Identifiers are in English, comments in French. The status tags in the comments mean: `[DS]` the console in general, `[CRA]` this game, `[SOURCE]` from a reference, `[CONFIRMÉ EXP-nnn]` proved by a recorded experiment, `[code lu]` read in the game's code, `[HYPOTHÈSE]` and `[INCONNU]` what they say.
