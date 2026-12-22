-- Phase 8, sous-étape 2 (EXP-028, relevé 2) : l'objet bombe pas à pas. Sans personne devant.
-- ROM USA. Lancé par l'assistant.
--
-- L'objet bombe est en S + 0x2E2C, long de 0x5FC octets (l'objet suivant, S + 0x3428, est
-- passé à la fonction appelée juste après) ; son dernier mot (+0x5F8) pointe sur la fiche.
-- UpdateBomb (0x020EB25C, notre nom) reçoit r0 = l'objet, r3 = la position de l'adversaire ;
-- elle est appelée en 0x020E4904, 0x020E4AC8 et 0x020E9830 (retours en +4).
--
-- Scénario (comme bomb_probe.lua) : arène de test, Robos posés sur la rangée dégagée (nous en
-- (−70, 15), l'adversaire muet en (−30, 15)) ; R bref (lancer), 120 images ; R tenu 30 images
-- (visée), puis relâché, 150 images.
--
-- Sortie : traces/bomb_trace.log
--   I;image;état du générateur;r1;r2;r3;mots de l'objet (383, signés)   entrée d'UpdateBomb
--   O;image;état du générateur;mots de l'objet                          sortie
--   A;image;r0;r1;r2;r3;[sp];[sp+4];appelant;[r3] (3, la position visée)  entrée de 0x020EA8DC
--   H;image;appelant;r0;[sp];fiche du coup (8 mots, [r3]);r1 (genre);direction ([r2], 3);
--     [sp + 4] (facteur);[sp + 8] (type)                                entrée d'AddHit
--     (les 5 derniers champs depuis le relevé 8)
--   Q;image;qui (1 adversaire, 2 lanceur);rayon du Robo;centre du Robo (3);âge de la boule;
--     rayon de la boule;centre de la boule (3);bits « déjà touché »   test de touche d'une boule
--   S;image;S+4;S+0x48                                                  notre Robo, quand ça change
--   #;repère;image

-- Relevé 6 : des scènes, comme pickup_film.lua ; chacune repart de la sauvegarde, équipe sa
-- bombe (equip_bomb.lua), pose les Robos et écrit traces/bomb_<scène>.log (la scène
-- « standard » garde traces/bomb_trace.log). Ligne de plus :
--   L;image;nom demandé par le jeu (catégorie 9, le nôtre d'abord)
-- Relevé 7 (juste après chaque ligne I) : les entrées d'UpdateBomb venues d'ailleurs :
--   R;image;5ᵉ argument (en l'air ?);[r1 + 0x4C] (vitesse du curseur ?);notre centre
--     ([bombe + 0x48] + 4, 3);centre de l'adversaire ([bombe + 0x4C] + 4, 3);position de
--     l'adversaire ([r3], 3);vecteur pointé par [bombe + 0x2C] (3, poussée du curseur ?)
-- Variable facultative : BOMB_ONLY = { "mine", … } (sinon toutes les scènes).

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT_DIR = "C:/hadron/traces/"
local BUS = "ARM9 System Bus"
EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_bomb.lua")
EQUIP_ONLY = nil
local S = 0x021C0248
local S2 = 0x021C3D14
local BOMB = S + 0x2E2C
local WORDS = 0x5FC // 4
local RAND = 0x020C85B0

local log = nil
local armed = false
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function i32(a) return memory.read_s32_le(a, BUS) end
local function at(x, z) return { math.floor(x * 4096), 410, math.floor(z * 4096) } end
local function object_words()
  local out = {}
  for k = 0, WORDS - 1 do out[#out + 1] = i32(BOMB + 4 * k) end
  return table.concat(out, ";")
end

local inside = false
event.on_bus_exec(function()
  if not armed or reg(0) ~= BOMB then return end
  inside = true
  log:write("I;", emu.framecount(), ";", hex(memory.read_u32_le(RAND, BUS)), ";", hex(reg(1)), ";",
    hex(reg(2)), ";", hex(reg(3)), ";", object_words(), "\n")
  -- Relevé 7 : les entrées d'UpdateBomb qui viennent d'ailleurs (avant que la bombe ne les lise).
  local sp = reg(13)
  local ours, foe = memory.read_u32_le(BOMB + 0x48, BUS), memory.read_u32_le(BOMB + 0x4C, BUS)
  local push = memory.read_u32_le(BOMB + 0x2C, BUS)
  local out = { "R", emu.framecount(), i32(sp), i32(reg(1) + 0x4C) }
  for _, a in ipairs({ ours + 4, foe + 4, reg(3) }) do
    for k = 0, 2 do out[#out + 1] = i32(a + 4 * k) end
  end
  for k = 0, 2 do out[#out + 1] = (push ~= 0) and i32(push + 4 * k) or 0 end
  log:write(table.concat(out, ";"), "\n")
end, 0x020EB25C, "BombIn")
for _, back in ipairs({ 0x020E4908, 0x020E4ACC, 0x020E9834 }) do
  event.on_bus_exec(function()
    if not inside then return end
    inside = false
    log:write("O;", emu.framecount(), ";", hex(memory.read_u32_le(RAND, BUS)), ";",
      object_words(), "\n")
  end, back, "BombOut" .. hex(back))
end

event.on_bus_exec(function()
  if not armed or reg(0) ~= BOMB then return end
  local sp = reg(13)
  log:write(table.concat({ "A", emu.framecount(), hex(reg(0)), hex(reg(1)), hex(reg(2)),
    hex(reg(3)), hex(memory.read_u32_le(sp, BUS)), hex(memory.read_u32_le(sp + 4, BUS)),
    hex(reg(14)), i32(reg(3)), i32(reg(3) + 4), i32(reg(3) + 8) }, ";"), "\n")
end, 0x020EA8DC, "BombAim")

-- Le test de touche d'une boule d'explosion (0x020EA2A4, relevé 5) : juste après chacun des
-- deux appels de 0x020E5104 (centre et rayon de touche d'un Robo, écrits en [sp+0x40] et
-- [sp+0x44..0x4C]) ; r5 = l'entrée de la boule (âge +4, rayon +8, centre +0xC, bits +2).
for who, at in pairs({ [1] = 0x020EA504, [2] = 0x020EA620 }) do
  event.on_bus_exec(function()
    if not armed then return end
    local sp, e = reg(13), reg(5)
    log:write(table.concat({ "Q", emu.framecount(), who, i32(sp + 0x40), i32(sp + 0x44),
      i32(sp + 0x48), i32(sp + 0x4C), memory.read_u16_le(e + 4, BUS), i32(e + 8), i32(e + 0xC),
      i32(e + 0x10), i32(e + 0x14), memory.read_u16_le(e + 2, BUS) }, ";"), "\n")
  end, at, "BlastTest" .. who)
end

event.on_bus_exec(function()
  if not armed then return end
  local out = { "H", emu.framecount(), hex(reg(14)), hex(reg(0)), memory.read_s32_le(reg(13), BUS) }
  for k = 0, 7 do out[#out + 1] = i32(reg(3) + 4 * k) end
  out[#out + 1] = reg(1) & 0xFFFF
  for k = 0, 2 do out[#out + 1] = i32(reg(2) + 4 * k) end
  out[#out + 1] = i32(reg(13) + 4)
  out[#out + 1] = i32(reg(13) + 8)
  log:write(table.concat(out, ";"), "\n")
end, 0x020F13A4, "AddHit")

-- Relevé 8 : la bombe remise à zéro par le Robo touché (0x020EA8C0 appelée de 0x020F8878).
--   Z;image;appelant
event.on_bus_exec(function()
  if armed and reg(0) == BOMB then log:write("Z;", emu.framecount(), ";", hex(reg(14)), "\n") end
end, 0x020EA8C0, "BombReset")

local last = nil
event.on_bus_exec(function()
  local s = reg(0)
  if s == S2 then
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
    return
  end
  if s ~= S or not armed then return end
  local now = memory.read_s8(S + 4, BUS) .. ";" .. i32(S + 0x48)
  if now ~= last then
    log:write("S;", emu.framecount(), ";", now, "\n")
    last = now
  end
end, 0x020F5050, "RoboIn")

local mode, seen_one = nil, false
event.on_bus_exec(function()
  mode = reg(1)
  if mode == 1 then seen_one = true end
end, 0x020E8E64, "Modes")

-- La bombe demandée par le jeu (catégorie 9) : la nôtre d'abord, puis celle de l'adversaire.
local function read_text(addr)
  local chars = {}
  for i = 0, 31 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
event.on_bus_exec(function()
  if log and reg(0) == 9 then log:write("L;", emu.framecount(), ";", read_text(reg(1)), "\n") end
end, 0x02096A20, "LoadPerform")

local function play(name, keys, frames)
  log:write("#;", name, ";", emu.framecount(), "\n")
  for _ = 1, frames do
    joypad.set(keys)
    emu.frameadvance()
  end
end

-- Le script des scènes : R bref (lancer), puis R tenu `hold` images (30 par défaut ; visée),
-- avec les touches `keys` en plus (la croix, relevé 8), et relâché.
local function throws(wait, hold, keys)
  play("repos", {}, 10)
  play("R bref", { R = true }, 2)
  play("après R bref", {}, wait)
  local held = { R = true }
  for k, v in pairs(keys or {}) do held[k] = v end
  play("R tenu", held, hold or 30)
  play("après R relâché", {}, 150)
end

-- Relevé 8 : R pressé pendant la salve de BM_DIRECT (7 pas), puis pendant la recharge (45 pas).
local function rapid()
  play("repos", {}, 10)
  play("R bref", { R = true }, 2)
  play("pendant la salve", {}, 4)
  play("R bref 2", { R = true }, 2)
  play("pendant la recharge", {}, 20)
  play("R bref 3", { R = true }, 2)
  play("après", {}, 150)
end

-- (nom, fichier, bombe, nous, adversaire, attente après le premier lancer, [R tenu (images),
-- touches pendant R tenu, script à la place de throws])
local SCENES = {
  { "standard", "bomb_trace.log", "bomb001", at(-70, 15), at(-30, 15), 120 },
  -- Le muret x ∈ [−50, −46], z ∈ [20, 50] entre les Robos : les branches « mur » du vol.
  { "mur", "bomb_mur.log", "bomb001", at(-56, 35), at(-20, 35), 120 },
  { "sway", "bomb_sway.log", "bomb008", at(-70, 15), at(-30, 15), 120 },    -- BM_R_SHOOT
  { "lock_on", "bomb_lock_on.log", "bomb054", at(-70, 15), at(-30, 15), 120 }, -- BM_DIRECT
  { "gemini", "bomb_gemini.log", "bomb017", at(-70, 15), at(-30, 15), 120 },  -- 2 obus
  { "wave", "bomb_wave.log", "bomb004", at(-70, 15), at(-30, 15), 120 },      -- 3 boules
  -- BM_IDLING_D : une mine (60 pas, fusée 12,5), posée à 15 % de 100, loin de l'adversaire.
  { "mine", "bomb_mine.log", "bomb012", at(-75, 15), at(25, 15), 200 },
  { "wall", "bomb_wall.log", "bomb027", at(-70, 15), at(-30, 15), 120 },      -- fin d'arc
  -- Relevé 8 : les chemins jamais parcourus.
  -- L'adversaire à 10 : l'explosion atteint aussi le lanceur.
  { "self", "bomb_self.log", "bomb001", at(-70, 15), at(-60, 15), 120 },
  -- BM_CARAT : arc plat, after_arc = 0 : l'obus continue tout droit ; 3 boules tous les 3 pas.
  { "straight", "bomb_straight.log", "bomb038", at(-70, 15), at(-10, 15), 120 },
  -- BM_SMASH : fiche + 0x97 = 1 (lancer à plat), vitesse 20, fusée de rayon 0.
  { "smash", "bomb_smash.log", "bomb028", at(-70, 15), at(-30, 15), 120 },
  -- BM_NAGAMITU : charge (30 pas) partielle, coups « depuis le lanceur » (from_owner).
  { "nagamitu", "bomb_nagamitu.log", "bomb036", at(-70, 15), at(-30, 15), 120 },
  -- BM_CHARGE : charge (20 pas) pleine.
  { "charge", "bomb_charge.log", "bomb051", at(-70, 15), at(-30, 15), 120, 60 },
  -- La croix en diagonale pendant 60 pas de visée : le curseur poussé, jusqu'au contour.
  { "croix", "bomb_croix.log", "bomb001", at(-70, 15), at(-30, 15), 120, 120,
    { Left = true, Up = true } },
  -- BM_DIRECT : R pendant la salve, puis pendant la recharge.
  { "recharge", "bomb_recharge.log", "bomb054", at(-70, 15), at(-30, 15), 0, nil, nil, rapid },
}

local function wanted(name)
  if BOMB_ONLY == nil then return true end
  for _, only in ipairs(BOMB_ONLY) do
    if only == name then return true end
  end
  return false
end

for _, scene in ipairs(SCENES) do
  local name, file, bomb, ours, foe, wait, hold, keys, script = table.unpack(scene, 1, 9)
  if wanted(name) then
    armed, inside, last = false, false, nil
    mode, seen_one = nil, false
    log = assert(io.open(OUT_DIR .. file, "w"))
    log:write("#;scène;", name, ";", bomb, "\n")
    assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
    equip_bomb(bomb)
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
    for i, c in ipairs(ours) do memory.write_s32_le(S + 0x70 + 4 * (i - 1), c, BUS) end
    for i, c in ipairs(foe) do memory.write_s32_le(S2 + 0x70 + 4 * (i - 1), c, BUS) end
    for _ = 1, 30 do emu.frameadvance() end
    armed = true
    if script then script() else throws(wait, hold, keys) end
    log:write("#;fin;", emu.framecount(), "\n")
    armed = false
    log:close()
    log = nil
  end
end
client.exit()
