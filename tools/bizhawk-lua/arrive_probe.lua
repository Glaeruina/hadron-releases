-- Phase 12, étape 12.3, partie c1 (EXP-072) : qui pose le héros à l'arrivée par le billet de
-- ChangeMap (état 0x19) ? ROM USA. Lancé par l'assistant, configuration à part (mkconfig.py).
--
-- Image : on écoute deux portes, le calcul du point d'approche (AdvMarkerApproachPoints) et la
-- pose d'un personnage (AdvActorWarp), pendant une visite de maps_visit.lua, en notant qui
-- appelle (lr) et l'état du directeur.
--
-- Sortie : <HADRON_OUT>arrive_probe.log : W;image;fonction;lr (hexa);état;r1;r2 (r0 = la case
-- du passage ou le personnage).
-- Lancement : comme maps_visit.lua, avec HADRON_MAPS=40, et
--   "--lua=C:/hadron/tools/bizhawk-lua/arrive_probe.lua".

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local probe = assert(io.open(OUT .. "arrive_probe.log", "w"))
local base0 = emu.framecount()
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hook(addr, name)
  event.on_bus_exec(function()
    local d = memory.read_u32_le(0x02167190, BUS)
    local state = (d >= 0x02000000 and d < 0x02400000) and memory.read_s32_le(d + 0x1CC, BUS) or -1
    probe:write(table.concat({ "W", emu.framecount() - base0, name,
      string.format("%08X", emu.getregister("ARM9 r14")), state,
      string.format("%08X", reg(0)), reg(1), reg(2) }, ";"), "\n")
    probe:flush()
  end, addr, "ArriveProbe" .. name)
end
hook(0x0212EA28, "AdvMarkerApproachPoints")
hook(0x02131AB0, "AdvActorWarp")

dofile("C:/hadron/tools/bizhawk-lua/maps_visit.lua")
