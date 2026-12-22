-- Validation de la Phase 5 (jalon M2) : rejouer un relevé dans BizHawk, synchronisé avec le
-- client Hadron qui rejoue le même relevé (`hadron-client --film <relevé> --sync`).
--
-- Image : deux projecteurs qui passent le même film côte à côte. Celui-ci attend, image figée
-- au début du film, que le client lui dise « partez » ; les deux démarrent alors ensemble.
--
-- Les touches viennent des lignes K du relevé (lectures de la manette du combat) : avant
-- chaque image, on tient les touches de la prochaine lecture. Le jeu étant déterministe
-- (Phase 4), il refait exactement le relevé. Relevés de l'arène de test seulement
-- (combat-depart.State, R comme les scripts d'origine).
--
-- Signaux (traces/bizhawk/, jamais versionnés) : le client écrit un numéro dans film_go.txt à
-- chaque départ (Espace au début, Entrée pour recommencer) ; un numéro dans film_stop.txt
-- (écrit par l'assistant) termine le script. Le relevé à rejouer : variable FILM_TRACE, sinon
-- traces/select_trace.log.
--
-- Lancement : par le serveur (server.lua), ou seul :
--   EmuHawk.exe --lua=...\film_play.lua ...\rom\cra-usa.nds

-- Options (variables globales posées par un script d'appel, comme film_react.lua) :
--   FILM_PLACE         refaire les placements des lignes P, à la même image ;
--   FILM_MUTE          rendre l'IA de l'adversaire muette (touches de S₂ effacées à l'entrée
--                      de chacun de ses UpdateRobo, comme react_film.lua) ;
--   FILM_QUIET_BEFORE  aucune touche avant la première lecture notée (le relevé n'a rien noté
--                      avant le début du film, et rien n'y était tenu) ;
--   FILM_POKES         refaire les retouches notées par ko_film.lua (EXP-023), à la même
--                      image : « #;drapeau KO baissé;image » ([combat + 0x24] = 0, objet
--                      combat du garage en 0x021C9670) et « #;PV adversaire;image;PV » ;
--   FILM_CHECK         chemin d'un fichier : un seul passage, sans attendre le client, en y
--                      notant l'adversaire à chaque pas (R;image;état;position), puis BizHawk
--                      se ferme (vérifier que le film se rejoue à l'identique).
--   FILM_EQUIP         (EXP-037) les pièces équipées en mémoire juste après la sauvegarde,
--                      comme le balayage : { body = "SP_14" }, { bomb = "bomb008" }… (les
--                      champs de pickup_film.lua : body, gun, bomb, pod, leg).
-- Sans elles, le comportement d'origine.

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"

-- Les fonctions d'équipement (equip_body, equip_gun…), seulement si on en a besoin.
if FILM_EQUIP then
  EQUIP_ONLY = true
  for _, name in ipairs({ "body", "gun", "bomb", "pod", "leg" }) do
    dofile("C:/hadron/tools/bizhawk-lua/equip_" .. name .. ".lua")
  end
end
local TRACE = FILM_TRACE or "C:/hadron/traces/select_trace.log"
local BUS = "ARM9 System Bus"
local S, S2 = 0x021C0248, 0x021C3D14
local COMBAT = 0x021C9670
local DIR = "C:/hadron/traces/bizhawk/"
local GO = DIR .. "film_go.txt"
local STOP = DIR .. "film_stop.txt"
local START = DIR .. "film_start.State"

-- Bits des touches dans les lignes K (ceux de hadron_sim::Buttons) → noms de BizHawk.
local BITS = { { 1, "A" }, { 2, "B" }, { 4, "Select" }, { 8, "Start" }, { 16, "Right" },
  { 32, "Left" }, { 64, "Up" }, { 128, "Down" }, { 256, "R" }, { 512, "L" }, { 1024, "X" },
  { 2048, "Y" } }
local function buttons(held)
  local t = {}
  for _, b in ipairs(BITS) do
    if held & b[1] ~= 0 then t[b[2]] = true end
  end
  return t
end

local function read_line(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local line = f:read("*l")
  f:close()
  return line
end

-- Le relevé : les lectures (image, touches) et l'image du premier pas de notre caméra en
-- mode 4 (le début du film, comme `hadron_client::film`).
local reads = {}
local placements = {}
local pokes = {}
local function add_poke(frame, addr, value)
  local list = pokes[frame] or {}
  list[#list + 1] = { addr, value }
  pokes[frame] = list
end
local first_step, our_cam = nil, nil
-- Les lignes C (image, caméra, mode), pour trouver notre caméra après la lecture : le jeu
-- appelle la nôtre en premier à chaque pas, mais un film peut commencer entre les deux appels
-- (EXP-037, gun_gun055) : notre caméra est la première de la première image qui en a deux.
local cams = {}
for line in io.lines(TRACE) do
  if FILM_POKES then
    local flag = line:match("^#;drapeau KO baissé;(%d+)$")
    if flag then add_poke(tonumber(flag), COMBAT + 0x24, 0) end
    local at, hp = line:match("^#;PV adversaire;(%d+);(%-?%d+)$")
    if at then add_poke(tonumber(at), S2 + 0x34, tonumber(hp)) end
  end
  local kind, frame, rest = line:match("^(%a);(%d+);(.*)$")
  if kind == "K" then
    reads[#reads + 1] = { tonumber(frame), tonumber(rest:match("^(%-?%d+)")) }
  elseif kind == "P" and FILM_PLACE then
    local who, x, y, z = rest:match("^(%d);(%-?%d+);(%-?%d+);(%-?%d+)")
    local list = placements[tonumber(frame)] or {}
    list[#list + 1] = { who == "1" and S or S2, tonumber(x), tonumber(y), tonumber(z) }
    placements[tonumber(frame)] = list
  elseif kind == "C" then
    local cam, mode = rest:match("^(%d+);(%d+);")
    cams[#cams + 1] = { tonumber(frame), cam, mode }
  end
end
for i = 2, #cams do
  if cams[i][1] == cams[i - 1][1] and cams[i][2] ~= cams[i - 1][2] then
    our_cam = cams[i - 1][2]
    break
  end
end
our_cam = our_cam or (cams[1] and cams[1][2])
for _, c in ipairs(cams) do
  if c[2] == our_cam and c[3] == "4" then
    first_step = c[1]
    break
  end
end
assert(first_step, "pas de début de film dans " .. TRACE)

-- Les touches à tenir pendant l'image `frame` : celles de la prochaine lecture.
local next_read = 1
local function held_for(frame)
  if FILM_QUIET_BEFORE and frame < reads[1][1] then return 0 end
  while next_read <= #reads and reads[next_read][1] < frame do next_read = next_read + 1 end
  if next_read > #reads then return 0 end
  return reads[next_read][2]
end

-- Les placements notés à cette image (faits après l'image, comme dans le relevé).
local function place_at(frame)
  for _, p in ipairs(placements[frame] or {}) do
    for i = 1, 3 do memory.write_s32_le(p[1] + 0x70 + 4 * (i - 1), p[i + 1], BUS) end
  end
end

-- Les retouches notées à cette image (FILM_POKES), une seule fois chacune.
local function poke_at(frame)
  for _, p in ipairs(pokes[frame] or {}) do
    memory.write_u32_le(p[1], p[2] & 0xFFFFFFFF, BUS)
  end
  pokes[frame] = nil
end

-- L'IA de l'adversaire muette, du début à la fin (comme react_film.lua).
if FILM_MUTE then
  event.on_bus_exec(function()
    if emu.getregister("ARM9 r0") ~= S2 then return end
    memory.write_u16_le(S2 + 0x3ABC, 0, BUS)
    memory.write_u16_le(S2 + 0x3ABE, 0, BUS)
    memory.write_u16_le(S2 + 0x3AC0, 0, BUS)
  end, 0x020F5050, "Mute")
end

-- Le départ, une seule fois : sauvegarde, R (2 images, comme les scripts d'origine), puis
-- les images jusqu'à juste avant le premier pas, avec les touches du relevé.
assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
if FILM_EQUIP then
  if FILM_EQUIP.body then equip_body(FILM_EQUIP.body) end
  if FILM_EQUIP.gun then equip_gun(FILM_EQUIP.gun) end
  if FILM_EQUIP.bomb then equip_bomb(FILM_EQUIP.bomb) end
  if FILM_EQUIP.pod then equip_pod(FILM_EQUIP.pod) end
  if FILM_EQUIP.leg then equip_leg(FILM_EQUIP.leg) end
end
joypad.set({ R = true })
emu.frameadvance()
joypad.set({ R = true })
emu.frameadvance()
while emu.framecount() < first_step - 1 do
  place_at(emu.framecount())
  poke_at(emu.framecount())
  joypad.set(buttons(held_for(emu.framecount())))
  emu.frameadvance()
end
-- Les retouches de ko_film.lua tombent à l'image d'arrêt de la boucle : avant la sauvegarde
-- du départ, pour qu'elle les contienne.
poke_at(emu.framecount())
savestate.save(START, true)
local last_frame = reads[#reads][1] + 30

if FILM_CHECK then
  local out = assert(io.open(FILM_CHECK, "w"))
  event.on_bus_exec(function()
    -- L'adversaire (R) et, depuis EXP-037, notre Robo (X) : sous-état et position.
    local s = emu.getregister("ARM9 r0")
    local tag = (s == S2 and "R") or (s == S and "X") or nil
    if tag == nil then return end
    out:write(table.concat({ tag, emu.framecount(), memory.read_s8(s + 4, BUS),
      memory.read_s32_le(s + 0x70, BUS), memory.read_s32_le(s + 0x74, BUS),
      memory.read_s32_le(s + 0x78, BUS) }, ";"), "\n")
  end, 0x020F5050, "Check")
  next_read = 1
  while emu.framecount() < last_frame do
    joypad.set(buttons(held_for(emu.framecount())))
    emu.frameadvance()
  end
  out:close()
  client.exit()
end

local seen_go = read_line(GO)
local seen_stop = read_line(STOP)
while true do
  -- Image figée au début du film, jusqu'au signal du client (ou l'ordre d'arrêt).
  savestate.load(START, true)
  client.pause()
  local go
  repeat
    emu.yield()
    if read_line(STOP) ~= seen_stop then
      client.unpause()
      client.exit()
    end
    go = read_line(GO)
  until go ~= seen_go
  seen_go = go
  client.unpause()
  next_read = 1
  while emu.framecount() < last_frame do
    joypad.set(buttons(held_for(emu.framecount())))
    emu.frameadvance()
  end
end
