-- EXP-036, relevé 26 : où le vrai combat de l'histoire (vrai-combat-depart.State) range-t-il le
-- nom du corps de notre Robo avant de le charger ? Cherche "SP_07\0" dans la mémoire
-- principale juste après le chargement de la sauvegarde. ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/find_body_name.log (une adresse par ligne)

local BUS = "ARM9 System Bus"
local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local log = assert(io.open("C:/hadron/traces/find_body_name.log", "w"))
assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
local needle = { 0x53, 0x50, 0x5F, 0x30, 0x37, 0x00 } -- "SP_07\0"
local base, size = 0x02000000, 0x400000
local chunk = 0x10000
for start = base, base + size - chunk, chunk do
  local bytes = memory.read_bytes_as_array(start, chunk + 8, BUS)
  for i = 1, chunk do
    local ok = true
    for k = 1, #needle do
      if bytes[i + k - 1] ~= needle[k] then ok = false break end
    end
    if ok then log:write(string.format("%08X\n", start + i - 1)) end
  end
end
log:close()
client.exit()
