-- 12.5, M3 (EXP-073) : la sonde de la salissure. ROM USA. Lancé par l'assistant après la
-- téléportation (teleport.lua → npc_one_hp.lua, HADRON_SCRIPT=soil_probe.lua), avec les touches
-- du pilote.
--
-- Image : un mouchard posé sur le seau de boue. Chaque fois que le jeu salit un Robo (SoilRobo,
-- 0x020E4FAC, overlay 2), on note qui, quoi, combien, et d'où vient l'appel.
--
-- Sortie (<HADRON_OUT>soil_probe.log) :
--   #;départ;image de l'émulateur
--   S;image du film;Robo (r0 − 0x304, hexa);genre (r1);quantité (r2);mode (r3);appelant (lr, hexa)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local base = emu.framecount()
local log = assert(io.open(DIR .. "soil_probe.log", "w"))
log:write("#;départ;", base, "\n")

-- L'adresse appartient à l'overlay 2 : on ne note que si son entrée est bien celle de SoilRobo
-- (la taille des Robos lue en 0x020E78B0, comme npc_one_hp.lua).
event.on_bus_exec(function()
  if memory.read_u32_le(0x020E78B0, BUS) ~= 0x3ACC then return end
  log:write(string.format("S;%d;%08X;%d;%d;%d;%08X\n", emu.framecount() - base,
    emu.getregister("ARM9 r0") - 0x304, emu.getregister("ARM9 r1"), emu.getregister("ARM9 r2"),
    emu.getregister("ARM9 r3"), emu.getregister("ARM9 r14")))
  log:flush()
end, 0x020E4FAC, "SoilProbe")

-- HADRON_WATCH (facultatif, hexadécimal) : une adresse dont chaque écriture est notée :
--   W;image du film;valeur lue après l'écriture (u16);pc (hexa);lr (hexa)
local watch = tonumber(os.getenv("HADRON_WATCH") or "", 16)
if watch then
  event.on_bus_write(function()
    log:write(string.format("W;%d;%d;%08X;%08X\n", emu.framecount() - base,
      memory.read_u16_le(watch, BUS), emu.getregister("ARM9 r15"), emu.getregister("ARM9 r14")))
    log:flush()
  end, watch, "SoilWatch", BUS)
end

dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
