-- Phase 11, étape 11.3, Garage, G1 partie d (EXP-067) : la 3D du menu du Garage (le diorama porté
-- et le Robo de l'équipement, sur l'écran du bas), relevée sur le film garage_menu.keys. ROM USA.
-- Lancé par l'assistant avec une configuration de BizHawk à part (--config) : la sauvegarde du
-- développeur n'est jamais touchée.
--
-- Image : comme battle_view.lua. À chaque image, la caméra des menus et la place du Robo ; aux
-- images choisies, la puce 3D (gpu3d.lua en mode serveur) et les matrices des 20 os du Robo.
--
-- Adresses [CRA][code lu, docs/re/systems/garage-menu.md] : 0x020E9588 GarageSceneRun (r0 = la
-- fiche) ; 0x0210A8F0 GarageFrameUpdateLogic (r0 = la scène G) ; 0x0204DE7C GarageSceneShutdown ;
-- G + 0x130D0 le contrôleur de caméra (sa caméra courante en +0xC), G + 0xC430 le Robo (HiRobo).
--
-- Sortie (dossier <HADRON_OUT>, et son sous-dossier vram/ à créer avant) : garage_view.log
--   #;départ;image de l'émulateur;déblocage
--   V;image;fiche                         entrée dans GarageSceneRun
--   C;image;mode;mode de caméra (contrôleur +0, +4)            début de chaque tour
--   E;image                               GarageSceneShutdown
--   K;image;drapeaux;œil ×3;visé ×3;haut ×3;distance;angles ×4;sin;cos;près;loin  fin d'image
--   P;image;place ×3;décalage du bassin ×3;5 lecteurs (image, drapeaux, longueur, vitesse)
--   J;image;os;matrice 4×3 de dessin (+0xB8 du nœud, 12 mots)     aux images de HADRON_GPU
--   #;relevé;image  puis les lignes de Python (F, L, Y, W, R, V) : la puce à la fin de l'image
--   screens.log, <image>.png : screens.lua (HADRON_SHOTS : photos de contrôle)
-- Variables : HADRON_OUT, HADRON_KEYS, HADRON_FRAMES, HADRON_SHOTS, HADRON_GPU (images des relevés
--   de la puce, virgules), HADRON_SERVER (le dossier du lecteur Python, un par émulateur).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = false
local LOG = DIR .. "garage_view.log"
local ERR = DIR .. "garage_view.err"
local VRAM = DIR .. "vram"

GPU3D_SERVER = os.getenv("HADRON_SERVER") or "C:/hadron/traces/bizhawk/gpu3d"
GPU3D_MATCH = "garage_view.lua"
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

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function hex(v) return string.format("%X", v) end
local function ram(p) return p >= 0x02000000 and p < 0x02400000 end

local inside, scene = false, nil
event.on_bus_exec(function()
  inside = true
  w("V", emu.framecount() - base, hex(emu.getregister("ARM9 r0")))
end, 0x020E9588, "GarageViewRun")

event.on_bus_exec(function()
  if not inside then return end
  scene = emu.getregister("ARM9 r0")
  w("C", emu.framecount() - base, s32(scene + 0x130D0), s32(scene + 0x130D4))
end, 0x0210A8F0, "GarageViewTour")

event.on_bus_exec(function()
  inside = false
  w("E", emu.framecount() - base)
end, 0x0204DE7C, "GarageViewEnd")

event.onframeend(function()
  local n = emu.framecount()
  if inside and scene then
    local cam, robo = scene + 0x130D0 + 0xC, scene + 0xC430
    local row = { "K", n - base, hex(u32(cam)) }
    for k = 0, 8 do row[#row + 1] = s32(cam + 4 + 4 * k) end
    row[#row + 1] = s32(cam + 0x4C)
    for k = 0, 3 do row[#row + 1] = memory.read_u16_le(cam + 0x50 + 2 * k, BUS) end
    for k = 0, 3 do row[#row + 1] = s32(cam + 0x58 + 4 * k) end
    w(table.unpack(row))
    row = { "P", n - base }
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
  if gpu_at[n] then
    gpu_at[n] = nil
    if inside and scene then
      local robo = scene + 0xC430
      for j = 0, 19 do
        local row = { "J", n - base, j }
        for k = 0, 11 do row[#row + 1] = s32(robo + 0x6C + 0x1F0 * j + 0xB8 + 4 * k) end
        w(table.unpack(row))
      end
    end
    w("#", "relevé", n - base)
    flush()
    if not gpu3d_read("full", LOG, n - base, ERR, VRAM) then w("#", "erreur Python", n - base) end
  end
end, "GarageViewFrame")

local exit = client.exit
client.exit = function()
  flush()
  gpu3d_stop()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
