-- Phase 7, sous-étape 3, palier 3 (EXP-021, relevé 2) : le film de la poussée entre Robos.
-- ROM USA. Copie d'anim_film.lua (même format), seules la scène et la sortie changent.
--
-- Image : avant le film (rien n'est noté), nous en (−40, 30) et l'adversaire 12 plus loin en
-- +x ; il est ensuite **tenu en place** (position réécrite après chaque image : son IA
-- s'enfuit sinon). Le film : on le traverse à la marche (Droite), puis on revient (Gauche).
-- Rejoué par crates/hadron-client/tests/anim_film.rs : nos positions doivent rester celles du
-- jeu à chaque pas, poussée comprise.
--
-- Sortie : traces/push_film.log
--   K, C, D, I, O, T : comme shot_film.lua
--   X;image;S;r3;position(3);élan(3);direction(3);vitesse;S+1;état S+0x48;s16 S+0x24;
--     s8 S+4;s16 S+0x22;horloge S+0x5C;regard S+0xF4 (3);s8 S+0xA;u8 S+0;
--     orientation S+0x104 (9);s8 S+3                    entrée d'UpdateRobo (notre Robo)
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\push_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/push_film.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local OURS = at(-40, 30)
local HELD = at(-28, 30)
local SEQUENCE = {
  { "repos", {}, 10 },
  { "traversée", { Right = true }, 50 }, { "repos", {}, 20 },
  { "retour", { Left = true }, 50 }, { "repos", {}, 30 },
}

-- Écrit une position (S + 0x70) ; sert au placement et à tenir l'adversaire.
local function put(s, p)
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
end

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
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end

local armed = false

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

-- Notre Robo à l'entrée d'UpdateRobo (format de shot_film.lua, plus l'animation).
event.on_bus_exec(function()
  if not armed or reg(0) ~= S then return end
  local rotation = {}
  append_words(rotation, S + 0x104, 9)
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS), memory.read_s8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS), i32(S + 0x5C), vec(S + 0xF4),
    memory.read_s8(S + 0xA, BUS), memory.read_u8(S, BUS), table.concat(rotation, ";"),
    memory.read_s8(S + 3, BUS) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

-- PushRobos (0x020F3F78) : entrée et sortie, comme push_probe.lua (lignes Q et q).
local pushing = nil
local function robo_side(s)
  return table.concat({ vec(s + 0x70), vec(s + 0x308), i32(u32(s + 0x370) + 0x238),
    memory.read_s8(s + 4, BUS), memory.read_s8(s + 9, BUS), i32(s + 0x32C) }, ";")
end
event.on_bus_exec(function()
  if not armed then return end
  local a, b = reg(1), reg(2)
  pushing = { a, b }
  log:write(table.concat({ "Q", emu.framecount(), string.format("%08X;%08X;%08X;%08X", reg(14),
    reg(0), a, b), robo_side(a), robo_side(b) }, ";"), "\n")
end, 0x020F3F78, "PushIn")
event.on_bus_exec(function()
  if pushing == nil then return end
  log:write(table.concat({ "q", emu.framecount(), vec(pushing[1] + 0x70), vec(pushing[2] + 0x70) },
    ";"), "\n")
  pushing = nil
end, 0x020F41C0, "PushOut")

-- Caméras (comme les films).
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

-- Notre pistolet, à l'entrée et à la sortie d'UpdateGun (format de gun_trace.lua).
local start = nil
local function gun_line(tag)
  local out = { tag, emu.framecount(), i32(RAND) }
  append_words(out, GUN, 16)
  append_words(out, start, 3)
  append_words(out, u32(GUN + 0x2118) + 4, 3)
  append_words(out, u32(GUN + 0x2114) + 4, 3)
  for slot = 0, 9 do append_words(out, GUN + 0x134 + 0x330 * slot, 12) end
  log:write(table.concat(out, ";"), "\n")
end
local inside = false
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  inside = true
  start = reg(1)
  gun_line("I")
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  gun_line("O")
  inside = false
end, 0x020FD9CC, "GunOut")
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    string.format("%08X", reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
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
-- Placement (rien n'est noté), puis 30 images de repos, l'adversaire tenu.
put(S, OURS)
for _ = 1, 30 do
  put(S2, HELD)
  emu.frameadvance()
end
put(S2, HELD)
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
    put(S2, HELD)
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
