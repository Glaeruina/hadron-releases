-- EXP-024, point 2 (intermède rattrapage L0) : notre Robo touché en **vrai** combat. ROM USA.
--
-- Image : react_probe.lua à l'envers. Au garage, l'adversaire ne tire jamais : nos réglages
-- de réaction (SP_07) n'ont jamais été vus en jeu. Ici, l'IA du vrai combat nous tire dessus ;
-- on ne touche à rien (manette vide), et on note à chaque pas l'état des deux Robos, notre
-- boîte aux lettres quand nous l'ouvrons, et ce que nous en avons fait. Nos PV sont écrits à
-- 400 : le combat finit par notre KO, la défaite.
--
-- Deux temps :
--   1. vrai-combat-depart.State (dernier menu) : Start, 600 images ; fichiers chargés (L),
--      pour savoir quelle arène est celle de ce combat ;
--   2. vrai-combat-deploye.State (60 images après la sortie du cube) : le relevé.
-- Adresses de la sauvegarde (EXP-023) : nous en 0x021C0614, l'adversaire (TF_01_H) en
-- 0x021C40E0, objet combat en 0x021C9A3C.
--
-- Sortie : traces/hurt_real.log
--   L;image;appelant;chemin                                fichier chargé (temps 1)
--   R, T, M, Z, H, F : comme react_probe.lua (qui = 1 nous, 2 l'adversaire)
--   G;image;phase [combat + 0x34]                         à chacun de nos UpdateRobo
--   U;image;qui                                            entrée d'UpdateGun (r0 = pistolet)
--   Y;image;PV r0;PV r1;r4;r7;[r7 + 0x24]                  comparaison des PV (0x020E83EC)
--   W;image;résultat [r7 + 0xC4]                           verdict rangé (0x020E8410)
--   E;image;PV écrits                                      notre PV forcé au départ
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\hurt_real.lua ...\rom\cra-usa.nds

local MENU = "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
local STATE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
local OUT = "C:/hadron/traces/hurt_real.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0614
local S2 = 0x021C40E0
local COMBAT = 0x021C9A3C
-- Premier essai (400 PV, 6 000 images, sans placement) : 3 coups seulement, l'IA tire de
-- loin derrière les caisses ; d'où le rapprochement (approach) et un relevé plus long.
local START_HP = 600
local MAX_FRAMES = 18000
local NEAR = 20 * 4096
local FAR = 30 * 4096

local log = assert(io.open(OUT, "w"))
local armed = false
local loading = false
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
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

-- Temps 1 : les fichiers chargés.
event.on_bus_exec(function()
  if not loading then return end
  log:write("L;", emu.framecount(), ";", hex(reg(14)), ";", read_text(reg(0)), "\n")
end, 0x0203F4FC, "Load")

-- Les deux Robos à l'entrée d'UpdateRobo (format de react_probe.lua), et la phase du combat.
local tuning_logged = {}
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = who_of(s)
  if who == nil then return end
  if who == 1 then log:write("G;", emu.framecount(), ";", i32(COMBAT + 0x34), "\n") end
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

-- L'ordre des pistolets dans le pas : entrée d'UpdateGun (r0 = le pistolet, S + 0xD08).
event.on_bus_exec(function()
  if not armed then return end
  local gun = reg(0)
  local who = (gun == S + 0xD08 and 1) or (gun == S2 + 0xD08 and 2) or hex(gun)
  log:write("U;", emu.framecount(), ";", who, "\n")
end, 0x020FC664, "GunIn")

-- Avant d'ouvrir une boîte qui n'est pas vide (comme react_probe.lua).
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

-- Boîte traitée et vidée (comme react_probe.lua).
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

-- Le verdict (comme ko_probe.lua, autres lettres : Z y sert déjà à la boîte).
local verdict_at = nil
event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "Y", emu.framecount(), s32(reg(0)), s32(reg(1)), hex(reg(4)),
    hex(reg(7)), i32(reg(7) + 0x24) }, ";"), "\n")
end, 0x020E83EC, "Verdict")
event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "W", emu.framecount(), i32(reg(7) + 0xC4) }, ";"), "\n")
  verdict_at = emu.framecount()
end, 0x020E8410, "Result")

-- Nous ramène à NEAR de l'adversaire, s'il est au sol et à plus de FAR, et si nous sommes
-- dans l'état normal (S + 4 = 0), au plus une fois toutes les 120 images ; à sa hauteur,
-- du côté du centre de l'arène. Ligne P (format de react_probe.lua) : le test la refait.
local last_place = -1000
local function approach()
  if emu.framecount() - last_place < 120 then return end
  if memory.read_s8(S + 4, BUS) ~= 0 or memory.read_u8(S2 + 1, BUS) == 2 then return end
  local fx, fy, fz = i32(S2 + 0x70), i32(S2 + 0x74), i32(S2 + 0x78)
  local dx, dz = i32(S + 0x70) - fx, i32(S + 0x78) - fz
  if math.sqrt(dx * dx + dz * dz) <= FAR then return end
  local d = math.sqrt(fx * fx + fz * fz)
  local k = d > 0 and NEAR / d or 0
  local p = { math.floor(fx - fx * k), fy, math.floor(fz - fz * k) }
  for i, c in ipairs(p) do
    memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS)
  end
  log:write("P;", emu.framecount(), ";1;", table.concat(p, ";"), "\n")
  last_place = emu.framecount()
end

-- Temps 1 : l'arène.
log:write("#;menu;", emu.framecount(), "\n")
assert(savestate.load(MENU, true), "sauvegarde d'état introuvable : " .. MENU)
loading = true
for _ = 1, 2 do
  joypad.set({ Start = true })
  emu.frameadvance()
end
for _ = 1, 600 do emu.frameadvance() end
loading = false

-- Temps 2 : le relevé.
assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
memory.write_s32_le(S + 0x34, START_HP, BUS)
log:write("E;", emu.framecount(), ";", START_HP, "\n")
armed = true
log:write("#;début;", emu.framecount(), "\n")
local frames = 0
while frames < MAX_FRAMES and (verdict_at == nil or emu.framecount() < verdict_at + 30) do
  joypad.set({})
  emu.frameadvance()
  frames = frames + 1
  if verdict_at == nil and i32(COMBAT + 0x34) == 5 then approach() end
  if frames % 1200 == 0 then
    client.screenshot("C:/hadron/traces/hurt_real_" .. emu.framecount() .. ".png")
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
