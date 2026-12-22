-- Phase 11, étape 11.3, System, partie a (EXP-067) : le film de l'écran System. ROM USA. Lancé
-- par l'assistant, la sauvegarde du développeur mise à l'abri (README, point 12) : confirmer écrit la
-- puce.
--
-- Image : comme map_film.lua. On ouvre System depuis le menu de la carte et on passe sur chaque
-- réglage (touches de system.keys), avec une photo des deux écrans à chaque image (screens.lua) ;
-- aux images choisies, l'état 2D du jeu (probe2d.lua). Au départ et à la fin, le bloc système de
-- la sauvegarde en mémoire (ce que Confirm a changé).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers system_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png           le film (screens.lua)
--   probe2d.log, system_<N>/           l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   system_start.bin, system_end.bin   0x020C9208, 0x34 octets (SaveSystemBlockGet)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/system/ HADRON_FRAMES=2460 HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/system.keys HADRON_PROBE=300,400,…
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/system_film.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = emu.framecount()
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  f:write(table.concat(bytes))
  f:close()
end
dump("system_start.bin", 0x020C9208, 0x34)

-- Partie c : le carnet des tours de l'écran System (system_film.log), à l'entrée
-- d'OptionsMenuDrawFrame (une fois avant la boucle, puis une fois par tour ; r0 = l'écran S) :
--   T;image du film;ligne (+0xC);valeur (+0x10);réglages (+0x14,+0x18,+0x1C);question (+0x34);
--     sortie (+8);+0x20;+0x30;images du tour (FramesSinceLastTick, 0x020C85AC : depuis le début du
--     tour d'avant ; ce que la lecture de la manette de fin de tour ajoute aux compteurs)
--   F;écran;en cours;sens;couleur;pas;niveau;attente   les deux fondus (S + 0x44 haut, + 0x74 bas)
--   U;taux (+0x38);phase (+0x3C)                        la couleur qui pulse
--   G;16 mots de g_pad (0x020C85F4 : +2 appuyées, +4 relâchées, +6 tenues, +8 les 12 compteurs)
--   S;image du film;r0;r1                              chaque son commun demandé (SoundCommonSePlay)
--   E;image du film                                     fin de l'écran (SystemScreenFreeAssets)
local log = assert(io.open(DIR .. "system_film.log", "w"))
log:write("#;départ;", base, "\n")
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local inside = false
event.on_bus_exec(function()
  local s = emu.getregister("ARM9 r0")
  inside = true
  log:write(table.concat({ "T", emu.framecount() - base, s32(s + 0xC), s32(s + 0x10), s32(s + 0x14),
    s32(s + 0x18), s32(s + 0x1C), s32(s + 0x34), s32(s + 8), s32(s + 0x20), s32(s + 0x30),
    s32(0x020C85AC) }, ";"), "\n")
  for _, at in ipairs({ 0x44, 0x74 }) do
    local f = s + at
    log:write(table.concat({ "F", s32(f), s32(f + 4), s32(f + 8), s32(f + 0xC), s32(f + 0x10),
      s32(f + 0x14), s32(f + 0x18) }, ";"), "\n")
  end
  log:write("U;", s32(s + 0x38), ";", s32(s + 0x3C), "\n")
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
end, 0x0214861C, "SystemFilmTour")
event.on_bus_exec(function()
  if inside then
    log:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0203609C, "SystemFilmSound")
event.on_bus_exec(function()
  inside = false
  log:write("E;", emu.framecount() - base, "\n")
end, 0x02148518, "SystemFilmEnd")
-- Partie d1d : la fin d'image de chaque tour (FrameEnd, juste après l'attente des VBlank et la
-- copie des écritures en file : l'appel de ReadPad, FrameEndReadPadAt) :
--   R;image du film
event.on_bus_exec(function()
  if inside then log:write("R;", emu.framecount() - base, "\n") end
end, 0x0204004C, "SystemFilmFrameEnd")

local exit = client.exit
client.exit = function()
  dump("system_end.bin", 0x020C9208, 0x34)
  log:close()
  exit()
end

FILM_SCENE = "system"
PROBE2D_AT = { system = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
