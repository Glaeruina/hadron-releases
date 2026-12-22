-- Phase 9, sous-étape 4 (EXP-041, palier B, pas B2) : le Robo de la scène de fin, exploration.
-- ROM USA. Lancé par l'assistant. Aucun appel externe.
--
-- Image : on ne connaît pas encore l'objet Robo de la scène de fin (overlay 0, alloué à part,
-- en [scène + 0x2118] + 0x194). On en recopie 0x3000 octets à quelques pas de la scène, pour y
-- chercher sa place (0 ; 14,0 ; 0 dans stage001), son orientation et l'horloge de son
-- animation (WIN_SF en victoire, DOWN_M en défaite).
--
-- end_film.lua sans captures (scènes parfaite et defaite) ; un guet à l'entrée de la mise en
-- scène (0x0200D684) compte les pas de la scène et, aux pas de AT, écrit :
--   R;image;scène;pas;adresse;mots (0xC00 mots de 32 bits à partir de l'objet Robo, signés)
--   A;image;scène;pas;adresse;mots (16 mots de l'objet d'animation pointé par Robo + 0x293C)
-- Sortie : traces/end_film/end_robot.log (journal d'end_film : end_robot_film.log).
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_robot.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local out = assert(io.open("C:/hadron/traces/end_film/end_robot.log", "w"))
local AT = { [1] = true, [2] = true, [3] = true, [30] = true, [61] = true, [62] = true,
  [77] = true, [78] = true, [79] = true, [100] = true, [140] = true, [200] = true, [400] = true }
local steps = 0
local scene_name = "?"

event.on_bus_exec(function()
  steps = steps + 1
  if not AT[steps] then return end
  -- L'objet Robo est alloué à part : son adresse est rangée en scène + 0x2118 (0x0200DE8C).
  local base = memory.read_u32_le(emu.getregister("ARM9 r0") + 0x2118, BUS) + 0x194
  local t = {}
  for k = 0, 0xBFF do t[#t + 1] = memory.read_s32_le(base + 4 * k, BUS) end
  out:write("R;", emu.framecount(), ";", scene_name, ";", steps, ";",
    string.format("%08X", base), ";", table.concat(t, ";"), "\n")
  -- L'objet d'animation de la pose de fin (pointé par Robo + 0x293C) : 16 mots.
  local anim = memory.read_u32_le(base + 0x293C, BUS)
  local a = {}
  for k = 0, 15 do a[#a + 1] = memory.read_s32_le(anim + 4 * k, BUS) end
  out:write("A;", emu.framecount(), ";", scene_name, ";", steps, ";",
    string.format("%08X", anim), ";", table.concat(a, ";"), "\n")
end, 0x0200D684, "EndRobot")

END_SCENES = {
  { name = "parfaite", foe_hp = 1, our_hp = nil, mute = true },
  { name = "defaite", foe_hp = nil, our_hp = 1, mute = false },
}
local index = 0
local load = savestate.load
pcall(function()
  savestate.load = function(...)
    index = index + 1
    scene_name = END_SCENES[index] and END_SCENES[index].name or "?"
    steps = 0
    return load(...)
  end
end)
local exit = client.exit
pcall(function()
  client.exit = function()
    out:close()
    exit()
  end
end)
END_SHOTS = false
END_LOG = "end_robot_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
