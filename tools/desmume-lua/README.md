# Lua scripts for DeSmuME

Our observation scripts for DeSmuME (Windows, 0.9.13 x64). They read the game's memory while it runs; they contain no game data.

## Requirements

- DeSmuME 0.9.13 x64 does not ship Lua: you need a **64-bit `lua51.dll`** next to `DeSmuME_0.9.13_x64.exe`. Source used (2026-11-14): LuaBinaries 5.1.5, `lua-5.1.5_Win64_dll17_lib.zip` (SourceForge, MD5 `f14c87e61c4fc5c1b547f5d2ba266851`). The package contains `lua5.1.dll`: rename it to `lua51.dll`.
- This version of DeSmuME has **no** GDB stub (`--arm9gdb` is unknown, the emulator exits with code 1). For breakpoints driven by a program, use the melonDS GDB stub instead.

## Usage

*Tools → Lua Scripting → New Lua Script Window… → Browse* → the script → *Run*.
The logs are written to `traces/` (ignored by git).

| Script | Role | Experiment |
|---|---|---|
| [fx_trace.lua](fx_trace.lua) | records the real inputs and outputs of the arithmetic functions (`FX_Div`, `FX_Sqrt`, `VEC_*`) → `traces/fx_trace.log` | EXP-010 |
| [rng_trace.lua](rng_trace.lua) | logs every seed, every draw (`max`, state before and after, result, caller) and every read of the hand-written generator's state; counts the calls to the two other generators → `traces/rng_trace.log` | EXP-015 |
| [input_probe.lua](input_probe.lua) | presses a button itself (`TAP_BUTTON`, DeSmuME's name, case included; checks each press) for 1 or 2 frames, and logs every frame (keys, `KEYINPUT`, the Robo's state and height), every step and every read of the controller by the battle → `traces/input_probe_<bouton>.log` | EXP-016 |

`memory.registerexec`, `memory.registerwrite`, `memory.getregister("r0")`, `memory.readbyte/readword/readdword`, `memory.writeword`, `gui.text` and `emu.framecount` work in this version.
