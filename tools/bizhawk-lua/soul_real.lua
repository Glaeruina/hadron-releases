-- Phase 8, sous-étape 4 (EXP-032, relevé 2) : la Fusion pure en **vrai** combat, et la
-- saleté qui la suit. ROM USA. Lancé par l'assistant. Calqué sur soul_probe.lua (relevé 1).
--
-- Question : la fin de la fusion salit-elle les pièces (« stage 3 dirt » d'après la
-- communauté), combien de temps, et que deviennent multiplicateurs et réglages ?
--
-- Lu dans le code (relevé 1) : à la fin de la fusion, les compteurs de saleté sont copiés
-- dans S + 0x344 (0x02052A04), puis 0x020E4FAC(S + 0x304, 0, 4, 1) appelle une fonction de
-- saleté du programme principal si [S + 0x32C] ≠ 0 ; le compteur d'après-fusion G + 0x24
-- compte 180 pas, puis 0x0204922C rapproche les compteurs de la copie, de 500 au plus.
-- La structure S + 0x32C : +0 drapeau ; +4 adresse de 12 demi-mots ; +8, +0xC, +0x10
-- adresses de 2 demi-mots ; +0x14 adresse de 4 demi-mots (les jambes : niveau en +6).
--
-- Sauvegarde : vrai-combat-deploye.State (arène stage001, adversaire TF_01_H) ; nous en
-- 0x021C0614, l'adversaire en 0x021C40E0, objet combat en 0x021C9A3C (mash_real.lua).
-- L'IA de l'adversaire est rendue muette (ses boutons à 0), comme au relevé 1.
--
-- Sortie : traces/soul_real.log
--   S;qui;S+0x32C..S+0x340 (6 mots)                           la structure de saleté
--   P;image;qui;S+4;G (15 mots);S+0x3AC4;multiplicateurs (5 u16);S+0x39F8;S+0x3A1C;
--     S+0x3A24;PV;compteurs pointés (12 + 2 + 2 + 2 + 4 demi-mots);copie S+0x344 (22)
--   A, E, U, W, Z : comme soul_probe.lua
--   D;image;fonction;appelant;r0;r1;r2;r3;[sp];[sp+4];[sp+8]   0x020E4FAC, 0x0204955C,
--                                                              0x02049888, 0x0204922C
--   #;repère;image
-- Captures : traces/soul_real_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local OUT = "C:/hadron/traces/soul_real.log"
local SHOTS = "C:/hadron/traces/soul_real_"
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
mark("jauge forcée")
local max = i32(S + G + 0x14)
if max <= 0 then max = 450 end
memory.write_s32_le(S + G + 0x20, 1, BUS)
memory.write_s32_le(S + G + 0xC, max, BUS)
idle(10)
mark("toucher")
for _ = 1, 4 do frame(true, false) end
idle(120, 40)
-- On attend la fin de la fusion, au plus 2 400 images.
mark("attente de la fin")
local left, waited = false, 0
while waited < 2400 do
  local state = i32(S + G + 8)
  if state ~= 0 then left = true elseif left then break end
  frame(false, waited % 300 == 0)
  waited = waited + 1
end
mark("fin de la fusion")
-- Après-fusion : 180 pas (360 images) puis le retour ; on regarde 1 200 images.
idle(1200, 60)
mark("fin")
log:close()
client.exit()
