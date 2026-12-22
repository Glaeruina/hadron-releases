-- Phase 11, étape 11.3, Notes, partie a (EXP-067) : le film de l'écran Notes (les conseils,
-- AdviceScreenRun), ouvert depuis la carte. ROM USA. Lancé par l'assistant, la sauvegarde du
-- développeur mise à l'abri (README, point 12) : Notes n'écrit rien, BizHawk réécrit la puce en
-- fermant.
--
-- Image : comme system_film.lua (une photo des deux écrans à chaque image, l'état 2D aux images
-- choisies). Avec HADRON_UNLOCK=1, on glisse en plus de faux tampons dans le carnet de la partie
-- juste avant que l'écran fasse sa liste (choix du développeur : voir les rubriques que sa
-- sauvegarde, au jour 2, ne montre pas) ; dans la mémoire de l'émulateur seulement.
--
-- Déblocage (HADRON_UNLOCK=1), à chaque entrée d'AdviceListBuild (0x0212CF1C) :
--   le jour (0x020D0828, partie + 0x5340, AdvScriptCmdSetDay)   ← 1000 (seuil des entrées)
--   variable 0x38 (0x020CE40C + 4 × 0x38)                          ← 1 (l'entrée 999)
--   variables 0x3B et 0x3C                                         ← 0x55555555 (un bit sur deux :
--                                                                    des films ouverts, des « ??? »)
-- et, dans PartInfoGetByName, à la lecture de l'octet des drapeaux (0x02044060, r8 + r2), pour la
-- catégorie 0xE (r7) pendant la liste (jusqu'à ListMenuSetWindowRect, 0x0212D22C) : bits 0 et 1
-- posés (ITM27 : Movies ; ITM08 : Mission Battle).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers notes_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png    le film (screens.lua)
--   probe2d.log, notes_<N>/     l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   notes.log                   L;image du film;jour, 0x38, 0x3B, 0x3C lus à l'entrée de la liste
--                               (avant déblocage) ; P;image;n° de la pièce débloquée
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/notes/ HADRON_FRAMES=… HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/notes.keys HADRON_PROBE=…
--   [HADRON_UNLOCK=1]
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/notes_film.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "notes.log", "w"))
log:write("#;départ;", base, ";déblocage;", unlock and 1 or 0, "\n")

local DAY = 0x020D0828
local function var(n) return 0x020CE40C + 4 * n end

local in_list = false
event.on_bus_exec(function()
  in_list = true
  log:write(table.concat({ "L", emu.framecount() - base, memory.read_s32_le(DAY, BUS),
    memory.read_u32_le(var(0x38), BUS), memory.read_u32_le(var(0x3B), BUS),
    memory.read_u32_le(var(0x3C), BUS) }, ";"), "\n")
  if unlock then
    memory.write_s32_le(DAY, 1000, BUS)
    memory.write_u32_le(var(0x38), 1, BUS)
    memory.write_u32_le(var(0x3B), 0x55555555, BUS)
    memory.write_u32_le(var(0x3C), 0x55555555, BUS)
  end
end, 0x0212CF1C, "NotesFilmList")
event.on_bus_exec(function() in_list = false end, 0x0212D22C, "NotesFilmListEnd")
if unlock then
  event.on_bus_exec(function()
    if in_list and emu.getregister("ARM9 r7") == 0xE then
      local item = emu.getregister("ARM9 r8") + emu.getregister("ARM9 r2")
      memory.write_u8(item, memory.read_u8(item, BUS) | 3, BUS)
      log:write("P;", emu.framecount() - base, ";", emu.getregister("ARM9 r2"), "\n")
    end
  end, 0x02044060, "NotesFilmItem")
end

-- Partie c : le carnet des tours (notes.log), pendant AdviceScreenRun seulement.
--   A;image;les 27 mots de la mémoire de l'écran (AdviceState, r0 à l'entrée d'AdviceScreenRun)
--   T;image;niveau (+4);listes (+8 ×4);curseurs (+0x30 ×4);défilements (+0x40 ×4);onglets
--     (+0x50, +0x58, +0x60);entrée affichée (r10);portrait (r9);page ([sp + 8]);pages
--     ([sp + 0xC]);toucher ([sp + 0x98], demi-mot);liste : entrées, lignes visibles, curseur, ligne
--     du haut, tours tenus, sons permis (ListMenu = système de texte du haut + 0x110C : +0x978,
--     +0x97C, +0x980, +0x988, +0x994, +0x9A8);FramesSinceLastTick (0x020C85AC)
--     à l'entrée d'AdviceScreenFrame (0x0212D40C ; r0 = l'écran, sp = celui d'AdviceScreenRun :
--     cadre de 0x150 octets) : une fois avant le fondu d'entrée, puis une fois par tour
--   G;16 mots de g_pad (0x020C85F4), juste après T
--   S;image;r0;r1        SoundCommonSePlay (0x0203609C)
--   C;image;r0;r1;r2     SoundCuePlay (0x02035EA0)
--   R;image              fin d'image (FrameEnd, lecture de la manette, 0x0204004C)
--   B;image;MASTER_BRIGHT du moteur A;du moteur B   à la fin de chaque image de l'émulateur
--   E;image;code de sortie (r11 à l'entrée d'AdviceScreenFree, 0x0212D2A0)
local inside = false
local function s32(a) return memory.read_s32_le(a, BUS) end
event.on_bus_exec(function()
  inside = true
  local st = emu.getregister("ARM9 r0")
  local words = { "A", emu.framecount() - base }
  for k = 0, 26 do words[#words + 1] = s32(st + 4 * k) end
  log:write(table.concat(words, ";"), "\n")
end, 0x0212DDE0, "NotesFilmRun")
event.on_bus_exec(function()
  local scr = emu.getregister("ARM9 r0")
  local st = memory.read_u32_le(scr, BUS)
  local sp = emu.getregister("ARM9 r13")
  local lm = memory.read_u32_le(scr + 0xA04, BUS) + 0x110C
  local t = { "T", emu.framecount() - base, s32(st + 4) }
  for _, o in ipairs({ 0x8, 0xC, 0x10, 0x14, 0x30, 0x34, 0x38, 0x3C, 0x40, 0x44, 0x48, 0x4C,
    0x50, 0x58, 0x60 }) do t[#t + 1] = s32(st + o) end
  t[#t + 1] = emu.getregister("ARM9 r10")
  t[#t + 1] = emu.getregister("ARM9 r9")
  t[#t + 1] = s32(sp + 8)
  t[#t + 1] = s32(sp + 0xC)
  t[#t + 1] = memory.read_s16_le(sp + 0x98, BUS)
  for _, o in ipairs({ 0x978, 0x97C, 0x980, 0x988, 0x994, 0x9A8 }) do t[#t + 1] = s32(lm + o) end
  t[#t + 1] = s32(0x020C85AC)
  log:write(table.concat(t, ";"), "\n")
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
end, 0x0212D40C, "NotesFilmFrame")
event.on_bus_exec(function()
  if inside then
    log:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0203609C, "NotesFilmSound")
event.on_bus_exec(function()
  if inside then
    log:write("C;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), ";", emu.getregister("ARM9 r2"), "\n")
  end
end, 0x02035EA0, "NotesFilmCue")
event.on_bus_exec(function()
  if inside then log:write("R;", emu.framecount() - base, "\n") end
end, 0x0204004C, "NotesFilmFrameEnd")
event.on_bus_exec(function()
  log:write("E;", emu.framecount() - base, ";", emu.getregister("ARM9 r11"), "\n")
  inside = false
end, 0x0212D2A0, "NotesFilmEnd")
event.onframeend(function()
  if inside then
    log:write("B;", emu.framecount() - base, ";", memory.read_u16_le(0x0400006C, BUS), ";",
      memory.read_u16_le(0x0400106C, BUS), "\n")
  end
end, "NotesFilmBright")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

FILM_SCENE = "notes"
PROBE2D_AT = { notes = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
