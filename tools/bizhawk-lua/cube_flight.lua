-- Phase 8, sous-étape 5, palier 3 (EXP-034, relevé 3) : le vol des dés, pas à pas. ROM USA.
-- Lancé par l'assistant.
--
-- À l'entrée de chaque mise à jour d'un dé (0x020F03DC, appelée par le gestionnaire M pour
-- chacun des deux dés, M + 0x70 puis M + 0x25C) : le dé entier (0x1EC octets) et l'état du
-- générateur ; chaque tirage du générateur (appelant, borne, résultat, état après) ; les
-- touches données au gestionnaire (0x020EE770) et son état.
--
-- Scènes, depuis vrai-combat-depart.State (comme cube_probe.lua) : rien, gauche, droite, haut,
-- bas, a_intro, chance_68, a_canon_tenu ; de Start jusqu'à ce que les deux dés soient posés
-- (mode 9), plus 30 images.
--
-- Sortie : traces/cube_flight.log
--   D;scène;image;dé (0 ou 1);générateur;mots dé + 0x000..0x1E8     entrée de 0x020F03DC
--   R;scène;image;appelant;borne;résultat;générateur après           RandNext
--   I;scène;image;état M;touches 1;touches 2                         entrée de 0x020EE770
--   #;scène;repère;image
--
-- Peu de guets (4 d'exécution) : BizHawk paie chaque guet à chaque instruction.

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local OUT = "C:/hadron/traces/cube_flight.log"
local BUS = "ARM9 System Bus"
local RAND = 0x020C85B0
local DIE_UPDATE = 0x020F03DC
local CUBES = 0x020EE770
local DIE_BYTES = 0x1EC
local MAX_FRAMES = 2600

local log = assert(io.open(OUT, "w"))
local scene_name = "?"
local function write(tag, ...)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end

local M, pad_reads = nil, 0

event.on_bus_exec(function()
  local die = reg(0)
  local index = (M and die == M + 0x25C) and 1 or 0
  local bytes = memory.read_bytes_as_array(die, DIE_BYTES, BUS)
  local words = {}
  for k = 0, DIE_BYTES / 4 - 1 do
    local i = 4 * k + 1
    words[#words + 1] = hex(bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24))
  end
  write("D", index, hex(u32(RAND)), table.concat(words, ";"))
end, DIE_UPDATE, "DieUpdate")

event.on_bus_exec(function()
  M = reg(0)
  write("I", s32(M + 0x454), hex(reg(1)), hex(reg(2)))
end, CUBES, "Cubes")

local draw = nil
event.on_bus_exec(function() draw = { hex(reg(14) - 4), hex(reg(0)) } end, 0x0203FF74, "RandIn")
event.on_bus_exec(function()
  if draw == nil then return end
  write("R", draw[1], draw[2], hex(reg(0)), hex(u32(RAND)))
  draw = nil
end, 0x0203FFB0, "RandOut")

-- La lecture de la manette, seulement pour savoir quand le combat commence.
event.on_bus_exec(function() pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")

local function mark(name) write("#", name) end
local function aiming() return M ~= nil and s32(M + 0x454) == 4 end
local function fired() return M ~= nil and s32(M + 0x454) >= 5 end
local function both_down()
  return M ~= nil and s32(M + 0x70 + 0xD8) == 9 and s32(M + 0x25C + 0xD8) == 9
end

local function run(name, aim, a_intro, a_tick, hold_canon)
  scene_name = name
  M, pad_reads = nil, 0
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  mark("départ")
  local frame = 0
  local function advance(keys)
    if keys then joypad.set(keys) end
    emu.frameadvance()
    frame = frame + 1
  end
  advance({ Start = true })
  advance({ Start = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  local first = frame
  while not fired() and frame < MAX_FRAMES do
    local keys = {}
    if aim then keys[aim] = true end
    if a_intro and frame - first >= 10 and frame - first < 12 then keys.A = true end
    if a_tick and aiming() and u16(M + 0x44A) == a_tick then keys.A = true end
    if hold_canon and aiming() then keys.A = true end
    advance(keys)
  end
  mark("tir")
  local down_at = nil
  while frame < MAX_FRAMES do
    if both_down() and not down_at then
      down_at = frame
      mark("dés posés")
    end
    if down_at and frame - down_at >= 30 then break end
    advance(nil)
  end
  mark("fin")
end

run("rien", nil, false, nil, false)
run("gauche", "Left", false, nil, false)
run("droite", "Right", false, nil, false)
run("haut", "Up", false, nil, false)
run("bas", "Down", false, nil, false)
run("a_intro", nil, true, nil, false)
run("chance_68", nil, false, 68, false)
run("a_canon_tenu", nil, false, nil, true)
log:close()
client.exit()
