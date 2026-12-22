-- Phase 8, sous-étape 4 (EXP-032, relevé 7) : le Robo pendant la scène de la Fusion pure.
-- ROM USA. Lancé par l'assistant. Calqué sur soul_turns.lua (relevé 5).
--
-- Question : où et comment le Robo est-il dessiné pendant la scène (la caméra de mode 8
-- regarde l'origine, relevé 6) ? Code lu : à chaque tour de la chronologie, l'orientation
-- S + 0x104 est forcée (angle fixe), 0x020F4CC0 calcule la pose de dessin à la place de
-- théâtre S + 0x2F4, l'objet d'animation de la case 34 ([S + 0x250], SB_M pour SP_07) avance
-- de 1,0, puis l'orientation est rendue ; aux tours 0 à 12, la place glisse de moitié.
--
-- Guets :
--   0x020F4CC0 (pose de dessin) quand r0 = S :
--     Q;image;S+0x2E0;position passée (3);S+0x104 (9 mots);image [[S+0x250]];S+0x318;
--       S+0x324;S+0x48;S+0x2F4 (3)
--   0x020EA234 (bascule d'animation) : B;image;appelant;r0;r1;[S+0x250];S+0x48
--   0x02101770 (état de la jauge) : E;image;appelant;qui;état ; avec S+0x2F4 (3), S+0x2E4,
--     S+0x2F0, S+0x48
--   0x020F5050 (UpdateRobo) : P;image;S+0x48;S+0x5C;image [[S+0x1C8 + 4 × S+0x48]]
--
-- Arène de test (combat-depart.State), IA de l'adversaire muette. Une fusion : jauge forcée,
-- toucher, la scène, 30 images de fusion. Sortie : traces/soul_pose.log ; captures
-- traces/soul_pose_<n>.png pendant la scène.

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/soul_pose.log"
local SHOTS = "C:/hadron/traces/soul_pose_"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local G = 0x2C8

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function vec(a) return table.concat({ i32(a), i32(a + 4), i32(a + 8) }, ";") end
local function words(a, n)
  local out = {}
  for k = 0, n - 1 do out[#out + 1] = i32(a + 4 * k) end
  return table.concat(out, ";")
end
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
  if not armed or s ~= S then return end
  local state = i32(S + 0x48)
  log:write(table.concat({ "P", emu.framecount(), state, i32(S + 0x5C),
    i32(u32(S + 0x1C8 + 4 * state)) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "Q", emu.framecount(), i32(S + 0x2E0), vec(reg(1)), words(S + 0x104, 9),
    i32(u32(S + 0x250)), i32(S + 0x318), i32(S + 0x324), i32(S + 0x48), vec(S + 0x2F4) }, ";"),
    "\n")
end, 0x020F4CC0, "ScenePose")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "B", emu.framecount(), hex(reg(14)), hex(reg(0)), hex(reg(1)),
    hex(u32(S + 0x250)), i32(S + 0x48) }, ";"), "\n")
end, 0x020EA234, "SetAnim")

event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "E", emu.framecount(), hex(reg(14)), who(reg(0) - G), reg(1),
    vec(S + 0x2F4), i32(S + 0x2E4), i32(S + 0x2F0), i32(S + 0x48) }, ";"), "\n")
end, 0x02101770, "SoulState")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local shots = 0
local function frame(touch, shoot)
  joypad.set({})
  if touch then
    joypad.set({ Touch = true })
    joypad.setanalog({ ["Touch X"] = 128, ["Touch Y"] = 96 })
  end
  emu.frameadvance()
  if shoot then
    shots = shots + 1
    client.screenshot(SHOTS .. shots .. ".png")
  end
end
local function mark(name) log:write("#;", name, ";", emu.framecount(), "\n") end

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
for _ = 1, 30 do emu.frameadvance() end
for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
for _ = 1, 30 do emu.frameadvance() end
armed = true

mark("jauge forcée")
memory.write_s32_le(S + G + 0x20, 1, BUS)
memory.write_s32_le(S + G + 0xC, i32(S + G + 0x14), BUS)
for _ = 1, 10 do frame(false, false) end
mark("toucher")
for _ = 1, 4 do frame(true, false) end
local n = 0
while i32(S + G + 8) ~= 3 and n < 400 do
  frame(false, n % 6 == 0)
  n = n + 1
end
mark("fusion")
for _ = 1, 30 do frame(false, false) end
mark("fin")
log:close()
client.exit()
