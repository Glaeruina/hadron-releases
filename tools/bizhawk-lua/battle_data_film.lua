-- Phase 11, étape 11.3, Battle Data, partie a (EXP-067) : le film de l'écran Battle Data (la
-- visionneuse PartsViewerMain(0), état 9 de GameFlowLoop), ouvert depuis la carte. ROM USA. Lancé
-- par l'assistant avec une configuration de BizHawk à part (--config, dossier des sauvegardes à soi) :
-- la sauvegarde du développeur n'est jamais touchée.
--
-- Image : comme items_film.lua (une photo des deux écrans à chaque image, l'état 2D aux images
-- choisies). Avec HADRON_UNLOCK=1, toutes les pièces des six onglets sont possédées (choix du
-- développeur, comme pour Items : voir le défilement et chaque modèle) ; dans la mémoire de
-- l'émulateur seulement.
--
-- Déblocage (HADRON_UNLOCK=1), une fois au départ : la table des pièces possédées du mode
-- histoire (0x020CB5CC = bloc de partie + 0xE4, ModeOwnedPartsGet ; PartFlags : corps +0 (58),
-- gun +0x3A (63), bombes +0x79 (53), pods +0xAE (56), jambes +0xE6 (27), arènes +0x101 (49),
-- un octet par rang du catalogue) : chaque octet non nul reçoit les bits 0x0F, ceux des pièces
-- possédées de la sauvegarde du développeur (les octets nuls, lignes sans pièce dans sa
-- sauvegarde, restent nuls : [HYPOTHÈSE] le bit 0 marque une ligne qui existe).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers battle_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png    le film (screens.lua)
--   probe2d.log, battle_<N>/    l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   battle.log                  #;départ;image de l'émulateur;déblocage
--                               D;genre;drapeaux de la table au départ (avant déblocage), en hexa
--                               V;image;mode (r0 à l'entrée de PartsViewerMain, 0x02146FC8)
--                               S;image;r0;r1        SoundCommonSePlay (0x0203609C)
--                               C;image;r0;r1;r2     SoundCuePlay (0x02035EA0)
--                               B;image;MASTER_BRIGHT des moteurs A et B, à chaque fin d'image
--                               T, F, G, R, E        le carnet des tours (plus bas)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/battle/ HADRON_FRAMES=… HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/battle_data.keys HADRON_PROBE=…
--   [HADRON_UNLOCK=1]
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/battle_data_film.lua"
--   "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"
-- « all » (M6-c0, lot g) : les octets nuls aussi (les pièces « Illegal », absentes de la partie).
local all = os.getenv("HADRON_UNLOCK") == "all"

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "battle.log", "w"))
log:write("#;départ;", base, ";déblocage;", all and 2 or unlock and 1 or 0, "\n")

local OWNED = 0x020CB5CC
local GENRES = { { 5, 0, 58 }, { 8, 0x3A, 63 }, { 9, 0x79, 53 }, { 10, 0xAE, 56 }, { 11, 0xE6, 27 },
  { 12, 0x101, 49 } }
for _, g in ipairs(GENRES) do
  local d = { "D", g[1] }
  for k = 0, g[3] - 1 do
    local a = OWNED + g[2] + k
    local v = memory.read_u8(a, BUS)
    d[#d + 1] = string.format("%02X", v)
    if all or unlock and v ~= 0 then memory.write_u8(a, v | 0x0F, BUS) end
  end
  log:write(table.concat(d, ";"), "\n")
end

local inside = false
event.on_bus_exec(function()
  inside = true
  log:write("V;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n")
end, 0x02146FC8, "BattleFilmMain")
event.on_bus_exec(function()
  if inside then
    log:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0203609C, "BattleFilmSound")
event.on_bus_exec(function()
  if inside then
    log:write("C;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), ";", emu.getregister("ARM9 r2"), "\n")
  end
end, 0x02035EA0, "BattleFilmCue")
event.onframeend(function()
  if inside then
    log:write("B;", emu.framecount() - base, ";", memory.read_u16_le(0x0400006C, BUS), ";",
      memory.read_u16_le(0x0400106C, BUS), "\n")
  end
end, "BattleFilmBright")

-- Le carnet des tours, à l'entrée de PartsViewerFrameEnd (0x02146EF0 ; r0 = la vue V), comme
-- items_film.lua, avec l'onglet et la fiche de joueur en plus à la fin :
--   T;image du film;sortie (+8);entrée montrée (+0x3A84);liste : entrées, lignes visibles,
--     curseur, ligne du haut, tours tenus, sons permis (ListMenu = [0x020DD264] : +0x978, +0x97C,
--     +0x980, +0x988, +0x994, +0x9A8);état secondaire de la scène (+0x3AAC + 0x1900);
--     FramesSinceLastTick (0x020C85AC);onglet (+0x3A74);fiche de joueur (+0x3A70)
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
  t[#t + 1] = s32(v + 0x3A74)
  t[#t + 1] = s32(v + 0x3A70)
  log:write(table.concat(t, ";"), "\n")
  for _, at in ipairs({ 0x44, 0x74 }) do
    local f = v + at
    log:write(table.concat({ "F", s32(f), s32(f + 4), s32(f + 8), s32(f + 0xC), s32(f + 0x10),
      s32(f + 0x14), s32(f + 0x18) }, ";"), "\n")
  end
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
end, 0x02146EF0, "BattleFilmTour")
event.on_bus_exec(function()
  if inside then log:write("R;", emu.framecount() - base, "\n") end
end, 0x0204004C, "BattleFilmFrameEnd")
-- Partie d2d : l'échange des tampons 3D et sa ligne de balayage (l'écriture du registre
-- SWAP_BUFFERS, 0x04000540, quelle que soit la fonction qui l'écrit) :
--   W;image du film;VCOUNT (0x04000006)
event.on_bus_write(function()
  if inside then
    log:write("W;", emu.framecount() - base, ";", memory.read_u16_le(0x04000006, BUS), "\n")
  end
end, 0x04000540, "BattleFilmSwap")
event.on_bus_exec(function()
  inside = false
  log:write("E;", emu.framecount() - base, "\n")
end, 0x021472A0, "BattleFilmEnd")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

FILM_SCENE = "battle"
PROBE2D_AT = { battle = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
