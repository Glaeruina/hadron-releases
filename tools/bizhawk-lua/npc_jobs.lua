-- Phase 11, étape 11.4 (EXP-070, restes de la fiche du mode 3, 2026-12-02) : la file de tâches du
-- présentoir pendant les pages Enemy du film de la défaite. But : expliquer la pose qui part deux
-- tours plus tard que l'arrêt des animations, et la fin du glissement de la caméra, à
-- l'ouverture d'une fiche (GaragePartListOpenKind). ROM USA. Lancé par l'assistant avec une
-- configuration de BizHawk à part.
--
-- Image : on note, à chaque tour, quelle tâche la file lance (la première), et ce que contient
-- la file quand une fiche s'ouvre. L'overlay 0 (Garage) et l'overlay 2 (combat) partagent les
-- mêmes adresses : un guet de l'overlay 0 vérifie d'abord le mot attendu (lu dans ov000.bin).
--
-- Sortie : <HADRON_OUT>npc_jobs.log
--   #;départ;image de l'émulateur
--   J;image;file;nombre;rappel 1;rappel 2;…   entrée de JobQueueRunHead (0x020E43F8, ov000)
--   O;image;genre                             entrée de GaragePartListOpenKind (0x020E9200, ov000)
--   H;image;vider;écran précédent;écran demandé (+4 du descripteur);mode (+8 de la scène)
--                                             entrée de HubSceneOpenScreen (0x020033BC, main)
--   P;image;lr                                entrée de PartViewJobBodyPose (0x020FAD08, ov000)
--   D;image;Robo;body_state;image de l'animation du corps;drapeaux;vitesse
--                                             entrée de EndDrawBody (0x020F70BC, ov000), images
--                                             1700 à 1800 (avant l'avance de ce tour)
-- Variables : HADRON_OUT (dossier existant), plus celles de npc_one_hp.lua et de npc_film.lua.
local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local log = assert(io.open(DIR .. "npc_jobs.log", "w"))
local base = emu.framecount()
log:write("#;départ;", base, "\n")
log:flush()

local function f() return emu.framecount() - base end
local function reg(r) return emu.getregister("ARM9 " .. r) end
local function hex(v) return string.format("%08X", v) end
-- Le guet ne vaut que si l'overlay 0 est en place à cette adresse.
local function ov000(addr, word) return memory.read_u32_le(addr, BUS) == word end

event.on_bus_exec(function()
  if not ov000(0x020E43F8, 0xE92D4030) then return end
  local q = reg("r0")
  local n = memory.read_s32_le(q + 8, BUS)
  local parts = { "J", f(), hex(q), n }
  for k = 0, math.min(n, 8) - 1 do parts[#parts + 1] = hex(memory.read_u32_le(q + 0xC + 8 * k, BUS)) end
  log:write(table.concat(parts, ";"), "\n")
end, 0x020E43F8, "JobQueueRunHead")

event.on_bus_exec(function()
  if not ov000(0x020E9200, 0xE92D41F0) then return end
  log:write("O;", f(), ";", reg("r0"), "\n")
end, 0x020E9200, "GaragePartListOpenKind")

event.on_bus_exec(function()
  local desc, scene = reg("r2"), reg("r3")
  log:write("H;", f(), ";", reg("r0"), ";", reg("r1"), ";", memory.read_s32_le(desc + 4, BUS), ";",
    memory.read_s32_le(scene + 8, BUS), "\n")
end, 0x020033BC, "HubSceneOpenScreen")

event.on_bus_exec(function()
  if not ov000(0x020E43F8, 0xE92D4030) then return end
  log:write("P;", f(), ";", hex(reg("r14")), "\n")
end, 0x020FAD08, "PartViewJobBodyPose")

-- D;image;Robo;body_state;image de l'animation;drapeaux;vitesse : entrée de EndDrawBody
-- (0x020F70BC, ov000), images 1700 à 1800 seulement (le départ de la respiration d'une fiche).
event.on_bus_exec(function()
  if not ov000(0x020F70BC, 0xE92D4070) then return end
  local n = f()
  if n < 1700 or n > 1800 then return end
  local robo = reg("r0")
  local anim = robo + 0x293C
  local obj = memory.read_u32_le(anim, BUS)
  local frame = obj ~= 0 and memory.read_s32_le(obj, BUS) or -1
  log:write("D;", n, ";", hex(robo), ";", hex(memory.read_u32_le(robo, BUS)), ";", frame, ";",
    memory.read_u32_le(anim + 4, BUS), ";", memory.read_s32_le(anim + 12, BUS), "\n")
end, 0x020F70BC, "EndDrawBody")

event.onexit(function() log:close() end)

dofile("C:/hadron/tools/bizhawk-lua/npc_one_hp.lua")
