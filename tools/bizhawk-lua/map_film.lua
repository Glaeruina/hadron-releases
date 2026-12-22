-- Phase 11, étape 11.1 (EXP-065, parties a et c1) : le film de la carte. ROM USA. Lancé par l'assistant.
--
-- Image : on filme la carte pendant que le personnage se promène et ouvre son menu (touches de
-- map_walk.keys), avec une photo des deux écrans à chaque image (screens.lua). Pour quelques
-- images choisies, on ouvre aussi le capot : tout l'état 2D du jeu (probe2d.lua). Au départ,
-- on recopie les deux blocs de la sauvegarde en mémoire : la fiche de l'écran du bas en vient
-- (nom, argent ; valeurs fixes du client jusqu'à l'étape 11.2). Partie c1 : à chaque tour du
-- jeu, son carnet (croix lue, joueur, caméra), pour rejouer la marche dans la simulation.
--
-- Sortie (dossier traces/map/film/ et ses sous-dossiers map_<N>/ à créer avant ; N = image de
-- l'émulateur, celle du départ + l'image du film) :
--   screens.log, <image>.png           le film (screens.lua)
--   probe2d.log, map_<N>/              l'état 2D aux images choisies (probe2d.lua)
--   save_system.bin                    0x020C9208, 0x34 octets (SaveSystemBlockGet)
--   save_game.bin                      0x020CB4E8, 0x56B8 octets (SaveGameBlockGet)
--   map_film.log                       un tour du jeu par groupe de lignes, au début du tour
--                                      (entrée d'AdvDirectorMapLoadStates, en tête de la boucle
--                                      d'AdvDirectorRun ; directeur D = [0x02167190]) :
--     #;départ;image de l'émulateur
--     T;image du film;état du directeur (D + 0x1CC)
--     K;touches tenues (g_pad, 0x020C85FA, hex) : celles que ce tour lit
--     P;x;y;vx;vy;vitesse (+0x88);orientation (+0x8C);ordre (+0xAC);bits (+0x9A);+0x9B;+0x9C
--        le joueur (n° D + 0x2D0) tel que l'a laissé le tour précédent (fx32 en entiers)
--     C;x;y                            coin haut gauche de la caméra (D + 0x49E4, + 0x49E8)
--     R;x;multiplicateur;additif       le générateur (g_rand, 0x020C85B0, hex)
--     A;n°;séquence (+8);séquence lue par le lecteur;page;temps;vitesse;allumé
--                                      chaque sprite chibi chargé (partie c4a)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/map/film/ HADRON_FRAMES=2660 HADRON_EVERY=1
--   HADRON_KEYS=C:/hadron/tools/bizhawk-lua/map_walk.keys
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/map_film.lua" "C:/hadron/rom/cra-usa.nds"

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

-- Les images du film relevées par la sonde : repos, marche, ouverture du menu image par image,
-- menu ouvert, choix déplacé, fermeture image par image, ouverture en marchant.
MAP_FILM_AT = { 20, 60, 140, 200, 520, 580 }
for i = 710, 730 do MAP_FILM_AT[#MAP_FILM_AT + 1] = i end
for _, i in ipairs({ 760, 772, 776, 780, 1012, 1072 }) do MAP_FILM_AT[#MAP_FILM_AT + 1] = i end
for i = 1160, 1180 do MAP_FILM_AT[#MAP_FILM_AT + 1] = i end
for _, i in ipairs({ 1228, 1356, 1360, 1380, 1480 }) do MAP_FILM_AT[#MAP_FILM_AT + 1] = i end
-- Partie c1 : caméra bornée en bas et à droite, glissement.
for _, i in ipairs({ 1800, 1980, 2120, 2578 }) do MAP_FILM_AT[#MAP_FILM_AT + 1] = i end
-- EXP-067, System, partie e2 : HADRON_NO_PROBE=1, le carnet seul (le film de System, rejoué
-- avec system.keys, a déjà ses captures et ses états).
if os.getenv("HADRON_NO_PROBE") then MAP_FILM_AT = {} end
-- EXP-067, Save, partie a : HADRON_PROBE=« 1,60,… » remplace les images sondées.
if os.getenv("HADRON_PROBE") then
  MAP_FILM_AT = {}
  for n in os.getenv("HADRON_PROBE"):gmatch("%d+") do MAP_FILM_AT[#MAP_FILM_AT + 1] = tonumber(n) end
end

-- EXP-067, G6 : chargé par garage_film.lua (HADRON_MAP=1), le carnet seul : HADRON_PROBE est
-- celui du Garage, et garage_film.lua charge lui-même probe2d.lua et screens.lua.
if MAP_FILM_LIBRARY then MAP_FILM_AT = {} end

-- La sauvegarde est chargée par BizHawk avant ce script : l'image 1 du film est base + 1.
local base = tonumber(os.getenv("HADRON_BASE") or "") or emu.framecount() -- HADRON_BASE : un morceau d'un long film (EXP-073)
local at = {}
for k, i in ipairs(MAP_FILM_AT) do at[k] = base + i end

local function dump(path, addr, len)
  local f = assert(io.open(DIR .. path, "wb"))
  local bytes = {}
  for k = 0, len - 1 do bytes[#bytes + 1] = string.char(memory.read_u8(addr + k, BUS)) end
  f:write(table.concat(bytes))
  f:close()
end
dump("save_system.bin", 0x020C9208, 0x34)
dump("save_game.bin", 0x020CB4E8, 0x56B8)

-- Le carnet des tours.
local tours = assert(io.open(DIR .. "map_film.log", "w"))
tours:write("#;départ;", base, "\n")
-- 12.3 a (maps_visit.lua) : le carnet partagé, pour y marquer le début de chaque visite.
MAP_FILM_LOG = tours
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function u8(a) return memory.read_u8(a, BUS) end
event.on_bus_exec(function()
  -- Seulement l'overlay 3 (la carte) : l'overlay 4 se charge à la même adresse ; l'instruction
  -- de l'entrée d'AdvDirectorRun est lue dans ov003.bin (EXP-073 : films depuis l'allumage).
  if u32(0x02137604) ~= 0xE92D4FF0 then return end
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return end
  local p = d + 0x4C88 + u8(d + 0x2D0) * 0x1F0
  tours:write("T;", emu.framecount() - base, ";", s32(d + 0x1CC), "\n")
  tours:write(string.format("K;%04X\n", memory.read_u16_le(0x020C85FA, BUS)))
  tours:write(table.concat({ "P", s32(p + 0x68), s32(p + 0x6C), s32(p + 0x70), s32(p + 0x74),
    s32(p + 0x88), s32(p + 0x8C), s32(p + 0xAC), u8(p + 0x9A), u8(p + 0x9B), u8(p + 0x9C) }, ";"), "\n")
  tours:write("C;", s32(d + 0x49E4), ";", s32(d + 0x49E8), "\n")
  -- Partie c4a : le générateur (g_rand, 0x020C85B0 : x, multiplicateur, additif) et l'animation
  -- de chaque sprite chibi chargé (D + 0xC0C8, 60 cases de 0x1A0 ; +0x24 = 1 chargé ; +8
  -- séquence ; +0x174 banque NANR, dont +4 = tableau des séquences de 16 octets ; +0x188 le
  -- lecteur : +0 page (cases de 8 octets depuis +0xC de la séquence), +8 allumé, +0xC temps,
  -- +0x10 vitesse, +0x18 séquence).
  tours:write(string.format("R;%08X;%08X;%08X\n", u32(0x020C85B0), u32(0x020C85B4), u32(0x020C85B8)))
  -- Partie d1 : le menu (drapeau 0x0216718D, choix 0x0216718C, angle 0x02167184, reste
  -- 0x02167188, rayon D + 0x129B4, échelle + 0x129B8, + 0x129BC, + 0x129C4) et la manette
  -- (g_pad 0x020C85F4 : + 2 appuyées, + 4 relâchées, + 6 tenues, + 8 les 12 compteurs).
  tours:write(table.concat({ "M", u8(0x0216718D), memory.read_s8(0x0216718C, BUS),
    s32(0x02167184), s32(0x02167188), s32(d + 0x129B4), s32(d + 0x129B8), s32(d + 0x129BC),
    s32(d + 0x129C4) }, ";"), "\n")
  -- Partie d2 : le fondu des icônes (menu D + 0x129B4 : + 0x14 en cours, + 0x18 niveau,
  -- + 0x1C sens) et la cellule animée du centre ([menu + 0x84] : séquence, page, temps,
  -- vitesse, allumée) : ligne N.
  local m = d + 0x129B4
  local c = u32(m + 0x84)
  local cseq = u32(c + 0x18)
  tours:write(table.concat({ "N", s32(m + 0x14), s32(m + 0x18), s32(m + 0x1C),
    (cseq - u32(u32(m + 0x80) + 4)) // 16, (u32(c) - u32(cseq + 0xC)) // 8, s32(c + 0xC),
    s32(c + 0x10), u32(c + 8) }, ";"), "\n")
  -- EXP-067, System, partie e2 : les deux fondus du directeur (fade_a D + 0x109C, moteur A,
  -- l'écran du bas ; fade_b D + 0x10CC, l'écran du haut : + 4 en cours, + 8 sens, + 0x14
  -- niveau), le directeur lui-même (une nouvelle fiche au retour) et FramesSinceLastTick.
  tours:write(table.concat({ "F", s32(d + 0x109C + 4), s32(d + 0x109C + 8), s32(d + 0x109C + 0x14),
    s32(d + 0x10CC + 4), s32(d + 0x10CC + 8), s32(d + 0x10CC + 0x14),
    string.format("%08X", d), u32(0x020C85AC) }, ";"), "\n")
  local pad = { "G" }
  for k = 0, 15 do pad[#pad + 1] = string.format("%04X", memory.read_u16_le(0x020C85F4 + 2 * k, BUS)) end
  tours:write(table.concat(pad, ";"), "\n")
  -- EXP-067, Save, partie a : les questions du menu (AdvMainMenuSaveQuitState, état 0xE) : l'étape
  -- (D + 0x330), la fenêtre du message (+0x311 fermée, +0x312 mode de la plaque, +0x313 demande,
  -- +0x314 nom) et les choix (+0x324 à +0x32C, pointeurs) : ligne Q.
  tours:write(table.concat({ "Q", s32(d + 0x330), u8(d + 0x311), u8(d + 0x312), u8(d + 0x313),
    u8(d + 0x314), string.format("%08X;%08X;%08X", u32(d + 0x324), u32(d + 0x328), u32(d + 0x32C)) },
    ";"), "\n")
  for n = 0, 59 do
    local s = d + 0xC0C8 + n * 0x1A0
    if u8(s + 0x24) == 1 then
      local c = u32(s + 0x188)
      local seq = u32(c + 0x18)
      local page = (u32(c) - u32(seq + 0xC)) // 8
      local rel = (seq - u32(u32(s + 0x174) + 4)) // 16
      tours:write(table.concat({ "A", n, u32(s + 8), rel, page, s32(c + 0xC), s32(c + 0x10), u32(c + 8) }, ";"), "\n")
    end
  end
end, 0x02137604, "MapFilmTour")
-- EXP-067, Save, partie a : chaque son commun demandé (SoundCommonSePlay) : S;image du film;r0;r1.
event.on_bus_exec(function()
  tours:write("S;", emu.framecount() - base, ";", emu.getregister("ARM9 r0"), ";",
    emu.getregister("ARM9 r1"), "\n")
end, 0x0203609C, "MapFilmSound")
local exit = client.exit
client.exit = function()
  -- EXP-067, Save, partie a : les deux blocs en mémoire à la fin (ce que Save a écrit).
  dump("save_system_end.bin", 0x020C9208, 0x34)
  dump("save_game_end.bin", 0x020CB4E8, 0x56B8)
  tours:close()
  exit()
end

if MAP_FILM_LIBRARY then return end

FILM_SCENE = "map"
PROBE2D_AT = { map = at }
PROBE2D_DIR = DIR
PROBE2D_LIBRARY = true
-- HADRON_NO_PROBE2D=1 (12.5, l'arcade, 2026-12-08) : sans les ≈ 90 guets d'écriture de probe2d.lua,
-- payés à chaque instruction pendant tout le film (registres 2D, palettes, OAM, DMA).
if os.getenv("HADRON_NO_PROBE2D") ~= "1" then
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end
dofile("C:/hadron/tools/bizhawk-lua/screens.lua")
