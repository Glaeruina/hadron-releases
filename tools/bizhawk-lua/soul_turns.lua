-- Phase 8, sous-étape 4 (EXP-032, relevé 5) : la scène de la Fusion pure comptée en tours
-- de boucle, et le générateur aléatoire pendant la scène. ROM USA. Lancé par l'assistant.
--
-- Questions : combien de tours de la boucle du combat dure la scène (les images varient de
-- 106 à 110) ? La manette est-elle lue pendant la scène ? Le générateur tire-t-il ?
--
-- Guets (peu nombreux) :
--   0x02027F30 ReadCombatPad (une fois par tour, EXP-016)       R;image;appelant
--   0x020E5384 la scène (un appel par tour de scène)            S;image;[S + 0x2E0];phase
--   0x020EC210 avance du fondu                                  F;image;appelant;valeur;vitesse
--   0x0203FF74 RandNext                                         N;image;appelant;r0;état
--   0x020F5050 UpdateRobo                                       P;image;qui
--   0x021018DC activation, 0x02101770 état de la jauge          A;… / E;…
--
-- Arène de test (combat-depart.State), IA de l'adversaire muette. Deux fusions : jauge forcée,
-- toucher, attente de l'état 3, 60 images, jauge mise à 15, attente du retour à l'état 0.
--
-- Sortie : traces/soul_turns.log

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/soul_turns.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local G = 0x2C8
local RAND = 0x020C85B0

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function who(s)
  if s == S then return 1 elseif s == S2 then return 2 end
  return hex(s)
end

local armed = false

event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
  end
  if armed then log:write("P;", emu.framecount(), ";", who(s), "\n") end
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if armed then log:write("R;", emu.framecount(), ";", hex(reg(14)), "\n") end
end, 0x02027F30, "PadRead")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "S", emu.framecount(), i32(S + 0x2E0), i32(reg(2)) }, ";"), "\n")
end, 0x020E5384, "Scene")

event.on_bus_exec(function()
  if not armed then return end
  local f = reg(0)
  log:write(table.concat({ "F", emu.framecount(), hex(reg(14)), i32(f + 0xC), i32(f + 0x10) },
    ";"), "\n")
end, 0x020EC210, "Fade")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "N", emu.framecount(), hex(reg(14)), reg(0), hex(u32(RAND)) }, ";"),
    "\n")
end, 0x0203FF74, "RandNext")

event.on_bus_exec(function()
  if not armed then return end
  local g = reg(0)
  log:write(table.concat({ "A", emu.framecount(), hex(reg(14)), who(g - G), i32(g + 0xC),
    i32(g + 8), i32(g + 0x20) }, ";"), "\n")
end, 0x021018DC, "SoulTry")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "E", emu.framecount(), hex(reg(14)), who(reg(0) - G), reg(1) },
    ";"), "\n")
end, 0x02101770, "SoulState")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local function frame(touch)
  joypad.set({})
  if touch then
    joypad.set({ Touch = true })
    joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 })
  end
  emu.frameadvance()
end
local function mark(name) log:write("#;", name, ";", emu.framecount(), "\n") end
local function run(frames, touch)
  for _ = 1, frames do frame(touch) end
end

local function place()
  for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
end

local function fusion(name)
  place()
  run(20)
  mark(name .. " : jauge forcée")
  local max = i32(S + G + 0x14)
  if max <= 0 then max = 450 end
  memory.write_s32_le(S + G + 0x20, 1, BUS)
  memory.write_s32_le(S + G + 0xC, max, BUS)
  run(10)
  mark(name .. " : toucher")
  run(4, true)
  local n = 0
  while i32(S + G + 8) ~= 3 and n < 400 do
    frame(false)
    n = n + 1
  end
  mark(name .. " : fusion")
  run(60)
  memory.write_s32_le(S + G + 0xC, 15, BUS)
  n = 0
  while i32(S + G + 8) ~= 0 and n < 200 do
    frame(false)
    n = n + 1
  end
  mark(name .. " : fin")
  run(30)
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

fusion("1")
fusion("2")

mark("fin")
log:close()
client.exit()
