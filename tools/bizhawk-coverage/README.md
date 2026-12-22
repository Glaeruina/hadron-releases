# The coverage map: an external tool for BizHawk (EXP-055)

Picture a highlighter laid over the game's code. During a scene, every instruction the ARM9 runs ticks a box. At the end, we know which functions the scene used. That gives the list of code to read for each phase of the plan.

Why a C# tool: a Lua hook per function costs one comparison per hook on every instruction (1,000 hooks: 1 frame per second), and a Lua hook on every instruction calls Lua a million times per frame (EXP-055). Here there is a single hook, in C#: **70 to 90 frames per second**, faster than the game.

## Build (≈ 3 s, redo when `CoverageTool.cs` changes)

```bash
dotnet build tools/bizhawk-coverage -c Release
```

Target: .NET Framework 4.8, like BizHawk 2.11.1 (Windows reference assemblies, nothing to download); references are taken from `C:\Emulators\BizHawk`. The DLL is copied to `C:\Emulators\BizHawk\ExternalTools\HadronCoverage.dll`. `bin/` and `obj/` are ignored by git. Close BizHawk during the build (otherwise the DLL is locked).

No confirmation window: BizHawk loads an external tool without asking only if the SHA-512 fingerprint of its DLL is in `config.ini` (`TrustedExtTools`), and every rebuild changes it. [trust.py](trust.py), called at the end of the build, writes the new fingerprint there (only the tool's line changes, the rest of the file is kept byte for byte; tested on a copy with a wrong fingerprint).

## Record a scene

**By playing** (the developer): one session per scene; you play normally, then close BizHawk.

```powershell
powershell -ExecutionPolicy Bypass -File tools\bizhawk-coverage\play.ps1 aventure_ville
powershell -ExecutionPolicy Bypass -File tools\bizhawk-coverage\play.ps1 combat_vrai C:\Emulators\BizHawk\NDS\State\vrai-combat-depart.State
```

Without a savestate, the scene starts from power-on. A savestate loaded during the session (F1…) discards what came before it (the boot); later ones add up.

**By script** (the assistant): [coverage.lua](../bizhawk-lua/coverage.lua) plays N frames, with an optional key file (`image;touches`).

```bash
HADRON_FRAMES=1500 HADRON_KEYS="C:/hadron/traces/coverage/arena_test.keys" \
  HADRON_COVERAGE="C:/hadron/traces/coverage/arena_test" \
  "C:/Emulators/BizHawk/EmuHawk.exe" "--open-ext-tool-dll=HadronCoverage.dll" \
  "--load-state=C:/Emulators/BizHawk/NDS/State/combat-depart.State" \
  "--lua=C:/hadron/tools/bizhawk-lua/coverage.lua" "C:/hadron/rom/cra-usa.nds"
```

`HADRON_PROFILE=freHFA` (optional) gives the opponent another AI profile, swapped in memory on entry to `AiBrainsCreate` (EXP-059).

The starting savestate is given to BizHawk (`--load-state`), not to the script: loaded by Lua after startup, it would leave the boot addresses ticked (EXP-055).

## Process the log

```bash
python -I tools/disasm/coverage.py aventure_ville traces/coverage/aventure_ville.log   # → tools/disasm/coverage.csv
python -I tools/disasm/hints.py && python -I tools/disasm/annotate.py extracted/disasm extracted/disasm/annotated   # scenes in the hints
```

[coverage.py](../disasm/coverage.py) files each address under its function (dsd disassembly), recognizes the overlay in place by its fingerprint, replaces the scene in [coverage.csv](../disasm/coverage.csv) (`module;adresse;scènes`, versioned: our measurements) and prints the summary per module. Control: the function that reads the controller (`0x0203EA48`, once per frame) must be in every scene.

## The log (`traces/coverage/<scène>.log`)

- `S;image`: a savestate was loaded along the way (everything is unticked; that frame is incomplete);
- `F;image;octets place A;octets place B`: 32 bytes at `0x020E2750` and `0x02118030`, after each overlay change;
- `O;image;load|unload;r0;r1`: a call to `FS_LoadOverlay` or `FS_UnloadOverlay` (r1 = the overlay number on load);
- `H;image;adresse`: the first execution of an address (since the last overlay change for the overlay area).

Limits: ARM9 only (the ARM7, the sound, is not recorded); an overlay the scene does not call through `FS_LoadOverlay` is recognized only by its fingerprint.
