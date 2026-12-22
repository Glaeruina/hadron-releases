-- Phase 8, sous-étape 4 (EXP-032, relevé 3) : la Fusion pure selon ce que fait le Robo.
-- ROM USA. Lancé par l'assistant. Calqué sur soul_probe.lua (relevé 1).
--
-- Questions :
--   - l'activation en l'air (UpdateRobo, 0x020F7558), en tirant, pendant l'attaque chargée
--     (X, sous-état 8), pendant un airdash ;
--   - la scène : compteur S + 0x2E0 (= G + 0x18) image par image, état du Robo avant et après
--     (animation mise de côté en S + 0x2E4 / S + 0x2F0, rendue à la fin) ;
--   - l'effet lancé quand la jauge vaut 10 (0x020F0B10) ;
--   - une balle reçue pendant la fusion : jauge vidée (0x020F38A8) ou remplie (0x020F3318) ?
--
-- Arène de test (combat-depart.State), IA de l'adversaire muette ; dans la scène 5, ses
-- boutons sont remplacés par B (2 lectures sur 20) pour qu'il nous tire dessus.
-- Chaque fusion est écourtée : 40 images après la fin de la scène, la jauge est mise à 15.
--
-- Sortie : traces/soul_scenes.log
--   C;image;état G;G+0x0C;S+0x2E0;S+0x2E4;S+0x2F0;S+4;S+0x48;y        chaque image
--   P;image;qui;S+4;S+0x48;S+0x5C;état G;G+0x0C;S+0x3AC4;S+0x3ABC;S+0x3AC0;x;y;z;PV
--   A, E, U, W, Z : comme soul_probe.lua
--   F;image;appelant;r0;r1;r2;r3;[sp]                                   0x020F0B10
--   H;image;appelant;r0;genre;facteur;type                              AddHit (0x020F13A4)
--   #;repère;image
-- Captures : traces/soul_scenes_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/soul_scenes.log"
local SHOTS = "C:/hadron/traces/soul_scenes_"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local G = 0x2C8
local B_BIT = 0x0002

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function who(s)
  if s == S then return 1 elseif s == S2 then return 2 end
  return hex(s)
end

local armed = false
local foe_fires = false
local foe_reads = 0

event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    -- L'adversaire : muet, ou B deux lectures sur vingt (scène 5).
    local held = 0
    if foe_fires then
      foe_reads = foe_reads + 1
      if foe_reads % 20 < 2 then held = B_BIT end
    end
    local before = u16(S2 + 0x3AC0)
    memory.write_u16_le(S2 + 0x3ABC, held & ~before, BUS)
    memory.write_u16_le(S2 + 0x3ABE, before & ~held, BUS)
    memory.write_u16_le(S2 + 0x3AC0, held, BUS)
  end
  if not armed or (s ~= S and s ~= S2) then return end
  log:write(table.concat({ "P", emu.framecount(), who(s), memory.read_s8(s + 4, BUS),
    i32(s + 0x48), i32(s + 0x5C), i32(s + G + 8), i32(s + G + 0xC), i32(s + 0x3AC4),
    u16(s + 0x3ABC), u16(s + 0x3AC0), i32(s + 0x70), i32(s + 0x74), i32(s + 0x78),
    i32(s + 0x34) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if not armed then return end
  local g = reg(0)
  log:write(table.concat({ "A", emu.framecount(), hex(reg(14)), who(g - G), reg(2),
    i32(g + 0xC), i32(g + 0x14), i32(g + 8), i32(g + 0x20) }, ";"), "\n")
end, 0x021018DC, "SoulTry")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "E", emu.framecount(), hex(reg(14)), who(reg(0) - G), reg(1) },
    ";"), "\n")
end, 0x02101770, "SoulState")

event.on_bus_exec(function()
  if not armed or reg(0) == 0 then return end
  log:write(table.concat({ "U", emu.framecount(), who(reg(9)), reg(0) }, ";"), "\n")
end, 0x020F9974, "SoulUpd")

event.on_bus_exec(function()
  if armed then log:write("W;", emu.framecount(), ";", who(reg(9)), "\n") end
end, 0x020F3318, "SoulFill")

event.on_bus_exec(function()
  if armed then log:write("Z;", emu.framecount(), ";", who(reg(9)), "\n") end
end, 0x020F38A8, "SoulZero")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "F", emu.framecount(), hex(reg(14)), hex(reg(0)), hex(reg(1)),
    hex(reg(2)), hex(reg(3)), hex(u32(reg(13))) }, ";"), "\n")
end, 0x020F0B10, "Effect")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "H", emu.framecount(), hex(reg(14)), who(reg(0)), reg(1) & 0xFFFF,
    i32(reg(13) + 4), i32(reg(13) + 8) }, ";"), "\n")
end, 0x020F13A4, "AddHit")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- Une image : touches, stylet, ligne C, capture.
local shots = 0
local function frame(keys, touch, shoot)
  joypad.set(keys or {})
  if touch then
    joypad.set({ Touch = true })
    joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 })
  end
  emu.frameadvance()
  if armed then
    log:write(table.concat({ "C", emu.framecount(), i32(S + G + 8), i32(S + G + 0xC),
      i32(S + 0x2E0), i32(S + 0x2E4), i32(S + 0x2F0), memory.read_s8(S + 4, BUS),
      i32(S + 0x48), i32(S + 0x74) }, ";"), "\n")
  end
  if shoot then
    shots = shots + 1
    client.screenshot(SHOTS .. shots .. ".png")
  end
end
local function mark(name) log:write("#;", name, ";", emu.framecount(), "\n") end
local function run(frames, keys, touch, every)
  for i = 1, frames do frame(keys, touch, every and i % every == 0) end
end

local function place()
  for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
end

local function force_gauge()
  local max = i32(S + G + 0x14)
  if max <= 0 then max = 450 end
  memory.write_s32_le(S + G + 0x20, 1, BUS)
  memory.write_s32_le(S + G + 0xC, max, BUS)
end

-- Après une activation : on attend l'état 3 (au plus 400 images), 40 images de fusion,
-- puis la jauge à 15 et l'attente du retour à l'état 0 (au plus 200 images).
local function finish(name)
  local n = 0
  while i32(S + G + 8) ~= 3 and n < 400 do
    frame({}, false, n % 8 == 0)
    n = n + 1
  end
  mark(name .. " : fusion")
  run(40, {}, false, 20)
  memory.write_s32_le(S + G + 0xC, 15, BUS)
  n = 0
  while i32(S + G + 8) ~= 0 and n < 200 do
    frame({}, false, false)
    n = n + 1
  end
  mark(name .. " : fin")
  run(30)
end

local function scene_start(name)
  place()
  run(30)
  mark(name)
  force_gauge()
  run(10)
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while not (seen_one and mode == 4) and waited < 900 do
  emu.frameadvance()
  waited = waited + 1
end
run(30)
place()
run(30)
armed = true

-- 1. En l'air : saut (A tenu 6 images), 6 images de montée, puis toucher.
scene_start("en l'air")
run(6, { A = true })
run(6)
mark("en l'air : toucher")
run(4, {}, true)
finish("en l'air")

-- 2. En tirant : B et le stylet ensemble, puis B tenu encore 20 images.
scene_start("en tirant")
mark("en tirant : toucher")
run(4, { B = true }, true)
run(20, { B = true })
finish("en tirant")

-- 3. Pendant l'attaque chargée : X bref, puis toucher 16 images plus tard ; si rien ne
--    se passe, on touche de nouveau 200 images plus tard (Robo revenu à la normale).
scene_start("attaque chargée")
run(2, { X = true })
run(16)
mark("attaque chargée : toucher")
run(4, {}, true)
run(200)
if i32(S + G + 8) == 0 then
  mark("attaque chargée : 2e toucher")
  run(4, {}, true)
end
finish("attaque chargée")

-- 4. Pendant un airdash : saut, A de nouveau en l'air avec la croix, puis toucher.
scene_start("airdash")
run(6, { A = true })
run(8)
run(2, { A = true, Right = true })
run(4, { Right = true })
mark("airdash : toucher")
run(4, { Right = true }, true)
finish("airdash")

-- 5. Touché pendant la fusion : l'adversaire tire.
scene_start("touché")
run(4, {}, true)
local n = 0
while i32(S + G + 8) ~= 3 and n < 400 do
  frame({}, false, false)
  n = n + 1
end
mark("touché : l'adversaire tire")
foe_fires = true
run(400, {}, false, 40)
foe_fires = false
mark("touché : fin des tirs")
memory.write_s32_le(S + G + 0xC, 15, BUS)
n = 0
while i32(S + G + 8) ~= 0 and n < 200 do
  frame({}, false, false)
  n = n + 1
end
run(30)

mark("fin")
log:close()
client.exit()
