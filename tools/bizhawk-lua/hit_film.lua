-- Phase 7, sous-étape 3 (EXP-020, relevé 2) : le film de la touche. ROM USA.
--
-- Image : un film rejouable (format d'anim_film.lua : lignes C, D, K, X, I, O, T), où nos
-- balles touchent l'adversaire par les trois chemins lus dans UpdateGun (relevé 1) :
--   - la position de la balle près du centre de la cible (scènes « loin », « en l'air ») ;
--   - « à bout portant » : la cible déjà près du canon quand la balle naît ;
--   - « contre le mur » : la balle s'arrête dans le décor tout près de la cible.
-- Le dernier chemin demande une REPRISE : la scène est d'abord jouée sans rien noter
-- (sauvegarde d'état en mémoire), on note le pas où une balle s'arrête dans le décor et sa
-- position, puis on revient en arrière et on pose l'adversaire à cet endroit juste avant ce pas.
--
-- Avant le film (rien n'est noté) : R ouvre l'arène de test, les deux Robos sont posés
-- (nous en (−40, 30), l'adversaire en (40, −4) : rien entre les deux), 30 images de repos.
--
-- Sortie : traces/hit_film.log
--   K, C, D, X, I, O, T : comme anim_film.lua
--   G;image;5ᵉ argument d'UpdateGun ([sp]);rayon de la cible [[cible + 0x6C] + 0x23C];
--     u8 [cible + 0x70];cible                           à l'entrée d'UpdateGun (notre pistolet)
--   H;image;appelant;coup;genre;attaque;f;type;vecteur [r2] (3);fiche [r3] (8 mots)
--                                                     entrée d'AddHit (0x020F13A4)
--   E;image;S touché;coup − S;8 mots du coup;PV avant  retrait des PV (0x020F8404)
--   Y;image;qui (1 = nous, 2 = l'adversaire);état S+0x48;S+4;position(3);PV S+0x34
--   P;image;qui;position(3)                           placement d'un Robo
--   #;repère;image
-- Lancement (par l'assistant, après python tools/bizhawk-lua/check.py) :
--   EmuHawk.exe --fullscreen --lua=...\hit_film.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/hit_film.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local S2 = 0x021C3D14
local GUN = S + 0xD08
local RAND = 0x020C85B0

local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local SHOOT_SPOT = at(-40, 30)
-- Caché derrière la caisse (carré de 14 centré à l'origine, EXP-018) : la ligne depuis
-- SHOOT_SPOT coupe son bord x = −7,14 vers z ≈ 2,6 ; les balles s'y arrêtent.
local HIDDEN = at(20, -20)
local CLEAR = at(-55, 5)      -- ligne dégagée depuis SHOOT_SPOT (touches du premier essai)
-- 11 unités devant nous, vers CLEAR (direction (−0,514 ; −0,857)) : le canon (≈ 7,6 devant
-- notre centre) est alors à ≈ 3,6 du centre de la cible, moins que rayon + nez (6,7).
local POINT_BLANK = at(-40 - 11 * 0.514, 30 - 11 * 0.857)

local B = { B = true }
-- { repère, touches, images, adversaire tenu à cette position (réécrite à chaque image) }
-- La scène « mur » vient d'abord (adversaire frais), « en l'air » en dernier (elle l'a mis
-- à terre au premier essai).
local SEQUENCE = {
  { "mur placement", {}, 30, HIDDEN }, { "mur B", B, 2, HIDDEN }, { "mur vol", {}, 60, HIDDEN },
  { "mur repos", {}, 220 },
  { "loin placement", {}, 30, CLEAR }, { "loin B", B, 2, CLEAR }, { "loin vol", {}, 60, CLEAR },
  { "loin repos", {}, 220 },
  { "bout portant", {}, 30, POINT_BLANK }, { "bout portant B", B, 2, POINT_BLANK },
  { "bout portant vol", {}, 60, POINT_BLANK }, { "bout portant repos", {}, 220 },
  { "air placement", {}, 30, CLEAR }, { "air saut", { A = true }, 2, CLEAR },
  { "air montée", {}, 6, CLEAR }, { "air B", B, 2, CLEAR }, { "air vol", {}, 120, CLEAR },
  { "repos", {}, 30 },
}
-- La répétition couvre les trois premiers mouvements (la scène « mur »).
local REHEARSED = 3

local log = assert(io.open(OUT, "w"))
local armed = false -- on note
local rehearsal = false -- on répète (rien n'est noté)
local function write(...)
  if armed then log:write(...) end
end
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
  write("K;", emu.framecount(), ";", memory.read_u16_le(dest + 4, BUS), "\n")
  dest = nil
end, 0x02028068, "PadOut")

-- Les deux Robos à l'entrée d'UpdateRobo : X pour nous (format d'anim_film.lua), Y pour les deux.
event.on_bus_exec(function()
  if not armed then return end
  local s = reg(0)
  local who = (s == S and 1) or (s == S2 and 2) or nil
  if who == nil then return end
  log:write(table.concat({ "Y", emu.framecount(), who, i32(s + 0x48), memory.read_s8(s + 4, BUS),
    vec(s + 0x70), i32(s + 0x34) }, ";"), "\n")
  if who ~= 1 then return end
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

-- Notre pistolet, à l'entrée et à la sortie d'UpdateGun (format de gun_trace.lua), plus G.
-- Pendant la répétition : on cherche le premier pas où une balle en vol s'arrête sans toucher.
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
local function slot_state(slot) return memory.read_u8(GUN + 0x134 + 0x330 * slot + 5, BUS) end
local inside, flying, hit_seen = false, {}, false
local wall_stop = nil -- { image, position } trouvé par la répétition
event.on_bus_exec(function()
  if reg(0) ~= GUN or not (armed or rehearsal) then return end
  inside = true
  start = reg(1)
  hit_seen = false
  for slot = 0, 9 do flying[slot] = slot_state(slot) == 1 end
  if armed then
    local target = u32(GUN + 0x2118)
    log:write(table.concat({ "G", emu.framecount(), i32(reg(13)), i32(u32(target + 0x6C) + 0x23C),
      memory.read_u8(target + 0x70, BUS), hex(target) }, ";"), "\n")
    gun_line("I")
  end
end, 0x020FC664, "GunIn")
event.on_bus_exec(function()
  if not inside then return end
  inside = false
  if armed then gun_line("O") end
  if rehearsal and wall_stop == nil and not hit_seen then
    for slot = 0, 9 do
      if flying[slot] and slot_state(slot) == 2 then
        local base = GUN + 0x134 + 0x330 * slot + 0x18
        wall_stop = { emu.framecount(), { i32(base), 410, i32(base + 8) } }
        break
      end
    end
  end
end, 0x020FD9CC, "GunOut")
event.on_bus_exec(function()
  if not armed or reg(0) ~= GUN then return end
  log:write(table.concat({ "T", emu.framecount(), s32(reg(1)), s32(reg(2)), s32(reg(3)),
    hex(reg(14)) }, ";"), "\n")
end, 0x020FC0D4, "GunStart")

-- Entrée d'AddHit (0x020F13A4) et retrait des PV (0x020F8404).
event.on_bus_exec(function()
  hit_seen = true
  if not armed then return end
  local sp = reg(13)
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), s32(reg(1)) }
  append_words(out, sp, 3)
  append_words(out, reg(2), 3)
  append_words(out, reg(3), 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")
event.on_bus_exec(function()
  if not armed then return end
  local s, hit = reg(9), reg(4)
  local out = { "E", emu.framecount(), hex(s), hex(hit - s) }
  append_words(out, hit, 8)
  out[#out + 1] = i32(s + 0x34)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F8404, "Damage")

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
  write("P;", emu.framecount(), ";", who, ";", table.concat(p, ";"), "\n")
end

-- Tient l'adversaire en place : sa position est réécrite après chaque image (une ligne P
-- seulement quand la position tenue change).
local held, held_logged = nil, nil
local function hold()
  if held == nil then return end
  for i, c in ipairs(held) do
    memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS)
  end
  if held_logged ~= held then
    held_logged = held
    write("P;", emu.framecount(), ";2;", table.concat(held, ";"), "\n")
  end
end

-- Joue un mouvement. Après la répétition, l'adversaire est tenu au point d'arrêt dans le décor
-- dès que les images jusqu'au pas d'avant l'arrêt sont faites, et jusqu'à la fin de la scène.
local at_wall = false
local function play(move, scene_wall)
  held = move[4]
  if scene_wall and at_wall then held = wall_stop[2] end
  hold()
  for _ = 1, move[3] do
    joypad.set(move[2])
    emu.frameadvance()
    -- Deux pas avant l'arrêt : le point visé [cible + 4] retarde d'un pas sur la position
    -- (premier essai : posé au pas d'avant, le pistolet testait encore l'ancien centre).
    if scene_wall and armed and wall_stop and not at_wall and emu.framecount() == wall_stop[1] - 3 then
      at_wall = true
      write("#;adversaire au point d'arrêt;", emu.framecount(), "\n")
      held = wall_stop[2]
    end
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
place(S2, 2, HIDDEN)
for _ = 1, 30 do emu.frameadvance() end
-- La répétition de la scène « mur », sans rien noter, puis retour en arrière.
local saved = memorysavestate.savecorestate()
rehearsal = true
for i = 1, REHEARSED do play(SEQUENCE[i], false) end
rehearsal = false
memorysavestate.loadcorestate(saved)
memorysavestate.removestate(saved)
armed = true
log:write("#;début;", emu.framecount(), "\n")
if wall_stop then
  log:write("#;répétition : arrêt dans le décor à l'image ", wall_stop[1], " en ",
    table.concat(wall_stop[2], ";"), ";", emu.framecount(), "\n")
else
  log:write("#;répétition : aucun arrêt dans le décor;", emu.framecount(), "\n")
end
for i, move in ipairs(SEQUENCE) do
  log:write("#;", move[1], ";", emu.framecount(), "\n")
  play(move, i <= REHEARSED)
end
log:write("#;fin;", emu.framecount(), "\n")
log:close()
client.exit()
