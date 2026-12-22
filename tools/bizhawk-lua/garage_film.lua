-- Phase 11, étape 11.3, Garage, G1 partie a (EXP-067) : le film du menu du Garage (GarageSceneRun,
-- ov000), ouvert depuis la carte. ROM USA. Lancé par l'assistant avec une configuration de BizHawk à
-- part (--config, dossier des sauvegardes à soi) : la sauvegarde du développeur n'est jamais
-- touchée.
--
-- Image : comme battle_data_film.lua (une photo des deux écrans à chaque image, l'état 2D aux
-- images choisies), avec le carnet des tours du Garage. Avec HADRON_UNLOCK=1, toutes les pièces
-- sont possédées (choix du développeur, comme pour Battle Data) ; dans la mémoire de l'émulateur
-- seulement (même table, même règle : chaque octet non nul reçoit 0x0F).
--
-- Sortie (dossier <HADRON_OUT> et ses sous-dossiers garage_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png    le film (screens.lua)
--   probe2d.log, garage_<N>/    l'état 2D aux images de HADRON_PROBE (probe2d.lua)
--   garage.log                  #;départ;image de l'émulateur;déblocage
--                               D;genre;drapeaux de la table au départ (avant déblocage), en hexa
--                               V;image;r0;mode         entrée de GarageSceneRun (0x020E9588) ;
--                                                       mode = GarageRequest + 0 (r0 = la fiche)
--                               S;image;r0;r1           SoundCommonSePlay (0x0203609C)
--                               C;image;r0;r1;r2        SoundCuePlay (0x02035EA0)
--                               B;image;MASTER_BRIGHT des moteurs A et B, à chaque fin d'image
--                               T, G, P, L, N, X, R, E  le carnet des tours (plus bas)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/menus/garage/menu/ HADRON_FRAMES=… HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/garage_menu.keys HADRON_PROBE=…
--   [HADRON_UNLOCK=1]
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/garage_film.lua"
--   "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local unlock = os.getenv("HADRON_UNLOCK") == "1"

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount() -- HADRON_BASE : un morceau d'un long film (EXP-073)
local at = {}
for n in (os.getenv("HADRON_PROBE") or ""):gmatch("%d+") do at[#at + 1] = base + tonumber(n) end

local log = assert(io.open(DIR .. "garage.log", "w"))
log:write("#;départ;", base, ";déblocage;", unlock and 1 or 0, "\n")

-- HADRON_LEFTY=1 (M6-c0, lot d) : le film joué en main gauche (System, Lefty : l'octet +0x2E du bloc
-- système en mémoire, OptionsGarageHandGet, à 5).
if os.getenv("HADRON_LEFTY") == "1" then memory.write_u8(0x020C9208 + 0x2E, 5, BUS) end

-- La table des pièces possédées du mode histoire (voir battle_data_film.lua).
local OWNED = 0x020CB5CC
-- G6 : la catégorie 13, les 62 dioramas, en 0x020CB511 (ModeOwnedPartsGet, pointeur + 0x134).
local GENRES = { { 5, 0, 58 }, { 8, 0x3A, 63 }, { 9, 0x79, 53 }, { 10, 0xAE, 56 }, { 11, 0xE6, 27 },
  { 12, 0x101, 49 }, { 13, 0x020CB511 - 0x020CB5CC, 62 } }
for _, g in ipairs(GENRES) do
  -- M6-c0, lot f : HADRON_OWN=<rang> : un corps de plus possédé, avant la copie des drapeaux.
  local own = g[1] == 5 and tonumber(os.getenv("HADRON_OWN") or "")
  if own then memory.write_u8(OWNED + own, 0x0F, BUS) end
  local d = { "D", g[1] }
  for k = 0, g[3] - 1 do
    local a = OWNED + g[2] + k
    local v = memory.read_u8(a, BUS)
    d[#d + 1] = string.format("%02X", v)
    if unlock and v ~= 0 then memory.write_u8(a, v | 0x0F, BUS) end
  end
  log:write(table.concat(d, ";"), "\n")
end
-- G6 : DN;les 62 noms du catalogue des dioramas (lignes de 20 octets dès 0x020C2A70, +0 l'adresse
-- du nom de la fiche). Avec HADRON_DIORAMAS=1, tous possédés (0x0F, comme la ligne 0 de la
-- sauvegarde du développeur), sauf les décors internes (DIO_*), dans la mémoire seulement.
local dioramas = os.getenv("HADRON_DIORAMAS") == "1"
local dn = { "DN" }
for k = 0, 61 do
  local p, s = memory.read_u32_le(0x020C2A70 + 20 * k, BUS), ""
  for i = 0, 15 do
    local c = memory.read_u8(p + i, BUS)
    if c == 0 then break end
    s = s .. string.char(c)
  end
  dn[#dn + 1] = s
  -- (le nombre possédé suit les 62 drapeaux : « x01 » dans la liste)
  if dioramas and s:sub(1, 4) ~= "DIO_" then
    memory.write_u8(0x020CB511 + k, 0x0F, BUS)
    memory.write_u8(0x020CB511 + 62 + k, 1, BUS)
  end
end
log:write(table.concat(dn, ";"), "\n")

-- G4 : avec HADRON_LOCKED=1, des pièces que la sauvegarde du développeur ne possède pas (octet 0
-- de la table plus haut) sont écrites dans les fiches d'équipement 1 et 2 (Garage 1 et 2), dans
-- la mémoire de l'émulateur seulement : noms de 8 octets en +4 corps, +0xC gun, +0x14 bombe,
-- +0x1C pod, +0x24 jambes. Garage 1 : corps et gun non possédés, le reste par défaut ; Garage 2 :
-- les cinq non possédés.
if os.getenv("HADRON_LOCKED") == "1" then
  local function put(slot, field, name)
    local a = 0x020CC010 + slot * 0x3D0 + field
    for k = 0, 7 do memory.write_u8(a + k, k < #name and name:byte(k + 1) or 0, BUS) end
  end
  put(1, 4, "SF_01")
  put(1, 0xC, "gun049")
  for field, name in pairs({ [4] = "SF_01", [0xC] = "gun049", [0x14] = "bomb044", [0x1C] = "pod041",
    [0x24] = "leg015" }) do put(2, field, name) end
  log:write("#;pièces non possédées dans Garage 1 et 2\n")
end

local function s32(a) return memory.read_s32_le(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end

-- G3 (Test Fire) : le Garage (ov000) et le combat (ov002) se chargent à la même adresse ; un
-- guet ne parle que si l'overlay attendu est là (l'instruction lue à son adresse).
local function loaded(addr, op) return u32(addr) == op end
local OV0_RUN, OV0_TOUR = 0xE92D4FF0, 0xE92D4010
local OV2_MATCH, OV2_SWITCH = 0xE92D4FF0, 0xE5990000

local inside = false
local fighting = false -- G3 : entre MatchStart et le Garage suivant (plus bas)
event.on_bus_exec(function()
  if not loaded(0x020E9588, OV0_RUN) then return end
  inside = true
  fighting = false
  local r0 = emu.getregister("ARM9 r0")
  log:write("V;", emu.framecount() - base, ";", string.format("%08X", r0), ";", s32(r0), "\n")
end, 0x020E9588, "GarageFilmRun")
event.on_bus_exec(function()
  if inside then
    log:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0203609C, "GarageFilmSound")
event.on_bus_exec(function()
  if inside then
    log:write("C;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), ";", emu.getregister("ARM9 r2"), "\n")
  end
end, 0x02035EA0, "GarageFilmCue")
event.onframeend(function()
  if inside then
    log:write("B;", emu.framecount() - base, ";", memory.read_u16_le(0x0400006C, BUS), ";",
      memory.read_u16_le(0x0400106C, BUS), "\n")
  end
end, "GarageFilmBright")

-- G4 (Load / Save Garage Data) : les 9 fiches d'équipement (bloc de partie + 0xB28 = 0x020CC010,
-- 0x3D0 octets chacune ; la 0 = le Robo porté) et les 8 noms de 25 octets (+ 0x2D78 =
-- 0x020CE260), écrits seulement quand ils changent (à chaque tour, et au premier tour en entier) :
--   O;image;n;0x3D0 octets (hexa)      la fiche n (0 à 8)
--   O;image;9;200 octets (hexa)        les 8 noms
local LOADOUTS, NAMES = 0x020CC010, 0x020CE260
local seen = {}
local function dump(img, n, addr, len)
  local h = memory.hash_region(addr, len, BUS)
  if seen[n] == h then return end
  seen[n] = h
  local b = memory.read_bytes_as_array(addr, len, BUS)
  local w = {}
  for k = 1, len do w[k] = string.format("%02X", b[k]) end
  log:write("O;", img, ";", n, ";", table.concat(w), "\n")
end
local function loadouts_check()
  local img = emu.framecount() - base
  for n = 0, 8 do dump(img, n, LOADOUTS + n * 0x3D0, 0x3D0) end
  dump(img, 9, NAMES, 200)
end
-- G5 (Polish Robo) : les octets du bloc de partie (0x020CB4E8, 0x56B8 octets : cases de saleté,
-- compteurs des chiffons…) qui ont changé depuis le tour d'avant, par suites contiguës :
--   M;image;décalage dans le bloc (hexa);octets (hexa)   (au premier tour : rien, la référence)
local GAME, GAME_LEN = 0x020CB4E8, 0x56B8
local polish_seen = false
local game_prev = nil
local function game_diff()
  local h = memory.hash_region(GAME, GAME_LEN, BUS)
  if game_prev and game_prev.h == h then return end
  local b = memory.read_bytes_as_array(GAME, GAME_LEN, BUS)
  if game_prev then
    local img, k = emu.framecount() - base, 1
    while k <= GAME_LEN do
      if b[k] ~= game_prev.b[k] then
        local j, w = k, {}
        while j <= GAME_LEN and b[j] ~= game_prev.b[j] do
          w[#w + 1] = string.format("%02X", b[j])
          j = j + 1
        end
        log:write("M;", img, ";", string.format("%X", k - 1), ";", table.concat(w), "\n")
        k = j
      else
        k = k + 1
      end
    end
  end
  game_prev = { h = h, b = b }
end
-- M6-c0, lot f : avec HADRON_RAY=1, chaque forme testée par la contrainte des membres
-- (PoseJointConstrain, 0x020FE81C, jusqu'à sa sortie 0x020FE988) :
--   RS;image;forme;12 mots de la matrice relue (RayPickShapeCallback, 0x0202E6F0 : sp + 8) ;
--     les 6 mots du segment (0x020C7F34 le départ, 0x020C7F28 l'arrivée)
--   RR;image;réponse (0x0202EACC : r0, 4 touché, 5 rien) ; RF;image;réponse de la contrainte
if os.getenv("HADRON_RAY") == "1" then
  local armed = false
  event.on_bus_exec(function()
    if inside and u32(emu.getregister("ARM9 r1")) & 0x20 ~= 0 then armed = true end
  end, 0x020FE81C, "GarageRayIn")
  event.on_bus_exec(function()
    if armed then
      log:write("RF;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n")
      armed = false
    end
  end, 0x020FE988, "GarageRayOut")
  event.on_bus_exec(function()
    if not armed then return end
    local w, sp = { "RS", emu.framecount() - base, emu.getregister("ARM9 r5") }, emu.getregister("ARM9 r13") + 8
    for k = 0, 11 do w[#w + 1] = s32(sp + 4 * k) end
    for k = 0, 2 do w[#w + 1] = s32(0x020C7F34 + 4 * k) end
    for k = 0, 2 do w[#w + 1] = s32(0x020C7F28 + 4 * k) end
    log:write(table.concat(w, ";"), "\n")
  end, 0x0202E6F0, "GarageRayShape")
  event.on_bus_exec(function()
    if armed then log:write("RR;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n") end
  end, 0x0202EACC, "GarageRayResult")
end
local watched = {}
local function watch(g, name, off, len)
  local h = memory.hash_region(g + off, len, BUS)
  if watched[name] == h then return end
  watched[name] = h
  local b = memory.read_bytes_as_array(g + off, len, BUS)
  local w = {}
  for k = 1, len do w[k] = string.format("%02X", b[k]) end
  log:write("DW;", emu.framecount() - base, ";", name, ";", table.concat(w), "\n")
end
-- G5 : avec HADRON_CLOTHS=1, des chiffons Super (ITM05) et Dirty (ITM06) que la sauvegarde du
-- développeur n'a pas, dans la mémoire de l'émulateur seulement : drapeaux des objets (bloc +
-- 0xA5 + rang du catalogue) à 0x0F comme ITM04, compteurs (+ 0x1E) à 1 et 2 ; l'usure du Super
-- (le mot + 0x2E84, SaveGameWord2E84Set) à 340 sur 350 (cmn001 + 0x644), pour le voir s'user.
if os.getenv("HADRON_CLOTHS") == "1" then
  for item, count in pairs({ [5] = 1, [6] = 2 }) do
    memory.write_u8(GAME + 0xA5 + item, 0x0F, BUS)
    memory.write_u8(GAME + 0xA5 + 0x1E + item, count, BUS)
  end
  memory.write_s32_le(GAME + 0x2E84, 340, BUS)
  log:write("#;chiffons Super ×1 (usé à 340) et Dirty ×2 donnés\n")
end
-- A;image;r0    SaveGameBlockWrite (0x0204151C) : l'écriture du bloc de partie dans la puce
-- H;image       BackupWriteTaskStep (0x0204083C) : un pas d'écriture, quel que soit le bloc
event.on_bus_exec(function()
  log:write("A;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n")
end, 0x0204151C, "GarageFilmSaveWrite")
event.on_bus_exec(function()
  log:write("H;", emu.framecount() - base, "\n")
end, 0x0204083C, "GarageFilmBackupStep")

-- Le carnet des tours, à l'entrée de GarageFrameUpdateLogic (0x0210A8F0 ; r0 = la scène G,
-- GarageScene de l'atlas) :
--   T;image du film;drapeaux du mode (+8, hexa);code de sortie (+0x10, hexa);prêt (+0x14);
--     tâches (+0x18);état (+0x1C);sous-menu (+0xA9B8);colonne, entrée, colonne précédente,
--     nombre de colonnes (menu +0x1343C : +0, +4, +8, +0x10);FramesSinceLastTick (0x020C85AC)
--   G;16 mots de g_pad (0x020C85F4) : la manette lue par ce tour
--   R;image du film                                     fin d'image (FrameEnd, ReadPad, 0x0204004C)
--   E;image du film                                     GarageSceneShutdown (0x0204DE7C)
event.on_bus_exec(function()
  if not inside or not loaded(0x0210A8F0, OV0_TOUR) then return end
  local g = emu.getregister("ARM9 r0")
  local m = g + 0x1343C
  log:write(table.concat({ "T", emu.framecount() - base, string.format("%X", u32(g + 8)),
    string.format("%X", u32(g + 0x10)), s32(g + 0x14), s32(g + 0x18), s32(g + 0x1C),
    s32(g + 0xA9B8), s32(m), s32(m + 4), s32(m + 8), s32(m + 0x10), s32(0x020C85AC) }, ";"), "\n")
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  log:write(table.concat(pad, ";"), "\n")
  -- P;les deux relevés du stylet (TouchState, 0x020C85CC : d'avant puis courant), x, y, posé,
  -- validité chacun (TouchSample) ; le couvercle (bit 15 de 0x027FFFA8).
  local p = { "P" }
  for k = 0, 7 do p[#p + 1] = memory.read_u16_le(0x020C85CC + 2 * k, BUS) end
  p[#p + 1] = (memory.read_u16_le(0x027FFFA8, BUS) >> 15) & 1
  log:write(table.concat(p, ";"), "\n")
  -- G2 (Customize) : L;les 43 mots de la liste des pièces (PartTabList, scène + 0x50, 0xAC
  -- octets ; hexa) ; N;état du générateur (g_rand, 0x020C85B0, hexa).
  local l = { "L" }
  for k = 0, 0xA8, 4 do l[#l + 1] = string.format("%X", u32(g + 0x50 + k)) end
  log:write(table.concat(l, ";"), "\n")
  log:write("N;", string.format("%08X", u32(0x020C85B0)), "\n")
  loadouts_check()
  game_diff()
  -- G6 (Diorama) : DW;image;zone;octets (hexa), seulement quand la zone a changé : la pose (G +
  -- 0xFC, 0x160 : sous-mode +0x104, drapeaux…), l'équipement (+0x505C : point du diorama, place
  -- du Robo), la caméra (+0x130D0), la maquette (+0xF018), la fin du Robo (+0xC430 + 0x272C : place,
  -- rotation, animations, pose) et chacun des 20 os (+0xC430 + 0x6C + 0x1F0 n, « j<n> »).
  watch(g, "pose", 0xFC, 0x160)
  watch(g, "eq", 0x505C, 0x40)
  watch(g, "cam", 0x130D0, 0x70)
  watch(g, "model", 0xF018, 0x150)
  watch(g, "robo", 0xC430 + 0x272C, 0x4AC)
  for n = 0, 19 do watch(g, "j" .. n, 0xC430 + 0x6C + 0x1F0 * n, 0x1F0) end
  -- M6-c0, lot f : les quatre rotules (geste + 0x160, 0x114 octets chacune : la matrice, une copie,
  -- le repos +0x60, le quart de tour +0x90 ; puis l'objet de dessin, pas relevé).
  for n = 0, 3 do watch(g, "ball" .. n, 0xFC + 0x160 + 0x114 * n, 0xC0) end
  -- G5 : U;actif (+0x54);mode (+0x64 : 1 vue d'ensemble, 2 gros plan);tache (+0xC4);drapeaux
  -- (+0xBC, hexa);chiffon (+0xC0);usure du Super (+0x27C);compteurs des chiffons (+0xE4, +0xE8,
  -- +0xEC);les 12 compteurs de saleté des taches (segments + 0x20 + 0x40 n) — l'écran du
  -- nettoyage, G + 0xF794 ; seulement s'il est actif.
  local b = g + 0xF794
  if s32(b + 0x54) ~= 0 then
    local u = { "U", s32(b + 0x54), s32(b + 0x64), s32(b + 0xC4), string.format("%X", u32(b + 0xBC)),
      s32(b + 0xC0), s32(b + 0x27C), s32(b + 0xE4), s32(b + 0xE8), s32(b + 0xEC) }
    local seg = u32(u32(b + 0x32D4) + 0x10)
    for n = 0, 11 do u[#u + 1] = s32(seg + 0x20 + 0x40 * n) end
    log:write(table.concat(u, ";"), "\n")
    -- J;tache;ses 8 voisines (segments + 0x40 n + 0x3C à + 0x58 : droite, haut-droite, haut,
    -- haut-gauche, gauche, bas-gauche, bas, bas-droite ; 0x7FFF : aucune), une fois par ouverture.
    if not polish_seen then
      polish_seen = true
      for n = 0, 11 do
        local j = { "J", n }
        for k = 0, 7 do j[#j + 1] = s32(seg + 0x40 * n + 0x3C + 4 * k) end
        log:write(table.concat(j, ";"), "\n")
      end
    end
  else
    polish_seen = false
  end
end, 0x0210A8F0, "GarageFilmTour")
-- X;image;tirage rendu (RandNextRetAt, 0x0203FFB0 : r0) ; seulement dans le Garage.
event.on_bus_exec(function()
  if inside then log:write("X;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), "\n") end
end, 0x0203FFB0, "GarageFilmRand")
-- G7 (les démos du Garage, mode 7) : GarageIdleTimeoutCheck (0x0210A08C ; r7 = la scène) :
--   KS;image;tics de départ (scène + 0x144B4, bas;haut ; hexa)   une fois
--   KT;image;tics lus (ReadTickCounter, rendus en r0;r1 ; hexa) ; rang rejoué (0x020D0BCC)
--   KM;image;ms écoulées (CRT_DivU64, r0 ; r1 = haut)
--   KF;image;5 (délai écoulé) ou 6 (vraie touche)               GarageFadeStartPreset
--   DQ;les 26 mots de la demande (scène + 0 → GarageRequest, 0x68 octets ; hexa)   une fois
--   DL;la fiche d'équipement de la démo (demande + 0x18, 0x3D0 octets ; hexa)       une fois
local demo_seen = false
event.on_bus_exec(function()
  if not inside then return end
  local g = emu.getregister("ARM9 r7")
  local img = emu.framecount() - base
  if not demo_seen then
    demo_seen = true
    log:write("KS;", img, ";", string.format("%X;%X", u32(g + 0x144B4), u32(g + 0x144B8)), "\n")
    local q, w = u32(g), { "DQ" }
    for k = 0, 0x64, 4 do w[#w + 1] = string.format("%X", u32(q + k)) end
    log:write(table.concat(w, ";"), "\n")
    local rec, d = u32(q + 0x18), {}
    for k = 0, 0x3CF do d[#d + 1] = string.format("%02X", memory.read_u8(rec + k, BUS)) end
    log:write("DL;", table.concat(d), "\n")
  end
  log:write("KT;", img, ";", string.format("%X;%X", emu.getregister("ARM9 r0"),
    emu.getregister("ARM9 r1")), ";", s32(0x020D0BCC), "\n")
end, 0x0210A0C0, "GarageFilmDemoTicks")
event.on_bus_exec(function()
  if inside then
    log:write("KM;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
      emu.getregister("ARM9 r1"), "\n")
  end
end, 0x0210A128, "GarageFilmDemoMs")
event.on_bus_exec(function()
  if inside then log:write("KF;", emu.framecount() - base, ";5\n") end
end, 0x0210A13C, "GarageFilmDemoEnd")
event.on_bus_exec(function()
  if inside then log:write("KF;", emu.framecount() - base, ";6\n") end
end, 0x0210A0E0, "GarageFilmDemoCut")
-- G3 : Z;image  la fin d'image d'un tour de combat (même fonction), pour dater ses dessins.
event.on_bus_exec(function()
  if inside then
    log:write("R;", emu.framecount() - base, "\n")
  elseif fighting then
    log:write("Z;", emu.framecount() - base, "\n")
  end
end, 0x0204004C, "GarageFilmFrameEnd")
-- G3 : l'échange des tampons 3D et sa ligne de balayage (écriture de SWAP_BUFFERS, 0x04000540,
-- comme garage_calls.lua) : W;image;VCOUNT au Garage, Y;image;VCOUNT au combat.
event.on_bus_write(function()
  local tag = inside and "W;" or (fighting and "Y;")
  if tag then
    log:write(tag, emu.framecount() - base, ";", memory.read_u16_le(0x04000006, BUS), "\n")
  end
end, 0x04000540, "GarageFilmSwap")
event.on_bus_exec(function()
  inside = false
  log:write("E;", emu.framecount() - base, "\n")
end, 0x0204DE7C, "GarageFilmEnd")

-- G3 (Test Fire), hors du Garage :
--   F;image;état de GameFlowLoop (0x020CEC0C), à chaque changement, vu en fin d'image
--   U;image;les 19 mots de la demande (r0, 0x4C octets ; hexa) : entrée d'UpperLoopB (0x0201607C)
--   M;image;S₁ (hexa)        MatchStart (0x020E747C, ov002) : notre Robo S₁, l'autre S₁ + 0x3ACC
--   K;image;tour;phase;générateur (hexa)   début de chaque tour du combat (0x020E6824, ov002 ;
--                                          tour = [sp + 0x124], phase = [r9])
--   Q;n;80 mots du Robo n (S + 0 à 0x13C ; hexa)    à chaque ligne K
--   QS;n;15 mots de la jauge de Fusion pure du Robo n (S + 0x2C8 à 0x300 ; hexa)   après chaque Q
local flow = nil
event.onframeend(function()
  local f = s32(0x020CEC0C)
  if f ~= flow then
    flow = f
    log:write("F;", emu.framecount() - base, ";", f, "\n")
  end
end, "GarageFilmFlow")
event.on_bus_exec(function()
  local r0 = emu.getregister("ARM9 r0")
  local w = { "U", emu.framecount() - base }
  for k = 0, 0x48, 4 do w[#w + 1] = string.format("%X", u32(r0 + k)) end
  log:write(table.concat(w, ";"), "\n")
end, 0x0201607C, "GarageFilmUpper")
--   J;image;tenues;appuyées;relâchées (hexa)   la manette lue par le combat (entrée 0x02027F30,
--                                          r1 = la fiche ; lue à la sortie 0x02028068), comme
--                                          les lignes K de launch_film.lua
local robos = nil
local pad_dest = nil
event.on_bus_exec(function() if fighting then pad_dest = emu.getregister("ARM9 r1") end end,
  0x02027F30, "GarageFilmPadIn")
event.on_bus_exec(function()
  if pad_dest == nil then return end
  log:write(table.concat({ "J", emu.framecount() - base,
    string.format("%X", memory.read_u16_le(pad_dest + 4, BUS)),
    string.format("%X", memory.read_u16_le(pad_dest, BUS)),
    string.format("%X", memory.read_u16_le(pad_dest + 2, BUS)) }, ";"), "\n")
  pad_dest = nil
end, 0x02028068, "GarageFilmPadOut")
event.on_bus_exec(function()
  if not loaded(0x020E747C, OV2_MATCH) then return end
  fighting = true
  local s = emu.getregister("ARM9 r0")
  robos = { s, s + 0x3ACC }
  log:write("M;", emu.framecount() - base, ";", string.format("%08X", s), "\n")
end, 0x020E747C, "GarageFilmMatch")
event.on_bus_exec(function()
  if robos == nil or not loaded(0x020E6824, OV2_SWITCH) then return end
  log:write(table.concat({ "K", emu.framecount() - base, u32(emu.getregister("ARM9 r13") + 0x124),
    s32(emu.getregister("ARM9 r9")), string.format("%08X", u32(0x020C85B0)) }, ";"), "\n")
  for n, s in ipairs(robos) do
    local w = { "Q", n }
    for k = 0, 0x13C, 4 do w[#w + 1] = string.format("%X", u32(s + k)) end
    log:write(table.concat(w, ";"), "\n")
    -- M6-b (b2) : QS;n;15 mots de la jauge de Fusion pure du Robo n (S + 0x2C8 à 0x300 :
    -- pause, automatique, état, jauge, mode, maximum, scène, …, permise + 0x20, après + 0x24).
    local v = { "QS", n }
    for k = 0x2C8, 0x300, 4 do v[#v + 1] = string.format("%X", u32(s + k)) end
    log:write(table.concat(v, ";"), "\n")
  end
end, 0x020E6824, "GarageFilmCombat")

-- EXP-073 (c4, la fin du temps) : MM;image;mode (Match + 0xCC);drapeaux (+0xC0, hexa);limite
-- (+0x2C);pendule (HUD + 0x7C);pas de la pendule (+0x80) ; dans le gestionnaire de la phase 5,
-- après la pendule et le guetteur du KO (0x020E6A10 ; r5 = le match, r4 = le HUD), à chaque
-- changement du mode ou des drapeaux, et toutes les 30 lignes.
local mm_last, mm_count = nil, 0
event.on_bus_exec(function()
  if robos == nil or not loaded(0x020E6824, OV2_SWITCH) then return end
  local m, h = emu.getregister("ARM9 r5"), emu.getregister("ARM9 r4")
  local key = s32(m + 0xCC) .. ";" .. string.format("%X", u32(m + 0xC0))
  mm_count = mm_count + 1
  if key ~= mm_last or mm_count % 30 == 0 then
    mm_last = key
    log:write(table.concat({ "MM", emu.framecount() - base, key, s32(m + 0x2C), s32(h + 0x7C),
      s32(h + 0x80) }, ";"), "\n")
  end
end, 0x020E6A10, "GarageFilmMatchMode")

local exit = client.exit
client.exit = function()
  log:close()
  exit()
end

-- G6 : avec HADRON_MAP=1, le relevé de la carte (map_film.lua, sans ses états 2D) dans le même
-- passage : map_film.log, save_game.bin… dans le même dossier.
if os.getenv("HADRON_MAP") == "1" or FILM_WITH_MAP then
  MAP_FILM_LIBRARY = true
  dofile("C:/hadron/tools/bizhawk-lua/map_film.lua")
end

FILM_SCENE = "garage"
PROBE2D_AT = { garage = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
-- HADRON_NO_PROBE2D=1 (12.5, l'arcade, 2026-12-08) : sans les ≈ 90 guets d'écriture de probe2d.lua,
-- payés à chaque instruction pendant tout le film (registres 2D, palettes, OAM, DMA).
if os.getenv("HADRON_NO_PROBE2D") ~= "1" then
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
