-- Phase 8, sous-étape 2 (EXP-028) : où sont les noms "bomb001" et "pod001" dans la mémoire, à
-- la sauvegarde combat-depart.State (avant R) ? Sans personne devant. ROM USA. Lancé par
-- L'assistant.
--
-- Comme "gun001" (0x020C03A4) et "leg001" (0x020C0754), les autres pièces sont demandées par
-- leur nom de fichier, lu dans une table de noms (EXP-025, relevé 1). On parcourt
-- 0x020A0000..0x020E0000 et on note chaque copie.
--
-- Sortie : traces/find_names.log   N;nom;adresse

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/find_names.log"
local BUS = "ARM9 System Bus"
local NAMES = { "bomb001", "pod001" }

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
local log = assert(io.open(OUT, "w"))
local from, to = 0x020A0000, 0x020E0000
local bytes = memory.read_bytes_as_array(from, to - from, BUS)
local text = {}
for i = 1, #bytes do text[i] = string.char(bytes[i]) end
text = table.concat(text)
for _, name in ipairs(NAMES) do
  local start = 1
  while true do
    local i = text:find(name .. "\0", start, true)
    if not i then break end
    log:write("N;", name, ";", string.format("%08X", from + i - 1), "\n")
    start = i + 1
  end
end
log:close()
client.exit()
