-- Phase 8, sous-étape 6 (EXP-036, relevé 26) : un corps « stable » dans la lave. `SP_03` est
-- le seul corps à body + 0x1FA = 1 : d'après le code, ses deux lectures du drapeau dmg sont
-- sautées (0x020F8D64, 0x020F965C) : il ne devrait jamais recevoir de coup de lave.
-- Sauvegarde du garage (equip_body.lua n'y vaut que là), fiche réécrite en stage009, SP_03
-- équipé ; A martelé jusqu'à la sortie des deux Robos ; 40 images plus tard notre Robo est
-- posé au milieu de la fosse de lave d'un coin, puis WATCH images sans toucher. Témoin : la
-- même chose avec SP_07 (LAVA_BODY = "SP_07", lava_sp07.lua). ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/lava_<corps>.log
--   F;image;S+4;S+1;PV;hauteur visée S+0x324;position (3)     à chaque image après la pose
--   #;repère;image

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local BUS = "ARM9 System Bus"
local ARENA = "stage009"
local BODY = LAVA_BODY or "SP_03"
local OUT = "C:/hadron/traces/lava_" .. BODY .. ".log"
local WATCH = 500
local PIT = { 276480, -8192 + 410, -276480 }

EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(a) return memory.read_s32_le(a, BUS) end

event.on_bus_exec(function()
  if reg(0) ~= 12 then return end
  for i = 0, #ARENA do
    local c = (i < #ARENA) and string.byte(ARENA, i + 1) or 0
    memory.write_u8(reg(1) + i, c, BUS)
  end
end, 0x02096A20, "LoadPerform")

local robos = {}
event.on_bus_exec(function()
  local s = reg(0)
  for _, r in ipairs(robos) do
    if r == s then return end
  end
  if #robos < 2 then robos[#robos + 1] = s end
end, 0x020F5050, "RoboIn")
local function out(n) return robos[n] and memory.read_u8(robos[n] + 2, BUS) == 3 end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
equip_body(BODY)
log:write("#;corps;", BODY, "\n")
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
local waited = 0
while waited < 1800 and not (out(1) and out(2)) do
  joypad.set((waited % 4 < 2) and { A = true } or {})
  emu.frameadvance()
  waited = waited + 1
end
log:write("#;sortis;", emu.framecount(), "\n")
for _ = 1, 40 do emu.frameadvance() end
-- Le nôtre = l'adresse la plus basse (comme pickup_film.lua) : le premier UpdateRobo vu peut
-- être celui de l'adversaire (premier témoin SP_07 : l'adversaire posé, sorti par son IA).
local s = math.min(robos[1], robos[2])
log:write("#;posé;", string.format("%08X", s), "\n")
for k = 0, 2 do memory.write_s32_le(s + 0x70 + 4 * k, PIT[k + 1], BUS) end
for k = 0, 2 do memory.write_s32_le(s + 0x7C + 4 * k, 0, BUS) end
log:write("#;placé;", emu.framecount(), "\n")
for _ = 1, WATCH do
  log:write(string.format("F;%d;%d;%d;%d;%d;%d;%d;%d\n", emu.framecount(),
    memory.read_s8(s + 4, BUS), memory.read_u8(s + 1, BUS), s32(s + 0x34), s32(s + 0x324),
    s32(s + 0x70), s32(s + 0x74), s32(s + 0x78)))
  emu.frameadvance()
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
