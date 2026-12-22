-- Phase 8, sous-étape 4 (EXP-032, relevé 1) : la Fusion pure (Soulboost). ROM USA.
-- Lancé par l'assistant. Calqué sur charge_probe.lua (EXP-031, relevé 1).
--
-- Question : toucher l'écran, jauge pleine et autorisée, déclenche-t-il la fusion ? Que
-- deviennent ensuite la jauge, l'état, la colonne, les multiplicateurs et les facteurs ?
--
-- L'objet jauge G = S + 0x2C8 (lu dans le code, rôles supposés) : +0x00 pause, +0x04 mode
-- automatique, +0x08 état, +0x0C jauge, +0x10 colonne de cmn001, +0x14 maximum, +0x20
-- autorisée, +0x24 compteur d'après-fusion, +0x38 adresse de cmn001.
-- Le 3ᵉ mot de la manette, S + 0x3AC4, est le drapeau rendu par 0x0203E4D4 (stylet ?).
--
-- Guets :
--   0x020F5050 (UpdateRobo, entrée) : un pas ; l'IA de l'adversaire muette (boutons à 0).
--   0x021018DC (activation) : chaque tentative, avec l'appelant.
--   0x02101770 (état de la jauge écrit) : appelant et valeur.
--   0x020F9974 (retour de la mise à jour de la jauge dans le pas) : r0 s'il n'est pas 0.
--   0x020F3318 (touche marquée 0x500000 : jauge au maximum) et 0x020F38A8 (jauge à 0).
--   0x020E8E64 (mode du combat) : chaque changement.
--
-- Scènes, depuis l'arène de test, Robos sur la rangée dégagée :
--   1. témoin : toucher l'écran 4 images, jauge laissée telle quelle ;
--   2. jauge forcée (autorisée, pleine), toucher l'écran 4 images ; pendant la fusion,
--      quelques tirs (B) sur l'adversaire ; on attend la fin, puis 420 images de plus ;
--   3. jauge forcée de nouveau, toucher l'écran : une 2ᵉ fusion est-elle possible ?
--
-- Sortie : traces/soul_probe.log
--   K;nom=valeur;...                                  touches connues de joypad.get()
--   P;image;qui;S+4;S+0x48;G (15 mots);S+0x3AC4;S+0x3ABC;multiplicateurs (5 u16, S+0xAA0);
--     S+0x39F8;S+0x3A1C;S+0x3A24;PV                   un pas (qui = 1 notre Robo, 2 l'autre)
--   A;image;appelant;qui;colonne;jauge;maximum;état;autorisée      tentative d'activation
--   E;image;appelant;qui;état écrit
--   U;image;qui;retour
--   W;image;qui   /   Z;image;qui                    branches de la touche
--   M;image;mode
--   #;repère;image
-- Captures : traces/soul_probe_<n>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/soul_probe.log"
local SHOTS = "C:/hadron/traces/soul_probe_"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local G = 0x2C8

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function who(s)
  if s == S then return 1 elseif s == S2 then return 2 end
  return hex(s)
end

local armed = false

-- Les touches que BizHawk connaît pour ce cœur : on vérifie les noms du stylet.
local names = {}
for k, v in pairs(joypad.get()) do names[#names + 1] = k .. "=" .. tostring(v) end
table.sort(names)
log:write("K;", table.concat(names, ";"), "\n")

-- Une ligne d'un pas, pour un Robo.
local function step_line(s)
  local out = { "P", emu.framecount(), who(s), memory.read_s8(s + 4, BUS), i32(s + 0x48) }
  for k = 0, 14 do out[#out + 1] = i32(s + G + 4 * k) end
  out[#out + 1] = i32(s + 0x3AC4)
  out[#out + 1] = u16(s + 0x3ABC)
  for k = 0, 4 do out[#out + 1] = u16(s + 0xAA0 + 2 * k) end
  out[#out + 1] = i32(s + 0x39F8)
  out[#out + 1] = i32(s + 0x3A1C)
  out[#out + 1] = i32(s + 0x3A24)
  out[#out + 1] = i32(s + 0x34)
  log:write(table.concat(out, ";"), "\n")
end

event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
  end
  if armed and (s == S or s == S2) then step_line(s) end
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

local mode, seen_one = nil, false
event.on_bus_exec(function()
  if reg(1) ~= mode and armed then log:write("M;", emu.framecount(), ";", reg(1), "\n") end
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- Une image jouée, captures comprises.
local shots = 0
local function frame(keys, touch, shoot)
  joypad.set(keys)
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
  for i = 1, frames do frame({}, false, every and i % every == 0) end
end
local function touch(frames)
  for _ = 1, frames do frame({}, true, false) end
end

-- Les deux Robos remis sur la rangée dégagée.
local function place()
  for i, c in ipairs(at(-70, 15)) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
  for i, c in ipairs(at(-30, 15)) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
end

-- Notre jauge autorisée et pleine (le maximum est lu ; 450 s'il manquait).
local function force_gauge()
  local max = i32(S + G + 0x14)
  if max <= 0 then max = 450 end
  memory.write_s32_le(S + G + 0x20, 1, BUS)
  memory.write_s32_le(S + G + 0xC, max, BUS)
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
for _ = 1, 30 do emu.frameadvance() end
place()
for _ = 1, 30 do emu.frameadvance() end
armed = true

-- 1. Témoin : toucher l'écran sans rien forcer.
mark("témoin")
idle(10)
mark("toucher témoin")
touch(4)
idle(120)

-- 2. Jauge forcée, toucher l'écran.
place()
idle(20)
mark("jauge forcée")
force_gauge()
idle(10)
mark("toucher")
touch(4)
mark("après le toucher")
idle(300, 10)
mark("tirs")
for _ = 1, 10 do
  frame({ B = true }, false, false)
  frame({ B = true }, false, false)
  idle(18)
end
-- On attend la fin de la fusion (état revenu à 0 après en être sorti), au plus 2 400 images.
mark("attente de la fin")
local left, waited_end = false, 0
while waited_end < 2400 do
  local state = i32(S + G + 8)
  if state ~= 0 then left = true elseif left then break end
  frame({}, false, waited_end % 60 == 0)
  waited_end = waited_end + 1
end
mark("fin de la fusion")
idle(420, 60)

-- 3. Une 2ᵉ fusion ?
mark("2e jauge forcée")
force_gauge()
idle(10)
mark("2e toucher")
touch(4)
idle(200, 20)

mark("fin")
log:close()
client.exit()
