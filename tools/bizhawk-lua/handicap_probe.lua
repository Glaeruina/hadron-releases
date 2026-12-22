-- Phase 8, sous-étape 4 (EXP-033, relevé 1) : le handicap. ROM USA. Lancé par l'assistant.
--
-- Lu dans le code (départ du combat, 0x020E747C, overlay 2) : r10 = objet combat ;
-- prep = [r10 + 0x9420] (la « fiche de match ») ; si le bit 0x400000 de prep + 0xC0 est
-- levé et prep + 0x30 > 0, les PV du Robo numéro prep + 0x24 deviennent
-- (prep + 0x30 × prep + 0x34) / 1000, recopiés en u16 dans r9 + 32 × n° + 0x42 (r9 = r1).
-- Les Robos sont en r10 + i × [0x020E78B0].
--
-- Trois scènes, chacune depuis vrai-combat-depart.State (dernier menu ; Start lance) :
--   1. témoin : rien de forcé ;
--   2. handicap forcé à l'entrée de la fonction : bit 0x400000, +0x30 = 700, +0x34 = 900
--      (attendu : 630 PV pour le Robo prep + 0x24) ;
--   3. comme 2, avec l'autre numéro dans prep + 0x24.
-- A martelé dans le cube (fin du lancement), puis 300 images de combat sans rien faire.
--
-- Sortie : traces/handicap_probe.log
--   B;scène;image;r10;r1;r2;prep;prep+0x00..0xFC (64 mots)      entrée de la fonction
--   X;scène;image;n°;PV robo 0;PV robo 1;u16 r9+0x40,+0x42 (n° 0);u16 r9+0x60,+0x62 (n° 1);
--     PV max [[r10+0x9424]+6]                                     sortie de la fonction
--   H;scène;image;PV robo 0;PV robo 1;u16 r9+0x40,+0x42,+0x60,+0x62   toutes les 30 images
--   W;scène;image;champ;valeur;pc;lr                             écritures de la fiche
--   #;scène;repère;image
-- Captures : traces/handicap_probe_<scène>_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/handicap_probe.log"
local SHOTS = "C:/hadron/traces/handicap_probe_"
local BUS = "ARM9 System Bus"
local START = 0x020E747C
local LEAVE = 0x020E78A0
local FLAG = 0x400000

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
-- Mémoire principale, ou DTCM (la pile : la fiche de match y est, essai du 2026-11-18).
local function valid(a)
  return (a >= 0x02000000 and a < 0x02400000) or (a >= 0x027E0000 and a < 0x027E4000)
end

local scene = 0
local base, hud, prep = nil, nil, nil
local robo = {}
local force = nil -- nil, ou { flip = vrai/faux }

local function hp_line(tag)
  if not base then return end
  local out = { tag, scene, emu.framecount() }
  for i = 1, 2 do out[#out + 1] = i32(robo[i] + 0x34) end
  for _, k in ipairs({ 0x40, 0x42, 0x60, 0x62 }) do out[#out + 1] = u16(hud + k) end
  log:write(table.concat(out, ";"), "\n")
end

event.on_bus_exec(function()
  base, hud = reg(0), reg(1)
  prep = u32(base + 0x9420)
  local size = u32(0x020E78B0)
  robo = { base, base + size }
  if force and valid(prep) then
    memory.write_u32_le(prep + 0xC0, u32(prep + 0xC0) | FLAG, BUS)
    memory.write_s32_le(prep + 0x30, 700, BUS)
    memory.write_s32_le(prep + 0x34, 900, BUS)
    if force.flip then memory.write_s32_le(prep + 0x24, 1 - i32(prep + 0x24), BUS) end
  end
  local out = { "B", scene, emu.framecount(), hex(base), hex(hud), hex(reg(2)), hex(prep) }
  for k = 0, 63 do out[#out + 1] = valid(prep) and hex(u32(prep + 4 * k)) or "-" end
  log:write(table.concat(out, ";"), "\n")
end, START, "MatchStart")

event.on_bus_exec(function()
  if not base then return end
  local n = valid(prep) and i32(prep + 0x24) or -1
  local out = { "X", scene, emu.framecount(), n }
  for i = 1, 2 do out[#out + 1] = i32(robo[i] + 0x34) end
  for _, k in ipairs({ 0x40, 0x42, 0x60, 0x62 }) do out[#out + 1] = u16(hud + k) end
  local maxp = u32(base + 0x9424)
  out[#out + 1] = valid(maxp) and u16(maxp + 6) or "-"
  log:write(table.concat(out, ";"), "\n")
end, LEAVE, "MatchStartEnd")

-- Guets d'écriture sur la fiche, posés une fois son adresse connue (scène 1).
local watched = false
local function watch(addr)
  for _, field in ipairs({ 0x24, 0x30, 0x34, 0xC0 }) do
    event.on_bus_write(function(_, value)
      local pc = (reg(15) - 8) & 0xFFFFFFFF
      log:write(table.concat({ "W", scene, emu.framecount(), string.format("%X", field),
        hex(value or u32(addr + field)), hex(pc), hex(reg(14)) }, ";"), "\n")
    end, addr + field, "Prep" .. field)
  end
  watched = true
end

local function mark(name) log:write("#;", scene, ";", name, ";", emu.framecount(), "\n") end

local function run(n, forced)
  scene, force = n, forced
  base, hud = nil, nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  mark("départ")
  if prep and valid(prep) then
    local out = { "P", scene, emu.framecount(), hex(prep) }
    for k = 0, 63 do out[#out + 1] = hex(u32(prep + 4 * k)) end
    log:write(table.concat(out, ";"), "\n")
  end
  for _ = 1, 2 do joypad.set({ Start = true }); emu.frameadvance() end
  local shots = 0
  for f = 1, 1500 do
    -- A martelé après le canon (le cube) ; sans effet ailleurs dans le combat.
    if f > 700 and f % 4 < 2 then joypad.set({ A = true }) end
    emu.frameadvance()
    if f % 30 == 0 then hp_line("H") end
    if f % 150 == 0 then
      shots = shots + 1
      client.screenshot(SHOTS .. n .. "_" .. shots .. ".png")
    end
  end
  mark("fin")
  if not watched and prep and valid(prep) then watch(prep) end
end

run(1, nil)
run(2, { flip = false })
run(3, { flip = true })
log:close()
client.exit()
