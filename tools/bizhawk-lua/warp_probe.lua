-- Phase 12, étape 12.3, partie c2 (EXP-072) : quand le jeu teste-t-il le passage devant le
-- joueur (AdvActorCheckMapWarp) ? ROM USA. Lancé par l'assistant, configuration à part.
--
-- Image : on écoute la porte du test de passage pendant une visite de maps_visit.lua, et on
-- note à chaque appel l'état du directeur, le fondu du haut et le personnage testé.
--
-- Sortie : <HADRON_OUT>warp_probe.log :
--   W;image;état (D + 0x1CC);fondu du haut actif (D + 0x10CC + 4);D + 0x1A6;personnage (r0, hexa);
--     libre (+0x63);x;y (+0x68, +0x6C, fx32);orientation (+0x8C);D + 4 (déclencheur parti)
--   S;image;état                     chaque entrée d'AdvScriptRun (état 0xC), pour situer
-- Lancement : comme maps_visit.lua (HADRON_DUMP=1, HADRON_MAPS=5), avec
--   "--lua=C:/hadron/tools/bizhawk-lua/warp_probe.lua".

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local probe = assert(io.open(OUT .. "warp_probe.log", "w"))
local base0 = emu.framecount()
local function u8(a) return memory.read_u8(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end

event.on_bus_exec(function()
  local d = u32(0x02167190)
  local a = emu.getregister("ARM9 r0")
  probe:write(table.concat({ "W", emu.framecount() - base0, s32(d + 0x1CC), s32(d + 0x10CC + 4),
    u8(d + 0x1A6), string.format("%08X", a), u8(a + 0x63), s32(a + 0x68), s32(a + 0x6C),
    s32(a + 0x8C), string.format("%08X", u32(d + 4)) }, ";"), "\n")
  probe:flush()
end, 0x02149794, "WarpProbeCheck")

dofile("C:/hadron/tools/bizhawk-lua/maps_visit.lua")
