-- Validation de la Phase 5 (EXP-017, relevé 21) : un film pour vérifier côte à côte que
-- notre Robo observe l'adversaire à l'arrêt comme dans le jeu. Même format que
-- walk_trace.lua (lignes K et C, lues par `hadron_client::film`), plus la ligne de vue du
-- jeu à chaque pas (le client n'a pas encore d'obstacles, Phase 6 : il la reprend du film).
-- Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State (garage) ; R ouvre l'arène de test (S = 0x021C0248) ; on
-- attend le passage de notre caméra en mode 4. Parcours : immobile 900 images (l'adversaire
-- passe derrière la caisse et en ressort), quelques pas en zone libre, immobile 600 images.
--
-- Sortie : traces/watch_film.log (décimaux signés) :
--   K;image;tenues                                         lecture de la manette du combat
--   C;image;cam;mode;borne1;borne2;A(4);B(4);38 mots       entrée d'UpdateCamera
--   S;image;vue S+0                                        entrée d'UpdateRobo, notre Robo
--   #;repère;image
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\watch_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/watch_film.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

local D, R = { Down = true }, { Right = true }
local U, L = { Up = true }, { Left = true }
-- Le Robo part de (−60, 0), entre le mur (x = −76) et un muret (x ∈ [−52, −48]) : rafales
-- courtes, chacune suivie de son contraire (comme walk_trace.lua).
local SEQUENCE = {
  { {}, 900 },
  { D, 8 }, { U, 8 }, { R, 6 }, { L, 6 }, { {}, 20 },
  { {}, 600 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = i32(addr + i) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ i32(addr + 0x70), i32(addr + 0x74), i32(addr + 0x78), i32(addr + 0x324) }, ";")
end

local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  dest = nil
end, 0x02028068, "PadOut")

event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode,
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(u32(reg(13))), words(cam) }, ";"), "\n")
end, 0x020E8FB4, "CameraIn")

event.on_bus_exec(function()
  if reg(0) ~= S then return end
  log:write("S;", emu.framecount(), ";", memory.read_s8(S, BUS), "\n")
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
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  for _ = 1, move[2] do
    joypad.set(move[1])
    emu.frameadvance()
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
