-- Phase 7, sous-étape 5, palier 2 (EXP-023, relevé 4) : le film du KO, au garage. ROM USA.
--
-- Image : le film de la réaction (react_film.lua, dont ce fichier est une copie), mais
-- jusqu'au bout : l'adversaire tombe à 0 PV, le combat passe au ralenti, l'écran blanchit,
-- l'arbitre rend son verdict.
--
-- Au garage, le KO n'existe pas (relevé 1) : on **baisse le drapeau « pas de KO »**
-- (`[combat + 0x24]` = 0, objet combat en 0x021C9670, relevé 1) et on **écrit 100 PV** dans
-- l'adversaire (un KO en quelques balles) ; les deux écritures sont notées (lignes #) pour
-- être refaites à l'identique.
--
-- En plus du format de react_film.lua, l'ordre du tour de combat (lignes notées dans
-- l'ordre d'exécution) :
--   B;image;phase;compteur KO;fondu valeur;pas;cible   entrée de la grande fonction
--                                                       (0x020E5CAC), objet combat
--   U;image                                            affichage (0x020E9B48)
--   N;image                                            un pas (0x020E9638)
--   Q;image;adresse;valeur                             gestionnaire du KO (0x020E828C) :
--                                                       le compteur pair / impair [sp + 4]
--   V;image;Robo 1;Robo 2                              PushRobos (0x020F3F78)
--   F;image;pc;valeur                                  écriture de la phase [combat + 0x34]
--   E;image;qui;pc;valeur                              écriture des PV d'un Robo
--   J;image;PV r0;PV r1 / Z;image;résultat             verdict (comme ko_probe.lua)
-- Captures : traces/ko_film_<image>.png (une par seconde après le KO).
--
-- Historique, la réaction (react_film.lua) :
-- L'IA de l'adversaire est rendue **muette** : à l'entrée de chacun de ses `UpdateRobo`, ses
-- touches (`S₂ + 0x3ABC` appuyées, `+0x3ABE` relâchées, `+0x3AC0` tenues) sont effacées.
-- Il se comporte alors comme l'adversaire simulé du client (manette vide) : il ne bouge que
-- sous nos coups (sonde du 2026-11-16 : immobile à sa place, il pivote seulement vers nous).
--
-- Avant le film (lignes P seulement) : R ouvre l'arène de test, les deux Robos sont posés
-- (nous en (−40, 30), l'adversaire en (−55, 5), comme react_probe.lua), 30 images de repos.
--
-- Sortie : traces/ko_film.log
--   K, C, D, X, I, O, T : comme hit_film.lua (format des films, lu par hadron_client::film)
--   R;image;2;…            l'adversaire à l'entrée d'UpdateRobo, format de react_probe.lua
--   H;…                    entrée d'AddHit, comme hit_film.lua
--   P;image;qui;position(3)  placement d'un Robo (aussi avant le film : film_play le refait)
--   #;IA muette;image      marque : film_play.lua (FILM_MUTE) rend l'IA muette aussi
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\ko_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/ko_film.log"
local SHOTS = "C:/hadron/traces/ko_film_"
local COMBAT = 0x021C9670
local FOE_HP = 100
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local SHOOT_SPOT = at(-40, 30)
local CLEAR = at(-55, 5)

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

-- Manette (comme les films).
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  if armed then log:write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n") end
  dest = nil
end, 0x02028068, "PadOut")

-- L'adversaire au format de react_probe.lua (ligne R).
local function foe_line(s)
  local out = { "R", emu.framecount(), 2 }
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
end

-- Les deux Robos à l'entrée d'UpdateRobo : l'IA de l'adversaire rendue muette (toujours),
-- puis X pour nous (format d'anim_film.lua) et R pour lui.
event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
    if armed then foe_line(S2) end
    return
  end
  if s ~= S or not armed then return end
  local rotation = {}
  append_words(rotation, S + 0x104, 9)
  log:write(table.concat({ "X", emu.framecount(), S, reg(3), vec(S + 0x70), vec(S + 0x7C),
    vec(S + 0x94), i32(S + 0x68), memory.read_u8(S + 1, BUS), i32(S + 0x48),
    memory.read_s16_le(S + 0x24, BUS), memory.read_s8(S + 4, BUS),
    memory.read_s16_le(S + 0x22, BUS), i32(S + 0x5C), vec(S + 0xF4),
    memory.read_s8(S + 0xA, BUS), memory.read_u8(S, BUS), table.concat(rotation, ";"),
    memory.read_s8(S + 3, BUS) }, ";"), "\n")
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
  if reg(0) ~= GUN or not armed then return end
  inside = true
  start = reg(1)
  gun_line("I")
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  inside = false
  gun_line("O")
end, 0x020FD9CC, "GunOut")
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    hex(reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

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

-- L'ordre du tour de combat (EXP-023, palier 2).
event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "B", emu.framecount(), i32(COMBAT + 0x34), i32(COMBAT + 0x2C),
    i32(COMBAT + 0x0C), i32(COMBAT + 0x10), i32(COMBAT + 0x14) }, ";"), "\n")
end, 0x020E5CAC, "Tick")
event.on_bus_exec(function()
  if armed then log:write("U;", emu.framecount(), "\n") end
end, 0x020E9B48, "Display")
local last_step = 0
event.on_bus_exec(function()
  last_step = emu.framecount()
  if armed then log:write("N;", emu.framecount(), "\n") end
end, 0x020E9638, "Step")
event.on_bus_exec(function()
  if not armed then return end
  local p = u32(reg(13) + 4)
  log:write(table.concat({ "Q", emu.framecount(), hex(p), i32(p) }, ";"), "\n")
end, 0x020E828C, "KoPhase")
event.on_bus_exec(function()
  if not armed then return end
  log:write(table.concat({ "V", emu.framecount(), hex(reg(1)), hex(reg(2)) }, ";"), "\n")
end, 0x020F3F78, "Push")
event.on_bus_write(function(_, value)
  if not armed then return end
  log:write(table.concat({ "F", emu.framecount(), hex(reg(15) - 8), tostring(value) }, ";"), "\n")
end, COMBAT + 0x34, "Phase")
for who, s in ipairs({ S, S2 }) do
  event.on_bus_write(function(_, value)
    if not armed then return end
    log:write(table.concat({ "E", emu.framecount(), who, hex(reg(15) - 8),
      tostring(s32(value or 0)) }, ";"), "\n")
  end, s + 0x34, "Hp" .. who)
end
event.on_bus_exec(function()
  log:write(table.concat({ "J", emu.framecount(), s32(reg(0)), s32(reg(1)) }, ";"), "\n")
end, 0x020E83EC, "Verdict")
event.on_bus_exec(function()
  log:write(table.concat({ "Z", emu.framecount(), i32(reg(7) + 0xC4) }, ";"), "\n")
end, 0x020E8410, "Result")

-- Attente du combat : la caméra passe en mode 1 puis en mode 4 (comme les films).
local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- Un placement, noté même avant le film : film_play.lua le refait à la même image.
local function place(s, who, p)
  for i, c in ipairs(p) do
    memory.write_s32_le(s + 0x70 + 4 * (i - 1), c, BUS)
  end
  log:write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
end

local function play(name, keys, frames)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for _ = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
  end
end

log:write("#;IA muette;", emu.framecount(), "\n")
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
for _ = 1, 30 do emu.frameadvance() end
-- Le garage sans son drapeau « pas de KO », et l'adversaire à 100 PV (vérifiés d'abord :
-- c'est bien l'objet combat du relevé 1).
assert(u32(COMBAT + 0x34) == 5 and u32(COMBAT + 0x24) == 1, "objet combat inattendu")
memory.write_u32_le(COMBAT + 0x24, 0, BUS)
log:write("#;drapeau KO baissé;", emu.framecount(), "\n")
memory.write_u32_le(S2 + 0x34, FOE_HP, BUS)
log:write("#;PV adversaire;", emu.framecount(), ";", FOE_HP, "\n")
armed = true
local B = { B = true }
log:write("#;début;", emu.framecount(), "\n")
-- 1. Des rafales jusqu'au KO (phase 6), puis 2 de plus (tirs ignorés ?).
local after = 0
for i = 1, 60 do
  play("rafale " .. i, B, 2)
  play("rafale vol " .. i, {}, 14)
  if u32(COMBAT + 0x34) ~= 5 then after = after + 1 end
  if after >= 2 then break end
end
log:write("#;KO;", emu.framecount(), ";", i32(S2 + 0x34), "\n")
-- 2. Repos jusqu'au dernier pas, plus 5 s ; une capture par seconde.
for f = 1, 1800 do
  joypad.set({})
  emu.frameadvance()
  if f % 60 == 0 then client.screenshot(SHOTS .. emu.framecount() .. ".png") end
  if emu.framecount() - last_step > 300 then break end
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
