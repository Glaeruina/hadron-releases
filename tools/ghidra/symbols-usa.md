# Names given to addresses (USA ROM)

Our work: an address, the name **we** give it, and what we know about it. Names are in English (like the Rust identifiers), comments in French. To be carried into Ghidra (key **L**); to be re-imported if the Ghidra project is lost.

Status: `[CONFIRMÉ EXP-xxx]` if an experiment proves it, otherwise `[HYPOTHÈSE]` (deduced from usage, code not yet read in full).

## Functions

| Address | Module | Name | Role | Status |
|---|---|---|---|---|
| `0x02020460` | main | `GetOverlayModeB` | returns the state of area B (`0x020B77F8`) | [HYPOTHÈSE] |
| `0x02020470` | main | `GetOverlayModeA` | returns the state of area A (`0x020B77F4`) | [HYPOTHÈSE] |
| `0x02020480` | main | `SetOverlayMode` | switch on `mode` 0 to 5 → loaded overlays (table in EXP-005) | [CONFIRMÉ EXP-005] |
| `0x02020594` | main | `LoadOverlayIntoSlot` | empties the slot then `FS_LoadOverlay(ARM9, n°)` | [CONFIRMÉ EXP-005] |
| `0x020205EC` | main | `UnloadOverlaySlot` | `FS_UnloadOverlay` if the slot is occupied | [HYPOTHÈSE] |
| `0x020754F4` | main | `FS_UnloadOverlay` | SDK (dsd signature) | [DS] |
| `0x02075548` | main | `FS_LoadOverlay` | SDK (dsd signature) | [DS] |
| `0x020E520C` | ov2 | `LoadRoboBody` | `(robot, nom)`: frees the old sheet then `LoadPerformFile(5, nom, 0)`; stores the address at `robot + 0x6C` | [CONFIRMÉ EXP-006] (address read back in memory) |
| `0x020EBE2C` | ov2 | (loads `bomb`) | `LoadPerformFile(9, …)`, address stored at `objet + 0x5F8` | [HYPOTHÈSE] |
| `0x020F1680` | ov2 | (loads `leg`) | `LoadPerformFile(11, …)`, `objet + 0x124` | [HYPOTHÈSE] |
| `0x020F2AE4` | ov2 | (loads `pod`) | `LoadPerformFile(10, …)`, `objet + 0x44` | [HYPOTHÈSE] |
| `0x020FDB48` | ov2 | (loads `gun`) | `LoadPerformFile(8, …)`, `objet + 0x211C` | [CONFIRMÉ EXP-012] (sheet modified in memory) |
| `0x020E9638` | ov2 | `CombatTick` | one battle step: runs once every 2 frames, calls the update of the Robos and their guns (`R1 U1 R2 U2`) | call once per step [CONFIRMÉ EXP-023]; order [CONFIRMÉ EXP-024]; rest of the content not read (H-027) |
| `0x020F5050` | ov2 | `UpdateRobo` (old name `HandleRoboHit`) | full update of a Robo at each step: state machine (writes the state `S + 0x48` at each step), speed, and hit handling (final damage computation and `PV -= dégâts`, `0x020F8404`–`0x020F844C`) | damage [CONFIRMÉ EXP-007]; overall role [CONFIRMÉ EXP-019] (H-031, branches read; EXP-022) |
| `0x02093D10` | main | (integer division) | called for the jump impulse: `t' / n` | [HYPOTHÈSE] (result checked on one case, EXP-017) |
| `0x020F9D14` | ov2 | (identity) | `bx lr`: returns `r0` (low part of a 64-bit product) | [CONFIRMÉ EXP-017] (code read) |
| `0x020F4238` | ov2 | `MashDown` | `(S)`: mashing of a Robo lying down, called at the DOWN threshold after the clock is written: shake `S + 0x60` in progress → clock + table `0x02109A4C`[shake − 1], shake − 1; non-zero change of the held buttons (`S + 0x3AC0`) against `S + 0x16` → `S + 0x24` − 2, and with no shake in progress, shake = 4; `S + 0x16` = held buttons | [CONFIRMÉ EXP-024] (addendum, `mash_real`) |
| `0x020F4F8C` | ov2 | `WishDirectionFromPad` | `(S, cam, out)`: held D-pad (`S+0x3AC0`) → angle from the table `0x0210A454` + camera angle (`cam+0x72`) → horizontal unit vector; returns the D-pad number | [CONFIRMÉ EXP-017] (code read, recording 10) |
| `0x020F52FC`–`0x020F5464` | ov2 | (turn, inside `UpdateRobo`) | walk direction `S+0x94` toward the wanted one: alignment if speed ≤ `0x400`, otherwise rotation of at most `S+0x3A04`; special turn beyond `u16 [réglages+8]` | [CONFIRMÉ EXP-017] (recording 13) |
| `0x020F8B40`–`0x020F8C08` | ov2 | (wish, inside `UpdateRobo`) | wish = `direction S+0x94 × arrondi(S+0x68 × S+0x44)`, then the only call to `IntegrateMotion` | [CONFIRMÉ EXP-017] (recording 15) |
| `0x020F5EC4`–`0x020F5F34` | ov2 | (air control, inside `UpdateRobo`) | momentum + `S+0x3A10` × wanted, height 0, ceiling `u16 S+0x3A0E`; x and z copied back | [CONFIRMÉ EXP-017] (recording 16) |
| `0x020F5DC0`–`0x020F5EC0` | ov2 | (airdash start) | A pressed in the air with `S+3 > 0`: sub-state `S+4` = 5, 6 or 7 (`[r10+0x1AC]`), preparation, momentum to 0, orientation `S+0xC4` | [CONFIRMÉ EXP-017] (recording 17, variant 6) |
| `0x020F51D8` | ov2 | (sub-state switch, inside `UpdateRobo`) | `S+4` = 0..12 → 13 handlers (0 = normal, 6 = airdash `0x020F6D3C`) | [CONFIRMÉ EXP-017] (code read) |
| `0x020F6D3C` | ov2 | (airdash, sub-state 6) | preparation `S+0x24`, momentum `S+0x18` (`RotateAxis(orientation × 6,0)`), end `0x020F6E80` | [CONFIRMÉ EXP-017] (recording 17) |
| `0x020F511C`–`0x020F5168` | ov2 | (direction toward the target, inside `UpdateRobo`) | `NormalizeOrUp([S+0x100] − position)`, height 0 | [CONFIRMÉ EXP-017] (recording 17) |
| `0x0210A454` | ov2 | `PadAngleTable` | 16 `u16`: angle of each D-pad value, opposites cancelled, `0xFFFF` if nothing is left | [CONFIRMÉ EXP-017] (ROM read) |
| `0x02068ADC` | main (Thumb) | `MTX_RotY33` | `(matrice, sin, cos)`: 3×3 Y rotation | [CONFIRMÉ EXP-017] (code read); SDK name [HYPOTHÈSE H-010] |
| `0x02068B10` | main | `MTX_MultVec33` | `(v, matrice, sortie)`: sums of 3 products, `>> 12` truncated | [CONFIRMÉ EXP-017] (code read); SDK name [HYPOTHÈSE H-010] |
| `0x020E8FB4` | ov2 | `UpdateCamera` | `(cam, mode 0..9, objet, Robo A, [sp] Robo B)`; mode 4: yaw, angle `cam+0x72` = atan2(eye `cam+0x14` − target `cam+0x20`), then `CameraFrame`; see docs/re/systems/camera.md | [CONFIRMÉ EXP-017] (mode 4, recording 12) |
| `0x02023E80` | main | `CameraSwingYaw` | `(cam, borne1, borne2)`: yaw `cam+0x76` += `s16 cam+0x88`, U-turn at the bounds | [CONFIRMÉ EXP-017] (recording 12) |
| `0x020E912C` | ov2 | (mode 6 of `UpdateCamera`) | street battles: same computation as mode 4 | [CONFIRMÉ EXP-036] (recording 3) |
| `0x020E76D8` | ov2 | (inside the battle start `0x020E747C`) | reads `[fiche stage] + 0x17C`: usual mode 4 or 6, tilt `0x1C00` or `0xD00`; then `+0x178` → bit `0x8000000` of `prep + 0xC0` (launch) | [CONFIRMÉ EXP-036] (recordings 1, 3, 4) |
| `0x020E31C0`, `0x020E6908` | ov2 | (calls of `ToggleRearView`) | Select skipped if `[fiche stage] + 0x17C` ≠ 0 | [CONFIRMÉ EXP-036] (recording 3) |
| `0x020E851C` | ov2 | (yaw speed) | writes +36 into `cam + 0x88` at the start of the battle | [CONFIRMÉ EXP-036] (recording 4, watchpoint) |
| `0x02023A28` | main | `CameraFrame` | `(cam, A, B, œil, [sp] cible)`: frames the two points, half of the way | [CONFIRMÉ EXP-017] (recording 12) |
| `0x02023E28` | main | (camera set) | `(cam, œil, cible)`: angle = atan2, copies eye and target; called at startup | [HYPOTHÈSE] (code read, recording 12) |
| `0x020352C8` | main | `VEC_Lerp` | `(a, b, t, out)`: `a·(1 − t) + b·t`, rounded products | [CONFIRMÉ EXP-017] (recording 12) |
| `0x02033F38` | main | `FX_Abs` | absolute value | [CONFIRMÉ EXP-017] (code read) |
| `0x0202EF00` | main | `SweepSphere` | `(monde, départ, arrivée, rayon)`: sweep of the bubble against the triangles of the world; answer 2 = contact (block `+0x87FC`) | [CONFIRMÉ EXP-018] ("pushed back" case: code read only) |
| `0x02093D10` | main | `Div32Signed` | signed integer division, rounded toward zero (software) | [CONFIRMÉ EXP-018] (code read) |
| `0x0202F650` | main | `CastRay` | `(monde, départ, arrivée)`: first triangle hit by the segment, point moved back by 0.1; answer 2 / 3 | [CONFIRMÉ EXP-018] |
| `0x02034D7C` | main | `RayVsTriangle` | segment against triangle; answer 4 = passes through, 5 = no | [CONFIRMÉ EXP-018] |
| `0x0203443C` | main | `SphereVsTriangle` | `(départ, arrivée, rayon, v0 ; [pile] v1, v2, normale, sortie jamais écrite, centre, distance signée)`; answer 4 = contact, 5 = no | [CONFIRMÉ EXP-018] ("stopped on the way" case) |
| `0x02033F58` | main | `RayVsSphere` | `(origine, direction, centre, rayon, [pile] t)`: `t = −b − √(b² − c)` in 64 bits | [CONFIRMÉ EXP-018] |
| `0x02034F78` | main | `ProjectOnPlane` | `(point, direction, v0, normale, [pile] pied, t)`: where the path pierces the plane; rounded product `t · direction` | [CONFIRMÉ EXP-018] |
| `0x02035058` | main | `TriangleContains` | `(point, v0, v1, v2, [pile] normale)`: 2 = inside, 3 = outside | [CONFIRMÉ EXP-018] |
| `0x02035134` | main | `ClosestOnEdge` | `(point, a, b, sortie)`: closest point of the edge, returns its distance; −1 outside the ends | [CONFIRMÉ EXP-018] |
| `0x020350F0` | main | `PlaneSide` | `(point, v0, normale)`: sign of `(point − v0) · n` | [CONFIRMÉ EXP-018] |
| `0x02035270` | main | `VEC_NormalizeOrKeep` | normalizes; zero vector → copied, returns 0 | [CONFIRMÉ EXP-018] (code read) |
| `0x020355E4` | main | `FX_Mul64` | rounded 64-bit product `(a·b + 0x800) >> 12` | [CONFIRMÉ EXP-018] |
| `0x0206A564` | main | `FX_Atan2` | `(y, x)` → `u16` angle (0 = `+x`, `0x4000` = `+y`); arctangent table at `0x020B5ECC`; called by the camera, `UpdateRobo` and others | [CONFIRMÉ EXP-017] (code read, 12,327 calls reproduced) |
| `0x020F8D50`–`0x020F8D78`, `0x020F9650`–`0x020F967C`, `0x020F9858`–`0x020F98D8` | ov2 | (lava hit, inside `UpdateRobo`) | `dmg` flag of the block read after the first sweep when the bubble is stopped by a wall (`0x020F8D74`, branch `0x020F8D00`) and after ground following (`0x020F9670`); deposit of kind 6 in the Robo's mailbox, airdashes returned | [CONFIRMÉ EXP-036] (recording 16) |
| `0x020F8004`–`0x020F8170` | ov2 | (lava DOWN, `S + 4` = 11, inside `UpdateRobo`) | countdown, air control and gravity, animation 31; end: getting up over 30 steps | [CONFIRMÉ EXP-036] (recording 16) |
| `0x020F9D18` | ov2 | `IntegrateMotion` | `(position, vitesse, envie, haut du sol ; poussée, drapeau, lim, k, g)` (on the ground, the speed arrives with one step of gravity in y: recording 15 of EXP-036): wish laid on the ground, speed brought closer to the wish, push, then position += speed (detail in EXP-017) | [CONFIRMÉ EXP-017] (499 calls reproduced) |
| `0x0202F8F4`, `0x0202F340` | main | (inside the ray cast and the sweep) | on the retained contact, copy the flags of the object (`+0x04` area, `+0x08` dmg, `+0x0C` wbox, `+0x14` ice, `+0x18` push) into the result block `monde + 0x8800..0x8810`, then `+0x2C`, `+0x4C`… | [CONFIRMÉ EXP-036] (recording 5) |
| `0x0202EE00` | main | (`push` trigger) | `(monde, entrée)`: resting `push` object (`+0x3C` = −1) → `+0x38` = 1, `+0x3C..+0x48` = 0 | [CRA] code read (EXP-036) |
| `0x0202EE80` | main | (damage to a crate) | `(monde, entrée, …, dégâts)`: `wbox` object → `+0x1C` (HP, 210) −= damage; ≤ 0 → answer 4 | [CRA] code read (EXP-036) |
| `0x0202EB8C` | main | (step of a moving `push` piece) | object under way (`+0x38` = 1, `+0x3C` ≥ 0) and `monde + 0x87F4` ≠ 0: counter +1; shaking (steps 1–29: −2 × sin(step × `0x1555` & `0x7FFF`)), 0 at step 30, −614 per step (31–130), +1,229 per step (251–300), rest at step 301; `monde + 0x87F8` = 1 at steps 1 and 251 (noise?) | [CONFIRMÉ EXP-036] (recordings 9 and 10) |
| `0x0202EB40` (end of a function) | main | (matrices of a collision object) | previous inverse `+0xF8` ← `+0xA4`; then `+0x80` (3×3), `+0xA4` (4×3 inverse), `+0xD4` (3×3 inverse) recomputed from `+0x50` | [CRA] code read (EXP-036) |
| `0x0202EB48` | main | (visibility of a collision object; called from `0x020A5D50`) | writes the word `+0x00` of the object = visibility slot of the scenery bone of the same name, reduced to its bit; once per turn, before the position and the Robos | [CONFIRMÉ EXP-036] (recording 14) |
| `0x02069A9C` | main | (matrix of a collision object; called from `0x020A6DF8`) | writes the translation of the object tracked by the animated scenery | [CONFIRMÉ EXP-036] (recording 14: writer of `+0x78`) |
| `0x0202F7DC`, `0x0202F0FC` | main | (inside the segment, the sweep) | object ignored if its word `+0x00` is 0; points carried by the inverse of the object (`+0xA4`, `+0xD4`), hit point and normal brought back by `+0x50`, `+0x80` | [CONFIRMÉ EXP-036] (recordings 12 and 13) |
| `0x020F3F78` | ov2 | `PushRobos` | `(?, S₁, S₂)`: centers read in the object of each Robo (`S + 0x304`, center at `+4`); flat circles | [CONFIRMÉ EXP-036] (recording 21: arguments, inputs and outputs; completes EXP-021) |
| `0x02025D40` | main | (bullet against a crate) | `(combat, entrée, direction, dégâts)`: `0x0202EE80`; if the crate breaks (answer 4): `[combat + 0x294]` = 0, effect `0x02035650(…, 6)`, center of its box + 3.5 in y carried by its matrix → `[combat + 0x2C8]`; called only by `UpdateGun` (`0x020FC9F4` barrel inside the scenery, `0x020FCFF4` stopped bullet) | [CONFIRMÉ EXP-036] (recording 20) |
| `0x0202EE80` | main | (wear of a crate) | `(monde, entrée, direction, dégâts)`: object of the entry; if `+0x0C` (crate): HP `+0x1C` −= damage, `+0x20` = direction × 2.0; answer 4 if HP ≤ 0, otherwise 0 | [CONFIRMÉ EXP-036] (recording 20: 210 → 64 → −70) |
| `0x0202EAE0`–`0x0202EB80` | main | (scenery pass, by bone) | for the bone's collision object: visibility slot forced to 0 for a `msh_area` or a crate with no HP, then `+0x00` = slot; matrices of the object from the bone | [CONFIRMÉ EXP-036] (recordings 14 and 20) |
| `0x02025D2C` | main | (touching a block) | `(combat, entrée)`: world = `[combat + 0x1CBC]`, jump to `0x0202EE00` | [CONFIRMÉ EXP-036] (recording 10) |
| `0x02026790` | main | (ground push) | `(S + 0x70, combat, S + 0xA0)`: `[combat + 8]` = 0 → 0; otherwise position × previous inverse × current matrix of the touched object − position, plus `monde + 0x8814` × `[fiche] + 0x164` | [CONFIRMÉ EXP-036] (recording 10, block part) |
| `0x020F95E4` | ov2 | (inside `UpdateRobo`) | ice of the result block → `S + 0x3C/40/44/64`; before: `push` → `0x02025D2C(combat, entrée)`; after: accumulated `dmg` (except `body + 0x1FA` = 1) | [CONFIRMÉ EXP-036] (recordings 6 and 7) |
| `0x0203F4FC` | main | `LoadFile` | `(chemin, destination, ?)`: loads a file from the ROM; called for all folders (portraits, scripts, models, arenas, `perform` sheets) | [CONFIRMÉ EXP-014] (352 paths observed) |
| `0x02096A20` | main | `LoadPerformFile` | `(catégorie, nom, destination)`: builds `perform/<dossier>/<nom>.bin` and loads it; destination 0 → reserves the memory and returns its address; categories in perform.md | [HYPOTHÈSE] (structure read; called functions not read) |
| `0x02025924` | main | `InitCombatRequest` | clears a battle request (`0xDC` bytes) and stores in it the default equipment of each Robo (5 names of 8 bytes at `+0x68 + 40i`) via `0x020443C8(catégorie, 3)` | [CRA] code read (EXP-025) |
| `0x020443C8` | main | `FindEquippedPartName` | `(catégorie, masque)`: first part of the category whose flags byte (`0x0204A27C`) contains the mask (3: "owned and equipped" [HYPOTHÈSE]), and returns its name (`0x02097160`) | [CRA] code read (EXP-025) |
| `0x02097160` | main | `PartName` | `(catégorie, numéro)` → name of the part (table of 8-byte names; `SP_07`: `0x020BFBCC`) | [CRA] code read (EXP-025, `loadout_readers.lua`) |
| `0x02024900` | main | `VEC_NormalizeOrUp` | normalizes a vector; zero length → `(0, 0, 1.0)`; 75 calls from the battle | [CONFIRMÉ EXP-010] (code read) |
| `0x02024BB4` | main | `VEC_RotateY` | `(vecteur, angle)`: rotates around Y, in place | [CONFIRMÉ EXP-010] (code read) |
| `0x02024C54` | main | `VEC_RotateX` | `(vecteur, angle)`: rotates around X, in place | [CONFIRMÉ EXP-010] (code read) |
| `0x02069DC0` | main | `Mod32` | remainder of a 32/32 integer division (hardware divider) | [CONFIRMÉ EXP-010] (code read) |
| `0x02069E18` | main | `Div32` | quotient of a 32/32 integer division (hardware divider) | [CONFIRMÉ EXP-010] (code read) |
| `0x02069E70` | main | `FX_DivAsync` | starts `(a << 32) / b` (64/32) without waiting | [CONFIRMÉ EXP-010] (code read); SDK name [HYPOTHÈSE H-010] |
| `0x02069EA8` | main | `FX_GetSqrtResult` | waits for the root; `(r + 0x200) >> 10` | [CONFIRMÉ EXP-010] (code read) |
| `0x02069ED4` | main | `FX_InvAsync` | starts `(0x1000 << 32) / b` | [CONFIRMÉ EXP-010] (code read) |
| `0x02069F10` | main | `FX_GetDivResult` | waits for the 64-bit quotient `q`; `(q + 0x80000) >> 20` | [CONFIRMÉ EXP-010] (code read) |
| `0x02069F4C` | main | `FX_GetDivResultFx64` | waits; raw 64-bit quotient | [CONFIRMÉ EXP-010] (code read) |
| `0x02069F74` | main | `FX_Sqrt` | `x ≤ 0` → 0; root of `x << 32` then `FX_GetSqrtResult` | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A01C` | main | `FX_Div` | `FX_DivAsync` then `FX_GetDivResult` | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A038` | main | `VEC_Distance` | distance between two points (`VEC_Mag` of the difference) | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A0C0` | main | `VEC_MultAdd` | `out = b + (f·a >> 12)`, no rounding | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A274` | main | `VEC_Normalize` | normalizes (64/64 division and root in parallel) | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A3B4` | main | `VEC_Mag` | length: `(√(S << 2) + 1) >> 1` | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A41C` | main | `VEC_CrossProduct` | cross product, each component rounded | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A4B8` | main | `VEC_DotProduct` | dot product, one rounding on the 64-bit sum | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A4FC` | main | `VEC_Subtract` | `out = a − b` | [CONFIRMÉ EXP-010] (code read) |
| `0x0206A530` | main | `VEC_Add` | `out = a + b` | [CONFIRMÉ EXP-010] (code read) |
| `0x02033804` | main | `VEC_Scale` | `(v, f, out)`: each component `(c·f + 0x800) >> 12` | [CONFIRMÉ EXP-017] (code read, 499 calls) |
| `0x02024AC4` | main | `VEC_IsNonZero` | returns `x \| y \| z` | [CONFIRMÉ EXP-017] (code read) |
| `0x02033EC4` | main | `VEC_RotateAxis` | `(v, axe, angle, out)`: axis normalized then `0x02033D80`; zero axis → output untouched | [CONFIRMÉ EXP-017] (recording 17) |
| `0x02033D80` | main | (core of `VEC_RotateAxis`) | `e1 = Normalize(k × v)`, `e2 = e1 × k`, cos and sin from the table | [CONFIRMÉ EXP-017] (recording 17) |
| `0x0203FF74` | main | `RandNext` | `(max)`: `x = x × mul + add` (32 bits); returns `x >> 16` if `max == 0`, otherwise `((x >> 16) × max) >> 16`; called by main, ov2, ov3 | [CONFIRMÉ EXP-015] |
| `0x0203FFB8` | main | `RandState` | returns `x` without changing it | [CONFIRMÉ EXP-015] |
| `0x0203FFC8` | main | `RandSeed` | `(graine)`: `x = graine`, `mul = 0x5D588B65`, `add = 0x269EC3` | [CONFIRMÉ EXP-015] |
| `0x02087F98` | main | `CRandSeed` | C library `srand` (state `0x020BF618`); called by ov4 only | [HYPOTHÈSE] (code read, EXP-015) |
| `0x02087FA8` | main | `CRand` | C `rand`: `x = x × 1103515245 + 12345`, returns `(x >> 16) & 0x7FFF`; ov4 only | [HYPOTHÈSE] (code read, EXP-015) |
| `0x0205D9E4` | main | `Rand64SeedFromClock` | seeds a 64-bit generator (`0x020D7070`) with a sum of date and time fields | [HYPOTHÈSE] (code read, EXP-015) |
| `0x02027F30` | main | `ReadCombatPad` | `(avant, où)`: reads `(KEYINPUT \| XY) ^ 0x2FFF`, stores pressed (+0), released (+2), held (+4); called by ov2 only | [CONFIRMÉ EXP-016] |
| `0x0203EA48` | main | `ReadPad` | general end-of-frame read; result at `0x020C85F4` (+2 pressed, +4 released, +6 held, +8 repeat counters) | [HYPOTHÈSE] (code read, EXP-016) |
| `0x020E5CAC` | ov2 | `CombatMain` | battle function: seeds the generator, then loops "step (`0x020E6934`), key read (`0x020E71CC`), end of frame (`0x02040030`)" | [CONFIRMÉ EXP-016] |
| `0x020FC664` | ov2 | `UpdateGun` | `(pistolet, départ, —, combat, [sp] = ligne de vue S + 0)`: burst, bullet flight, hit (EXP-019, EXP-020) | [CONFIRMÉ EXP-019]; 5th argument [CONFIRMÉ EXP-020] |
| `0x020F13A4` | ov2 | `AddHit` | `(boîte, genre, vecteur, fiche du coup ; [sp] attaque, facteur, type)`: drops a hit into the mailbox of the Robo that was hit (`objet + 0x70`), damage accumulated | [CONFIRMÉ EXP-020] |
| `0x020F1384` | ov2 | `ClearHit` | empties the mailbox (kind, `+0x10`, `+0x18`, `+0x1A`) at the end of hit handling | [CONFIRMÉ EXP-020] (writes recorded) |
| `0x020F3F78` | ov2 | `PushRobos` | `(monde, A, B)`: at the end of the step, two overlapping flat circles (radii `body + 0x238`) move apart by `(chevauchement × 0,5) × 0,1875` each; called by `0x020E6D60` | [CONFIRMÉ EXP-021] |
| `0x020E5028` | ov2 | `GetPushCircle` | `(objet, &rayon, &centre)`: center `[objet + 4]`, radius `[[objet + 0x6C] + 0x238]` | [CONFIRMÉ EXP-021] |
| `0x020E5104` | ov2 | `GetHitSphere` | `(cible, &rayon, &centre)`: center `[cible + 4]`, radius `[[cible + 0x6C] + 0x23C]` | [CONFIRMÉ EXP-020] (code read, radius recorded) |

## Data

| Address | Name | Role | Status |
|---|---|---|---|
| `0x020B77F4` | `g_overlayModeA` | state of area A: 1, 2, 3 = overlays 0, 1, 2 | [CONFIRMÉ EXP-005] |
| `0x020B77F8` | `g_overlayModeB` | state of area B: 4, 5 = overlays 3, 4 | [CONFIRMÉ EXP-005] |
| `0x020C7D68` | `g_overlaySlotB` | slot of area B `{occupé, n°}` | [HYPOTHÈSE] |
| `0x020C7D70` | `g_overlaySlotA` | slot of area A `{occupé, n°}` | [HYPOTHÈSE] |
| `0x020B1ECC` | `FX_SinCosTable` | 4096 pairs `(sin, cos)` of `s16` (1.0 = 4096), equal to `round(4096·sin/cos)`; slot = `angle >> 4` | [CONFIRMÉ EXP-010] |
| `0x020C85B0` | `g_rand` | state of the battle generator: `x` (+0), multiplier (+4), addend (+8) | [CONFIRMÉ EXP-015] |
| `0x020D0BC8` | `g_padSettings` | key settings: `+0x0C` mode (0 direct, 1 replay, 2 recording), `+0x24` cut keys | [HYPOTHÈSE] (code read; mode 0 seen, EXP-016) |
| `0x020C85F4` | `g_pad` | result of `ReadPad` | [HYPOTHÈSE] (code read, EXP-016) |
