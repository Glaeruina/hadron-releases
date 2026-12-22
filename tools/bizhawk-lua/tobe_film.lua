-- Phase 12, étape 12.6, partie T1 (EXP-073) : le carnet de l'écran « à suivre »
-- (ToBeContinuedScreenRun, état du jeu 0x14, PlayMovie 7 au jour 21 dans player_room), après une
-- téléportation (teleport.lua, npc_one_hp.lua avec HADRON_SCRIPT=tobe_film.lua). ROM USA. Lancé
-- par l'assistant (teleport_movie.sh, HADRON_MOVIE_SCRIPT=tobe_film.lua).
--
-- Image : un greffier à côté de l'écran ; à chaque image, il note où en est l'écran (son état,
-- son compteur, le choix, les tâches en cours, le fondu, l'appel différé). Les touches sont
-- rejouées par screens.lua (le film du pilote).
--
-- Sortie (<HADRON_OUT>tobe.log, images comptées comme celles de screens.lua) :
--   #;départ;image de l'émulateur
--   E;image;+0 (libre) ;+4 (tâches) ;+8 (fini) ;+0xC (état) ;+0x10 (compteur) ;+0x14 (choix) ;
--     fondu +0x2034 (actif ; valeur fx32 ; temps) ;appel différé +0x205C (actif ; attente) ;
--     MASTER_BRIGHT A ; MASTER_BRIGHT B
-- Chaque ligne à l'entrée du pas de l'écran (0x021518A0, une fois par image), r0 = le contexte
-- (0x2258 octets).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local STEP = 0x021518A0
local base = emu.framecount()
local log = assert(io.open(DIR .. "tobe.log", "w"))
log:write("#;départ;", base, "\n")

local function f() return emu.framecount() - base end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end

event.on_bus_exec(function()
  -- La même adresse appartient à d'autres overlays : « stmdb sp!, {r4, lr} », « mov r4, r0 »,
  -- « bl 0x02150F88 ».
  if u32(STEP) ~= 0xE92D4010 or u32(STEP + 4) ~= 0xE1A04000 or u32(STEP + 8) ~= 0xEBFFFDB6 then
    return
  end
  local c = emu.getregister("ARM9 r0")
  log:write(table.concat({ "E", f(), s32(c), s32(c + 4), s32(c + 8), s32(c + 0xC), s32(c + 0x10),
    s32(c + 0x14), s32(c + 0x2034), s32(c + 0x2038), s32(c + 0x203C), s32(c + 0x205C),
    s32(c + 0x2060), memory.read_u16_le(0x0400006C, BUS), memory.read_u16_le(0x0400106C, BUS) },
    ";"), "\n")
end, STEP, "TobeStep")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
