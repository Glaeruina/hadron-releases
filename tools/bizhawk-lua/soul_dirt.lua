-- Phase 8, sous-étape 4 (EXP-032, relevé 4) : la saleté variée avant la fin d'une Fusion
-- pure. ROM USA. Lancé par l'assistant. Copie de soul_real.lua (relevé 2), mêmes lignes de sortie.
--
-- Question : le relevé 2 n'avait que des pièces au niveau 1, dont les niveaux étaient tous
-- égaux ; il ne départage pas « garder le reste au-dessus du palier » de « ajouter 15 000 »,
-- ni la moyenne des sept niveaux du corps. Ici, avant la fusion, les compteurs de notre Robo
-- sont écrits à des valeurs variées (niveaux 1 à 7 ; une bombe au niveau 5, que le code fait
-- redescendre à 33 000) ; les octets de niveau ne sont pas touchés (le jeu les recalcule à la
-- salissure). La fusion est écourtée : 40 images après la scène, la jauge est mise à 15.
--
-- Sauvegarde, adresses et lignes : comme soul_real.lua ; repère « #;saleté forcée ».
-- Sortie : traces/soul_dirt.log ; captures traces/soul_dirt_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local OUT = "C:/hadron/traces/soul_dirt.log"
local SHOTS = "C:/hadron/traces/soul_dirt_"
local BUS = "ARM9 System Bus"
local S = 0x021C0614
local S2 = 0x021C40E0
local G = 0x2C8

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function who(s)
  if s == S then return 1 elseif s == S2 then return 2 end
  return hex(s)
end
-- Une adresse valable de la mémoire principale ?
local function valid(a) return a >= 0x02000000 and a < 0x02400000 end

local armed = false

-- n demi-mots à l'adresse rangée en addr (des « - » si l'adresse est nulle).
local function pointed(out, addr, n)
  local p = u32(addr)
  for k = 0, n - 1 do out[#out + 1] = valid(p) and u16(p + 2 * k) or "-" end
end

local function step_line(s)
  local out = { "P", emu.framecount(), who(s), memory.read_s8(s + 4, BUS) }
  for k = 0, 14 do out[#out + 1] = i32(s + G + 4 * k) end
  out[#out + 1] = i32(s + 0x3AC4)
  for k = 0, 4 do out[#out + 1] = u16(s + 0xAA0 + 2 * k) end
  out[#out + 1] = i32(s + 0x39F8)
  out[#out + 1] = i32(s + 0x3A1C)
  out[#out + 1] = i32(s + 0x3A24)
  out[#out + 1] = i32(s + 0x34)
  pointed(out, s + 0x330, 12)
  pointed(out, s + 0x334, 2)
  pointed(out, s + 0x338, 2)
  pointed(out, s + 0x33C, 2)
  pointed(out, s + 0x340, 4)
  for k = 0, 21 do out[#out + 1] = u16(s + 0x344 + 2 * k) end
  log:write(table.concat(out, ";"), "\n")
end

event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
  end
  if armed and s == S then step_line(s) end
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

-- Les fonctions de saleté : entrée, arguments (registres et trois mots de la pile).
local function dirt_hook(addr, name)
  event.on_bus_exec(function()
    if not armed then return end
    local sp = reg(13)
    log:write(table.concat({ "D", emu.framecount(), name, hex(reg(14)), hex(reg(0)),
      hex(reg(1)), hex(reg(2)), hex(reg(3)), hex(u32(sp)), hex(u32(sp + 4)), hex(u32(sp + 8)) },
      ";"), "\n")
  end, addr, name)
end
dirt_hook(0x020E4FAC, "AddDirt")
dirt_hook(0x0204955C, "Dirt955C")
dirt_hook(0x02049888, "Dirt9888")
dirt_hook(0x0204922C, "Dirt922C")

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
local function idle(frames, every)
  for i = 1, frames do frame(false, every and i % every == 0) end
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
memory.write_s32_le(S + 0x34, 1000, BUS)
for _, s in ipairs({ S, S2 }) do
  local out = { "S", who(s) }
  for k = 0, 5 do out[#out + 1] = hex(u32(s + 0x32C + 4 * k)) end
  log:write(table.concat(out, ";"), "\n")
end
armed = true

mark("départ")
idle(20, 20)
-- Les compteurs variés : corps (7), pistolet, bombe, pod, jambes (2).
mark("saleté forcée")
local body = { 0, 3599, 3600, 5000, 7499, 16000, 34500 }
for k, v in ipairs(body) do memory.write_u16_le(u32(S + 0x330) + 2 * k, v, BUS) end
memory.write_u16_le(u32(S + 0x334), 14999, BUS)
memory.write_u16_le(u32(S + 0x338), 33500, BUS)
memory.write_u16_le(u32(S + 0x33C), 40000, BUS)
memory.write_u16_le(u32(S + 0x340), 100, BUS)
memory.write_u16_le(u32(S + 0x340) + 2, 34200, BUS)
idle(10)
mark("jauge forcée")
local max = i32(S + G + 0x14)
if max <= 0 then max = 450 end
memory.write_s32_le(S + G + 0x20, 1, BUS)
memory.write_s32_le(S + G + 0xC, max, BUS)
idle(10)
mark("toucher")
for _ = 1, 4 do frame(true, false) end
-- La scène, puis 40 images de fusion, puis la jauge à 15.
local waited = 0
while i32(S + G + 8) ~= 3 and waited < 600 do
  frame(false, false)
  waited = waited + 1
end
idle(40)
mark("jauge écourtée")
memory.write_s32_le(S + G + 0xC, 15, BUS)
waited = 0
while i32(S + G + 8) ~= 0 and waited < 200 do
  frame(false, false)
  waited = waited + 1
end
mark("fin de la fusion")
-- Après-fusion : 180 pas (360 images), puis le rinçage ; on regarde 1 200 images.
idle(1200, 120)
mark("fin")
log:close()
client.exit()
