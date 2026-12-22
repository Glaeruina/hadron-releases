-- Phase 6 (EXP-018, relevé 8) : un film (format de walk_trace.lua : lignes C, D, K, X, plus
-- la ligne de vue S comme watch_film.lua) où notre Robo **marche** pendant que la caisse
-- cache et découvre l'adversaire : la ligne de vue est-elle calculée avec notre position
-- d'avant ou d'après notre pas ? Pour tests/film.rs. Sans personne devant. ROM USA.
--
-- Avant le film (rien n'est noté) : R ouvre l'arène de test, notre Robo est téléporté au sol
-- en (−20, −20), près de la caisse. Le film : Haut, Bas, Haut (allers-retours), repos.
--
-- Sortie : traces/sight_film.log.
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\sight_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/sight_film.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248

local SEQUENCE = {
  { "haut", { Up = true }, 40 }, { "bas", { Down = true }, 80 }, { "haut2", { Up = true }, 80 },
  { "repos", {}, 20 },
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
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function words(addr)
  local out = {}
  for i = 0, 0x98 - 4, 4 do out[#out + 1] = i32(addr + i) end
  return table.concat(out, ";")
end
local function robo(addr)
  return table.concat({ i32(addr + 0x70), i32(addr + 0x74), i32(addr + 0x78), i32(addr + 0x324) }, ";")
end

local armed = false

local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS) }, ";"), "\n")
  log:write("S;", emu.framecount(), ";", memory.read_s8(S, BUS), "\n")
end, 0x020F5050, "RoboIn")

local current = nil
event.on_bus_exec(function()
  if not armed then return end
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local base = u32(obj)
  log:write(table.concat({ "C", emu.framecount(), cam, mode,
    memory.read_u16_le(base + 0x168, BUS), memory.read_u16_le(base + 0x16A, BUS),
    robo(a), robo(u32(reg(13))), words(cam) }, ";"), "\n")
  current = cam
end, 0x020E8FB4, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  log:write(table.concat({ "D", emu.framecount(), current, words(current) }, ";"), "\n")
  current = nil
end, 0x020E959C, "CameraOut")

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
-- Au sol près de la caisse, sans rien noter.
for i, c in ipairs({ -0x14000, 410, -0x14000 }) do
  memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS)
end
for _ = 1, 20 do emu.frameadvance() end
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
