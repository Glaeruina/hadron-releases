-- Phase 8, sous-étape 6, palier 6 (EXP-036, relevé 21) : l'« écart de décor » de stage001
-- (EXP-024, mash_real : notre Robo en l'air écarté de 0,02 à 0,14 pendant 4 pas). Rejoue
-- mash_real.lua tel quel (mêmes touches : mêmes images) avec une sonde sur PushRobos
-- (0x020F3F78) : les deux Robos (r1, r2) à l'entrée et au retour. ROM USA. Lancé par l'assistant.
--
-- Sortie : traces/push_real.log (décimal signé)
--   IN;image;S1;S2;position S1 (3);centre S1 [S1 + 0x308] (3);position S2 (3);centre S2 (3)
--   OUT;image;position S1 (3);position S2 (3)
-- (plus traces/mash_real.log, réécrit à l'identique)

-- Réglages facultatifs (rattrapage, relevé 22) : PUSH_OUT (nom du fichier dans traces/) et
-- PUSH_SCRIPT (le relevé à envelopper, `mash_real.lua` par défaut).
local BUS = "ARM9 System Bus"
local OUT = "C:/hadron/traces/" .. (PUSH_OUT or "push_real.log")
local PUSH = 0x020F3F78

local probe = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function vec(a) return s32(a) .. ";" .. s32(a + 4) .. ";" .. s32(a + 8) end

local pending = nil
local hooked = {}
local function on_return()
  if pending == nil then return end
  probe:write(table.concat({ "OUT", emu.framecount(), vec(pending[1] + 0x70),
    vec(pending[2] + 0x70) }, ";"), "\n")
  probe:flush()
  pending = nil
end

event.on_bus_exec(function()
  local a, b = reg(1), reg(2)
  probe:write(table.concat({ "IN", emu.framecount(), string.format("%08X", a),
    string.format("%08X", b), vec(a + 0x70), vec(a + 0x308), vec(b + 0x70), vec(b + 0x308) },
    ";"), "\n")
  pending = { a, b }
  local lr = reg(14) & 0xFFFFFFFE
  if not hooked[lr] then
    hooked[lr] = true
    event.on_bus_exec(on_return, lr, "PushOut" .. lr)
  end
end, PUSH, "PushIn")

dofile("C:/hadron/tools/bizhawk-lua/" .. (PUSH_SCRIPT or "mash_real.lua"))
