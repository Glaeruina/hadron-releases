-- Phase 5, validation (EXP-017, relevé 21) : à l'arrêt, notre Robo se tourne vers
-- l'adversaire dès que rien ne bloque la vue, même s'il est dans son dos ; il arrête de le
-- suivre quand l'adversaire passe derrière un obstacle (observation du développeur,
-- 2026-11-15). Qui écrit ce regard, et d'après quoi ? Sans personne devant. ROM USA.
--
-- UpdateRobo (0x020F5050) recopie à sa fin le vecteur de regard d'une case de sa pile
-- (sp + 0x13C, lue en 0x020F9770) vers S + 0xF4. On guette les écritures de cette case
-- pendant les pas de NOTRE Robo, immobile ; l'adversaire se promène seul autour de la caisse.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test (S = 0x021C0248) ; on
-- attend le passage de notre caméra en mode 4, puis on ne touche plus à rien.
--
-- Sortie : traces/observe_trace.log (décimaux signés) :
--   V;image;regard sp+0x13C (3);sp+0x148 (3);position (3);adversaire (3);vitesse S+0x68;
--     vue S+0;compteur de virage S+0xA;état S+0x48;temps d'animation S+0x5C;
--     décalage S+0x3A9C (3)               en 0x020F9770 (regard final du pas), notre Robo
--   W;image;mot (0, 4 ou 8);valeur;r15;r14 écriture de sp+0x13C..0x147 par notre pas
--   #;repère;image
-- et une capture toutes les 120 images : traces/observe_trace_<image>.png.
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\observe_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/observe_trace.log"
local SHOTS = "C:/hadron/traces/observe_trace_"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local FRAMES = 1800

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function vec(addr)
  return table.concat({ s32(u32(addr)), s32(u32(addr + 4)), s32(u32(addr + 8)) }, ";")
end

-- Notre pas en cours ? (UpdateRobo est appelée pour chaque Robo, r0 = S.)
local ours = false
event.on_bus_exec(function() ours = (reg(0) == S) end, 0x020F5050, "RoboIn")

local watched = nil
local function watch(addr)
  for i = 0, 8, 4 do
    event.on_bus_write(function(_, value)
      if not ours then return end
      log:write(string.format("W;%d;%d;%d;%08X;%08X\n", emu.framecount(), i, s32(value or 0),
        reg(15), reg(14)))
    end, addr + i, "Look" .. i)
  end
end

event.on_bus_exec(function()
  if not ours then return end
  local sp = reg(13)
  if watched == nil then
    -- Même profondeur de pile à chaque pas (même appelant) : on pose les guets une fois ;
    -- ils serviront dès le pas suivant.
    watched = sp + 0x13C
    watch(watched)
    log:write(string.format("#;guet;%d;%08X\n", emu.framecount(), watched))
  elseif sp + 0x13C ~= watched then
    log:write(string.format("#;pile déplacée;%d;%08X\n", emu.framecount(), sp + 0x13C))
  end
  -- Suite du relevé 21 : vue S+0 (s8), compteur de virage S+0xA (s8), état S+0x48, temps
  -- d'animation S+0x5C, décalage S+0x3A9C (3) ajouté à notre position (0x020F42F8).
  log:write(table.concat({ "V", emu.framecount(), vec(sp + 0x13C), vec(sp + 0x148),
    vec(S + 0x70), vec(u32(S + 0x100)), s32(u32(S + 0x68)), memory.read_s8(S, BUS),
    memory.read_s8(S + 0xA, BUS), s32(u32(S + 0x48)), s32(u32(S + 0x5C)), vec(S + 0x3A9C) },
    ";"), "\n")
end, 0x020F9770, "LookUse")

-- L'arène de test commence en mode 1 (3 pas), puis passe en mode 4 : on attend ce passage.
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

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
log:write("#;début;", emu.framecount(), "\n")
for i = 1, FRAMES do
  joypad.set({})
  emu.frameadvance()
  if i % 120 == 0 then client.screenshot(SHOTS .. emu.framecount() .. ".png") end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
