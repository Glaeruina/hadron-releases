-- Phase 8, sous-étape 1, pas 4 : EXP-025, relevé 2. Plusieurs corps équipés tour à tour
-- (equip_body.lua) dans l'arène de test, notre Robo au repos. Sans personne devant. ROM USA.
-- Lancé par l'assistant.
--
-- Une passe par corps (BODIES ; SP_07 d'abord, témoin) : sauvegarde, equip_body, R, 150
-- images sans toucher, puis lecture. Pendant la passe :
--   - LoadRoboBody (0x020E520C, r0 = sous-objet S + 0x304) : la première fois, notre S ;
--   - LoadFile (0x0203F4FC) : le modèle du corps chargé (model_lo/body_parts/…) ;
--   - un guet d'écriture sur 0x021C0248 + 0x324 (notre S avec SP_07 ; si S change avec le
--     corps, la ligne B le dit et ce guet ne voit rien) : la hauteur visée [S + 0x324].
-- À la fin : les mots de S + 0x39F0 à 0x3AC0 (réglages, os cherchés, repos du bassin),
-- S + 0x314 à 0x327 (bassin animé, remontée, hauteur visée), S + 0x48 à 0x5F (état,
-- drapeaux S + 0x50 : bit 4 = correction du bassin, bit 0x400 = échelles de repos), S + 0x70
-- (position), et une capture.
--
-- Sortie : traces/bodies_trace.log
--   B;corps;S                         (S = r0 de LoadRoboBody − 0x304, premier appel)
--   L;corps;chemin                    (modèle du corps chargé)
--   W;corps;image;pc;r14;valeur       (écriture de [S + 0x324], S supposé 0x021C0248)
--   F;corps;décalage;mot              (hexadécimal, mot de 4 octets à S + décalage)
-- Captures : traces/bodies_<corps>.png

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/bodies_trace.log"
local BUS = "ARM9 System Bus"
local ASSUMED_S = 0x021C0248
local BODIES = BODIES_OVERRIDE or { "SP_07", "LR_01", "LS_01", "SP_12", "UG_05", "TF_01", "SP_03" }

EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")
EQUIP_ONLY = nil

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local current = nil
local our_s = nil

event.on_bus_exec(function()
  if current and not our_s then
    our_s = reg(0) - 0x304
    log:write("B;", current, ";", hex(our_s), "\n")
  end
end, 0x020E520C, "LoadRoboBody")

event.on_bus_exec(function()
  if not current then return end
  local path = read_text(reg(0))
  if path:find("body_parts/") then log:write("L;", current, ";", path, "\n") end
end, 0x0203F4FC, "Load")

event.on_bus_write(function()
  if not current then return end
  log:write("W;", current, ";", emu.framecount(), ";", hex(reg(15)), ";", hex(reg(14)), ";",
    hex(memory.read_u32_le(ASSUMED_S + 0x324, BUS)), "\n")
end, ASSUMED_S + 0x324, "AimHeight")

local function words(body, s, from, to)
  for offset = from, to - 4, 4 do
    log:write("F;", body, ";", string.format("%X", offset), ";",
      hex(memory.read_u32_le(s + offset, BUS)), "\n")
  end
end

for _, body in ipairs(BODIES) do
  current, our_s = nil, nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  equip_body(body)
  current = body
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for _ = 1, 150 do emu.frameadvance() end
  local s = our_s or ASSUMED_S
  words(body, s, 0x39F0, 0x3AC0)
  words(body, s, 0x314, 0x328)
  words(body, s, 0x48, 0x60)
  words(body, s, 0x70, 0x7C)
  client.screenshot("C:/hadron/traces/bodies_" .. body .. ".png")
  log:flush()
end
current = nil
log:close()
client.exit()
