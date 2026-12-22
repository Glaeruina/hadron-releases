-- Phase 7, sous-étape 4 (EXP-022, relevé 1) : reconnaissance de la réaction. ROM USA.
--
-- Image : on tire sur l'adversaire, d'abord une fois (un sursaut), puis sans arrêt (usure,
-- DOWN, coups à terre, relevé, invulnérabilité), et on note à chaque pas l'état des deux
-- Robos, la boîte aux lettres au moment où le Robo touché l'ouvre, et ce qu'il en a fait.
--
-- L'adversaire est tenu en place (x et z réécrits après chaque image) seulement dans son
-- état normal (S + 4 = 0) : pendant la réaction (S + 4 = 9 à 12), il est libre de reculer
-- et de tomber. Son IA le fait fuir sinon (leçon d'EXP-020).
--
-- Avant le relevé (rien n'est noté) : R ouvre l'arène de test, les deux Robos sont posés
-- (nous en (−40, 30), l'adversaire en (−55, 5) : ligne dégagée, comme hit_film.lua).
--
-- Sortie : traces/react_probe.log
--   R;image;qui;octets S+0..S+0xB (12);s16 S+0x18;S+0x22;S+0x24;S+0x26;S+0x28;u16 S+0x2A;
--     PV S+0x34;état S+0x48;S+0x58;S+0x5C;S+0x60;S+0x68;position(3);élan S+0x7C(3);
--     S+0x94(3);S+0xAC(3);rotation S+0x104(9);u16 S+0x3430;S+0x38;sol S+0xB8(3);
--     poussée S+0xA0(3);S+0x3C;S+0x40;S+0x44;S+0x64;hauteur S+0x324;regard S+0xF4(3);
--     case jouée S+0x54;u16 S+0x16                                 entrée d'UpdateRobo
--   T;qui;bloc de réglages S+0x39F8..0x3A2C (13 mots)           une fois par Robo
--   M;image;qui;[sp+0x30];mode [[sp+0x30C]+0x34];boîte (12 mots);regard sp+0x13C(3);
--     r7;s16 [r7];s16 [r7+0x3C]             0x020F8358 : avant d'ouvrir une boîte non vide
--   Z;image;qui;S+1;S+4;S+7;S+8;S+9;S+0x22;S+0x24;S+0x28;PV;élan(3);sp+0x148(3);S+0x58
--                                           0x020F8B40 : la même boîte, traitée et vidée
-- (Premiers essais : guets posés 0x200 trop bas, l'overlay 2 lu en 0x020E2540 au lieu de
-- 0x020E2740 ; ils ne se déclenchaient jamais.)
--   H;image;appelant;boîte;genre;vecteur [r2](3);fiche [r3](8 mots)          entrée d'AddHit
--   F;qui;r10;mots de la fiche body de 0x184 à 0x1FF                          une fois par Robo
--   P;image;qui;position(3)                                       placement d'un Robo
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\react_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/react_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local SHOOT_SPOT = at(-40, 30)
local CLEAR = at(-55, 5)

local B = { B = true }
local log = assert(io.open(OUT, "w"))
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function s16(addr) return memory.read_s16_le(addr, BUS) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end
local function who_of(s) return (s == S and 1) or (s == S2 and 2) or nil end

-- Les deux Robos à l'entrée d'UpdateRobo (0x020F5050, r0 = S).
local tuning_logged = {}
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = who_of(s)
  if who == nil then return end
  local out = { "R", emu.framecount(), who }
  for k = 0, 11 do out[#out + 1] = memory.read_u8(s + k, BUS) end
  for _, off in ipairs({ 0x18, 0x22, 0x24, 0x26, 0x28 }) do out[#out + 1] = s16(s + off) end
  out[#out + 1] = memory.read_u16_le(s + 0x2A, BUS)
  for _, off in ipairs({ 0x34, 0x48, 0x58, 0x5C, 0x60, 0x68 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0x70)
  out[#out + 1] = vec(s + 0x7C)
  out[#out + 1] = vec(s + 0x94)
  out[#out + 1] = vec(s + 0xAC)
  append_words(out, s + 0x104, 9)
  out[#out + 1] = memory.read_u16_le(s + 0x3430, BUS)
  out[#out + 1] = i32(s + 0x38)
  out[#out + 1] = vec(s + 0xB8)
  out[#out + 1] = vec(s + 0xA0)
  for _, off in ipairs({ 0x3C, 0x40, 0x44, 0x64, 0x324 }) do out[#out + 1] = i32(s + off) end
  out[#out + 1] = vec(s + 0xF4)
  out[#out + 1] = i32(s + 0x54)
  out[#out + 1] = memory.read_u16_le(s + 0x16, BUS)
  log:write(table.concat(out, ";"), "\n")
  if not tuning_logged[who] then
    tuning_logged[who] = true
    local t = { "T", who }
    append_words(t, s + 0x39F8, 13)
    log:write(table.concat(t, ";"), "\n")
  end
end, 0x020F5050, "RoboIn")

-- Avant d'ouvrir une boîte qui n'est pas vide (r9 = S, r4 = boîte, r10 = fiche body, r7 =
-- réglages communs ?). 0x020F8358 n'est atteint que si la boîte n'est pas vide.
local body_logged = {}
local opened = {}
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  local who = who_of(s)
  if who == nil then return end
  local sp, box, r7 = reg(13), reg(4), reg(7)
  if not body_logged[who] then
    body_logged[who] = true
    local out = { "F", who, hex(reg(10)) }
    append_words(out, reg(10) + 0x184, (0x200 - 0x184) // 4)
    log:write(table.concat(out, ";"), "\n")
  end
  opened[who] = true
  local out = { "M", emu.framecount(), who, i32(sp + 0x30), i32(u32(sp + 0x30C) + 0x34) }
  append_words(out, box, 12)
  out[#out + 1] = vec(sp + 0x13C)
  out[#out + 1] = hex(r7)
  out[#out + 1] = s16(r7)
  out[#out + 1] = s16(r7 + 0x3C)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F8358, "BoxOpen")

-- Boîte traitée et vidée (0x020F8B40, retour de l'appel de 0x020F1184) : seulement après M.
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(9)
  local who = who_of(s)
  if who == nil or not opened[who] then return end
  opened[who] = false
  local sp = reg(13)
  local out = { "Z", emu.framecount(), who, memory.read_u8(s + 1, BUS), memory.read_s8(s + 4, BUS),
    memory.read_s8(s + 7, BUS), memory.read_s8(s + 8, BUS), memory.read_s8(s + 9, BUS),
    s16(s + 0x22), s16(s + 0x24), s16(s + 0x28), i32(s + 0x34), vec(s + 0x7C), vec(sp + 0x148),
    i32(s + 0x58) }
  log:write(table.concat(out, ";"), "\n")
end, 0x020F8B40, "BoxDone")

-- Entrée d'AddHit (0x020F13A4).
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }
  append_words(out, sp, 3)
  append_words(out, reg(2), 3)
  append_words(out, reg(3), 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

local function place(s, who, p)
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
  if armed then log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n") end
end

-- Tient l'adversaire en x et z, seulement dans son état normal (S + 4 = 0). Une ligne P
-- à chaque reprise de la tenue (après une réaction).
local holding = false
local function hold()
  if memory.read_s8(S2 + 4, BUS) ~= 0 then
    holding = false
    return
  end
  memory.write_s32_le(S2 + 0x70, CLEAR[1], BUS)
  memory.write_s32_le(S2 + 0x78, CLEAR[3], BUS)
  if not holding then
    holding = true
    if armed then
      log:write("P;", emu.framecount(), ";2;", CLEAR[1], ";", i32(S2 + 0x74), ";", CLEAR[3], "\n")
    end
  end
end

local function play(name, keys, frames)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for _ = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
    hold()
  end
end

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
place(S, 1, SHOOT_SPOT)
place(S2, 2, CLEAR)
for _ = 1, 30 do
  emu.frameadvance()
  hold()
end
armed = true
log:write("#;début;", emu.framecount(), "\n")
-- 1. Un seul tir : un sursaut.
play("sursaut B", B, 2)
play("sursaut vol", {}, 160)
-- 2. Des tirs sans arrêt : usure, DOWN, coups à terre, relevé, invulnérabilité.
for i = 1, 60 do
  play("rafale " .. i, B, 2)
  play("rafale vol " .. i, {}, 14)
end
-- 3. Repos : la fin du DOWN et le relevé sans coup.
play("repos", {}, 400)
-- 4. Tirs en l'air (coups de genre 2 : tireur en l'air).
for i = 1, 3 do
  play("air saut " .. i, { A = true }, 2)
  play("air montée " .. i, {}, 6)
  play("air B " .. i, B, 2)
  play("air vol " .. i, {}, 150)
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
