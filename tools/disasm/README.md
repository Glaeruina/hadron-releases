# The game code, disassembled once and for all (fast reading)

Why: running Ghidra without an interface (`tools/archive/ghidra/scripts/DumpRanges.java`) re-imports the program every time, tens of seconds per read; a code investigation did it dozens of times (EXP-040: 28 minutes for the HUD). Here, all the code is disassembled **once** into text files, and can be searched instantly with `grep`.

**Nothing that is produced goes into the repository**: `extracted/` is ignored by git (game code).

## Producing it (≈ 1 second, to redo only if the dsd configuration changes)

```bash
C:/Tools/DS/dsd-0.12.0/dsd.exe dis --config-path extracted/dsd/config/arm9/config.yaml --asm-path extracted/disasm
python -I tools/disasm/annotate.py extracted/disasm extracted/disasm/annotated
```

- `dsd dis`: one file per module (`_dsd_gap@main_3.s` main program, `itcm_0`, `dtcm_1`, `ov000_3` to `ov004_3`), functions named by their address (`func_ov002_020e5cac`, `func_0202f650`), calls to these names (`bl func_…`), local labels `.L_ADRESSE`.
- [annotate.py](annotate.py) (our tool): copies into `extracted/disasm/annotated/` with **the address of each instruction at the start of the line** (resynced at each label).
- **our names**: [annotate.py](annotate.py) copies the table [names.csv](names.csv) as `;;` comments: `;; == [Nom] rôle` at the head of a named function or data item, `;; @ [Nom] rôle` on a named instruction (a point in the middle of a function), `;; → [Nom]` on every line that calls or cites it. ARM7: `python -I tools/disasm/annotate.py --names-only extracted/disasm/arm7` (in place, can be run again).

## The name table (`names.csv`, versioned)

Picture: an address book of the game. Each time we understand a function, we write it in; the annotated disassembly then shows its name everywhere it is called, and the next reading goes faster.

One line per address: `module;adresse;nom;rôle;source` (`main`, `itcm`, `dtcm`, `ov000` to `ov004`, `arm7`; address as 8 lowercase hexadecimal digits; name in English CamelCase; one-line role in French, which may contain `;`; EXP sheet or file that establishes it). The module is essential: overlays share their addresses. The table holds only our names and our words, never game code.

**Rule** (decided on 2026-11-20): every reading of the code (by the assistant or by an agent) **adds** to the table the functions and data it has understood, then runs `annotate.py` again (and `--names-only` for the ARM7). Before reading a function, look for its name: `grep -n "\[NomConnu\]" extracted/disasm/annotated/*.s`, or its address in `names.csv`.

## The structure atlas (`structs.csv`, `params.csv`, versioned)

Picture: `names.csv` says "at this address, this function"; the atlas says "in a Robo, the slot `+0x34` is the HP". Copied into Ghidra by [ImportStructs.java](../ghidra/scripts/ImportStructs.java), it makes the pseudo-C write `param_1->hp` instead of `*(int *)(param_1 + 0x34)`.

- [structs.csv](structs.csv): `structure;décalage;type;nom;rôle;source`, one line per field (offset `0x…`, as in the docs). Types: `u8`, `s8`, `u16`, `s16`, `u32`, `s32`, `fx32`, `f32` (single float, rare: the launch), `angle` (16 bits for one turn), `word` (4 bytes of unknown type), `ptr` (address of unknown type), a structure of the atlas (included: `Vec3`), a pointer (`Robo*`), an array (`u16[3]`, `BoneRest[7]`); an `end` line gives the size of the structure. Names in English, in `snake_case`, **those of our Rust code** when the field exists there; the status in the role when it is not confirmed (`[HYPOTHÈSE]`, `[INCONNU]`).
- [params.csv](params.csv): `module;adresse;paramètre;type;source` (parameter 1 = `r0`): which structure a function receives. Without this table, Ghidra knows the structures but does not know where to put them.
- A field is written only **once**, in the object that contains it: a Robo contains its body (`body`, `S + 0x304`), its gun, its bomb…; `S + 0x324` is `RoboBody.aim_height` (`0x304 + 0x20`).
- `ImportStructs.java` checks the whole atlas before writing (unknown type, overlapping fields, an end that cuts a field, duplicate name): at the slightest error, it stops and changes nothing.
- The fields that the game reads but the atlas ignores appear as `field_0x…` in the pseudo-C: the list of what is left to understand.

**Rule**: as for `names.csv`, every reading of the code that understands a field adds it to the atlas (and a function that receives a structure, to `params.csv`).

### The arguments Ghidra does not see (`arity.py`, ≈ 5 seconds)

Picture: a function that reads `r1`, `r2` or `r3` before having written them received them from its caller. Ghidra is mostly wrong when the argument is only **passed along** to another function (`AnimCellJumpToPage(anim, page)` passes the page unchanged to `AnimCellSetFrame`: Ghidra gave it a single parameter, and the pseudo-C lost the pages at every call).

```bash
python -I tools/disasm/arity.py extracted/disasm/annotated extracted/decomp   # module;address;name;Ghidra;read;callers
```

- Straight-line reading from the entry to the first call or unconditional jump; saves onto the stack (`stmdb sp!, {r3, lr}` aligns the stack) do not count; a register passed intact to the first called function counts if it is one of its arguments (computation redone until nothing changes any more). A read after a conditional return is not seen: the tool may undercount, never invent.
- Each candidate goes into `params.csv` (the parameter of the highest rank, type `word`: `ImportStructs.java` adds those before it), then the pseudo-C is redone. Done on 2026-11-25 (EXP-067): 548 then 20 functions (the second round: those whose called function had just gained arguments); **no candidate** is left. To be run again after each new disassembly.
- `ImportStructs.java` skips a function whose return Ghidra cannot freeze (constant storage: `func_ov004_0213abd4`): its parameters alone, reported in the log.

## Searching

```bash
grep -n "^020f94c8" extracted/disasm/annotated/_dsd_gap@ov002_3.s        # one precise address (battle: ov002)
grep -n "^020f5050" -A80 extracted/disasm/annotated/_dsd_gap@ov002_3.s   # a whole function
grep -rn "bl func_ov002_020e5cac" extracted/disasm/                      # who calls it
grep -rn "0x04000060\|0x4000060" extracted/disasm/                       # a constant (register…)
```

## The pseudo-C (≈ 2 minutes, to redo when the tables change)

Picture: Ghidra rewrites the assembly as a rough C (`if`, loops, variables), easier to read; it is not the real source code. We produce it **once** for all the functions, with our names, instead of a one-minute import per reading (65 s measured on 2026-11-22). For reading, **never for transcribing** (the project's rules).

```bash
"C:/Tools/Ghidra/ghidra_11.2.1_PUBLIC/support/analyzeHeadless.bat" "C:/hadron/ghidra-project" hadron-usa \
  -process cra-usa.nds -noanalysis -scriptPath "C:/hadron/tools/ghidra/scripts" \
  -postScript ImportNames.java "C:/hadron/tools/disasm/names.csv" \
  -postScript ImportStructs.java "C:/hadron/tools/disasm/structs.csv" "C:/hadron/tools/disasm/params.csv" \
  -postScript DecompileAll.java "C:/hadron/extracted/decomp"
```

- [ImportStructs.java](../ghidra/scripts/ImportStructs.java) copies the atlas (previous section); without it, the rest works too.
- [ImportNames.java](../ghidra/scripts/ImportNames.java) copies `names.csv` into the Ghidra project (`ghidra-project/`, saved): our names in place of those of dsd, the role as a head comment; it can be run again (a changed name replaces the old one; a removed line leaves its name in the project). The project must not be open in Ghidra's interface during this time (lock).
- [DecompileAll.java](../ghidra/scripts/DecompileAll.java) writes `extracted/decomp/<module>/<adresse>.c` (one file per function, 11,711, on all threads), first line `// ov002 020f5050 UpdateRobo : …`. Each overlay has its own address space in the project (`arm9_ov002::…`): no mix-up between overlays.
- ARM7 (995 functions, 7 s more): the same two scripts, added to the command of the next section, with `arm7` as second argument (see that command); `extracted/decomp/arm7/`.

```bash
cat extracted/decomp/ov002/020f5050.c                       # the pseudo-C of one function (module, address)
grep -rl " UpdateRobo : " extracted/decomp/                 # the file of a named function
grep -rl "RoboSePlay(" extracted/decomp/                    # who calls it (≈ 5 s: 12,700 files; several searches → a single pass in Python)
```

## The hints (`hints.py`, ≈ 4 seconds, after the pseudo-C)

Picture: a function with no name is an anonymous door; through the window, we see what it cites, whom it calls, who calls it, whether it switches on a state. These are **hints, never names**: they say where to look, not what the function does; a name is written into `names.csv` only after reading.

```bash
python -I tools/disasm/hints.py extracted/decomp extracted/dsd/rom            # → extracted/decomp/index.txt
python -I tools/disasm/annotate.py extracted/disasm extracted/disasm/annotated   # copies the hints (";; ~")
```

- [hints.py](hints.py) reads all the pseudo-C in one pass and writes `extracted/decomp/index.txt`, one line per function: `ov002 020f5050 UpdateRobo | appelle 82 : … | appelée par 2 : CombatTick, … | switch 1 (13 cas) | structures Robo, …`. The texts come from the pseudo-C when Ghidra shows them (`"jnt_kataR"`), otherwise from the ROM bytes at the cited address (`&data_020b7c5c` → `"%s:stg.nsbca"`, read in `extracted/dsd/rom`). Check at the end: two known texts must come out.
- `annotate.py` adds these hints at the head of each **unnamed** function of the annotated disassembly: `func_ov003_02118020: ; 0x02118020 ;; ~ textes "title/title/", ".lz", "TIP" | appelle 7 | appelée par 1`.

```bash
grep "scenario/" extracted/decomp/index.txt          # the functions that cite a text
grep "switch" extracted/decomp/index.txt | grep "^ov003"   # the switches of an overlay
grep "appelée par .*UpdateRobo" extracted/decomp/index.txt   # the functions that UpdateRobo calls (6 named callers at most per line)
```

What the texts suggested about the overlays (H-063): `ov000` the garage, `ov001` the Wi-Fi setup, `ov002` the battle, `ov003` the adventure, `ov004` online play. The coverage map (EXP-055) corrected this: `ov000` and `ov003` are loaded at startup and stay together outside battle (menus, garage, adventure); a battle replaces them with `ov002`. `ov001` and `ov004` (the network) are outside the project.

## The coverage map (`coverage.csv`, versioned)

Which functions run in each scene: `module;adresse;scènes`, one line per function run at least once, filled by [coverage.py](coverage.py) from the recordings of the BizHawk tool [tools/bizhawk-coverage](../bizhawk-coverage/README.md) (EXP-055). `hints.py` copies the scenes into `index.txt` (`| scènes garage arene_test`), therefore into the `;; ~` hints.

```bash
grep ";.*arene_test" tools/disasm/coverage.csv | grep -c "^ov002"     # how many battle functions a scene uses
grep "scènes [a-z_ ]*garage" extracted/decomp/index.txt | grep -v "arene_test"   # the functions specific to one scene
```

## Naming in waves (abandoned)

The waves of agents of EXP-056 (`naming.py`, stored in tools/archive/disasm/) named all the functions that run; since then, we name as we read (`names.csv`, then `annotate.py`). Convention: a recognized library function gets its SDK name (`OS_DisableIrq`, role `[DS]`), suffixed `Arm7` on the ARM7.

## The ARM7 (≈ 55 seconds, to redo when the `arm7` names change)

dsd does not disassemble the ARM7 (it can only extract it). We go through Ghidra without an interface, with three scripts of our own ([tools/ghidra/scripts/](../ghidra/scripts/)), plus the three of the pseudo-C (names, structure atlas with only the `arm7` parameters, pseudo-C):

```bash
"C:/Tools/Ghidra/ghidra_11.2.1_PUBLIC/support/analyzeHeadless.bat" <dossier temporaire> arm7tmp \
  -import "C:/hadron/extracted/dsd/rom/arm7/arm7.bin" -loader BinaryLoader \
  -loader-baseAddr 0x02380000 -processor ARM:LE:32:v4t \
  -scriptPath "C:/hadron/tools/ghidra/scripts" -preScript Arm7Layout.java \
  -postScript FindPointedCode.java -postScript DumpListing.java \
  "C:/hadron/extracted/disasm/arm7" \
  -postScript ImportNames.java "C:/hadron/tools/disasm/names.csv" arm7 \
  -postScript ImportStructs.java "C:/hadron/tools/disasm/structs.csv" "C:/hadron/tools/disasm/params.csv" arm7 \
  -postScript DecompileAll.java "C:/hadron/extracted/decomp" arm7 -deleteProject
python -I tools/disasm/annotate.py --names-only extracted/disasm/arm7   # DumpListing erased our ";;" comments
```

- [Arm7Layout.java](../ghidra/scripts/Arm7Layout.java) (before the analysis): reads the module list of the startup code and places each module at its run address (see rom-layout.md, "Programme ARM7");
- [FindPointedCode.java](../ghidra/scripts/FindPointedCode.java) (after the analysis): opens the functions that Ghidra does not reach by following calls (addresses stored in constants, `stmdb sp!, {…, lr}` starts, runs of `add pc, pc, …`); 72 + 2 functions and 2 unrolled division loops on the first pass;
- **The ARM9 ITCM** (the VX video decoder, hand-written assembly; EXP-068): `dsd` and Ghidra's analysis leave as raw bytes what is reached only through a table. Full listing, keeping nothing in the project (`-readOnly`): `analyzeHeadless.bat … hadron-usa -process cra-usa.nds -noanalysis -readOnly -scriptPath … -postScript FindPointedCode.java -postScript DisassembleRest.java itcm.text -postScript DumpListing.java "C:/hadron/extracted/disasm/arm9_ghidra"` → `extracted/disasm/arm9_ghidra/itcm.text.s`; [DisassembleRest.java](../ghidra/scripts/DisassembleRest.java) disassembles every word still unknown in the named blocks (the tables become false instructions). A few `bl` remain as `.word` (target = address + 8 + 4 × 24-bit signed displacement).
- [DumpListing.java](../ghidra/scripts/DumpListing.java): one file per block, `arm7_crt0.s`, `arm7_037f8000.s`, `arm7_027e0000.s`, already in the "address at the start of the line" format (no need for `annotate.py`); the value of each constant loaded by `ldr` is written as a comment (`; = 0x04000500`); the header of each function says who calls it.

Result (USA ROM): 3 + 450 + 542 functions; 81%, 93% and 94% of the bytes read as code, the rest being constants and tables (sine, decibels, pointers).

```bash
grep -n "^037fee1c" extracted/disasm/arm7/arm7_037f8000.s           # an address
grep -n "= 0x040004" extracted/disasm/arm7/*.s                      # who loads the address of a sound register
grep -n "func_037fba28" extracted/disasm/arm7/*.s                   # a function and its callers
```

Pitfalls:
- **overlays are loaded at the same addresses**: `0x020e5cac` exists in ov000, ov001 and ov002; the battle is **ov002** (loaded at `0x020E2740`), the rest is chosen according to the screen;
- **a call from the main program to an overlay is ambiguous**: Ghidra picks an overlay at random from its layout (113 calls from `main` written toward `ov000` in the pseudo-C, some of which really go to `ov002`: `BattleFlowLoop` calls `CombatPrep`, not `func_ov000_020e2740`); the "called by" entries of `index.txt` inherit the error; calls inside an overlay are right (found by an agent, EXP-056);
- **`0x027E0000` exists twice**: the ARM9 DTCM (`_dsd_gap@dtcm_1.s`) and module 1 of the ARM7 (`arm7/arm7_027e0000.s`), two different memories;
- 32-bit constants are often in a "pool" after the function (`ldr r0, .L_…` then `.L_…: .word …`);
- Ghidra remains useful for the pseudo-C of a complicated function; we never copy anything from it into the repository.
- **a typing can block the decompiler**: `SystemScreenLoadAssets` (`ov003:021486bc`), the parameter typed `SystemScreen*`, takes more than 10 minutes (2026-11-25, EXP-067); the typing is removed from `params.csv`, but it stays in the already imported Ghidra project: read this function in the annotated disassembly. To decompile a few functions alone again, with 10 minutes each: `DecompileAll.java extracted/decomp - ov003:021486bc,…`. **The commas**: `analyzeHeadless.bat` goes through cmd.exe, which takes them for separators (a single function redone, with no error); from Bash or PowerShell, write the command in a `.cmd` file (list in quotes, `call` before the `.bat`) and run `cmd //c <fichier>.cmd` (2026-11-25, EXP-067).
