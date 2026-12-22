-- Bilan de la Phase 9, point 2 : l'équipement des deux Robos au départ du combat, lu dans la
-- fiche de match (prep = [combat + 0x9420], sur la pile). ROM USA. Lancé par l'assistant.
--
-- Fiche de match (tools/disasm/structs.csv, « Match ») : + 0x10 les noms de profil d'IA
-- (8 octets par Robo), + 0x68 les noms des pièces (40 octets par Robo, recopiés de
-- MatchSetup.loadout_names).
--
-- Deux scènes : 1. le garage (combat-depart.State, R : l'arène de test) ; 2. le vrai combat
-- (vrai-combat-depart.State, Start : stage001 contre TF_01).
--
-- Sortie : traces/match_loadout.log
--   M;scène;image;combat;prep;prep+0x00..0xFF (64 mots)
--   N;scène;robo;texte des 40 octets des pièces (octets nuls en « . »)
--   I;scène;robo;texte des 8 octets du profil d'IA
--   #;scène;repère;image

local STATES = "C:/Emulators/BizHawk/NDS/State/"
local OUT = "C:/hadron/traces/match_loadout.log"
local BUS = "ARM9 System Bus"

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end

-- Le texte de n octets à partir de a : les octets imprimables tels quels, les autres en « . ».
local function text(a, n)
  local out = {}
  for k = 0, n - 1 do
    local b = u8(a + k)
    out[#out + 1] = (b >= 0x20 and b < 0x7F) and string.char(b) or "."
  end
  return table.concat(out)
end

local scene = 0
local seen = false

event.on_bus_exec(function()
  local base = reg(0)
  local prep = u32(base + 0x9420)
  local out = { "M", scene, emu.framecount(), hex(base), hex(prep) }
  for k = 0, 63 do out[#out + 1] = hex(u32(prep + 4 * k)) end
  log:write(table.concat(out, ";"), "\n")
  for robo = 0, 1 do
    log:write(table.concat({ "N", scene, robo, text(prep + 0x68 + 40 * robo, 40) }, ";"), "\n")
    log:write(table.concat({ "I", scene, robo, text(prep + 0x10 + 8 * robo, 8) }, ";"), "\n")
  end
  seen = true
end, 0x020E747C, "MatchStart")

local function mark(name) log:write("#;", scene, ";", name, ";", emu.framecount(), "\n") end

local function press(button, frames)
  for _ = 1, frames do joypad.set({ [button] = true }); emu.frameadvance() end
end

local function run(n, state, button)
  scene, seen = n, false
  local path = STATES .. state .. ".State"
  assert(savestate.load(path, true), "sauvegarde d'état introuvable : " .. path)
  mark("départ " .. state)
  for _ = 1, 10 do emu.frameadvance() end
  press(button, 2)
  for _ = 1, 1200 do
    emu.frameadvance()
    if seen then break end
  end
  mark(seen and "fiche lue" or "fiche jamais lue")
end

run(1, "combat-depart", "R")
run(2, "vrai-combat-depart", "Start")
log:close()
client.exit()
