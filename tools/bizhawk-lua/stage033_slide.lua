-- Phase 9, sous-étape 5 (à part : la simulation de stage033). ROM USA.
--
-- Image : le film des jambes de arena_shots.lua dans stage033 diverge d'un trait à l'image 5345,
-- quand le Robo se met à marcher et glisse contre un obstacle. On rejoue le même film et, autour
-- de cette image seulement, on note ce que fait le glissement du jeu (les crochets de
-- slide_trace.lua, EXP-018 relevé 4).
--
-- Sortie : traces/slide033/leg_leg001_stage033.log (le film, pour vérifier qu'il est le même
-- que traces/shots/leg_leg001_stage033.log) et traces/slide033/slide.log (décimaux signés) :
--   P;image;S;position (3);élan (3);drapeau S+1;état S+4      avant IntegrateMotion (0x020F8BBC)
--   U;image;S;rayon;centre de départ (3);centre d'arrivée (3);position (3);élan (3)  (0x020F8C54)
--   Q;image;S;position (3);élan (3);normale du mur S+0xAC (3)  après le glissement (0x020F93C0)
-- Le dossier traces/slide033/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\stage033_slide.lua ...\rom\cra-usa.nds

local FIRST, LAST = 5330, 5380
local BUS = "ARM9 System Bus"
local slide_log = assert(io.open("C:/hadron/traces/slide033/slide.log", "w"))

local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function vec(addr)
  return table.concat({ s32(u32(addr)), s32(u32(addr + 4)), s32(u32(addr + 8)) }, ";")
end
local function s8(addr)
  local v = memory.read_u8(addr, BUS)
  if v >= 0x80 then return v - 0x100 end
  return v
end
local function armed()
  local f = emu.framecount()
  return f >= FIRST and f <= LAST
end

event.on_bus_exec(function()
  if not armed() then return end
  local s = reg(9)
  slide_log:write(table.concat({ "P", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    memory.read_u8(s + 1, BUS), s8(s + 4) }, ";"), "\n")
end, 0x020F8BBC, "SlideIn")
event.on_bus_exec(function()
  if not armed() then return end
  local sp, s = reg(13), reg(9)
  slide_log:write(table.concat({ "U", emu.framecount(), s, s32(u32(sp + 0x108)),
    vec(sp + 0x1FC), vec(sp + 0x1F0), vec(s + 0x70), vec(s + 0x7C) }, ";"), "\n")
end, 0x020F8C54, "SlideBubble")
event.on_bus_exec(function()
  if not armed() then return end
  local s = reg(9)
  slide_log:write(table.concat({ "Q", emu.framecount(), s, vec(s + 0x70), vec(s + 0x7C),
    vec(s + 0xAC) }, ";"), "\n")
  slide_log:flush()
end, 0x020F93C0, "SlideOut")

ARENAS = { "stage033" }
SWEEP_ONLY = { "leg;leg001" }
SWEEP_LIST = "C:/hadron/traces/shots/sheets.txt"
SWEEP_OUT = "slide033/"
dofile("C:/hadron/tools/bizhawk-lua/sweep_film.lua")
