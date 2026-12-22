-- Phase 8, sous-étape 1, pas 4 : où le jeu lit-il le nom du corps équipé ?
-- Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- 0x02096A20 (main) charge une fiche perform : r0 = catégorie, r1 = adresse du nom
-- ("SP_07", "gun001"…), r2 = destination ; il colle préfixe + nom + ".bin" (code lu).
-- On note chaque appel pendant l'ouverture de l'arène de test (R depuis le garage), avec
-- l'appelant (r14) et les 0x80 octets qui entourent le nom (de nom − 0x40 à nom + 0x40),
-- pour voir dans quelle structure il vit.
--
-- Sortie : traces/loadout_probe.log
--   A;image;catégorie;adresse du nom;appelant;nom
--   M;adresse de départ;octets en hexadécimal (0x80)

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/loadout_probe.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end

local function read_text(addr)
  local chars = {}
  for i = 0, 31 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local function dump(addr)
  local bytes = {}
  for i = 0, 0x7F do
    bytes[#bytes + 1] = string.format("%02X", memory.read_u8(addr + i, BUS))
  end
  log:write("M;", string.format("%08X", addr), ";", table.concat(bytes), "\n")
end

event.on_bus_exec(function()
  local name = reg(1)
  log:write("A;", emu.framecount(), ";", reg(0), ";", string.format("%08X", name), ";",
    string.format("%08X", reg(14)), ";", read_text(name), "\n")
  dump(name - 0x40)
end, 0x02096A20, "LoadPerform")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 120 do emu.frameadvance() end
log:close()
client.exit()
