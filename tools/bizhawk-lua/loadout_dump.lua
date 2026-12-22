-- Phase 8, sous-étape 1, pas 4 : les octets autour du corps équipé (0x020BFBCC, prouvé par
-- loadout_poke.lua), au chargement de la sauvegarde. Sans personne devant. Lancé par l'assistant.
--
-- Sortie : traces/loadout_dump.log : une ligne par bloc de 16 octets, de 0x020BFB80 à
-- 0x020C0800 : adresse;hexadécimal;texte (caractères imprimables, sinon « . »)

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/loadout_dump.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
for line = 0x020BFB80, 0x020C0800 - 1, 16 do
  local hexes, text = {}, {}
  for i = 0, 15 do
    local c = memory.read_u8(line + i, BUS)
    hexes[#hexes + 1] = string.format("%02X", c)
    text[#text + 1] = (c >= 32 and c <= 126) and string.char(c) or "."
  end
  log:write(string.format("%08X", line), ";", table.concat(hexes), ";", table.concat(text), "\n")
end
log:close()
client.exit()
