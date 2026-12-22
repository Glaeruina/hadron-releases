-- Phase 8, sous-étape 1, pas 4 : quelle copie du nom "SP_07" décide du corps chargé ?
-- Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- Pour chaque adresse candidate (trouvées par loadout_origin.lua au départ) : on recharge la
-- sauvegarde, on écrit "LR_01" (5 lettres, comme "SP_07") à cette adresse, on appuie sur R,
-- et on note le nom passé à 0x02096A20 pour la catégorie 5 (la fiche du corps). Une passe
-- témoin sans écriture d'abord.
--
-- Sortie : traces/loadout_poke.log
--   P;adresse écrite (ou "aucune");corps chargé pour notre Robo;corps de l'adversaire

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/loadout_poke.log"
local BUS = "ARM9 System Bus"
local CANDIDATES = {
  0x020B733C, 0x020B7344, 0x020BB45C, 0x020BFBCC, 0x020CC014, 0x020CC3E4, 0x021D1378,
  0x0220DD68,
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end

local function read_text(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local bodies = {}
event.on_bus_exec(function()
  if reg(0) == 5 then bodies[#bodies + 1] = read_text(reg(1)) end
end, 0x02096A20, "LoadPerform")

local function pass(addr)
  bodies = {}
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  if addr then
    for i, c in ipairs({ 0x4C, 0x52, 0x5F, 0x30, 0x31 }) do -- "LR_01"
      memory.write_u8(addr + i - 1, c, BUS)
    end
  end
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for _ = 1, 90 do emu.frameadvance() end
  log:write("P;", addr and string.format("%08X", addr) or "aucune", ";", bodies[1] or "-", ";",
    bodies[2] or "-", "\n")
  log:flush()
end

pass(nil)
for _, addr in ipairs(CANDIDATES) do pass(addr) end
log:close()
client.exit()
