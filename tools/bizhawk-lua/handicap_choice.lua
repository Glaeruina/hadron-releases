-- Phase 8, sous-étape 4 (EXP-033, relevé 2) : le handicap proposé par le jeu. ROM USA.
-- Lancé par l'assistant.
--
-- Sauvegarde : combat-handicap25.State (développeur, 2026-11-18, après trois défaites de
-- suite) : écran « Set your opponent's HP handicap. », choix « No handicap » (sélectionné)
-- et « HP down 25% » ; A confirme et le combat part seul (repérage : handicap_look.lua).
--
-- 2e sauvegarde : combat-handicap75.State (développeur, 2026-11-18, après sept défaites ;
-- d'après lui, 50 % est proposé après cinq défaites, 75 % après sept).
--
-- Six scènes : 1. A (No handicap) ; 2. bas, puis A (HP down 25%) ; 3 à 6 : depuis
-- combat-handicap75.State, 0 à 3 appuis sur bas, puis A. Dans chacune :
--   - la fiche de match au coup d'envoi (0x020E747C) et les PV à la sortie, comme
--     handicap_probe.lua ;
--   - les écritures de prep + 0x24, 0x30, 0x34, 0x38, 0xC0 (prep = 0x027E3508, sur la pile)
--     entre le choix et le coup d'envoi, une ligne par (champ, instruction, valeur).
--
-- Sortie : traces/handicap_choice.log
--   B;scène;image;lr;r10;prep;prep+0x00..0xFC (64 mots)
--   X;scène;image;PV robo 0;PV robo 1;PV max [[r10+0x9424]+6]
--   W;scène;image;champ;valeur;pc;lr
--   F;scène;image;r5;[r5+4];[r5+8];r11;[r11+0x28];[r11+0x2C];r8;[r8+0x28];[r8+0x2C]
--     facteurs du calcul des PV de la fiche (0x02027858, programme principal)
--   H;scène;image;valeur;pc;lr        écritures des PV de l'adversaire (S2 + 0x34)
--   #;scène;repère;image
-- Captures : traces/handicap_choice_<scène>_<n>.png

local STATES = "C:/Emulators/BizHawk/NDS/State/"
local OUT = "C:/hadron/traces/handicap_choice.log"
local SHOTS = "C:/hadron/traces/handicap_choice_"
local BUS = "ARM9 System Bus"
local PREP = 0x027E3508

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function valid(a)
  return (a >= 0x02000000 and a < 0x02400000) or (a >= 0x027E0000 and a < 0x027E4000)
end

local scene = 0
local watching = false
local seen = {}
local base = nil

for _, field in ipairs({ 0x24, 0x30, 0x34, 0x38, 0xC0 }) do
  event.on_bus_write(function(_, value)
    if not watching then return end
    local pc = (reg(15) - 8) & 0xFFFFFFFF
    local v = value or u32(PREP + field)
    local key = string.format("%d;%X;%08X;%08X", scene, field, pc, v)
    if seen[key] then return end
    seen[key] = true
    log:write(table.concat({ "W", scene, emu.framecount(), string.format("%X", field), hex(v),
      hex(pc), hex(reg(14)) }, ";"), "\n")
  end, PREP + field, "Prep" .. field)
end

-- Le calcul des PV de la fiche (programme principal, 0x02027858) : facteurs a ([r5 + 4],
-- [r5 + 8], sinon [r11 + 0x28], [r11 + 0x2C]) et b ([r8 + 0x28], [r8 + 0x2C]).
event.on_bus_exec(function()
  if not watching then return end
  local r5, r8, r11 = reg(5), reg(8), reg(11)
  local function w(a) return valid(a) and i32(a) or "-" end
  log:write(table.concat({ "F", scene, emu.framecount(), hex(r5), w(r5 + 4), w(r5 + 8),
    hex(r11), w(r11 + 0x28), w(r11 + 0x2C), hex(r8), w(r8 + 0x28), w(r8 + 0x2C) }, ";"), "\n")
end, 0x02027858, "PrepHp")

-- Les PV de l'adversaire (S2 + 0x34, vrai combat : S2 = 0x021C40E0) : qui les écrit.
event.on_bus_write(function(_, value)
  if not watching then return end
  local pc = (reg(15) - 8) & 0xFFFFFFFF
  log:write(table.concat({ "H", scene, emu.framecount(), hex(value or i32(0x021C40E0 + 0x34)),
    hex(pc), hex(reg(14)) }, ";"), "\n")
end, 0x021C40E0 + 0x34, "FoeHp")

event.on_bus_exec(function()
  base = reg(0)
  local prep = u32(base + 0x9420)
  local out = { "B", scene, emu.framecount(), hex(reg(14)), hex(base), hex(prep) }
  for k = 0, 63 do out[#out + 1] = valid(prep) and hex(u32(prep + 4 * k)) or "-" end
  log:write(table.concat(out, ";"), "\n")
end, 0x020E747C, "MatchStart")

event.on_bus_exec(function()
  if not base then return end
  local size = u32(0x020E78B0)
  local maxp = u32(base + 0x9424)
  log:write(table.concat({ "X", scene, emu.framecount(), i32(base + 0x34),
    i32(base + size + 0x34), valid(maxp) and u16(maxp + 6) or "-" }, ";"), "\n")
end, 0x020E78A0, "MatchStartEnd")

local function mark(name) log:write("#;", scene, ";", name, ";", emu.framecount(), "\n") end

local function press(button, frames)
  for _ = 1, frames do joypad.set({ [button] = true }); emu.frameadvance() end
end

local function run(n, state, downs)
  scene, base, watching = n, nil, false
  local path = STATES .. state .. ".State"
  assert(savestate.load(path, true), "sauvegarde d'état introuvable : " .. path)
  mark("départ " .. state .. ", bas × " .. downs)
  for _ = 1, 10 do emu.frameadvance() end
  for _ = 1, downs do
    press("Down", 2)
    for _ = 1, 20 do emu.frameadvance() end
  end
  client.screenshot(SHOTS .. n .. "_choix.png")
  mark("A")
  watching = true
  press("A", 2)
  local shots = 0
  for f = 1, 1500 do
    emu.frameadvance()
    if f % 300 == 0 then
      shots = shots + 1
      client.screenshot(SHOTS .. n .. "_" .. shots .. ".png")
    end
  end
  watching = false
  mark("fin")
end

run(1, "combat-handicap25", 0)
run(2, "combat-handicap25", 1)
for downs = 0, 3 do run(3 + downs, "combat-handicap75", downs) end
log:close()
client.exit()
