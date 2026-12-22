-- Phase 8, sous-étape 1, pas 4 : EXP-025, relevé 6. Qui écrit le point des yeux S + 0x3A9C
-- (lu par 0x020F42F8 : position + [S + 0x3A9C], d'où le Robo regarde l'adversaire à l'arrêt) ?
-- Sans personne devant. ROM USA. Lancé par l'assistant.
--
-- Deux guets d'écriture (x et y), pour SP_07 puis SP_03 : equip_body, R, 120 images.
--
-- Sortie : traces/eye_writers.log
--   W;corps;image;mot (x ou y);pc;r14;r0;r1;r2;r3;valeur avant

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/eye_writers.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")
EQUIP_ONLY = nil

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v) end

local current = nil
for _, field in ipairs({ { "x", 0x3A9C }, { "y", 0x3AA0 } }) do
  event.on_bus_write(function()
    if not current then return end
    log:write(table.concat({ "W", current, emu.framecount(), field[1], hex(reg(15)), hex(reg(14)),
      hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)),
      hex(memory.read_u32_le(S + field[2], BUS)) }, ";"), "\n")
  end, S + field[2], "Eye" .. field[1])
end

for _, body in ipairs({ "SP_07", "SP_03" }) do
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  equip_body(body)
  current = body
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for _ = 1, 120 do emu.frameadvance() end
  current = nil
  log:flush()
end
log:close()
client.exit()
