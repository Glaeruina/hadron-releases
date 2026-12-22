-- Phase 6, palier 2 (EXP-018, relevé 3) : des appels réels du test « bulle contre triangle »
-- (0x0203443C, main), pour vérifier notre fonction Rust appel par appel. Sans personne
-- devant. ROM USA. Même départ et même parcours que world_trace.lua.
--
-- Arguments du jeu (code lu) : r0 = départ (3), r1 = arrivée (3), r2 = rayon, r3 = sommet 0 ;
-- sur la pile : sommet 1, sommet 2, normale, une sortie jamais écrite, le centre corrigé (3),
-- la distance signée (1).
--
-- Sortie : traces/contact_trace.log (décimaux signés) :
--   C;image;départ (3);arrivée (3);rayon;v0 (3);v1 (3);v2 (3);normale (3)   entrée
--   c;image;réponse;centre (3);distance                                     sortie
--   (centre et distance ne sont écrits par le jeu que si la réponse vaut 4 : sinon, restes)
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\contact_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/contact_trace.log"
local BUS = "ARM9 System Bus"

local L, R = { Left = true }, { Right = true }
local RA = { Right = true, A = true }
local SEQUENCE = {
  { "mur", L, 60 }, { "repos", {}, 20 }, { "retour", R, 16 }, { "repos", {}, 20 },
  { "caisse", R, 70 }, { "repos", {}, 20 }, { "retour", L, 16 }, { "repos", {}, 20 },
  { "elan", R, 10 }, { "saut", RA, 16 }, { "dessus", R, 30 }, { "repos", {}, 40 },
}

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

local armed = false
-- Les adresses des deux sorties, notées à l'entrée (la pile change pendant la fonction).
local outputs = nil
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  outputs = { u32(sp + 0x10), u32(sp + 0x14) }
  log:write(table.concat({ "C", emu.framecount(), vec(reg(0)), vec(reg(1)), s32(reg(2)),
    vec(reg(3)), vec(u32(sp)), vec(u32(sp + 4)), vec(u32(sp + 8)) }, ";"), "\n")
end, 0x0203443C, "ContactIn")
-- Toutes les réponses passent par l'épilogue commun (add sp, sp, #0x6c).
event.on_bus_exec(function()
  if outputs == nil then return end
  log:write(table.concat({ "c", emu.framecount(), s32(reg(0)), vec(outputs[1]),
    s32(u32(outputs[2])) }, ";"), "\n")
  outputs = nil
end, 0x02034D74, "ContactOut")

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
for _ = 1, 30 do emu.frameadvance() end
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
