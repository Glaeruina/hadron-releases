-- 12.4 (EXP-073, d5) : les tirages du générateur commun dans une fenêtre d'images (qui tire
-- entre le tour du verdict et le choix de la pose de fin ?). ROM USA. Lancé par l'assistant,
-- configuration à part.
--
-- Image : chaque appel de la fonction de tirage (RandNext, 0x0203FF74, programme principal)
-- est noté avec son appelant, son maximum et l'état du générateur avant le tirage.
--
-- Sortie : <HADRON_OUT>rand_calls.log
--   N;image de l'émulateur;appelant (lr);max (r0);état avant (0x020C85B0)
--   S;image de l'émulateur;appelant (lr);graine (r0)     (RandSeed, 0x0203FFC8)
--   P;image;VCOUNT;KEYINPUT brut;tenues d'avant (ReadPad, 0x0203EA48)
-- seulement de HADRON_RAND_FROM à HADRON_RAND_TO (images de l'émulateur).
-- Puis le script HADRON_NEXT (screens.lua par défaut).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local FROM = tonumber(os.getenv("HADRON_RAND_FROM") or "0")
local TO = tonumber(os.getenv("HADRON_RAND_TO") or "0")
local RAND = 0x020C85B0
local log = assert(io.open(DIR .. "rand_calls.log", "w"))

event.on_bus_exec(function()
  local now = emu.framecount()
  if now < FROM or now > TO then return end
  log:write("N;", now, ";", string.format("%08X", emu.getregister("ARM9 r14")), ";",
    emu.getregister("ARM9 r0"), ";", string.format("%08X", memory.read_u32_le(RAND, BUS)), "\n")
  log:flush()
end, 0x0203FF74, "RandCalls")

-- S;image;appelant (lr);graine (r0) : les semailles (RandSeed, 0x0203FFC8).
event.on_bus_exec(function()
  local now = emu.framecount()
  if now < FROM or now > TO then return end
  log:write("S;", now, ";", string.format("%08X", emu.getregister("ARM9 r14")), ";",
    string.format("%08X", emu.getregister("ARM9 r0")), "\n")
  log:flush()
end, 0x0203FFC8, "RandSeedCalls")

-- P;image;VCOUNT;KEYINPUT (brut, bits à 0 = appuyé);tenues de la lecture d'avant (g_pad + 6) :
-- chaque lecture de la manette (ReadPad, 0x0203EA48).
event.on_bus_exec(function()
  local now = emu.framecount()
  if now < FROM or now > TO then return end
  log:write("P;", now, ";", memory.read_u16_le(0x04000006, BUS), ";",
    string.format("%04X", memory.read_u16_le(0x04000130, BUS)), ";",
    string.format("%04X", memory.read_u16_le(0x020C85FA, BUS)), "\n")
  log:flush()
end, 0x0203EA48, "ReadPadCalls")

dofile("C:/hadron/tools/bizhawk-lua/" .. (os.getenv("HADRON_NEXT") or "screens.lua"))
