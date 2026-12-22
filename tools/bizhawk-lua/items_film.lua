-- Phase 11, étape 11.3, Items, partie a (EXP-067) : le film de l'écran Items (la visionneuse
-- PartsViewerMain(1), état 10 de GameFlowLoop), ouvert depuis la carte. ROM USA. Lancé par l'assistant,
-- la sauvegarde du développeur mise à l'abri (README, point 12) : Items n'écrit rien, BizHawk
-- réécrit la puce en fermant.
--
-- Image : comme notes_film.lua (une photo des deux écrans à chaque image, l'état 2D aux images
-- choisies). Avec HADRON_UNLOCK=1, tous les objets du catalogue sont possédés (choix du
-- développeur : voir le défilement de la liste et chaque modèle) ; dans la mémoire de
-- l'émulateur seulement.
--
-- Déblocage (HADRON_UNLOCK=1), une fois au départ : les 30 octets de drapeaux des objets
-- (0x020CB58D = bloc 0x020CB4E8 + 0xA5, un par ligne du catalogue, EXP-067 Notes) reçoivent les
-- bits 0x0F, ceux des objets possédés de la sauvegarde ; la liste ne compte que le bit 1
-- (PartListCountInGroup(0xE, 2, 0)).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers items_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png    le film (screens.lua)
--   probe2d.log, items_<N>/     l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   items.log                   #;départ;image de l'émulateur;déblocage (carnet des tours plus bas)
--                               D;drapeaux des 30 objets au départ (avant déblocage), en hexa
--                               V;image;mode (r0 à l'entrée de PartsViewerMain, 0x02146FC8)
--                               S;image;r0;r1        SoundCommonSePlay (0x0203609C)
--                               C;image;r0;r1;r2     SoundCuePlay (0x02035EA0)
--                               B;image;MASTER_BRIGHT des moteurs A et B, à chaque fin d'image
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/items/ HADRON_FRAMES=… HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/items.keys HADRON_PROBE=…
--   [HADRON_UNLOCK=1]
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/items_film.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "items.log", "w"))
log:write("#;départ;", base, ";déblocage;", unlock and 1 or 0, "\n")

local FLAGS = 0x020CB58D
local d = { "D" }
for k = 0, 29 do
  d[#d + 1] = string.format("%02X", memory.read_u8(FLAGS + k, BUS))
  if unlock then memory.write_u8(FLAGS + k, memory.read_u8(FLAGS + k, BUS) | 0x0F, BUS) end
end
log:write(table.concat(d, ";"), "\n")

local inside = false
event.on_bus_exec(function()
  inside = true
  log:write("V;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n")
end, 0x02146FC8, "ItemsFilmMain")
event.on_bus_exec(function()
  if inside then
    log:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0203609C, "ItemsFilmSound")
event.on_bus_exec(function()
  if inside then
    log:write("C;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), ";", emu.getregister("ARM9 r2"), "\n")
  end
end, 0x02035EA0, "ItemsFilmCue")
event.onframeend(function()
  if inside then
    log:write("B;", emu.framecount() - base, ";", memory.read_u16_le(0x0400006C, BUS), ";",
      memory.read_u16_le(0x0400106C, BUS), "\n")
  end
end, "ItemsFilmBright")

-- Partie c : le carnet des tours de la visionneuse (items.log), à l'entrée de
-- PartsViewerFrameEnd (0x02146EF0 ; r0 = la vue V ; une fois par tour, après le pas et les
-- fondus, avant la lecture de la manette) :
--   T;image du film;sortie (+8);entrée montrée (+0x3A84);liste : entrées, lignes visibles,
--     curseur, ligne du haut, tours tenus, sons permis (ListMenu = [0x020DD264] : +0x978, +0x97C,
--     +0x980, +0x988, +0x994, +0x9A8);état secondaire de la scène (+0x3AAC + 0x1900 : 10 =
--     caméra libre);FramesSinceLastTick (0x020C85AC)
--   F;écran;en cours;sens;couleur;pas;niveau;attente   les deux fondus (V + 0x44, + 0x74)
--   G;16 mots de g_pad (0x020C85F4) : la manette lue par ce tour
--   R;image du film                                     fin d'image (FrameEnd, ReadPad, 0x0204004C)
--   E;image du film                                     sortie de la boucle (0x021472A0)
local function s32(a) return memory.read_s32_le(a, BUS) end
event.on_bus_exec(function()
  local v = emu.getregister("ARM9 r0")
  local lm = memory.read_u32_le(0x020DD264, BUS)
  local t = { "T", emu.framecount() - base, s32(v + 8), s32(v + 0x3A84) }
  for _, o in ipairs({ 0x978, 0x97C, 0x980, 0x988, 0x994, 0x9A8 }) do t[#t + 1] = s32(lm + o) end
  t[#t + 1] = s32(v + 0x3AAC + 0x1900)
  t[#t + 1] = s32(0x020C85AC)
  log:write(table.concat(t, ";"), "\n")
  for _, at in ipairs({ 0x44, 0x74 }) do
    local f = v + at
    log:write(table.concat({ "F", s32(f), s32(f + 4), s32(f + 8), s32(f + 0xC), s32(f + 0x10),
      s32(f + 0x14), s32(f + 0x18) }, ";"), "\n")
  end
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
end, 0x02146EF0, "ItemsFilmTour")
event.on_bus_exec(function()
  if inside then log:write("R;", emu.framecount() - base, "\n") end
end, 0x0204004C, "ItemsFilmFrameEnd")
event.on_bus_exec(function()
  inside = false
  log:write("E;", emu.framecount() - base, "\n")
end, 0x021472A0, "ItemsFilmEnd")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

FILM_SCENE = "items"
PROBE2D_AT = { items = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
