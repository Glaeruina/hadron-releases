-- Phase 8, sous-étape 1, pas 4 : d'où viennent les 5 noms d'un Robo (corps, pistolet, bombe,
-- pod, jambes) ? Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- 0x02027A10 (main) appelle une copie de 40 octets : r0 = source (r8 + 0x48 + 40 × i), r1 =
-- destination (le bloc de pile 0x027E3508 vu par loadout_probe.lua). Elle n'a lieu que si le
-- nom en r8 + 0x18 + 8 × i est égal à la chaîne pointée par le mot 0x02027E7C (code lu).
-- On note r0, r1, r6 (= i), r8, la chaîne de comparaison, et 0xC0 octets à partir de r8.
-- On relit aussi les mêmes 0xC0 octets juste après le chargement de la sauvegarde d'état,
-- une fois l'adresse connue (deuxième passe : la variable R8_GUESS).
--
-- Sortie : traces/loadout_source.log
--   C;image;source;destination;i;r8;chaîne comparée
--   M;étiquette;adresse;octets (0xC0, hexadécimal)

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/loadout_source.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v) end

local function read_text(addr)
  local chars = {}
  for i = 0, 31 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local function dump(label, addr)
  local bytes = {}
  for i = 0, 0xBF do
    bytes[#bytes + 1] = string.format("%02X", memory.read_u8(addr + i, BUS))
  end
  log:write("M;", label, ";", hex(addr), ";", table.concat(bytes), "\n")
end

local seen = nil
event.on_bus_exec(function()
  local r8 = reg(8)
  local marker = read_text(memory.read_u32_le(0x02027E7C, BUS))
  log:write("C;", emu.framecount(), ";", hex(reg(0)), ";", hex(reg(1)), ";", reg(6), ";",
    hex(r8), ";", marker, "\n")
  dump("appel", r8)
  seen = r8
end, 0x02027A10, "LoadoutCopy")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
-- Première passe : on ne connaît pas encore r8.
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 60 do emu.frameadvance() end

-- Deuxième passe : la même adresse, lue dès le chargement de la sauvegarde.
if seen then
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  dump("depart", seen)
end
log:close()
client.exit()
