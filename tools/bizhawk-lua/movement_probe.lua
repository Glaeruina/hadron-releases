-- Phase 5, EXP-017 : qui écrit la position, la vitesse et l'état du Robo, et comment le Robo
-- bouge pour des touches connues. Sans personne devant. ROM USA.
--
-- Départ : combat-depart.State. Depuis le relevé 4 (2026-11-15), c'est le menu du garage :
-- R ouvre l'arène de test, avec un adversaire qui bouge mais n'attaque pas (développeur).
-- (Relevés 1 à 3 : dernier menu avant un combat, Start.) Le script :
--   1. appuie sur LAUNCH_BUTTON, attend SANS TOUCHE que le Robo apparaisse (marteler A dans
--      un menu pourrait choisir quelque chose), puis martèle A (2 images enfoncé / 2 relâché)
--      tant qu'il est dans l'état 38 (cube, H-030) ;
--   2. attend que le Robo soit posé, puis joue la batterie SEQUENCE (touches tenues pendant
--      un nombre d'images) ;
--   3. ferme l'émulateur.
-- Pendant toute la partie, des guets d'écriture (event.on_bus_write) sur S + 0x48 (état),
-- S + 0x70..0x78 (position) et S + 0x7C..0x84 (vitesse) comptent les instructions qui écrivent.
--
-- Sorties :
--   traces/movement_probe.log      même format que combat_trace.lua (S, R, K, P, C, #),
--                                  plus « Q;image;étiquette » au début de chaque mouvement
--   traces/movement_writers.txt    pour chaque champ : adresse de l'instruction (r15) et
--                                  appelant (r14), avec le nombre d'écritures
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\movement_probe.lua ...\rom\cra-usa.nds

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/movement_probe"
local WRITERS = "C:/hadron/traces/movement_writers.txt"
local BUS = "ARM9 System Bus"
local RAND = 0x020C85B0
local IN_CUBE = 0x26
local LAUNCH_BUTTON = "R"

-- Batterie : { étiquette, touches tenues, durée en images }. « Up » = croix vers le haut.
-- Relevé 2 : d'après le développeur, tenir A fait sauter plus haut ; l'airdash part à l'appui
-- de A en l'air, dans la direction de la croix tenue.
local SEQUENCE = {
  -- Relevé 10 : la caméra (H-034). Marche dans les 4 directions, longue attente (la vue de
  -- dessus tourne lentement), puis marche vers le haut. (Relevés 2 à 9 : voir EXP-017.)
  { "immobile", {}, 30 },
  { "haut", { Up = true }, 90 },
  { "droite", { Right = true }, 60 },
  { "bas", { Down = true }, 60 },
  { "gauche", { Left = true }, 60 },
  { "attente", {}, 600 },
  { "haut 2", { Up = true }, 90 },
  { "fin", {}, 30 },
}

local log = assert(io.open(OUT .. ".log", "w"))
local function write(...) log:write(table.concat({ ... }, ";"), "\n") end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(addr) return memory.read_u32_le(addr, BUS) end
local function vec(addr)
  return hex(u32(addr)) .. ";" .. hex(u32(addr + 4)) .. ";" .. hex(u32(addr + 8))
end

-- Robo du joueur (EXP-013).
local S = nil
local function read_name(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
-- Relevé 6 : l'adversaire aussi (E = le premier autre Robo vu), pour la direction de l'airdash.
local E = nil
event.on_bus_exec(function()
  local s = reg(0)
  if read_name(u32(s + 0x304 + 0x6C)) == "SP_07_H" then
    S = S or s
  elseif E == nil and s ~= S then
    E = s
  end
end, 0x020F4328, "FindRobo")

-- Trace, comme combat_trace.lua.
event.on_bus_exec(function()
  write("S", emu.framecount(), hex(reg(14) - 4), hex(reg(0)))
end, 0x0203FFC8, "RandSeed")
local draw = nil
event.on_bus_exec(function() draw = { hex(reg(14) - 4), hex(reg(0)) } end, 0x0203FF74, "RandIn")
event.on_bus_exec(function()
  if draw == nil then return end
  write("R", emu.framecount(), draw[1], draw[2], hex(reg(0)), hex(u32(RAND)))
  draw = nil
end, 0x0203FFB0, "RandOut")
local dest = nil
event.on_bus_exec(function() dest = reg(1) end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  write("K", emu.framecount(), hex(memory.read_u16_le(dest + 4, BUS)),
    hex(memory.read_u16_le(dest, BUS)), hex(memory.read_u16_le(dest + 2, BUS)))
  dest = nil
end, 0x02028068, "PadOut")
event.on_bus_exec(function()
  if S == nil then
    write("P", emu.framecount(), hex(u32(RAND)), "-", "-", "-", "-")
  else
    write("P", emu.framecount(), hex(u32(RAND)), hex(u32(S + 0x48)),
      hex(u32(S + 0x70)), hex(u32(S + 0x74)), hex(u32(S + 0x78)),
      hex(u32(S + 0x7C)), hex(u32(S + 0x80)), hex(u32(S + 0x84)), hex(u32(S + 0x34)),
      -- Relevé 3 : ce que UpdateRobo passe à IntegrateMotion (EXP-017) : envie =
      -- direction (S+0x94) × (vitesse S+0x68 × coefficient S+0x44) ; haut du sol S+0xB8 ;
      -- octets S+1 (drapeau), S+4, S+5 (comparé à 1 et 2 dans le code).
      hex(u32(S + 0x44)), hex(u32(S + 0x68)), vec(S + 0x94), vec(S + 0xB8),
      hex(memory.read_u8(S + 1, BUS)), hex(memory.read_u8(S + 4, BUS)),
      hex(memory.read_u8(S + 5, BUS)),
      E and vec(E + 0x70) or "-;-;-",
      -- Relevé 7 : la cible ([S+0x100] = adresse d'un point) et la direction S+0xC4.
      hex(u32(S + 0x100)), vec(u32(S + 0x100)), vec(S + 0xC4),
      -- Relevé 8 : compteurs de la reprise à l'atterrissage (s16 S+0x22, S+0x24), S+3 (s8).
      hex(memory.read_s16_le(S + 0x22, BUS)), hex(memory.read_s16_le(S + 0x24, BUS)),
      hex(memory.read_s8(S + 3, BUS)),
      -- Relevé 8 : intensité de chute S+0x38, supplément S+0x26, réglages S+0x3A14, S+0x3A1A.
      hex(u32(S + 0x38)), hex(memory.read_s16_le(S + 0x26, BUS)),
      hex(memory.read_s16_le(S + 0x3A14, BUS)), hex(memory.read_s16_le(S + 0x3A1A, BUS)))
  end
end, 0x020E9638, "Step")

-- Chaque appel de IntegrateMotion (0x020F9D18) pour le Robo du joueur : toutes les entrées
-- à l'entrée, la position, la vitesse et le drapeau à la sortie (0x020F9F18, avant le retour).
--   r0 = position, r1 = vitesse, r2 = vecteur W, r3 = vecteur N ; sur la pile : [sp] = adresse
--   du vecteur A, [sp+4] = adresse du drapeau, [sp+8] lim, [sp+0xC] k, [sp+0x10] g.
-- Ligne : I;image;drapeau;lim;k;g;P;V;W;N;A;=;drapeau;P;V   (vecteurs : 3 mots)
local integ = nil
event.on_bus_exec(function()
  if S == nil or reg(0) ~= S + 0x70 then return end
  local sp = reg(13)
  local flag_addr = u32(sp + 4)
  integ = {
    flag = flag_addr,
    text = table.concat({ hex(memory.read_u8(flag_addr, BUS)), hex(u32(sp + 8)),
      hex(u32(sp + 0xC)), hex(u32(sp + 0x10)), vec(reg(0)), vec(reg(1)), vec(reg(2)),
      vec(reg(3)), vec(u32(sp)) }, ";"),
  }
end, 0x020F9D18, "IntegIn")
event.on_bus_exec(function()
  if integ == nil then return end
  write("I", emu.framecount(), integ.text, "=", hex(memory.read_u8(integ.flag, BUS)),
    vec(S + 0x70), vec(S + 0x7C))
  integ = nil
end, 0x020F9F18, "IntegOut")

-- Relevé 5 : chaque VEC_MultAdd (0x0206A0C0) dont la sortie est la vitesse du Robo :
--   M;image;appelant;f;a;b   (out = b + f·a, tronqué ; vecteurs = 3 mots)
event.on_bus_exec(function()
  if S == nil or reg(3) ~= S + 0x7C then return end
  write("M", emu.framecount(), hex(reg(14) - 4), hex(reg(0)), vec(reg(1)), vec(reg(2)))
end, 0x0206A0C0, "MultAddVel")

-- Relevé 5 : réglages lus par UpdateRobo (0x020F5050) pour la gravité et le saut, notés à
-- chaque changement : arg = 1er argument sur la pile ([sp] à l'entrée).
--   G;image;[arg+0x40];u16 S+0x3A16;s16 S+0x3A0C;u32 S+0x3A08;s16 S+0x3A28;s16 S+0x3A2A;u16 S+0x3ABC
local last_g = nil
event.on_bus_exec(function()
  if S == nil or reg(0) ~= S then return end
  local arg = u32(reg(13))
  local text = table.concat({ hex(u32(arg + 0x40)), hex(memory.read_u16_le(S + 0x3A16, BUS)),
    hex(memory.read_s16_le(S + 0x3A0C, BUS)), hex(u32(S + 0x3A08)),
    hex(memory.read_s16_le(S + 0x3A28, BUS)), hex(memory.read_s16_le(S + 0x3A2A, BUS)),
    hex(memory.read_u16_le(S + 0x3ABC, BUS)) }, ";")
  if text ~= last_g then
    write("G", emu.framecount(), text)
    last_g = text
  end
end, 0x020F5050, "UpdateRoboIn")

-- Relevé 10 : la caméra du joueur = 4ᵉ argument de UpdateRobo (r3) ; angle = u16 [cam + 0x72] ;
-- croix tenue recopiée dans u16 S+0x3AC0 ; direction voulue S+0xDC (calculée par 0x020F4F8C).
--   V;image;cam;angle;croix;voulue
event.on_bus_exec(function()
  if S == nil or reg(0) ~= S then return end
  local cam = reg(3)
  write("V", emu.framecount(), hex(cam), hex(memory.read_u16_le(cam + 0x72, BUS)),
    hex(memory.read_u16_le(S + 0x3AC0, BUS)), vec(S + 0xDC))
end, 0x020F5050, "Camera")
-- Qui écrit l'angle de la caméra (adresse fixe dans cet essai déterministe : 0x021C94A0).
local cam_writers = {}
event.on_bus_write(function()
  local key = hex(reg(15)) .. " (appelant " .. hex(reg(14)) .. ")"
  cam_writers[key] = (cam_writers[key] or 0) + 1
end, 0x021C94A0 + 0x72, "CamAngle")

-- Relevé 7 : les rotations (piste caméra, H-034).
--   Y;image;appelant;angle;vecteur avant      VEC_RotateY (0x02024BB4) sur la direction S+0x94
--   X;image;appelant;angle;axe;vecteur        VEC_RotateAxis (0x02033EC4) appelé depuis UpdateRobo
event.on_bus_exec(function()
  if S == nil or reg(0) ~= S + 0x94 then return end
  write("Y", emu.framecount(), hex(reg(14) - 4), hex(reg(1)), vec(reg(0)))
end, 0x02024BB4, "RotY")
event.on_bus_exec(function()
  local lr = reg(14)
  if S == nil or lr < 0x020F5050 or lr > 0x020F9D14 then return end
  write("X", emu.framecount(), hex(lr - 4), hex(reg(2)), vec(reg(1)), vec(reg(0)))
end, 0x02033EC4, "RotAxis")

-- Guets d'écriture, posés quand le Robo est connu.
local FIELDS = {
  { 0x48, "état" }, { 0x70, "x" }, { 0x74, "y" }, { 0x78, "z" },
  { 0x7C, "vx" }, { 0x80, "vy" }, { 0x84, "vz" },
  { 0x24, "reprise" }, { 0x38, "chute" }, { 0x68, "vitesse" },
  { 0xDC, "voulue x" }, { 0xE4, "voulue z" }, { 0x44, "coefficient" }, { 0x94, "direction x" }, { 0x9C, "direction z" },
}
local writers = {}
local watching = false
local function watch()
  for _, f in ipairs(FIELDS) do
    local offset, name = f[1], f[2]
    writers[name] = {}
    event.on_bus_write(function(_, value)
      local key = hex(reg(15)) .. " (appelant " .. hex(reg(14)) .. ")"
      writers[name][key] = (writers[name][key] or 0) + 1
      -- Relevé 5 : chaque écriture de la vitesse verticale, avec sa valeur.
      if name == "reprise" then
        write("L", emu.framecount(), hex(reg(15)), hex(reg(14)), hex(value or 0))
      end
      if name == "vy" then
        write("W", emu.framecount(), hex(reg(15)), hex(reg(14)), hex(value or 0))
      end
    end, S + offset, "W_" .. name)
  end
  watching = true
end

local function robot_state()
  if S == nil then return nil end
  return u32(S + 0x48)
end

local function frame_with(buttons)
  if buttons then joypad.set(buttons) end
  emu.frameadvance()
  if not watching and S ~= nil then watch() end
end

assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
write("#", "départ", emu.framecount())

-- 1. Start, puis A martelé tant que le Robo est dans le cube.
frame_with({ [LAUNCH_BUTTON] = true })
frame_with({ [LAUNCH_BUTTON] = true })
local i = 0
while robot_state() == nil and i < 3000 do
  frame_with(nil)
  i = i + 1
end
write("#", "Robo trouvé", emu.framecount(), hex(robot_state() or 0))
client.screenshot(OUT .. "_arrivee.png")
i = 0
while robot_state() == IN_CUBE and i < 3000 do
  frame_with((i % 4) < 2 and { A = true } or nil)
  i = i + 1
end
write("#", "sorti du cube", emu.framecount())
client.screenshot(OUT .. "_deploy.png")

-- 2. Attendre que le Robo soit posé et immobile (état 5, EXP-013), au plus 5 s.
local wait = 0
while robot_state() ~= 5 and wait < 300 do
  frame_with(nil)
  wait = wait + 1
end
write("#", "au sol", emu.framecount(), hex(robot_state() or 0))

-- 3. La batterie.
for _, move in ipairs(SEQUENCE) do
  if move[4] then
    local waited = 0
    while robot_state() ~= move[4] and waited < 600 do
      frame_with(nil)
      waited = waited + 1
    end
  end
  write("Q", emu.framecount(), move[1])
  for _ = 1, move[3] do frame_with(move[2]) end
end
client.screenshot(OUT .. "_end.png")
write("#", "fin", emu.framecount())
log:close()

-- Résumé des écrivains.
local out = assert(io.open(WRITERS, "w"))
for _, f in ipairs(FIELDS) do
  local name = f[2]
  out:write("== ", name, string.format(" (S + 0x%02X)", f[1]), "\n")
  local rows = {}
  for key, n in pairs(writers[name] or {}) do rows[#rows + 1] = { key, n } end
  table.sort(rows, function(a, b) return a[2] > b[2] end)
  for _, r in ipairs(rows) do out:write(string.format("  %6d  %s\n", r[2], r[1])) end
end
out:write("== angle caméra (0x021C94A0 + 0x72)\n")
for key, n in pairs(cam_writers) do out:write(string.format("  %6d  %s\n", n, key)) end
out:close()
client.exit()
