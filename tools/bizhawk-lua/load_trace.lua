-- Phase 5, sous-étape 4 (palier 2) : quels fichiers le jeu charge en ouvrant l'arène de test
-- (modèles du Robo en combat : model_hi ou model_lo ? jambes, armes séparées ?).
-- Sans personne devant. ROM USA.
--
-- On note le chemin passé à 0x0203F4FC (chargeur de fichiers de main, vu en Phase 2 :
-- r0 = chemin) à chaque appel, pendant 600 images après R.
--
-- Sortie : traces/load_trace.log : L;image;appelant (r14);chemin
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\load_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/load_trace.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

event.on_bus_exec(function()
  log:write("L;", emu.framecount(), ";", string.format("%08X", reg(14)), ";", read_text(reg(0)), "\n")
end, 0x0203F4FC, "Load")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
client.screenshot("C:/hadron/traces/load_trace_0600.png")
log:close()
client.exit()
