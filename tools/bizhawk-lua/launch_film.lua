-- Phase 8, sous-étape 5, palier 6, pas 6a1 (EXP-034, relevé 10) : un lancement complet, tout à
-- la fois, pour l'arbitre du lancement (hadron_sim::kickoff). ROM USA. Lancé par l'assistant.
--
-- Réunit cube_flight.lua (dés et générateur), cube_robo.lua (les deux Robos) et
-- cube_camera.lua (caméras), avec les mêmes lignes, plus les boutons tenus que voit le
-- gestionnaire de la phase 0 (la touche qui abrège l'intro).
--
-- Scènes, depuis vrai-combat-depart.State : rien, a_intro (A aux images 10 et 11 de l'intro),
-- gauche (visée à gauche), chance_68 (A au minuteur 68 du canon : puissance), toutes avec A
-- martelé 2/2 dans le dé ; sans_a (aucune touche) ; de Start jusqu'à 200 images après la
-- sortie des deux Robos. Sur demande seulement (LAUNCH_FILM_SCENES, EXP-053) : toupie et
-- chute, « rien » avec le type d'intro du canon imposé (1 et 2 ; ligne « #;intro »).
--
-- Sortie : traces/launch_film.log (hexadécimal, sauf mention)
--   T;scène;image;tour;phase;état M (décimal)             début du tour (0x020E6824)
--   P0;scène;image;tenus 1;tenus 2                        entrée du gestionnaire de la phase 0
--   I;scène;image;état M;touches 1;touches 2              entrée du gestionnaire des dés
--   D;scène;image;dé (0 ou 1);générateur;mots dé + 0x000..0x1E8   entrée de 0x020F03DC
--   R;scène;image;moment (T ou P);n°;mots S+0x000..0x13C;mots S+0x2F0..0x37C;mots S+0x3A90..0x3ACC
--                                                  les deux Robos, au début du tour (T) et à
--                                                  l'entrée du pas du combat (P, 0x020E9638)
--   C;scène;image;phase;cam;mode;objet;borne1;borne2;-;-;A.x;A.y;A.z;A.h;B.x;B.y;B.z;B.h;
--     38 mots de la fiche (décimal)                 entrée d'UpdateCamera
--   E;scène;image;cam;38 mots de la fiche (décimal)       sortie d'UpdateCamera
--   K;scène;image;tenues;appuyées;relâchées               lecture de la manette du combat
--   B;scène;image;base du canon (3, décimal);rotation u16 M + 0x1A;échelle M + 0x20 (décimal)
--                                                  au premier appel du gestionnaire des dés
--   #;scène;repère;image
--
-- Autres arènes (EXP-036, relevé 2) : LAUNCH_FILM_ARENAS (liste posée par un lanceur, voir
-- launch_arenas.lua) ; le nom de la fiche stage001 est réécrit au vol (comme dans
-- stage_world.lua) et chaque arène écrit traces/launch_film_<arène>.log, avec les scènes de
-- LAUNCH_FILM_SCENES (noms) si elle est donnée, et LAUNCH_FILM_SUFFIX ajouté au nom du
-- fichier. Sans liste : stage001 seule, les scènes du relevé 10 (pas « glace », qui ne se
-- joue que demandée), traces/launch_film.log.

-- LAUNCH_FILM_STATE, LAUNCH_FILM_START_KEY, LAUNCH_FILM_OUT (10.4, EXP-062) : une autre
-- sauvegarde, une autre touche de départ (R au garage : l'arène de test, sans cube) et un autre
-- nom de fichier (ai_arena.lua).
local STATE = LAUNCH_FILM_STATE or "C:/Emulators/BizHawk/NDS/State/vrai-combat-depart.State"
if LAUNCH_FILM_BODY then
  EQUIP_ONLY = true
  dofile("C:/hadron/tools/bizhawk-lua/equip_body.lua")
end
local TRACES = "C:/hadron/traces/"
local ARENAS = LAUNCH_FILM_ARENAS or { "stage001" }
local SCENES = LAUNCH_FILM_SCENES
local BUS = "ARM9 System Bus"
local SWITCH, STEP, PHASE0 = 0x020E6824, 0x020E9638, 0x020E8C60
local CUBES, DIE_UPDATE, RAND = 0x020EE770, 0x020F03DC, 0x020C85B0
local MATCH_START, ROBO_SIZE_AT = 0x020E747C, 0x020E78B0
local CAMERA, CAMERA_OUT = 0x020E8FB4, 0x020E959C
local DIE_BYTES = 0x1EC
local MAX_FRAMES = 3500
local AFTER_EXIT = 200
local BLOCKS = { { 0x000, 0x140 }, { 0x2F0, 0x90 }, { 0x3A90, 0x40 } }

local log = nil
local arena = "stage001"
local scene_name = "?"
local function write(tag, ...)
  if not log then return end -- journal fermé (LAUNCH_FILM_NO_EXIT : les guets restent posés)
  log:write(table.concat({ tag, scene_name, emu.framecount(), ... }, ";"), "\n")
end
local function hex(v) return string.format("%08X", v & 0xFFFFFFFF) end
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u16(a) return memory.read_u16_le(a, BUS) end
local function s8(a) return memory.read_s8(a, BUS) end

-- Des mots de 32 bits, en hexadécimal (signed = false) ou en décimal signé.
local function words(addr, size, signed)
  local bytes = memory.read_bytes_as_array(addr, size, BUS)
  local out = {}
  for k = 0, size / 4 - 1 do
    local i = 4 * k + 1
    local v = bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24)
    if signed then
      if v >= 0x80000000 then v = v - 0x100000000 end
      out[#out + 1] = v
    else
      out[#out + 1] = hex(v)
    end
  end
  return table.concat(out, ";")
end

local robos, M, pad_reads, phase_at = {}, nil, 0, nil
local pod_watched = false
local function phase() return phase_at and s32(phase_at) or -1 end

local function dump(moment)
  for n, s in ipairs(robos) do
    local parts = {}
    for _, b in ipairs(BLOCKS) do parts[#parts + 1] = words(s + b[1], b[2], false) end
    write("R", moment, n, table.concat(parts, ";"))
  end
end

event.on_bus_exec(function()
  local base = reg(0)
  robos = { base, base + u32(ROBO_SIZE_AT) }
end, MATCH_START, "MatchStart")

-- LAUNCH_FILM_SOUND (EXP-057, pas 2d2) : les sons demandés, en lignes s… (sound_hooks.lua) ;
-- le pupitre d'un Robo est RoboBody.sound_table (S + 0x304 + 0x734).
if LAUNCH_FILM_SOUND then
  dofile("C:/hadron/tools/bizhawk-lua/sound_hooks.lua")
  sound_hooks(function(fields) write(table.unpack(fields)) end, function(n)
    return robos[n] and u32(robos[n] + 0x304 + 0x734) or nil
  end)
end

-- LAUNCH_FILM_DRIVER (EXP-057, pas 3c) : le pilote son de l'ARM7, en lignes a…
-- (driver_hooks.lua) ; LAUNCH_FILM_BIOS : fichier où copier la zone « ARM7 BIOS ».
if LAUNCH_FILM_DRIVER then
  dofile("C:/hadron/tools/bizhawk-lua/driver_hooks.lua")
  driver_hooks(function(fields) write(table.unpack(fields)) end, LAUNCH_FILM_BIOS)
end

-- LAUNCH_FILM_NNS (EXP-057, pas 3f2) : la couche son de l'ARM9 (NitroSystem), en lignes n…
-- (nns_hooks.lua).
if LAUNCH_FILM_NNS then
  dofile("C:/hadron/tools/bizhawk-lua/nns_hooks.lua")
  nns_hooks(function(fields) write(table.unpack(fields)) end)
end

-- LAUNCH_FILM_AI (Phase 10, sous-étape 10.3) : le cerveau de l'adversaire à chaque tour.
--   AI;scène;image;générateur avant;générateur après;fight_state des deux Robos (décimal);
--      445 mots du cerveau 1 (AiBrains + 4 + 0x6F4, 0x6F4 octets) au retour d'AiBrainsStep
if LAUNCH_FILM_AI then
  local brains, rand_before = nil, nil
  event.on_bus_exec(function()
    brains, rand_before = reg(0), u32(RAND)
  end, 0x02109618, "AiBrainsStep")
  -- L'instruction qui suit l'appel d'AiBrainsStep dans CombatMain (EXP-060).
  event.on_bus_exec(function()
    if brains == nil then return end
    local states = #robos == 2 and (memory.read_u8(robos[1] + 2, BUS) .. ";" .. memory.read_u8(robos[2] + 2, BUS)) or "-;-"
    write("AI", hex(rand_before), hex(u32(RAND)), states, words(brains + 4 + 0x6F4, 0x6F4, false))
    brains = nil
  end, 0x020E6674, "AiBrainsStepRet")
end

-- LAUNCH_FILM_GUN (Phase 10, 10.4, EXP-062) : le pistolet de chaque Robo (S + 0xD08) à l'entrée
-- (G) et à la sortie (g) d'UpdateGun, comme gun_trace.lua (hexadécimal) :
--   G|g;scène;image;robo;générateur;pistolet +0x00..+0x3C (16 mots);départ [r1 à l'entrée] (3);
--      visé [[+0x2118]+4] (3);propre centre [[+0x2114]+4] (3);10 cases × 12 mots (+0x134 + 0x330 × n)
if LAUNCH_FILM_GUN then
  local starts, inside = {}, {}
  local function gun_line(tag, n, gun)
    local out = { hex(u32(RAND)), words(gun, 0x40, false), words(starts[n], 12, false),
      words(u32(gun + 0x2118) + 4, 12, false), words(u32(gun + 0x2114) + 4, 12, false) }
    for slot = 0, 9 do out[#out + 1] = words(gun + 0x134 + 0x330 * slot, 0x30, false) end
    write(tag, n, table.concat(out, ";"))
  end
  event.on_bus_exec(function()
    if #robos ~= 2 then return end
    local gun = reg(0)
    for n = 1, 2 do
      if gun == robos[n] + 0xD08 then
        starts[n], inside[n] = reg(1), true
        gun_line("G", n, gun)
      end
    end
  end, 0x020FC664, "GunIn")
  event.on_bus_exec(function()
    for n = 1, 2 do
      if inside[n] then
        gun_line("g", n, robos[n] + 0xD08)
        inside[n] = false
      end
    end
  end, 0x020FD9CC, "GunOut")
end

-- LAUNCH_FILM_POD (Phase 10, 10.4, EXP-062) : le pod de chaque Robo (S + 0x3428, 370 mots) à
-- l'entrée d'UpdatePod (0x020F20A0), et chaque coup déposé (entrée d'AddHit, 0x020F13A4) :
--   U;scène;image;robo;370 mots de l'objet pod (hexadécimal)
--   H;scène;image;appelant (lr);r0 (la boîte);r1 (genre, décimal)
if LAUNCH_FILM_POD then
  event.on_bus_exec(function()
    if #robos ~= 2 then return end
    local pod = reg(0)
    for n = 1, 2 do
      if pod == robos[n] + 0x3428 then write("U", n, words(pod, 370 * 4, false)) end
    end
    -- LAUNCH_FILM_WATCH_POD (clôture de la Phase 10) : qui écrit la charge du pod de
    -- l'adversaire (pod + 8, u16) : « W;scène;image;pc;lr;valeur ». Un seul guet d'écriture.
    if LAUNCH_FILM_WATCH_POD and not pod_watched and pod == robos[2] + 0x3428 then
      pod_watched = true
      event.on_bus_write(function(_, value)
        write("W", hex((reg(15) - 8) & 0xFFFFFFFF), hex(reg(14)), value and hex(value) or "?")
      end, pod + 8, "PodChargeWrite")
    end
  end, 0x020F20A0, "PodIn")
  event.on_bus_exec(function()
    write("H", hex(reg(14)), hex(reg(0)), emu.getregister("ARM9 r1"))
  end, 0x020F13A4, "AddHit")
  -- La bombe de chaque Robo (S + 0x2E2C, 0x5FC octets) à l'entrée d'UpdateBomb (0x020EB25C) :
  --   J;scène;image;robo;383 mots de l'objet bombe (hexadécimal)
  event.on_bus_exec(function()
    if #robos ~= 2 then return end
    local bomb = reg(0)
    for n = 1, 2 do
      if bomb == robos[n] + 0x2E2C then write("J", n, words(bomb, 0x5FC, false)) end
    end
  end, 0x020EB25C, "BombIn")
end

-- LAUNCH_FILM_PROFILE (Phase 10, 10.3) : le nom d'une fiche perform/commander donnée à
-- l'adversaire à la place de la sienne (match + 0x10 + 8, écrit à l'entrée d'AiBrainsCreate,
-- comme coverage.lua, EXP-059) ; noté « #;scène;profil;ancien>nouveau ».
if LAUNCH_FILM_PROFILE then
  local name = LAUNCH_FILM_PROFILE
  assert(#name <= 7, "LAUNCH_FILM_PROFILE : 7 caractères au plus")
  local swapped = false
  event.on_bus_exec(function()
    -- Une seule fois : après le combat, l'overlay 2 déchargé, un autre code passe ici.
    if swapped then return end
    swapped = true
    local slot = u32(reg(0) + 0x9420) + 0x10 + 8
    local old = {}
    for k = 0, 7 do
      local b = memory.read_u8(slot + k, BUS)
      if b ~= 0 then old[#old + 1] = string.char(b) end
      memory.write_u8(slot + k, k < #name and name:byte(k + 1) or 0, BUS)
    end
    write("#", "profil", table.concat(old) .. ">" .. name)
  end, 0x02104C30, "AiBrainsCreate")
end

-- LAUNCH_FILM_FOE (clôture de la Phase 10) : l'adversaire **entier** échangé, corps et pièces
-- compris : le nom de sa fiche perform/commander écrit dans la demande (MatchSetup + 0x18 + 8,
-- r1 à l'entrée de MatchSetupFromRequest), qui la lit ensuite comme la sienne (pièces, Fusion,
-- saleté, **arène**) ; noté « #;scène;adversaire;ancien>nouveau ».
-- LAUNCH_FILM_OUR_GUN : notre pistolet échangé de même (MatchSetup + 0x48 + 8 : nos pièces,
-- recopiées de la demande) ; noté « #;scène;notre pistolet;ancien>nouveau ».
-- À l'entrée d'AiBrainsCreate, ce que la fiche de match a reçu : « #;scène;pièces;profil;corps;
-- pistolet;bombe;pod;jambes;arène » (Match + 0x10 + 8, + 0x68 + 0x28, + 4), puis
-- « #;scène;nos pièces;corps;pistolet;bombe;pod;jambes » (Match + 0x68).
if LAUNCH_FILM_FOE or LAUNCH_FILM_OUR_GUN then
  local function text(at)
    local out = {}
    for k = 0, 7 do
      local b = memory.read_u8(at + k, BUS)
      if b == 0 then break end
      out[#out + 1] = string.char(b)
    end
    return table.concat(out)
  end
  local function swap(slot, name, label)
    assert(#name <= 7, label .. " : 7 caractères au plus")
    local old = text(slot)
    for k = 0, 7 do
      memory.write_u8(slot + k, k < #name and name:byte(k + 1) or 0, BUS)
    end
    write("#", label, old .. ">" .. name)
  end
  local swapped, noted = false, false
  event.on_bus_exec(function()
    if swapped then return end
    swapped = true
    if LAUNCH_FILM_FOE then swap(reg(1) + 0x18 + 8, LAUNCH_FILM_FOE, "adversaire") end
    if LAUNCH_FILM_OUR_GUN then swap(reg(1) + 0x48 + 8, LAUNCH_FILM_OUR_GUN, "notre pistolet") end
  end, 0x020275F0, "MatchSetupFromRequest")
  event.on_bus_exec(function()
    if noted then return end
    noted = true
    local match = u32(reg(0) + 0x9420)
    local names = { text(match + 0x10 + 8) }
    for k = 0, 4 do names[#names + 1] = text(match + 0x68 + 0x28 + 8 * k) end
    names[#names + 1] = text(match + 4)
    write("#", "pièces", table.concat(names, ";"))
    local ours = {}
    for k = 0, 4 do ours[#ours + 1] = text(match + 0x68 + 8 * k) end
    write("#", "nos pièces", table.concat(ours, ";"))
  end, 0x02104C30, "FoeLoadout")
end

-- LAUNCH_FILM_MUTE (EXP-036, relevé 18) : l'IA de l'adversaire muette (ses touches effacées à
-- l'entrée de chacun de ses UpdateRobo, comme film_play.lua) : il ne tire plus sur notre Robo.
if LAUNCH_FILM_MUTE then
  event.on_bus_exec(function()
    local s2 = robos[2]
    if s2 == nil or reg(0) ~= s2 then return end
    memory.write_u16_le(s2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(s2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(s2 + 0x3AC0, 0, BUS)
  end, 0x020F5050, "Mute")
end

-- Relevé 10 d'EXP-036 : un objet de collision suivi à chaque tour (LAUNCH_FILM_OBJECT, son
-- numéro ; le monde est pris au premier balayage), et la fonction qui fait avancer les objets
-- mobiles (0x0202EB8C, lignes M) :
--   Q;scène;image;objet;74 mots de l'objet (décimal)      au début du tour
--   M;scène;image;r0                                        entrée de 0x0202EB8C
local OBJECT = LAUNCH_FILM_OBJECT
local world = nil
if OBJECT then
  event.on_bus_exec(function()
    if world == nil then world = reg(0) end
  end, 0x0202EF00, "SweepWorld")
  event.on_bus_exec(function()
    write("M", hex(reg(0)))
  end, 0x0202EB8C, "MovingUpdate")
end

-- EXP-047, palier 1 : les horloges des animations de texture et de matériau du décor
-- (LAUNCH_FILM_DECOR = true). 0x02026570 (ArenaAnimStep, r0 = l'arène A) fait avancer d'une
-- image les animations [A + 0x80] (stg.nsbta), [A + 0x8C] (stg.nsbma), [A + 0x98], [A + 0xA4] ;
-- 0x02026468 (ArenaAnimSet, r1 = l'image) les pose toutes. Valeurs lues à l'entrée (l'image que
-- le tour vient de dessiner) ; « - » : pas d'animation dans cette case.
--   Z;scène;image;lr;A;4 horloges (décimal)        entrée de 0x02026570
--   ZS;scène;image;lr;image posée (décimal);4 horloges   entrée de 0x02026468
if LAUNCH_FILM_DECOR then
  local function clocks(a)
    local out = {}
    for _, at in ipairs({ 0x80, 0x8C, 0x98, 0xA4 }) do
      local p = u32(a + at)
      out[#out + 1] = (p ~= 0) and tostring(s32(p)) or "-"
    end
    return table.concat(out, ";")
  end
  event.on_bus_exec(function()
    write("Z", hex(reg(14)), hex(reg(0)), clocks(reg(0)))
  end, 0x02026570, "ArenaAnimStep")
  event.on_bus_exec(function()
    write("ZS", hex(reg(14)), reg(1), clocks(reg(0)))
  end, 0x02026468, "ArenaAnimSet")
end

event.on_bus_exec(function()
  phase_at = reg(9)
  write("T", u32(reg(13) + 0x124), phase(), M and s32(M + 0x454) or "-")
  if #robos == 2 then dump("T") end
  if OBJECT and world then
    -- Un numéro, ou une liste de numéros (EXP-062 : tous les objets de stage044).
    local list = type(OBJECT) == "table" and OBJECT or { OBJECT }
    for _, o in ipairs(list) do
      write("Q", o, words(world + 0x80 + o * 0x128, 0x128, true))
    end
  end
end, SWITCH, "PhaseSwitch")

-- Gestionnaire de la phase 0 : son 5ᵉ argument ([sp] à l'entrée) pointe sur les deux
-- manettes ; les boutons tenus sont en + 4.
event.on_bus_exec(function()
  local pads = u32(reg(13))
  write("P0", hex(u16(u32(pads) + 4)), hex(u16(u32(pads + 4) + 4)))
end, PHASE0, "Phase0")

event.on_bus_exec(function()
  if M == nil then
    local m = reg(0)
    write("B", s32(m), s32(m + 4), s32(m + 8), u16(m + 0x1A), s32(m + 0x20))
  end
  M = reg(0)
  write("I", s32(M + 0x454), hex(reg(1)), hex(reg(2)))
end, CUBES, "Cubes")

-- La fiche de l'arène (LoadPerformFile, catégorie 12) : stage001 devient l'arène relevée.
local function read_text(addr)
  local chars = {}
  for i = 0, 15 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end
event.on_bus_exec(function()
  if reg(0) ~= 12 or arena == "stage001" then return end
  local name = read_text(reg(1))
  for i = 0, #arena do
    local c = (i < #arena) and string.byte(arena, i + 1) or 0
    memory.write_u8(reg(1) + i, c, BUS)
  end
  write("#", "fiche " .. name .. " -> " .. arena)
end, 0x02096A20, "LoadPerform")

event.on_bus_exec(function()
  local die = reg(0)
  local index = (M and die == M + 0x25C) and 1 or 0
  write("D", index, hex(u32(RAND)), words(die, DIE_BYTES, false))
end, DIE_UPDATE, "DieUpdate")

event.on_bus_exec(function()
  if #robos == 2 then dump("P") end
end, STEP, "Step")

-- EXP-053, relevé 1 : le type d'intro du canon imposé (scènes « toupie » et « chute »). La
-- création du gestionnaire tire le type au hasard (RandNext(3), 0x020EEB3C) puis le range en
-- M + 0x458 par l'instruction 0x020EEB40 : on remplace r0 juste avant. Le tirage a bien lieu
-- (le générateur avance comme d'habitude) ; seul le type change. Ligne « #;intro tiré -> imposé ».
local forced_intro = nil
event.on_bus_exec(function()
  if forced_intro == nil then return end
  local drawn = reg(0)
  emu.setregister("ARM9 r0", forced_intro)
  write("#", "intro " .. drawn .. " -> " .. forced_intro)
end, 0x020EEB40, "IntroType")

local function robo(addr)
  return table.concat({ s32(addr + 0x70), s32(addr + 0x74), s32(addr + 0x78), s32(addr + 0x324) }, ";")
end
local current = nil
event.on_bus_exec(function()
  local cam, mode, obj, a = reg(0), reg(1), reg(2), reg(3)
  local b = u32(reg(13))
  local base = u32(obj)
  write("C", phase(), hex(cam), mode, hex(obj), u16(base + 0x168), u16(base + 0x16A), "-", "-",
    robo(a), robo(b), words(cam, 0x98, true))
  current = cam
end, CAMERA, "CameraIn")
event.on_bus_exec(function()
  if current == nil then return end
  write("E", hex(current), words(current, 0x98, true))
  current = nil
end, CAMERA_OUT, "CameraOut")

local dest = nil
event.on_bus_exec(function() dest = reg(1); pad_reads = pad_reads + 1 end, 0x02027F30, "PadIn")
event.on_bus_exec(function()
  if dest == nil then return end
  write("K", hex(u16(dest + 4)), hex(u16(dest)), hex(u16(dest + 2)))
  dest = nil
end, 0x02028068, "PadOut")

local function flag(n) return robos[n] and s8(robos[n] + 2) or nil end
local function stage() return M and s32(M + 0x454) or -1 end

-- `walk(n)` (facultatif) : les touches tenues `n` images après la sortie de notre Robo ; la
-- scène dure alors jusqu'à `walk_frames` images après sa sortie (EXP-036, relevé 7).
-- `on_out(S)` (facultatif) : appelé une fois, à la sortie de notre Robo (relevé 10 : le poser
-- ailleurs en mémoire) ; une ligne « #;placé » le note.
local function run(name, aim, a_intro, a_tick, mash, walk, walk_frames, on_out, intro)
  scene_name = name
  -- Lu par probe2d.lua (PROBE2D_LIBRARY, pause_film2d.lua).
  FILM_SCENE = name
  forced_intro = intro
  robos, M, pad_reads, phase_at, current, world = {}, nil, 0, nil, nil, nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  -- LAUNCH_FILM_BODY : un autre corps pour notre Robo (equip_body.lua, relevé 26).
  if LAUNCH_FILM_BODY then
    equip_body(LAUNCH_FILM_BODY)
    -- Le vrai combat lit le nom ailleurs que le garage : LAUNCH_FILM_BODY_AT, les cases où
    -- find_body_name.lua a trouvé "SP_07" (relevé 26).
    for _, at in ipairs(LAUNCH_FILM_BODY_AT or {}) do
      for i = 0, 7 do
        local c = (i < #LAUNCH_FILM_BODY) and string.byte(LAUNCH_FILM_BODY, i + 1) or 0
        memory.write_u8(at + i, c, BUS)
      end
    end
    write("#", "corps", LAUNCH_FILM_BODY)
  end
  write("#", "départ")
  local frame = 0
  local function advance(keys)
    if keys then joypad.set(keys) end
    emu.frameadvance()
    frame = frame + 1
    -- LAUNCH_FILM_SHOTS (EXP-068, f-d) : le dossier (existant, terminé par « / ») où
    -- photographier les deux écrans à la fin de chaque image, la photo nommée par le compteur
    -- d'images de l'émulateur à ce moment : tours et photos de la même course.
    if LAUNCH_FILM_SHOTS then
      client.screenshot(string.format("%s%05d.png", LAUNCH_FILM_SHOTS, emu.framecount()))
    end
  end
  local start_key = LAUNCH_FILM_START_KEY or "Start"
  advance({ [start_key] = true })
  advance({ [start_key] = true })
  while pad_reads == 0 and frame < MAX_FRAMES do advance(nil) end
  local first = frame
  write("#", "première lecture de manette")
  local k, out_at, ours_at = 0, nil, nil
  while frame < MAX_FRAMES do
    if flag(1) == 3 and flag(2) == 3 and not out_at then
      out_at = frame
      write("#", "deux Robos sortis")
    end
    if flag(1) == 3 and not ours_at then
      ours_at = frame
      if on_out then
        on_out(robos[1])
        write("#", "placé")
      end
    end
    if walk then
      if ours_at and frame - ours_at >= walk_frames then break end
    elseif out_at and frame - out_at >= AFTER_EXIT then
      break
    end
    local keys = {}
    if walk and ours_at then keys = walk(frame - ours_at) end
    if aim and stage() < 5 then keys[aim] = true end
    if a_intro and frame - first >= 10 and frame - first < 12 then keys.A = true end
    if a_tick and stage() == 4 and u16(M + 0x44A) == a_tick then keys.A = true end
    if mash and flag(1) == 2 then
      if mash(k) then keys.A = true end
      k = k + 1
    end
    advance(keys)
  end
  write("#", "fin")
end

local function mash_2_2(k) return (k % 4) < 2 end

local ALL_SCENES = {
  { "rien", nil, false, nil, mash_2_2 },
  { "a_intro", nil, true, nil, mash_2_2 },
  { "gauche", "Left", false, nil, mash_2_2 },
  { "chance_68", nil, false, 68, mash_2_2 },
  { "sans_a", nil, false, nil, nil },
  -- EXP-053, relevé 1 : « rien » avec le type d'intro du canon imposé (9ᵉ champ : 1 = la
  -- toupie, 2 = la chute) ; jouées seulement si demandées (LAUNCH_FILM_SCENES).
  { "toupie", nil, false, nil, mash_2_2, nil, nil, nil, 1 },
  { "chute", nil, false, nil, mash_2_2, nil, nil, nil, 2 },
  -- Marcher après la sortie (pour la glace de stage013, relevé 7) : droite, arrêt, haut,
  -- arrêt, diagonale, arrêt, demi-tour à gauche, arrêt.
  { "glace", nil, false, nil, mash_2_2, function(n)
    if n >= 30 and n < 70 then return { Right = true } end
    if n >= 100 and n < 140 then return { Up = true } end
    if n >= 170 and n < 210 then return { Up = true, Left = true } end
    if n >= 250 and n < 300 then return { Left = true } end
    return {}
  end, 380 },
  -- Phase 10, 10.4 (EXP-062) : un combat contre l'IA du jeu, LAUNCH_FILM_FRAMES images après
  -- notre sortie (1 800 par défaut) : cycle de 240 images, la croix tourne (droite, haut,
  -- gauche, bas, 60 images chacune), B 2 images sur 10, A puis A (saut, airdash), R tenu 30
  -- images (bombe), L (pod), X un cycle sur trois (attaque chargée).
  { "combat", nil, false, nil, mash_2_2, function(n)
    local c = n % 240
    local keys = { [({ "Right", "Up", "Left", "Down" })[c // 60 + 1]] = true }
    if c % 10 < 2 then keys.B = true end
    if (c >= 100 and c < 104) or (c >= 108 and c < 111) then keys.A = true end
    if c >= 150 and c < 180 then keys.R = true end
    if c >= 200 and c < 202 then keys.L = true end
    if c >= 220 and c < 222 and (n // 240) % 3 == 2 then keys.X = true end
    return keys
  end, LAUNCH_FILM_FRAMES or 1800 },
  -- Phase 10, 10.4, palier 4d2 (EXP-062) : « combat », mais B seulement avant l'image 140 du
  -- cycle : dans « combat », B tombe aux images où R et L sont tout juste appuyés, et le tir
  -- passe avant eux (aucune bombe ni aucun pod ne part). Ici bombes et pods partent : les
  -- menaces de l'IA ont de quoi être relevées.
  { "armes", nil, false, nil, mash_2_2, function(n)
    local c = n % 240
    local keys = { [({ "Right", "Up", "Left", "Down" })[c // 60 + 1]] = true }
    if c < 140 and c % 10 < 2 then keys.B = true end
    if (c >= 100 and c < 104) or (c >= 108 and c < 111) then keys.A = true end
    if c >= 150 and c < 180 then keys.R = true end
    if c >= 200 and c < 202 then keys.L = true end
    if c >= 220 and c < 222 and (n // 240) % 3 == 2 then keys.X = true end
    return keys
  end, LAUNCH_FILM_FRAMES or 1800 },
  -- Phase 11, menu de pause (EXP-064, partie b) : « combat », avec quatre pauses ; pendant
  -- chacune, seules les touches du menu (tenues 3 images) : 1. Continue ; 2. Bas tenu 50
  -- images (répétition), puis B ; 3. Quit, No, Continue ; 4. Start de nouveau (sans effet),
  -- Quit, Yes : le combat s'arrête.
  { "pause", nil, false, nil, mash_2_2, function(n)
    local PAUSES = {
      { 300, 70, { { 0, "Start" }, { 50, "A" } } },
      { 520, 130, { { 0, "Start" }, { 40, "Down", 50 }, { 100, "B" } } },
      { 760, 200, { { 0, "Start" }, { 40, "Up" }, { 60, "A" }, { 100, "Down" }, { 120, "A" },
        { 170, "A" } } },
      { 1080, 400, { { 0, "Start" }, { 20, "Start" }, { 40, "Up" }, { 60, "A" }, { 100, "A" } } },
    }
    for _, p in ipairs(PAUSES) do
      local d = n - p[1]
      if d >= 0 and d < p[2] then
        local keys = {}
        for _, g in ipairs(p[3]) do
          if d >= g[1] and d < g[1] + (g[3] or 3) then keys[g[2]] = true end
        end
        return keys
      end
    end
    local c = n % 240
    local keys = { [({ "Right", "Up", "Left", "Down" })[c // 60 + 1]] = true }
    if c % 10 < 2 then keys.B = true end
    if (c >= 100 and c < 104) or (c >= 108 and c < 111) then keys.A = true end
    if c >= 150 and c < 180 then keys.R = true end
    if c >= 200 and c < 202 then keys.L = true end
    if c >= 220 and c < 222 and (n // 240) % 3 == 2 then keys.X = true end
    return keys
  end, LAUNCH_FILM_FRAMES or 1260 },
  -- Phase 10, clôture : notre attaque chargée souvent, pour l'esquive de l'IA (manœuvre 3) et
  -- H-040. Cycle de 180 images : la croix tourne (45 images par direction), B aux images 0 et
  -- 1 (un tir du Basic Gun dure ≈ 76 images et bloquerait X), X aux images 120 et 121 ; ni A,
  -- ni R, ni L (au sol, le tronc des commandes libre).
  { "charge", nil, false, nil, mash_2_2, function(n)
    local c = n % 180
    local keys = { [({ "Right", "Up", "Left", "Down" })[c // 45 + 1]] = true }
    if c < 2 then keys.B = true end
    if c >= 120 and c < 122 then keys.X = true end
    return keys
  end, LAUNCH_FILM_FRAMES or 3600 },
  -- Plus aucune touche après la sortie, LAUNCH_FILM_FRAMES images (900 par défaut) : laisser
  -- jouer le décor et sa partition de sons (EXP-057, pas 2d2, stage016).
  { "attente", nil, false, nil, mash_2_2, function() return {} end, LAUNCH_FILM_FRAMES or 900 },
  -- Notre Robo posé sur le bloc central de stage014 (dessus à y = 12, centre en x = z = 0),
  -- élan nul, puis plus aucune touche : il déclenche le cycle et descend avec le bloc
  -- (relevé 10).
  { "bloc", nil, false, nil, mash_2_2, function() return {} end, 900, function(s)
    memory.write_s32_le(s + 0x70, 0, BUS)
    memory.write_s32_le(s + 0x74, 12 * 4096 + 410, BUS)
    memory.write_s32_le(s + 0x78, 0, BUS)
    for k = 0, 2 do memory.write_s32_le(s + 0x7C + 4 * k, 0, BUS) end
  end },
  -- Notre Robo posé sur le tapis de stage015 (dessus à y = 0), dans le couloir libre x = −24
  -- (entre msh_obj2 et msh_obj8), z = −45, élan nul, 40 images après sa sortie (une fois
  -- posé : écrit pendant le saut de sortie, son animation n'a plus de sens), puis plus aucune
  -- touche : le tapis l'emmène vers +z, vers le muret mobile et la lave (relevé 11).
  { "tapis", nil, false, nil, mash_2_2, function(n)
    if n == 40 then
      local s = robos[1]
      memory.write_s32_le(s + 0x70, -24 * 4096, BUS)
      memory.write_s32_le(s + 0x74, 410, BUS)
      memory.write_s32_le(s + 0x78, -45 * 4096, BUS)
      for k = 0, 2 do memory.write_s32_le(s + 0x7C + 4 * k, 0, BUS) end
      write("#", "placé")
    end
    return {}
  end, 1200 },
  -- Notre Robo posé à LAUNCH_FILM_PLACE (x, y, z en fx32, posé par le lanceur), élan nul,
  -- 40 images après sa sortie, puis plus aucune touche : dans une fosse de lave (palier 4,
  -- relevé 16), au-dessus d'un pilier de feu (relevé 18). Durée : LAUNCH_FILM_FRAMES images
  -- après la sortie (440 par défaut).
  { "lave", nil, false, nil, mash_2_2, function(n)
    if n == 40 then
      local s, at = robos[1], LAUNCH_FILM_PLACE
      for k = 0, 2 do memory.write_s32_le(s + 0x70 + 4 * k, at[k + 1], BUS) end
      for k = 0, 2 do memory.write_s32_le(s + 0x7C + 4 * k, 0, BUS) end
      write("#", "placé")
    end
    -- LAUNCH_FILM_WALK = { touche, de, à } : la touche tenue de l'image `de` à l'image `à`
    -- après la sortie (relevé 25 : marcher contre le flanc d'un pilier de feu).
    local w = LAUNCH_FILM_WALK
    if w and n >= w[2] and n < w[3] then return { [w[1]] = true } end
    return {}
  end, LAUNCH_FILM_FRAMES or 440 },
  -- Notre Robo couché dans la lave (rattrapage, relevé 23) : posé sur le sol à
  -- LAUNCH_FILM_PLACE 40 images après sa sortie ; à 44, sa boîte aux lettres reçoit
  -- LAUNCH_FILM_BOX (12 mots, `S + 0x374` : un coup sans projection qui le couche, traité
  -- par le jeu au pas suivant ; ligne X) ; à LAUNCH_FILM_MOVE_AT, couché, il est déplacé à
  -- LAUNCH_FILM_MOVE (dans la lave ; ligne L). Plus aucune touche.
  { "lave_terre", nil, false, nil, mash_2_2, function(n)
    local s = robos[1]
    if n == 40 then
      local at = LAUNCH_FILM_PLACE
      for k = 0, 2 do memory.write_s32_le(s + 0x70 + 4 * k, at[k + 1], BUS) end
      for k = 0, 2 do memory.write_s32_le(s + 0x7C + 4 * k, 0, BUS) end
      write("#", "placé")
    elseif n == 44 then
      for k, w in ipairs(LAUNCH_FILM_BOX) do
        memory.write_s32_le(s + 0x374 + 4 * (k - 1), w, BUS)
      end
      write("X", table.concat(LAUNCH_FILM_BOX, ";"))
    elseif n == LAUNCH_FILM_MOVE_AT then
      local at = LAUNCH_FILM_MOVE
      for k = 0, 2 do memory.write_s32_le(s + 0x70 + 4 * k, at[k + 1], BUS) end
      write("L", at[1], at[2], at[3])
    end
    return {}
  end, LAUNCH_FILM_FRAMES or 440 },
}
local function wanted(name)
  if SCENES == nil then return true end
  for _, n in ipairs(SCENES) do
    if n == name then return true end
  end
  return false
end

for _, a in ipairs(ARENAS) do
  arena = a
  local suffix = LAUNCH_FILM_SUFFIX or ""
  local out = LAUNCH_FILM_OUT or ((a == "stage001" and suffix == "") and "launch_film.log"
    or ("launch_film_" .. a .. suffix .. ".log"))
  log = assert(io.open(TRACES .. out, "w"))
  for _, s in ipairs(ALL_SCENES) do
    if wanted(s[1]) and ((s[6] == nil and s[9] == nil) or SCENES ~= nil) then
      run(s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9])
    end
  end
  log:close()
  log = nil
end
-- LAUNCH_FILM_NO_EXIT (EXP-057, palier 4) : pendant un enregistrement du son, c'est BizHawk qui
-- s'arrête (--dump-length, --dump-close) : client.exit() ouvrirait la fenêtre « arrêter
-- l'enregistrement ? ». On laisse tourner jusque-là.
if LAUNCH_FILM_NO_EXIT then
  while true do emu.frameadvance() end
end
client.exit()
