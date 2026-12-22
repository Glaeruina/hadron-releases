-- Phase 9, sous-étape 4 (EXP-041, palier B, pas B4a) : la chronologie de la fin, image par
-- image, pour enchaîner la scène de fin dans le client. ROM USA. Lancé par l'assistant. Aucun appel
-- externe : tout est lu par le bus de l'ARM9.
--
-- Image : on filme la fin du combat image par image, du KO au panneau du bas, en notant à
-- chaque image où en est le jeu : la phase du combat, le pas de la scène de fin, la luminosité
-- des deux écrans (le fondu au blanc puis son retour), le mélange alpha. On photographie chaque
-- image du verdict jusqu'aux premiers pas de la scène (arrivée des textures sous le blanc).
--
-- end_film.lua sans ses captures (scènes parfaite et defaite), plus :
--   T;image;scène;phase;pas;MASTER_BRIGHT A;MASTER_BRIGHT B;BLDCNT A;BLDALPHA A;DISPCNT A;
--     DISPCNT B;POWCNT1     à la fin de chaque image, du KO à KO + LENGTH (registres en hex)
--   K;image;scène;pas;étape;compteur      chaque pas de la scène de fin (guet de 0x0200D684 :
--                                         scène + 0x2164, + 0x2168)
--   S;image;fichier                       capture (deux écrans), du verdict à verdict + SHOTS
-- Sortie : traces/end_timeline/end_timeline.log, captures traces/end_timeline/<scène>_<N>.png ;
-- journal d'end_film : traces/end_timeline/end_timeline_film.log.
-- Le dossier traces/end_timeline/ doit exister.
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/end_timeline.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
-- TIMELINE_DIR, TIMELINE_SCENES, TIMELINE_FILM : posés par un script d'appel (end_egalite.lua)
-- pour un autre dossier, d'autres scènes, un autre journal d'end_film.
local DIR = TIMELINE_DIR or "C:/hadron/traces/end_timeline/"
local COMBAT = 0x021C9A3C
local LENGTH = 1300
local SHOTS = 170

local out = assert(io.open(DIR .. "end_timeline.log", "w"))
local scene_name = "?"
local steps = 0
local ko_at = nil
local verdict_at = nil

local function hex16(addr) return string.format("%04X", memory.read_u16_le(addr, BUS)) end
local function hex32(addr) return string.format("%08X", memory.read_u32_le(addr, BUS)) end

-- Le verdict rangé (0x020E8410, comme end_film.lua) : départ des captures.
event.on_bus_exec(function()
  if verdict_at == nil then verdict_at = emu.framecount() end
end, 0x020E8410, "TimelineVerdict")

-- Chaque pas de la scène de fin.
event.on_bus_exec(function()
  steps = steps + 1
  local scene = emu.getregister("ARM9 r0")
  out:write("K;", emu.framecount(), ";", scene_name, ";", steps, ";",
    memory.read_s32_le(scene + 0x2164, BUS), ";", memory.read_s32_le(scene + 0x2168, BUS), "\n")
end, 0x0200D684, "TimelineStep")

event.onframeend(function()
  local n = emu.framecount()
  local phase = memory.read_s32_le(COMBAT + 0x34, BUS)
  if ko_at == nil and phase == 6 then ko_at = n end
  if ko_at == nil or n > ko_at + LENGTH then return end
  out:write("T;", n, ";", scene_name, ";", phase, ";", steps, ";",
    hex16(0x0400006C), ";", hex16(0x0400106C), ";", hex16(0x04000050), ";",
    hex16(0x04000052), ";", hex32(0x04000000), ";", hex32(0x04001000), ";",
    hex16(0x04000304), "\n")
  if verdict_at ~= nil and n >= verdict_at and n <= verdict_at + SHOTS then
    local file = DIR .. scene_name .. "_" .. n .. ".png"
    client.screenshot(file)
    out:write("S;", n, ";", file, "\n")
  end
end)

END_SCENES = TIMELINE_SCENES or {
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
    ko_at, verdict_at = nil, nil
    local r = load(...)
    out:write("#;scène;", scene_name, ";", emu.framecount(), "\n")
    return r
  end
end)
local exit = client.exit
pcall(function()
  client.exit = function()
    out:close()
    exit()
  end
end)
-- 40 s après le KO suffisent (panneau du bas vers KO + 770) ; A ensuite, comme end_film.
END_SHOTS = false
END_LOG = TIMELINE_FILM or "../end_timeline/end_timeline_film.log"
dofile("C:/hadron/tools/bizhawk-lua/end_film.lua")
