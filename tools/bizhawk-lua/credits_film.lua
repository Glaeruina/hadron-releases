-- Phase 12, étape 12.6, partie G1 (EXP-073) : le carnet du générique de fin (EndingCreditsRun,
-- état du jeu 0x13), après une téléportation (teleport.lua, npc_one_hp.lua avec
-- HADRON_SCRIPT=credits_film.lua). ROM USA. Lancé par l'assistant (teleport_movie.sh,
-- HADRON_MOVIE_SCRIPT=credits_film.lua).
--
-- Image : un greffier assis à côté du projectionniste : à chaque image du générique, il note où
-- en sont les deux pistes de commandes et les six calques ; les touches sont rejouées par
-- screens.lua (le film du pilote).
--
-- Sortie (<HADRON_OUT>credits.log, images comptées comme celles de screens.lua) :
--   #;départ;image de l'émulateur
--   E;image;état de la scène (*r1) ;pour chaque piste 0 et 1 : compteur ; synchro ; position
--       (adresse de sa commande courante, hexa)
--   L;image;n° du calque (0 à 5) ;BG (+0) ;x (+0x20) ;y (+0x2C) ;mouvement (+0x38, +0x3C) ;
--       alpha (+0x40) ;fondu (+0x4C, +0x50)
-- Chaque ligne à l'entrée du pas de la scène (0x02155280, une fois par image), le contexte r0
-- (0x6CC octets : pistes en +0, calques de 0x54 octets en +0x18).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local STEP = 0x02155280
local base = emu.framecount()
local log = assert(io.open(DIR .. "credits.log", "w"))
log:write("#;départ;", base, "\n")

local function f() return emu.framecount() - base end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end

event.on_bus_exec(function()
  -- La même adresse appartient à un autre overlay hors du générique : « stmdb sp!, {r4-r11, lr} »
  -- puis « sub sp, sp, #0x3c ».
  if u32(STEP) ~= 0xE92D4FF0 or u32(STEP + 4) ~= 0xE24DD03C then return end
  local ctx, state = emu.getregister("ARM9 r0"), emu.getregister("ARM9 r1")
  local line = { "E", f(), s32(state) }
  for t = 0, 1 do
    local p = ctx + t * 0xC
    line[#line + 1] = s32(p)
    line[#line + 1] = s32(p + 4)
    line[#line + 1] = hex(u32(p + 8))
  end
  log:write(table.concat(line, ";"), "\n")
  for k = 0, 5 do
    local p = ctx + 0x18 + k * 0x54
    log:write(table.concat({ "L", f(), k, s32(p), s32(p + 0x20), s32(p + 0x2C), s32(p + 0x38),
      s32(p + 0x3C), s32(p + 0x40), s32(p + 0x4C), s32(p + 0x50) }, ";"), "\n")
  end
end, STEP, "CreditsStep")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
