-- Phase 9, sous-étapes 3 + 4 (EXP-044, relevé 1) : l'écran du bas en action (jauges du
-- pistolet et de la bombe pendant le tir et la recharge, pods lancés) et pendant le lancement.
-- ROM USA. Lancé par l'assistant. Aucun appel externe : tout est lu par le bus de l'ARM9.
--
-- Image : notre Robo tire, lance des bombes et des pods, l'IA de l'adversaire muette ; à chaque
-- dessin du bas, on note ce que le HUD va afficher et d'où il le tient (nos objets pistolet,
-- bombe, pods) ; à chaque image, l'OAM du bas et une capture. Puis un lancement entier.
--
-- Scènes :
--   action    : vrai-combat-deploye.State ; B (2 images) à 30, 200, 700 ; R tenu 12 images à 360
--               et 900 ; L (2 images) à 520, 560, 600, 1000 ; 1 300 images ;
--   lancement : vrai-combat-depart.State ; Start (2 images), puis 1 100 images sans touche.
--
-- Sortie : traces/lower_action/lower_action.log (le dossier doit exister)
--   #;scène;nom;image
--   D;image;H;H+0xB0..0xFF;S+0xD08..0xD2F;S+0x2E2C..0x2E53;S+0x3420..0x342F;S+0x00..0x07
--                                        entrée de HudDrawLower (0x020FF364), hex
--   B;image;octets                       OAM du bas, cases 4 à 66 (0x07000420), quand elle change
--   K;image;touches                      touches posées (quand elles changent)
--   S;image;fichier                      capture des deux écrans, à chaque image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--lua=C:/hadron/tools/bizhawk-lua/lower_action.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = "C:/hadron/traces/lower_action/"
local DEPLOYED = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local START = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local S = 0x021C0614
local S2 = 0x021C40E0
local out = assert(io.open(DIR .. "lower_action.log", "w"))
local scene = nil
local mute = false
local last_low, last_keys = nil, nil

local function hex_bytes(addr, len)
  local bytes = memory.read_bytes_as_array(addr, len, BUS)
  local t = {}
  for i = 1, #bytes do t[i] = string.format("%02X", bytes[i]) end
  return table.concat(t)
end
local function reg(n) return emu.getregister("ARM9 r" .. n) end

-- Ce que le bas va dessiner, et d'où il le tient. Notre Robo n'existe qu'au combat : pendant
-- le lancement, ses objets sont notés quand même (adresses fixes de la sauvegarde).
event.on_bus_exec(function()
  if scene == nil then return end
  local h = reg(0)
  out:write("D;", emu.framecount(), ";", string.format("%08X", h), ";", hex_bytes(h + 0xB0, 0x50),
    ";", hex_bytes(S + 0xD08, 0x28), ";", hex_bytes(S + 0x2E2C, 0x28), ";",
    hex_bytes(S + 0x3420, 0x10), ";", hex_bytes(S, 8), "\n")
end, 0x020FF364, "LowerDraw")

-- L'IA de l'adversaire muette (comme end_film.lua).
event.on_bus_exec(function()
  if not mute or reg(0) ~= S2 then return end
  memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
  memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
  memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
end, 0x020F5050, "LowerMute")

event.onframeend(function()
  if scene == nil then return end
  local n = emu.framecount()
  local low = hex_bytes(0x07000420, 504)
  if low ~= last_low then
    out:write("B;", n, ";", low, "\n")
    last_low = low
  end
  local file = DIR .. scene .. "_" .. n .. ".png"
  client.screenshot(file)
  out:write("S;", n, ";", file, "\n")
end, "LowerFrame")

local function press(keys)
  local names = {}
  for k in pairs(keys) do names[#names + 1] = k end
  table.sort(names)
  local s = table.concat(names, "+")
  if s ~= last_keys then
    out:write("K;", emu.framecount(), ";", s, "\n")
    last_keys = s
  end
  joypad.set(keys)
  emu.frameadvance()
end

-- 1. L'action.
assert(savestate.load(DEPLOYED, true), "sauvegarde d'état introuvable : " .. DEPLOYED)
scene, mute, last_low, last_keys = "action", true, nil, nil
out:write("#;scène;action;", emu.framecount(), "\n")
local function within(k, at, len) return k >= at and k < at + len end
for k = 0, 1299 do
  local keys = {}
  for _, at in ipairs({ 30, 200, 700 }) do
    if within(k, at, 2) then keys.B = true end
  end
  for _, at in ipairs({ 360, 900 }) do
    if within(k, at, 12) then keys.R = true end
  end
  for _, at in ipairs({ 520, 560, 600, 1000 }) do
    if within(k, at, 2) then keys.L = true end
  end
  press(keys)
end

-- 2. Le lancement.
assert(savestate.load(START, true), "sauvegarde d'état introuvable : " .. START)
scene, mute, last_low, last_keys = "lancement", false, nil, nil
out:write("#;scène;lancement;", emu.framecount(), "\n")
for k = 0, 1099 do
  press(k < 2 and { Start = true } or {})
end
scene = nil
out:close()
client.exit()
