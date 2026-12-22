-- Phase 11, étape 11.3, Battle Data, partie d2e1 (EXP-067) : le Robo d'exposition en 3D de
-- l'écran Battle Data (la visionneuse PartsViewerMain(0), scène commune HubScene en mode 3).
-- ROM USA. Lancé par l'assistant avec une configuration de BizHawk à part (--config) : la sauvegarde
-- du développeur n'est jamais touchée.
--
-- Image : comme items_view.lua. On rejoue le film de touches et, à chaque tour, on recopie la
-- file de tâches et l'état du Robo ; à chaque image, la caméra, la place du Robo et les lecteurs
-- d'animation ; aux images choisies, la puce 3D (gpu3d.lua en mode serveur) et les matrices des
-- 20 os du Robo.
--
-- Adresses [CRA][code lu, docs/re/systems/part-view.md] :
--   0x02146FC8 PartsViewerMain (r0 = mode) ; 0x02004B28 HubSceneUpdate (r0 = la scène) ;
--   0x02146EF0 PartsViewerFrameEnd ; scène +0x18BC → liens (GarageInfoLinks) : +4 le Robo
--   (HiRobo), +0x1C la caméra ; scène +0x18C0 → la file de tâches.
--
-- Sortie (dossier <HADRON_OUT>, et son sous-dossier vram/ à créer avant) : battle_view.log
--   #;départ;image de l'émulateur;déblocage
--   V;image;mode                         entrée dans PartsViewerMain
--   Q;image;scène;+4;+8;+0x10;+0x1900;écran +0x18C4;occupée;vide;nombre;rappel 1..8
--     avant HubSceneUpdate (le début du tour)
--   S;image;5 états des pièces (+0 à +0x10);bits +0x2BBC;pose +0x2B94;5 « animée » (+0x2B74…);
--     attente +0x2BAC                      avant HubSceneUpdate
--   E;image                              PartsViewerFrameEnd : fin du tour
--   K;image;drapeaux;œil ×3;visé ×3;haut ×3;distance;angles ×4;sin;cos;près;loin  fin d'image
--   P;image;place ×3;décalage du bassin ×3;5 lecteurs (image, drapeaux, longueur, vitesse ;
--     ordre corps, gun, bombe, pod, jambes)                                        fin d'image
--   T;image;plateau : drapeaux;angle (+6);4 lecteurs (image, drapeaux, longueur)  fin d'image
--   J;image;os;matrice 4×3 de dessin (+0xB8 du nœud, 12 mots)     aux images de HADRON_GPU
--   #;relevé;image  puis les lignes de Python (F, L, Y, W, R, V) : la puce à la fin de l'image
--   screens.log, <image>.png : screens.lua (HADRON_SHOTS : photos de contrôle)
-- Variables : HADRON_OUT, HADRON_KEYS, HADRON_FRAMES, HADRON_SHOTS, HADRON_UNLOCK=1 (toutes les
--   pièces, comme battle_data_film.lua), HADRON_GPU (images des relevés de la puce, virgules),
--   HADRON_SERVER (le dossier du lecteur Python, un par émulateur).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"
local LOG = DIR .. "battle_view.log"
local ERR = DIR .. "battle_view.err"
local VRAM = DIR .. "vram"

GPU3D_SERVER = os.getenv("HADRON_SERVER") or "C:/hadron/traces/bizhawk/gpu3d"
GPU3D_MATCH = "battle_view.lua"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

local pending = {}
local function w(...) pending[#pending + 1] = table.concat({ ... }, ";") end
local function flush()
  local f = assert(io.open(LOG, "a"))
  if #pending > 0 then f:write(table.concat(pending, "\n"), "\n") end
  f:close()
  pending = {}
end
do
  local f = assert(io.open(LOG, "w"))
  f:close()
end

local base = emu.framecount()
local gpu_at = {}
for n in (os.getenv("HADRON_GPU") or ""):gmatch("%d+") do gpu_at[base + tonumber(n)] = true end
w("#", "départ", base, "déblocage", unlock and 1 or 0)

-- Le déblocage de battle_data_film.lua : 0x0F sur chaque octet non nul de la table des pièces
-- possédées du mode histoire.
local OWNED = 0x020CB5CC
if unlock then
  for k = 0, 0x131 do
    local v = memory.read_u8(OWNED + k, BUS)
    if v ~= 0 then memory.write_u8(OWNED + k, v | 0x0F, BUS) end
  end
end

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function hex(v) return string.format("%X", v) end
local function ram(p) return p >= 0x02000000 and p < 0x02400000 end

local inside, scene = false, nil
event.on_bus_exec(function()
  inside = true
  w("V", emu.framecount() - base, emu.getregister("ARM9 r0"))
end, 0x02146FC8, "BattleViewMain")

event.on_bus_exec(function()
  if not inside then return end
  scene = emu.getregister("ARM9 r0")
  local q = u32(scene + 0x18C0)
  local row = { "Q", emu.framecount() - base, hex(scene), s32(scene + 4), s32(scene + 8),
    s32(scene + 0x10), s32(scene + 0x1900), s32(scene + 0x18C4), s32(q), s32(q + 4), s32(q + 8) }
  for k = 0, 7 do row[#row + 1] = hex(u32(q + 0xC + 8 * k)) end
  w(table.unpack(row))
  local robo = u32(u32(scene + 0x18BC) + 4)
  if ram(robo) then
    local s = { "S", emu.framecount() - base }
    for k = 0, 4 do s[#s + 1] = s32(robo + 4 * k) end
    s[#s + 1] = hex(u32(robo + 0x2BBC))
    s[#s + 1] = s32(robo + 0x2B94)
    for k = 0, 4 do s[#s + 1] = s32(robo + 0x2B74 + 4 * k) end
    s[#s + 1] = hex(u32(robo + 0x2BAC))
    w(table.unpack(s))
  end
end, 0x02004B28, "BattleViewHub")

event.on_bus_exec(function()
  if inside then w("E", emu.framecount() - base) end
end, 0x02146EF0, "BattleViewEnd")

event.on_bus_exec(function()
  inside = false
end, 0x021472A0, "BattleViewOut")

event.onframeend(function()
  local n = emu.framecount()
  if inside and scene then
    local links = u32(scene + 0x18BC)
    local robo, cam = u32(links + 4), u32(links + 0x1C)
    if ram(cam) then
      local row = { "K", n - base, hex(u32(cam)) }
      for k = 0, 8 do row[#row + 1] = s32(cam + 4 + 4 * k) end
      row[#row + 1] = s32(cam + 0x4C)
      for k = 0, 3 do row[#row + 1] = memory.read_u16_le(cam + 0x50 + 2 * k, BUS) end
      for k = 0, 3 do row[#row + 1] = s32(cam + 0x58 + 4 * k) end
      w(table.unpack(row))
    end
    local tt = u32(links + 0x18)
    if ram(tt) then
      -- Le plateau tournant (arènes) : drapeaux, angle (+6), ses 4 lecteurs (+0x60 +0x70
      -- +0x80 +0x90 : image, drapeaux, longueur).
      local row = { "T", n - base, hex(u32(tt)), memory.read_u16_le(tt + 6, BUS) }
      for _, off in ipairs({ 0x60, 0x70, 0x80, 0x90 }) do
        local obj = u32(tt + off)
        row[#row + 1] = ram(obj) and s32(obj) or 0
        row[#row + 1] = hex(u32(tt + off + 4))
        row[#row + 1] = s32(tt + off + 8)
      end
      w(table.unpack(row))
    end
    if ram(robo) then
      local row = { "P", n - base }
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x272C + 4 * k) end
      for k = 0, 2 do row[#row + 1] = s32(robo + 0x2B88 + 4 * k) end
      for k = 0, 4 do
        local p = robo + 0x293C + 0x10 * k
        local obj = u32(p)
        row[#row + 1] = ram(obj) and s32(obj) or 0
        row[#row + 1] = hex(u32(p + 4))
        row[#row + 1] = s32(p + 8)
        row[#row + 1] = s32(p + 12)
      end
      w(table.unpack(row))
    end
  end
  if gpu_at[n] then
    gpu_at[n] = nil
    if inside and scene then
      local robo = u32(u32(scene + 0x18BC) + 4)
      if ram(robo) then
        for j = 0, 19 do
          local row = { "J", n - base, j }
          for k = 0, 11 do row[#row + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
          w(table.unpack(row))
        end
      end
    end
    w("#", "relevé", n - base)
    flush()
    if not gpu3d_read("full", LOG, n - base, ERR, VRAM) then w("#", "erreur Python", n - base) end
  end
end, "BattleViewFrame")

local exit = client.exit
client.exit = function()
  flush()
  gpu3d_stop()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
