-- Phase 5, EXP-017 (relevé 11) : chaque appel de FX_Atan2 (0x0206A564, main), avec ses deux
-- entrées et son résultat, pour vérifier `hadron-fx` au bit près. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (menu du garage) ; R ouvre l'arène de test. Le Robo marche
-- ensuite dans toutes les directions (la caméra tourne en le suivant, donc l'angle varie).
--
-- Entrées : r0 = y, r1 = x (lu dans le code : y > 0 et x = 0 donne 0x4000). Le résultat est
-- dans r0 au moment des retours (« bx lr ») de la fonction ; le retour conditionnel 0x0206A6D0
-- n'est pas guetté : il ne peut pas être pris (le diviseur y est toujours > 0).
--
-- Sortie : traces/atan2_trace.log, au format de traces/fx_trace.log (lu par
-- crates/hadron-fx/tests/trace.rs) :  image;FX_Atan2;y;x;=;résultat   (décimaux signés)
-- suivi de lignes « # appelant;nombre d'appels ».
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\atan2_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/atan2_trace.log"
local BUS = "ARM9 System Bus"
local ATAN2 = 0x0206A564
local RETURNS = { 0x0206A5AC, 0x0206A5F0, 0x0206A5FC, 0x0206A658, 0x0206A6A0, 0x0206A6AC,
  0x0206A6C0, 0x0206A704, 0x0206A730 }

-- Touches : { croix tenue, durée en images }. Huit directions, puis des tours.
local SEQUENCE = {
  { {}, 60 },
  { { Up = true }, 90 }, { { Up = true, Right = true }, 60 }, { { Right = true }, 60 },
  { { Down = true, Right = true }, 60 }, { { Down = true }, 90 },
  { { Down = true, Left = true }, 60 }, { { Left = true }, 60 }, { { Up = true, Left = true }, 60 },
  { {}, 300 },
}
for _ = 1, 3 do
  for _, d in ipairs({ { Up = true }, { Right = true }, { Down = true }, { Left = true } }) do
    SEQUENCE[#SEQUENCE + 1] = { d, 40 }
  end
end
SEQUENCE[#SEQUENCE + 1] = { {}, 300 }

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function signed(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end

local pending = nil
local callers = {}
local count = 0
event.on_bus_exec(function()
  local caller = string.format("%08X", (reg(14) - 4) & 0xFFFFFFFF)
  callers[caller] = (callers[caller] or 0) + 1
  pending = { signed(reg(0)), signed(reg(1)) }
end, ATAN2, "Atan2In")
for _, addr in ipairs(RETURNS) do
  event.on_bus_exec(function()
    if pending == nil then return end
    log:write(emu.framecount(), ";FX_Atan2;", pending[1], ";", pending[2], ";=;",
      reg(0) & 0xFFFF, "\n")
    count = count + 1
    pending = nil
  end, addr, string.format("Atan2Out%08X", addr))
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
-- Arrivée dans l'arène et pose du Robo (EXP-017 : environ 10 s au plus).
for _ = 1, 600 do emu.frameadvance() end
for _, move in ipairs(SEQUENCE) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end

for caller, n in pairs(callers) do log:write("# ", caller, ";", n, "\n") end
log:write("# total;", count, "\n")
log:close()
client.exit()
