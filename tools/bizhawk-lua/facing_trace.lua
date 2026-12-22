-- Phase 5, sous-étape 4 (palier 4) : l'orientation du Robo au dessin. 0x020F4CC0 passe la
-- matrice S + 0x104 comme rotation de base du modèle. Qui l'écrit, et d'après quoi ?
-- Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test (S = 0x021C0248).
-- Attente, marche à droite, saut, marche en haut à gauche, attente.
--
-- Sortie : traces/facing_trace.log (décimaux signés) :
--   W;image;décalage;valeur;r15;r14                 écriture dans S + 0x104..0x127
--   X;image;matrice S+0x104 (9);direction S+0x94 (3);orientation S+0xC4 (3);élan S+0x7C (3);
--     position S+0x70 (3);adversaire [S+0x100] (3);vitesse au sol S+0x68;reprise s16 S+0x24;
--     touches tenues u16 S+0x3AC0 (la lecture utilisée par ce pas);ligne de vue u8 S+0
--     (ajoutée en sous-étape 3 de la Phase 7, pour le test du chef d'orchestre)
--                                                  à l'entrée d'UpdateRobo, notre Robo
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\facing_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/facing_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function i32(addr) return s32(memory.read_u32_le(addr, BUS)) end
local function words(addr, n)
  local out = {}
  for i = 0, n - 1 do out[#out + 1] = i32(addr + 4 * i) end
  return table.concat(out, ";")
end

local armed = false
for offset = 0x104, 0x124, 4 do
  event.on_bus_write(function(_, value)
    if not armed then return end
    log:write(table.concat({ "W", emu.framecount(), string.format("%X", offset), s32(value or 0),
      string.format("%08X", reg(15)), string.format("%08X", reg(14)) }, ";"), "\n")
  end, S + offset, "F" .. offset)
end
event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "X", emu.framecount(), words(S + 0x104, 9), words(S + 0x94, 3),
    words(S + 0xC4, 3), words(S + 0x7C, 3), words(S + 0x70, 3),
    words(memory.read_u32_le(S + 0x100, BUS), 3), i32(S + 0x68),
    memory.read_s16_le(S + 0x24, BUS), memory.read_u16_le(S + 0x3AC0, BUS),
    memory.read_u8(S, BUS) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
for _ = 1, 600 do emu.frameadvance() end
armed = true
local plan = {
  { {}, 30 }, { { Right = true }, 40 }, { { A = true }, 10 }, { {}, 40 },
  { { Up = true, Left = true }, 40 }, { {}, 40 },
}
for _, move in ipairs(plan) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end
log:close()
client.exit()
