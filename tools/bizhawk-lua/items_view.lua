-- Phase 11, étape 11.3, Items, partie b (EXP-067) : l'objet en 3D de l'écran Items (la
-- visionneuse PartsViewerMain(1), scène commune HubScene en mode 2). ROM USA. Lancé par l'assistant,
-- la sauvegarde du développeur mise à l'abri (README, point 12).
--
-- Image : on rejoue un film de touches (comme items_film.lua) et, à chaque image, on recopie
-- l'état de l'objet montré (ItemView : drapeaux, angles, matrice, lecteurs d'animation), la
-- caméra des menus et la file de tâches de la scène. Aux images choisies, un seul lecteur
-- Python (gpu3d.lua en mode serveur) recopie ce que la puce 3D va dessiner.
--
-- Adresses [CRA][code lu, docs/re/systems/item-view.md] :
--   0x02146FC8 PartsViewerMain (r0 = mode) : entrée dans la visionneuse ;
--   0x02004B28 HubSceneUpdate (r0 = la scène de 0x1A4C) : la file, lue avant le tour ;
--   scène +0x18BC → liens : +0x0C ItemView, +0x1C caméra ; scène +0x18C0 → file de tâches.
--
-- Sortie (dossier <HADRON_OUT>, et son sous-dossier vram/ à créer avant) :
--   items_view.log
--     #;départ;image de l'émulateur;déblocage
--     V;image;mode                      entrée dans PartsViewerMain
--     Q;image;scène;+4;+8;+0x10;+0x1900;occupée;vide;nombre;rappel 1..6   avant HubSceneUpdate
--     E;image                           PartsViewerFrameEnd (0x02146EF0) : fin du tour
--     I;image;objet;drapeaux;+4;+8;tangage;lacet;matrice ×9;fiche;4 lecteurs (pointeur,
--       image, drapeaux, longueur, vitesse ; ordre +0x60 +0x70 +0x80 +0x90)        fin d'image
--     K;image;drapeaux;œil ×3;visé ×3;haut ×3;distance;angles ×4;sin;cos;près;loin   fin d'image
--     #;relevé;image  puis les lignes de Python (F, L, Y, W, R, V) : la puce à la fin de l'image
--   screens.log, <image>.png : screens.lua (HADRON_SHOTS : photos de contrôle)
--   items_view.err : sortie de Python
-- Variables : HADRON_OUT, HADRON_KEYS, HADRON_FRAMES, HADRON_SHOTS (screens.lua),
--   HADRON_UNLOCK=1 (tous les objets possédés, comme items_film.lua), HADRON_GPU (images des
--   relevés de la puce, séparées par des virgules).
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/items_view/unlock/ HADRON_FRAMES=2900
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/items_unlock.keys HADRON_UNLOCK=1
--   HADRON_GPU=… "C:/Emulators/BizHawk/EmuHawk.exe"
--   "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/items_view.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"
local LOG = DIR .. "items_view.log"
local ERR = DIR .. "items_view.err"
local VRAM = DIR .. "vram"

GPU3D_SERVER = "C:/hadron/traces/bizhawk/gpu3d"
GPU3D_MATCH = "items_view.lua"
dofile("C:/hadron/tools/bizhawk-lua/gpu3d.lua")

-- Les lignes attendent dans un tampon ; on le vide avant chaque appel de Python (qui ajoute
-- ses lignes au même journal) et à la fin.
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

local FLAGS = 0x020CB58D
if unlock then
  for k = 0, 29 do memory.write_u8(FLAGS + k, memory.read_u8(FLAGS + k, BUS) | 0x0F, BUS) end
end

local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function hex(v) return string.format("%X", v) end
local function name(a)
  local t = {}
  for k = 0, 15 do
    local c = memory.read_u8(a + k, BUS)
    if c == 0 then break end
    t[#t + 1] = string.char(c)
  end
  return table.concat(t)
end

local inside, scene = false, nil
event.on_bus_exec(function()
  inside = true
  w("V", emu.framecount() - base, emu.getregister("ARM9 r0"))
end, 0x02146FC8, "ItemsViewMain")

event.on_bus_exec(function()
  if not inside then return end
  scene = emu.getregister("ARM9 r0")
  local q = u32(scene + 0x18C0)
  local row = { "Q", emu.framecount() - base, hex(scene), s32(scene + 4), s32(scene + 8),
    s32(scene + 0x10), s32(scene + 0x1900), s32(q), s32(q + 4), s32(q + 8) }
  for k = 0, 5 do row[#row + 1] = hex(u32(q + 0xC + 8 * k)) end
  w(table.unpack(row))
end, 0x02004B28, "ItemsViewHub")

-- La fin du tour (dessin du curseur, échange des tampons 3D) : l'image où le tour se termine.
event.on_bus_exec(function()
  if inside then w("E", emu.framecount() - base) end
end, 0x02146EF0, "ItemsViewEnd")

event.onframeend(function()
  local n = emu.framecount()
  if inside and scene then
    local links = u32(scene + 0x18BC)
    local item, cam = u32(links + 0xC), u32(links + 0x1C)
    if item >= 0x02000000 and item < 0x02400000 then
      local row = { "I", n - base, hex(item), hex(u32(item)), s32(item + 4), s32(item + 8),
        memory.read_u16_le(item + 0xA0, BUS), memory.read_u16_le(item + 0xA2, BUS) }
      for k = 0, 8 do row[#row + 1] = s32(item + 0xA8 + 4 * k) end
      local sheet = u32(item + 0xF0)
      row[#row + 1] = (sheet >= 0x02000000 and sheet < 0x02400000) and name(sheet) or "-"
      for _, off in ipairs({ 0x60, 0x70, 0x80, 0x90 }) do
        local p = u32(item + off)
        local frame = (p >= 0x02000000 and p < 0x02400000) and s32(p) or 0
        row[#row + 1] = hex(p)
        row[#row + 1] = frame
        row[#row + 1] = hex(u32(item + off + 4))
        row[#row + 1] = s32(item + off + 8)
        row[#row + 1] = s32(item + off + 12)
      end
      w(table.unpack(row))
    end
    if cam >= 0x02000000 and cam < 0x02400000 then
      local row = { "K", n - base, hex(u32(cam)) }
      for k = 0, 8 do row[#row + 1] = s32(cam + 4 + 4 * k) end
      row[#row + 1] = s32(cam + 0x4C)
      for k = 0, 3 do row[#row + 1] = memory.read_u16_le(cam + 0x50 + 2 * k, BUS) end
      for k = 0, 3 do row[#row + 1] = s32(cam + 0x58 + 4 * k) end
      w(table.unpack(row))
    end
  end
  if gpu_at[n] then
    gpu_at[n] = nil
    w("#", "relevé", n - base)
    flush()
    if not gpu3d_read("full", LOG, n - base, ERR, VRAM) then w("#", "erreur Python", n - base) end
  end
end, "ItemsViewFrame")

local exit = client.exit
client.exit = function()
  flush()
  gpu3d_stop()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
