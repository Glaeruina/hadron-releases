-- Phase 9, sous-étape 4 (EXP-041, palier B, pas B3a) : ce que la puce 3D dessine pendant la
-- scène de fin. ROM USA. Lancé par l'assistant.
--
-- Image : comme raster_probe.lua pour le combat. À quelques pas de la scène de fin, on arrête
-- l'émulateur et un seul appel Python (gpu3d_read.py full) recopie ce que la puce 3D va
-- dessiner : polygones et sommets, lampes et matériau courant, registres du dessin, mémoire
-- des textures et des palettes. On photographie l'écran qui en sort. On note aussi la saleté
-- des pièces de notre Robo (sauvegarde), qui choisit sans doute leurs textures (`_HD`).
--
-- end_film.lua sans ses captures en rafale, scènes parfaite et defaite. Un guet à l'entrée de
-- la mise en scène (0x0200D684, une fois par pas de la scène) compte les pas ; pour un pas de
-- AT commencé à l'image F, relevés à la fin des images F + 2 et F + 3 (le dessin relevé à la
-- fin de N vient du pas commencé à N − 2 ou N − 3, EXP-038) et captures F + 3 et F + 4 (la
-- liste relevée à la fin de N est à l'écran à N + 1).
--
-- Sortie : traces/end_draw/end_draw.log
--   #;scène;nom                        début d'une scène (après le chargement de l'état)
--   K;image;scène;étape;compteur;rail  chaque pas de la scène (scène + 0x2164, + 0x2168, image
--                                      du rail = 1er mot de l'objet d'animation de la caméra :
--                                      non relu ici, voir end_camera.log ; ici : 0)
--   D;image;scène;pas;corps(12 u16);pistolet(2);bombe(2);pod(2);jambes(4)
--                                      compteurs et niveaux de saleté (0x020CB768…, memory-map)
--   B;image;VRAMCNT A..I;DISP3DCNT;DISPCNT A;BG0CNT;BLDCNT;BLDALPHA;MASTER_BRIGHT A
--   #;relevé;N;N+1 puis les lignes de Python (F, L, Y, W, R, V : gpu3d_read.py)
--   S;image;fichier                    capture (deux écrans, 256 × 384)
-- Mémoire vidéo : traces/end_draw/vram/<N>_tex.bin, _pal.bin, _banks.bin.
-- Journal d'end_film : traces/end_draw/end_draw_film.log ; erreurs de Python :
-- traces/end_draw/end_draw.err (vide si tout va bien).
-- Le dossier traces/end_draw/ doit exister (Python crée vram/).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_draw.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
-- Réglages d'un script d'appel (end_dirt.lua) : END_DRAW_DIR (dossier de sortie, sous traces/),
-- END_DRAW_SCENES (scènes d'end_film), END_DRAW_AFTER_LOAD (fonction appelée avec le nom de la
-- scène juste après le chargement de l'état).
local DIR = "C:/hadron/traces/" .. (END_DRAW_DIR or "end_draw") .. "/"
local LOG = DIR .. "end_draw.log"
local ERR = DIR .. "end_draw.err"
local VRAM = DIR .. "vram"
-- Les pas relevés, par scène : début et milieu du rail, bout du rail, glissade, caméra
-- immobile (départ de la pose), pose en cours, dernière image tenue.
local AT = {
  parfaite = { [2] = true, [30] = true, [61] = true, [70] = true, [78] = true, [79] = true,
    [110] = true, [150] = true, [300] = true },
  defaite = { [2] = true, [30] = true, [61] = true, [62] = true, [100] = true },
}

dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

-- Le journal est rouvert à chaque écriture : Python y ajoute ses lignes entre deux.
local function write(...)
  local f = assert(io.open(LOG, "a"))
  f:write(table.concat({ ... }, ";"), "\n")
  f:close()
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

local scene_name = "?"
local steps = 0
local probe_at = {}  -- image → vrai : relevé à la fin de cette image
local shot_at = {}   -- image → vrai : capture à la fin de cette image
local checked = false

local function u16s(addr, n)
  local t = {}
  for k = 0, n - 1 do t[#t + 1] = memory.read_u16_le(addr + 2 * k, BUS) end
  return table.concat(t, ",")
end

local function dirt(n)
  write("D", emu.framecount(), scene_name, n, u16s(0x020CB768, 12), u16s(0x020CBCCC, 2),
    u16s(0x020CBDB0, 2), u16s(0x020CBE90, 2), u16s(0x020CBF48, 4))
end

-- Registres lus côté DS par le bus de l'ARM9 (comme pickup_film.lua), pour vérifier ceux que
-- Python lit dans melonDS.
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

-- Chaque pas de la scène de fin.
event.on_bus_exec(function()
  steps = steps + 1
  local scene = emu.getregister("ARM9 r0")
  local f = emu.framecount()
  write("K", f, scene_name, steps, memory.read_s32_le(scene + 0x2164, BUS),
    memory.read_s32_le(scene + 0x2168, BUS), 0)
  local at = AT[scene_name]
  if at and at[steps] then
    dirt(steps)
    probe_at[f + 2], probe_at[f + 3] = true, true
    shot_at[f + 3], shot_at[f + 4] = true, true
  end
end, 0x0200D684, "EndDraw")

event.onframeend(function()
  local n = emu.framecount()
  -- Une fois par scène, pendant le combat (lampes du combat : le motif que cherche Python s'il
  -- doit retrouver l'objet GPU3D), on vérifie l'adresse gardée.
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

END_SCENES = END_DRAW_SCENES or {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = END_SCENES[index] and END_SCENES[index].name or "?"
    steps = 0
    checked = false
    probe_at, shot_at = {}, {}
    local r = load(...)
    write("#", "scène", scene_name)
    if END_DRAW_AFTER_LOAD then END_DRAW_AFTER_LOAD(scene_name) end
    return r
  end
end)
END_SHOTS = false
END_LOG = "../" .. (END_DRAW_DIR or "end_draw") .. "/end_draw_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
