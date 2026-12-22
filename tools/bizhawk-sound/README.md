# The sound hooks: an external tool for BizHawk (EXP-057, stage 4)

Picture the three microphones of the sound (the game, NitroSystem, the ARM7 driver) placed directly inside BizHawk, in C#. The movie's Lua script now only loads the savestate and presses the keys.

The tool writes **the same lines** as [sound_hooks.lua](../bizhawk-lua/sound_hooks.lua) (`s…`), [nns_hooks.lua](../bizhawk-lua/nns_hooks.lua) (`n…`) and [driver_hooks.lua](../bizhawk-lua/driver_hooks.lua) (`a…`), in the same order, but in its own log (the Lua movie keeps its own). Checked on 2026-11-23 on the real `stage001` battle: 168,651 lines identical to those of the Lua hooks.

Why it is faster: BizHawk compares every executed instruction with every hook set on an address. The tool sets only **one**, on all addresses (like [the coverage tool](../bizhawk-coverage/README.md)), and looks at one bit per address itself. The same recording: **1 min 45 instead of 5 min 20**.

## Build (≈ 3 s, BizHawk closed)

```bash
dotnet build tools/bizhawk-sound -c Release
```

The DLL goes to `C:\Emulators\BizHawk\ExternalTools\HadronSound.dll`, and [trust.py](../bizhawk-coverage/trust.py) (with the DLL name as argument) adds it to BizHawk's trusted tools. `bin/` and `obj/` are ignored by git.

## Record

Environment variables: `HADRON_SOUND` (the log; without it, the tool does nothing), `HADRON_SOUND_SCENE` (the scene name written in each line, « attente » by default). The movie plays with `DRIVER_TOOL = true` in its instance script ([driver_film.lua](../bizhawk-lua/driver_film.lua)):

```bash
HADRON_SOUND="C:/hadron/traces/launch_film_stage001_outil_son.log" \
  "C:/Emulators/BizHawk/EmuHawk.exe" "--open-ext-tool-dll=HadronSound.dll" \
  "--lua=C:/hadron/traces/bizhawk/parts/pilote_tool.lua" "C:/hadron/rom/cra-usa.nds"
```

The judges read the sound lines in this log (same format as those of the Lua movies).

Lines added for the "screen sound" interlude (2026-11-30; recording of all screens: [screens_sound.py](../bizhawk-lua/screens_sound.py)):

- `sK;push|pop;jeu;musique;hauteur;appel`: `SoundBgmStatePush`, `SoundBgmStatePop` (the sound set and the music playing, the stack height, at the time of the call);
- `sL;jeu demandé;jeu chargé;appel`: `SoundSetLoad`;
- `sF;r0;r1;appel`: `SoundBgmVolumeFadeStart`;
- `sZ;quoi;a;b;appel`: `StopAll` (`SoundStopAll`), `PlayersStopFade` (`SoundBgmPlayersStopFade`, the duration), `SeqStopFade` (`SoundSeqStopFade`, handle, duration), `StopByArcName` (`SoundSeqStopByArcName`, the archive; the second field is not a readable name).

Lines specific to the tool (stage 4b, the melonDS chip; formats at the top of the "sound chip" part of [SoundTool.cs](SoundTool.cs)):

- `a#`: the address of the `melonDS::SPU` object, searched once in the waterbox block (like [spu_read.py](../bizhawk-lua/spu_read.py), but from inside the process, through `ReadProcessMemory`: a missing page makes the read fail, not BizHawk);
- `aZ`: a snapshot of the chip at the start (`U`) and at the end (`E`) of the register update;
- `aR`: the time (`BlipTimer`) of each register write, on the instruction itself;
- `aB`: the state of `blip_buf` after each frame;
- the `aW` lines also end with the `BlipTimer`.

Chip recording (`traces/bizhawk/parts/puce.lua`: `DRIVER_TOOL` and `DRIVER_WAV`):

```bash
HADRON_SOUND="C:/hadron/traces/launch_film_stage001_puce_son.log"   "C:/Emulators/BizHawk/EmuHawk.exe" "--open-ext-tool-dll=HadronSound.dll" "--dump-type=wave"   "--dump-name=C:/hadron/traces/audio/stage001_puce.wav" "--dump-length=2500" "--dump-close"   "--lua=C:/hadron/traces/bizhawk/parts/puce.lua" "C:/hadron/rom/cra-usa.nds"
```

Limits: the movie's own hooks (cameras, Robos, dice) stay in Lua; the copy of the ARM7 BIOS is made only by the Lua version.
