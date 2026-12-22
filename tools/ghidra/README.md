# Ghidra: installation, scripts and exports

This folder will contain (from Phase 2):

- **the symbol exports**: a list "address → name we gave → comment", USA version. This is our work, so we version it. It lets us rebuild the analysis if the Ghidra project is lost;
- **our Ghidra scripts** (Java or Python), if we write any. Our names and our atlas in the project, then the pseudo-C of the whole game (`ImportNames.java`, `ImportStructs.java`, `DecompileAll.java`): see [tools/disasm/README.md](../disasm/README.md#the-pseudo-c--2-minutes-to-redo-when-the-tables-change).

The **Ghidra project itself** (`*.gpr`, `*.rep/`) contains disassembled game code. It is ignored by git and must stay local, in `ghidra-project/` at the root.

We never copy pseudo-code or assembly from the game here.

## Installation (2026-11-14)

| Tool | Version | Source | Note |
|---|---|---|---|
| Ghidra | 11.2.1 | GitHub `NationalSecurityAgency/ghidra`, `ghidra_11.2.1_PUBLIC_20241105.zip` | needs Java 21 at least, no maximum: JDK 23 accepted |
| dsd-ghidra | v0.7.0 | GitHub `AetiasHax/dsd-ghidra` | built for **Ghidra 11.2.1 exactly**; bundles **dsd 0.12.0** |
| dsd | **0.12.0** | GitHub `AetiasHax/ds-decomp` | **same version as the one bundled by dsd-ghidra** (see the pitfalls) |

SHA-256 fingerprints checked against the published ones.
- dsd-ghidra is installed by extracting its zip into `<Ghidra>/Ghidra/Extensions/`, as Ghidra's documentation describes.
- On the developer's machine: `C:\Tools\Ghidra\ghidra_11.2.1_PUBLIC`, `C:\Tools\DS\dsd-0.12.0\dsd.exe`.

## Rebuild the analysis

From the repository root:

```bash
dsd rom extract --rom rom/cra-usa.nds --output-path extracted/dsd/rom
dsd init --rom-config extracted/dsd/rom/config.yaml --output-path extracted/dsd/config \
         --build-path extracted/dsd/build --allow-unknown-function-calls
dsd sig apply --config-path extracted/dsd/config/arm9/config.yaml --all
```

- The extraction does **not** need an ARM7 BIOS for CRA.
- `init` finds about 11,700 functions (main program 4,492, ITCM 260, overlays 0 to 4: 1,485 / 1,105 / 398 / 1,256 / 2,716).
- `sig apply` knows only two signatures: `FS_LoadOverlay` (`0x02075548`) and `FS_UnloadOverlay` (`0x020754F4`).

Then in Ghidra:
1. Create the project in `ghidra-project/` (name: `hadron-usa`).
2. *File → Import File* on `rom/cra-usa.nds` (drag and drop was refused by Windows); processor **ARM9**; **decline the auto-analysis**.
3. Open the program, run `SyncDsd` from the *Script Manager*, choose `extracted/dsd/config/arm9/config.yaml`.
4. Control: **G** → `02075548` shows `FS_LoadOverlay`.

## Pitfalls met

Details in docs/problems.md:
- `dsd init` stops on a data table placed in the middle of a function (`0x02094118`): option `--allow-unknown-function-calls`.
- A configuration produced by dsd 0.12.1 crashes `SyncDsd` (dsd-ghidra bundles 0.12.0): use **the same dsd version as dsd-ghidra**.
