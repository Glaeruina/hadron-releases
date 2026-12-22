-- Phase 9, sous-étape 5 (EXP-053, palier 2, relevé 1) : ce que la puce 3D dessine pendant le
-- lancement depuis le cube (dés, canon, fumée, traînée). ROM USA. Lancé par l'assistant.
--
-- Image : comme end_draw.lua pour la scène de fin. On rejoue des lancements de launch_film.lua
-- (même sauvegarde, mêmes touches) et, à des moments choisis (le canon qui apparaît, le tir et
-- le recul, la disparition, le vol, l'arrêt et l'ouverture du dé), on arrête l'émulateur :
-- gpu3d_read.py (mode serveur) recopie ce que la puce va dessiner, et on photographie l'écran.
-- À chaque tour, on note aussi l'état du canon, des dés et des effets tel qu'il va être dessiné.
--
-- Scènes (launch_film.lua) : rien (type d'intro tiré, 0 jusqu'ici), toupie (type 1 imposé),
-- chute (type 2 imposé) ; pour les deux dernières, seulement les moments de l'intro.
--
-- Moments : chaque moment est relevé une fois par scène, au premier tour où il se présente.
-- Pour un tour dessiné à l'image F (entrée de CubesRefresh ou de CubeOpenClock), relevés à la
-- fin des images F + 2 et F + 3 et captures F + 3 et F + 4 (règle d'end_draw.lua, EXP-038).
--
-- Sortie : traces/cube_draw/cube_draw.log
--   #;scène;nom                          début d'une scène (après le chargement de l'état)
--   G;image;scène;état M;k M+0x44A;décompte M+0x44C;type M+0x458;place M+0 (3);repos M+0xC (3);
--     rotY M+0x1A;échelle M+0x20 (3);alpha M+0x2C;visée 1 M+0x30,M+0x34;visée 2 M+0x50,M+0x54;
--     recul 1 M+0x38 (flottant, hex);recul 2 M+0x58 (hex);écrasement 1 M+0x3C (3);écrasement 2
--     M+0x5C (3)                         entrée de CubesRefresh (décimal sauf mention)
--   H;image;scène;dé;mode +0xD8;place +0 (3);échelle +0x38 (3);orientation +0x7C (9);
--     horloge d'ouverture +0x1E0          les deux dés, même moment
--   X;image;scène;n;genre;vie;image;échelle;place (3);vitesse (3)   chaque effet de la liste
--     [M + 0x4E4 + 0x854], même moment
--   O;image;scène;joueur;horloge (entrée, avant + 2,0);centre S+0x308 (3);S+0x74   entrée de
--     CubeOpenClock (dé ouvert)
--   A;image;scène;moment                 un moment retenu
--   B;image;VRAMCNT A..I;DISP3DCNT;DISPCNT A;BG0CNT;BLDCNT;BLDALPHA;MASTER_BRIGHT A
--   #;relevé;N;N+1 puis les lignes de Python (F, L, Y, W, R, V : gpu3d_read.py)
--   S;image;fichier                      capture (deux écrans, 256 × 384)
-- Mémoire vidéo : traces/cube_draw/vram/<N>_tex.bin, _pal.bin, _banks.bin.
-- Journal de launch_film : traces/launch_film_stage001_draw.log ; erreurs de Python :
-- traces/cube_draw/cube_draw.err (vide si tout va bien).
-- Le dossier traces/cube_draw/ doit exister (Python crée vram/).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/cube_draw.lua" "C:/hadron/rom/cra-usa.nds"

-- Relevé 2 (EXP-053, palier 4) : cube_draw2.lua pose, avant de charger ce fichier,
--   CUBE_DRAW_NAME     nom du journal (cube_draw2 → traces/cube_draw/cube_draw2.log) ;
--   CUBE_DRAW_SCENES   les noms des scènes, dans l'ordre où launch_film.lua les joue
--                      (arène par arène, puis scène par scène) ;
--   CUBE_DRAW_LIGHT    vrai : moins de moments (voir LIGHT plus bas), et des moments pour le
--                      Robo qui éclot après la fin de l'animation du dé (pose_<joueur>_<n>) ;
--   LAUNCH_FILM_ARENAS, LAUNCH_FILM_SCENES, LAUNCH_FILM_SUFFIX (launch_film.lua).
-- Sans eux : le relevé 1 (stage001 ; rien, toupie, chute).

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/cube_draw/"
local NAME = CUBE_DRAW_NAME or "cube_draw"
local LOG = DIR .. NAME .. ".log"
local ERR = DIR .. NAME .. ".err"
local VRAM = DIR .. "vram"
local REFRESH, OPEN_CLOCK = 0x020EE4C4, 0x020EE6A0
local EFFECTS = 0x4E4 + 0x854

GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

local function write(...)
  local f = assert(io.open(LOG, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

local function s32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function s16(a) return memory.read_s16_le(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32s(a, n)
  local t = {}
  for k = 0, n - 1 do t[#t + 1] = s32(a + 4 * k) end
  return table.concat(t, ";")
end

-- Les moments retenus. `intro_only` : scènes toupie et chute.
local INTRO_K = { [1] = true, [2] = true, [3] = true, [4] = true, [8] = true, [13] = true,
  [18] = true, [24] = true, [30] = true }
local FIRE_K = { [1] = true, [2] = true, [5] = true, [10] = true, [20] = true }
local VANISH_N = { [1] = true, [2] = true, [3] = true, [4] = true, [5] = true, [6] = true,
  [7] = true, [9] = true, [11] = true }
local FLIGHT_N = { [1] = true, [3] = true, [10] = true }
local OPEN_AT = { [0] = true, [2] = true, [4] = true, [10] = true, [30] = true, [60] = true,
  [90] = true, [98] = true }
-- Le jeu de moments réduit du relevé 2.
local LIGHT = CUBE_DRAW_LIGHT
if LIGHT then
  INTRO_K = { [4] = true, [13] = true }
  FIRE_K = { [1] = true, [5] = true }
  VANISH_N = { [2] = true, [5] = true }
  OPEN_AT = { [0] = true, [2] = true, [10] = true, [50] = true, [98] = true }
end
-- Les tours d'un Robo dans son dé après la fin de l'animation du dé (horloge 100,0) : il
-- éclot encore (relevé 2).
local POSE_N = { [1] = true, [10] = true, [30] = true }

local scene_name, intro_only = "?", false
local done, probe_at, shot_at = {}, {}, {}
local state_steps, flight_steps = {}, 0
local pose_calls = { [0] = 0, [1] = 0 }
local checked = false

local function moment(key)
  if done[key] then return end
  done[key] = true
  local f = emu.framecount()
  write("A", f, scene_name, key)
  probe_at[f + 2], probe_at[f + 3] = true, true
  shot_at[f + 3], shot_at[f + 4] = true, true
end

local function dice_line(m, n)
  local d = m + 0x70 + n * 0x1EC
  write("H", emu.framecount(), scene_name, n, s32(d + 0xD8), s32s(d, 3), s32s(d + 0x38, 3),
    s32s(d + 0x7C, 9), s32(d + 0x1E0))
  return s32(d + 0xD8)
end

local function effects_line(m)
  local node, n = u32(m + EFFECTS), 0
  while node ~= 0 and n < 40 do
    write("X", emu.framecount(), scene_name, n, s32(node + 0xC), s16(node + 0x8),
      s32(node + 0x10), s32(node + 0x14), s32s(node + 0x18, 3), s32s(node + 0x28, 3))
    node = u32(node + 4)
    n = n + 1
  end
end

event.on_bus_exec(function()
  local m = reg(0)
  local f = emu.framecount()
  local state, k = s32(m + 0x454), u16(m + 0x44A)
  write("G", f, scene_name, state, k, u16(m + 0x44C), u8(m + 0x458), s32s(m, 3),
    s32s(m + 0xC, 3), u16(m + 0x1A), s32s(m + 0x20, 3), u8(m + 0x2C), u16(m + 0x30),
    u16(m + 0x34), u16(m + 0x50), u16(m + 0x54), hex(u32(m + 0x38)), hex(u32(m + 0x58)),
    s32s(m + 0x3C, 3), s32s(m + 0x5C, 3))
  local mode0 = dice_line(m, 0)
  local mode1 = dice_line(m, 1)
  effects_line(m)
  state_steps[state] = (state_steps[state] or 0) + 1
  local n = state_steps[state]
  if state == 1 then
    if k == 0 and n == 1 then moment("intro_attente") end
    if k > 0 and INTRO_K[k] then moment("intro_" .. k) end
  elseif state == 2 then
    moment("decompte")
  elseif state == 3 then
    moment("visee")
  end
  if intro_only then return end
  if state == 4 and n == 1 then moment("visee_minuteur") end
  if state == 4 and k == 40 then moment("visee_40") end
  if state == 5 and FIRE_K[k] then moment("tir_" .. k) end
  if state == 6 and VANISH_N[n] then moment("disparition_" .. n) end
  if (state == 7 or state == 8 or state == 9) and n <= 2 then moment("etat_" .. state .. "_" .. n) end
  if mode0 == 4 then
    flight_steps = flight_steps + 1
    if FLIGHT_N[flight_steps] then moment("vol_" .. flight_steps) end
  end
  for _, mode in ipairs({ 6, 7, 8, 9 }) do
    if mode0 == mode then moment("de0_mode_" .. mode) end
    if mode1 == mode then moment("de1_mode_" .. mode) end
  end
end, REFRESH, "CubesRefresh")

event.on_bus_exec(function()
  local m, player, center, pos = reg(0), reg(1), reg(2), reg(3)
  local clock = s32(m + 0x70 + player * 0x1EC + 0x1E0)
  write("O", emu.framecount(), scene_name, player, clock, s32s(center, 3), s32(pos + 4))
  if intro_only then return end
  local whole = clock // 4096
  if clock % 4096 == 0 and OPEN_AT[whole] and (player == 0 or whole == 2 or whole == 60) then
    moment("ouverture_" .. player .. "_" .. whole)
  end
  -- Relevé 2 : le Robo qui éclot encore, une fois le dé ouvert effacé (horloge 100,0).
  if LIGHT and clock == 100 * 4096 then
    pose_calls[player] = pose_calls[player] + 1
    local n = pose_calls[player]
    if POSE_N[n] and (player == 0 or n == 10) then moment("pose_" .. player .. "_" .. n) end
  end
end, OPEN_CLOCK, "CubeOpenClock")

-- Registres lus côté DS par le bus de l'ARM9 (comme end_draw.lua).
local function bus_registers(n)
  local ok, line = pcall(function()
    local cnt = {}
    for a = 0x04000240, 0x04000249 do
      if a ~= 0x04000247 then cnt[#cnt + 1] = string.format("%02X", memory.read_u8(a, BUS)) end
    end
    return { "B", n, table.concat(cnt, ","),
      string.format("%08X", memory.read_u32_le(0x04000060, BUS)),
      string.format("%08X", memory.read_u32_le(0x04000000, BUS)),
      string.format("%04X", memory.read_u16_le(0x04000008, BUS)),
      string.format("%04X", memory.read_u16_le(0x04000050, BUS)),
      string.format("%04X", memory.read_u16_le(0x04000052, BUS)),
      string.format("%04X", memory.read_u16_le(0x0400006C, BUS)) }
  end)
  if ok then write(table.unpack(line)) else write("B", n, "erreur", tostring(line)) end
end

event.onframeend(function()
  local n = emu.framecount()
  if not checked then
    checked = true
    write("#", "vérification", n)
    if not gpu3d_read("head", LOG, n, ERR) then write("#", "erreur Python", n) end
  end
  if probe_at[n] then
    probe_at[n] = nil
    write("#", "relevé", n, n + 1)
    bus_registers(n)
    if not gpu3d_read("full", LOG, n, ERR, VRAM) then write("#", "erreur Python", n) end
  end
  if shot_at[n] then
    shot_at[n] = nil
    local file = DIR .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    write("S", n, file)
  end
end)

-- Les scènes, dans l'ordre où launch_film.lua les joue (celui de sa table ALL_SCENES).
local SCENES = CUBE_DRAW_SCENES or { "rien", "toupie", "chute" }
local index = 0
local load = savestate.load
savestate.load = function(...)
  index = index + 1
  scene_name = SCENES[index] or "?"
  intro_only = scene_name == "toupie" or scene_name == "chute"
  done, probe_at, shot_at, state_steps, flight_steps = {}, {}, {}, {}, 0
  pose_calls = { [0] = 0, [1] = 0 }
  checked = false
  local r = load(...)
  write("#", "scène", scene_name)
  return r
end

-- client.exit() de launch_film.lua ferme l'émulateur : le serveur de gpu3d_read.py s'arrête
-- seul quand EmuHawk se ferme.
LAUNCH_FILM_ARENAS = LAUNCH_FILM_ARENAS or { "stage001" }
LAUNCH_FILM_SCENES = LAUNCH_FILM_SCENES or SCENES
LAUNCH_FILM_SUFFIX = LAUNCH_FILM_SUFFIX or "_draw"
dofile("C:/hadron/tools/bizhawk-lua/launch_film.lua")
