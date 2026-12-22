-- Phase 6, palier 2 (EXP-018, relevé 2) : le monde des collisions en RAM, et des appels réels
-- de la bulle (0x020E5160), du balayage (0x0202EF00) et du lancer de segment (0x0202F650),
-- pour vérifier nos fonctions Rust appel par appel. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test (stage018, S = 0x021C0248).
-- Parcours : mur à gauche, retour, caisse à droite (et son coin), saut sur la caisse.
--
-- Sortie : traces/world_trace.log (décimaux signés) :
--   H;monde;32 premiers mots du monde                         au premier balayage
--   E;entrée;9 mots (objet, nombre de triangles, liste, boîte min (3), boîte max (3))
--   T;entrée;numéro;12 mots du triangle (0x30 octets)
--   O;objet;74 mots de l'objet (0x128 octets, en monde + 0x80 + objet × 0x128)
--   B;image;objet;position (3);mode;r14            entrée de la bulle (0x020E5160)
--   b;image;rayon;centre (3)                       sortie de la bulle
--   S;image;départ (3);arrivée (3);rayon;r14       entrée du balayage (0x0202EF00)
--   s;image;réponse;20 mots du monde en + 0x87FC;11 mots en + 0x8894   sortie du balayage
--   R;image;départ (3);arrivée (3);r14             entrée du lancer de segment (0x0202F650)
--   r;image;réponse;20 mots en + 0x87FC;11 mots en + 0x8894            sortie du lancer
--   (+ 0x8894 : sommes des points (3) ; + 0x88A0 : normale (3) ; + 0x88AC : point (3) ;
--    + 0x88B8 : distance ou profondeur ; + 0x88BC)
--   X;image;position (3);élan (3)                  entrée d'UpdateRobo, notre Robo
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\world_trace.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/world_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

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
local function words(addr, n)
  local out = {}
  for i = 0, n - 1 do out[#out + 1] = s32(u32(addr + 4 * i)) end
  return table.concat(out, ";")
end

local armed = false
local dumped = false
local function dump_world(world)
  log:write("H;", world, ";", words(world, 32), "\n")
  local objects = {}
  for e = 0, 31 do
    local entry = world + 0x2580 + e * 0x24
    log:write("E;", e, ";", words(entry, 9), "\n")
    local count, list = u32(entry + 4), u32(entry + 8)
    if count > 0 then
      objects[u32(entry)] = true
      for k = 0, count - 1 do
        log:write("T;", e, ";", k, ";", words(list + k * 0x30, 12), "\n")
      end
    end
  end
  for obj in pairs(objects) do
    log:write("O;", obj, ";", words(world + 0x80 + obj * 0x128, 0x128 // 4), "\n")
  end
end

-- La bulle : entrée (objet, position, sorties, mode sur la pile), puis sortie.
local bubble = nil
event.on_bus_exec(function()
  if not armed then return end
  bubble = { reg(2), reg(3) }
  log:write(table.concat({ "B", emu.framecount(), reg(0), vec(reg(1)), s32(u32(reg(13) + 8)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x020E5160, "BubbleIn")
event.on_bus_exec(function()
  if bubble == nil then return end
  log:write(table.concat({ "b", emu.framecount(), s32(u32(bubble[1])), vec(bubble[2]) }, ";"),
    "\n")
  bubble = nil
end, 0x020E51D0, "BubbleOut")

-- Le balayage et le lancer de segment : r0 = monde, r1 = départ, r2 = arrivée (r3 = rayon).
local sweep_world, ray_world = nil, nil
event.on_bus_exec(function()
  if not armed then return end
  local world = reg(0)
  if not dumped then
    dump_world(world)
    dumped = true
  end
  sweep_world = world
  log:write(table.concat({ "S", emu.framecount(), vec(reg(1)), vec(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x0202EF00, "SweepIn")
event.on_bus_exec(function()
  if sweep_world == nil then return end
  log:write(table.concat({ "s", emu.framecount(), s32(reg(0)), words(sweep_world + 0x87FC, 20),
    words(sweep_world + 0x8894, 11) }, ";"), "\n")
  sweep_world = nil
end, 0x0202F630, "SweepOut")
event.on_bus_exec(function()
  if not armed then return end
  ray_world = reg(0)
  log:write(table.concat({ "R", emu.framecount(), vec(reg(1)), vec(reg(2)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x0202F650, "RayIn")
event.on_bus_exec(function()
  if ray_world == nil then return end
  log:write(table.concat({ "r", emu.framecount(), s32(reg(0)), words(ray_world + 0x87FC, 20),
    words(ray_world + 0x8894, 11) }, ";"), "\n")
  ray_world = nil
end, 0x0202FA08, "RayOut")

event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "X", emu.framecount(), vec(S + 0x70), vec(S + 0x7C) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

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
