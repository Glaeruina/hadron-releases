-- Phase 8, sous-étape 1, pas 4 : qui écrit les noms de notre Robo dans la demande de combat
-- (0x027E3630 = r8 + 0x48, vu par loadout_source.lua) ? Et où vivent-ils durablement ?
-- Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- 1. Au chargement de la sauvegarde : on cherche "SP_07\0" et "gun001\0" dans toute la RAM
--    principale (4 Mio, lue d'un bloc).
-- 2. Un guet d'écriture sur 0x027E3630 ; à chaque écriture qui y laisse "SP_0" : PC, r14,
--    r0 à r3 (r1 sera sans doute la source d'une copie).
--
-- Sortie : traces/loadout_origin.log
--   F;nom;adresse          (chaque occurrence trouvée au départ)
--   W;image;pc;r14;r0;r1;r2;r3;texte à r1 (s'il ressemble à un nom)

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/loadout_origin.log"
local BUS = "ARM9 System Bus"
local TARGET = 0x027E3630

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v) end

local function read_text(addr)
  if addr < 0x02000000 or addr >= 0x02800000 then return "" end
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    if c < 32 or c > 126 then return "" end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local function find_all(ram, needle)
  local hits = {}
  local start = 1
  while true do
    local i = string.find(ram, needle, start, true)
    if not i then break end
    hits[#hits + 1] = 0x02000000 + i - 1
    start = i + 1
  end
  return hits
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
local bytes = memory.read_bytes_as_array(0, 0x400000, "Main RAM")
local chunks = {}
for i = 1, #bytes, 4096 do
  chunks[#chunks + 1] = string.char(table.unpack(bytes, i, math.min(i + 4095, #bytes)))
end
local ram = table.concat(chunks)
for _, needle in ipairs({ "SP_07\0", "gun001\0", "leg001\0" }) do
  for _, addr in ipairs(find_all(ram, needle)) do
    log:write("F;", needle:sub(1, -2), ";", hex(addr), "\n")
  end
end

event.on_bus_write(function()
  local w = memory.read_u32_le(TARGET, BUS)
  log:write("W;", emu.framecount(), ";", hex(reg(15)), ";", hex(reg(14)), ";", hex(reg(0)),
    ";", hex(reg(1)), ";", hex(reg(2)), ";", hex(reg(3)), ";", read_text(reg(1)), ";",
    hex(w), "\n")
end, TARGET, "RequestName")

joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 40 do emu.frameadvance() end
log:close()
client.exit()
