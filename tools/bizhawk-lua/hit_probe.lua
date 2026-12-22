-- Phase 7, sous-étape 3 (EXP-020, relevé 1) : reconnaissance de la touche. ROM USA.
--
-- Image : on sait où le jeu retire les PV (EXP-007 : 0x020F8404, dans UpdateRobo du Robo
-- touché). À cet endroit, r9 = l'état S du Robo touché et r4 = le « coup » qu'il a reçu
-- (+0x02 genre, +0x04 vecteur, +0x10, +0x14 type, +0x18 brut : lecture du code). On cherche
-- qui remplit ce coup : c'est là que se cache le test « la balle rencontre le Robo ».
--   1. un micro sur 0x020F8404 note le coup et les PV ;
--   2. dès le premier coup, des guets d'écriture sont posés sur ses 8 premiers mots : aux
--      coups suivants, ils notent l'instruction qui écrit (le jeu est déterministe) ;
--   3. les photos du pistolet (I / O) et l'adversaire à chaque pas montrent le sort de la balle.
--
-- Scène : celle du relevé 7, scène A (nous en (−40, 30), l'adversaire en (40, −4), rien entre
-- les deux), sans écarter l'adversaire : trois salves.
--
-- Sortie : traces/hit_probe.log (nombres en décimal signé, sauf adresses en hexadécimal)
--   D;image;r9 (S touché);r4 (coup);r4 − r9;r5;r6;r14;8 mots du coup (+0x00..+0x1C);PV avant
--   H;… / G;…                                          comme hit_film.lua (ajoutées au relevé 2)
--   W;image;adresse écrite;décalage dans le coup;instruction (r15);r14;r0;r1;r2;r3
--   Y;image;qui (1 = nous, 2 = l'adversaire);état S+0x48;S+4;position(3);PV S+0x34
--   I;… / O;… / T;… / K;…                              comme flight_film.lua
--   P;image;qui;position(3)                            placement d'un Robo
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\hit_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/hit_probe.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

local function at(x, z) return { x * 4096, 410, z * 4096 } end
local SHOOT_SPOT = at(-40, 30)
local FACING = at(40, -4)

local B = { B = true }
-- { repère, touches, images, placement de notre Robo, placement de l'adversaire }
local SEQUENCE = {
  { "repos", {}, 30 },
  { "placement", {}, 30, SHOOT_SPOT, FACING },
  { "salve 1", B, 2 }, { "vol 1", {}, 90 },
  { "salve 2", B, 2 }, { "vol 2", {}, 90 },
  { "salve 3", B, 2 }, { "vol 3", {}, 120 },
}

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function s32(v)
  v = v & 0xFFFFFFFF
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function i32(addr) return s32(u32(addr)) end
local function vec(addr) return table.concat({ i32(addr), i32(addr + 4), i32(addr + 8) }, ";") end
local function append_words(out, addr, n)
  for k = 0, n - 1 do out[#out + 1] = i32(addr + 4 * k) end
end

local armed = false

-- 1. Le micro sur le retrait des PV. Le premier coup donne l'adresse à guetter.
local hit_base = nil
event.on_bus_exec(function()
  if not armed then return end
  local s, hit = reg(9), reg(4)
  local out = { "D", emu.framecount(), hex(s), hex(hit), hex(hit - s), hex(reg(5)), hex(reg(6)),
    hex(reg(14)) }
  append_words(out, hit, 8)
  out[#out + 1] = i32(s + 0x34)
  log:write(table.concat(out, ";"), "\n")
  if hit_base == nil then hit_base = hit end
end, 0x020F8404, "Damage")

-- 1 bis. Entrée d'AddHit (0x020F13A4, notre nom) : qui ajoute une touche, et avec quoi
-- (format des lignes H de hit_film.lua).
--   H;image;appelant (r14);r0 (coup);r1 (genre);3 arguments de pile;vecteur [r2] (3);
--     fiche [r3] (8 mots)
event.on_bus_exec(function()
  if not armed then return end
  local sp = reg(13)
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }
  append_words(out, sp, 3)
  append_words(out, reg(2), 3)
  append_words(out, reg(3), 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- 1 ter. Ce que le jeu lit à l'entrée d'UpdateGun (format des lignes G de hit_film.lua).
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  local target = u32(GUN + 0x2118)
  log:write(table.concat({ "G", emu.framecount(), i32(reg(13)), i32(u32(target + 0x6C) + 0x23C),
    memory.read_u8(target + 0x70, BUS), hex(target) }, ";"), "\n")
end, 0x020FC664, "GunSight")

-- 2. Les guets, posés hors du micro (dans la boucle principale) une seule fois.
local guarded = false
local seen = {}
local function guard(base)
  for offset = 0, 0x1C, 4 do
    event.on_bus_write(function()
      if not armed then return end
      local key = string.format("%d;%X;%X", emu.framecount(), offset, reg(15))
      if seen[key] then return end
      seen[key] = true
      log:write(table.concat({ "W", emu.framecount(), hex(base + offset), string.format("%02X", offset),
        hex(reg(15)), hex(reg(14)), hex(reg(0)), hex(reg(1)), hex(reg(2)), hex(reg(3)) }, ";"), "\n")
    end, base + offset, "Hit" .. offset)
  end
  log:write("#;guets posés sur ", hex(base), ";", emu.framecount(), "\n")
end

-- 3. Les deux Robos à l'entrée d'UpdateRobo, puis notre pistolet (format de flight_film.lua).
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = (s == S and 1) or (s == S2 and 2) or nil
  if who == nil then return end
  log:write(table.concat({ "Y", emu.framecount(), who, i32(s + 0x48), memory.read_s8(s + 4, BUS),
    vec(s + 0x70), i32(s + 0x34) }, ";"), "\n")
end, 0x020F5050, "RoboIn")

local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then
    log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  end
  dest = nil
end, 0x02028068, "PadOut")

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
    hex(reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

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
  log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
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
armed = true
log:write("#;début;", emu.framecount(), "\n")
for _, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  if move[4] then place(S, 1, move[4]) end
  if move[5] then place(S2, 2, move[5]) end
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
    if hit_base ~= nil and not guarded then
      guarded = true
      guard(hit_base)
    end
  end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
