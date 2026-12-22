-- Phase 7, sous-étape 2, palier 2, poste 4 (EXP-019, relevé 14) : le film de l'état, de
-- l'horloge d'animation, du regard et de l'orientation de notre Robo. ROM USA.
--
-- Image : un film rejouable (format de shot_film.lua : lignes C, D, K, X, I, O, T), pour que
-- le client rejoue la manette et compare, pas à pas, ce que notre simulation décide pour les
-- marionnettes (état S + 0x48, horloge S + 0x5C, regard S + 0xF4, orientation S + 0x104).
--
-- Sortie : traces/anim_film.log
--   K, C, D, I, O, T : comme shot_film.lua
--   X;image;S;r3;position(3);élan(3);direction(3);vitesse;S+1;état S+0x48;s16 S+0x24;
--     s8 S+4;s16 S+0x22;horloge S+0x5C;regard S+0xF4 (3);s8 S+0xA;u8 S+0;
--     orientation S+0x104 (9);s8 S+3;position de l'adversaire pointée par [S+0x100] (3);
--     intensité d'atterrissage en attente S+0x38
--                                                       entrée d'UpdateRobo (notre Robo)
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\anim_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
-- EXP-025, relevé 3 : le même film avec un autre corps (body_film.lua) ; par défaut, celui de
-- la sauvegarde (SP_07).
local OUT = OUT_OVERRIDE or "C:/hadron/traces/anim_film.log"
local BODY = BODY_OVERRIDE
if BODY then
  EQUIP_ONLY = true
  dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")
  EQUIP_ONLY = nil
end
-- EXP-027, relevé 2 : le même film avec d'autres jambes (legs_film.lua : nom de fichier,
-- "leg009"…), équipées par equip_leg.lua.
local LEG = LEG_OVERRIDE
if LEG then
  EQUIP_ONLY = true
  dofile("C:/hadron/tools/bizhawk-lua/equip_leg.lua")
  EQUIP_ONLY = nil
end
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local GUN = S + 0xD08
local RAND = 0x020C85B0

-- Sauts et airdash d'abord, adversaire encore loin, airdash dirigé vers l'arrière (A + Bas) :
-- un premier essai (airdash vers l'adversaire) a fini contre lui, et les Robos se repoussent
-- (pas encore simulé).
local SEQUENCE = {
  { "repos", {}, 20 },
  { "saut", { A = true }, 2 }, { "air", {}, 40 }, { "repos", {}, 20 },
  { "saut tenu", { A = true }, 16 }, { "air", {}, 4 },
  { "airdash", { A = true, Down = true }, 2 }, { "air 2", {}, 50 }, { "repos", {}, 20 },
  { "marche longue", { Down = true }, 60 }, { "repos", {}, 20 },
  { "avancer", { Up = true }, 40 }, { "repos", {}, 10 },
  { "gauche", { Left = true }, 30 }, { "droite", { Right = true }, 30 }, { "repos", {}, 20 },
  { "reculer", { Left = true }, 40 }, { "repos", {}, 20 },
  { "B", { B = true }, 2 }, { "tir", {}, 80 }, { "repos", {}, 30 },
  { "saut 2", { A = true }, 2 }, { "montée", {}, 6 }, { "B en l'air", { B = true }, 2 },
  { "tir en l'air", {}, 120 }, { "repos", {}, 30 },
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
    memory.read_s8(S + 3, BUS), vec(u32(S + 0x100)), i32(S + 0x38) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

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
if BODY then
  equip_body(BODY)
  log:write("#;corps;", BODY, "\n")
end
if LEG then
  equip_leg(LEG)
  log:write("#;jambes;", LEG, "\n")
end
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
