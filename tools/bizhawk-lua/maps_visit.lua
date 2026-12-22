-- Phase 12, étape 12.3, partie a (EXP-072) : la visite de toutes les cartes. ROM USA. Lancé par
-- L'assistant avec une configuration de BizHawk à part (mkconfig.py : dossier des sauvegardes à soi).
--
-- Image : 181 visites guidées, chacune repartie de la même photo de la partie (explo-map.State,
-- la ville du parc, sauvegarde du développeur). Au premier tour, on glisse au directeur le billet
-- que lui donne la commande ChangeMap du script (AdvScriptCmdChangeMap) : la carte n° id devient
-- visée et courante, état 0x19. Le jeu change alors de carte lui-même (AdvDirectorMapLoadStates).
-- L'arrivée est celle d'une partie neuve (AdvDirectorInit) : le passage qui ramène vers la carte
-- par son passage n° 0 (MapTableFindReturnWarp(id, 0), le dernier qui correspond), comme si on
-- l'avait franchi ; le héros entre seul dans la carte. On filme l'arrivée, puis le héros fait
-- demi-tour et ressort à pied par le passage (un vrai passage, AdvActorCheckMapWarp).
-- Seule écriture du script : le billet du premier tour, dans la mémoire de l'émulateur (choix du
-- développeur, 2026-12-03). Non imité : AdvPartyRecordOrder (le héros est seul au chapitre 0).
--
-- Une visite (images k comptées depuis le chargement, la photo est à l'image 1011) :
--   1. le billet, au premier tour où le directeur est libre (état 0) ;
--   2. l'arrivée a : la première image où le directeur est de nouveau libre ; on filme jusqu'à
--      a + 128 (les cellules animées) ;
--   3. le demi-tour : la croix opposée à l'orientation du héros, tenue jusqu'au départ (le
--      directeur quitte l'état 0) ou 150 images ;
--   4. l'arrivée b sur l'autre carte ; on filme jusqu'à b + 64.
--   Une visite bloquée (une scène lancée par l'arrivée, aucun passage) s'arrête à l'image 900.
--
-- Sortie (dossiers à créer avant : <HADRON_OUT>m<id>/ et <HADRON_OUT>probe/m<id>_1131/) :
--   m<id>/<k>.png              les deux écrans à chaque image (256 × 384)
--   probe/probe2d.log, probe/m<id>_1131/   l'état 2D à l'image 120 de la visite (probe2d.lua)
--   map_film.log               le carnet des tours (map_film.lua), une ligne « V;id » par visite
--   save_system.bin, save_game.bin          les blocs de la sauvegarde au départ
--   maps_visit.log :
--     #;départ;image
--     V;id;nom (Shift-JIS, hexa);fichier;passages;passage de retour (hexa, 0 = aucun)   chaque visite
--     B;k;tour                  le billet posé pendant l'image k (tour = n° du tour de la visite, depuis 1)
--     A;k;carte en cours        la première fin d'image où l'état se lit 0 : un 0 passager pendant
--                               le chargement (image 14 à 17) ; le vrai premier tour libre est au
--                               carnet (T) et aux lignes D (12.3 c1). Le demi-tour part à A + 128.
--     D;a|b;k;tour              HADRON_DUMP : le directeur relevé en tête de ce tour
--     K;k;touche                chaque changement de touches (« ; » vide : tout relâché)
--     L;k;carte en cours        le départ (le directeur a quitté l'état 0 après le demi-tour)
--     E;k;carte en cours;état   la fin de la visite (« bloquée » si l'image 900 est atteinte)
-- Lancement :
--   HADRON_OUT=C:/hadron/traces/maps/visit/
--   "C:/Emulators/BizHawk/EmuHawk.exe" "--config=<copie de config.ini>"
--   "--load-state=C:/Emulators/BizHawk/NDS/State/explo-map.State"
--   "--lua=C:/hadron/tools/bizhawk-lua/maps_visit.lua" "C:/hadron/rom/cra-usa.nds"
--   HADRON_MAPS=« 0,12,40 » : seulement ces cartes (essai).
--   HADRON_DUMP=1 (12.3 c1) : le directeur entier à chaque arrivée, sans captures (voir plus bas).

local BUS = "ARM9 System Bus"
local OUT = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")
local STATE = "C:/Emulators/BizHawk/NDS/State/explo-map.State"
local TABLE = 0x02162AA8 -- la table des cartes (overlay 3), cases de 0x18 octets
local COUNT = 181 -- MapTableFindByName : indices 0 à 180
local PROBE_K = 120

local function u8(a) return memory.read_u8(a, BUS) end
local function u32(a) return memory.read_u32_le(a, BUS) end
local function s32(a) return memory.read_s32_le(a, BUS) end
local function cstr(a)
  local t = {}
  for k = 0, 63 do
    local c = u8(a + k)
    if c == 0 then break end
    t[#t + 1] = string.char(c)
  end
  return table.concat(t)
end

-- Le nom d'une carte (+0) est en Shift-JIS : écrit en hexadécimal.
local function hex_name(s) return (s:gsub(".", function(c) return string.format("%02X", c:byte()) end)) end

local base = emu.framecount()
local log = assert(io.open(OUT .. "maps_visit.log", "w"), "dossier de sortie absent : " .. OUT)
local function w(...) log:write(table.concat({ ... }, ";"), "\n"); log:flush() end
w("#", "départ", base)

-- Le carnet des tours et l'état 2D : map_film.lua (carnet seul) et probe2d.lua (sonde seule).
local list = {}
for n in (os.getenv("HADRON_MAPS") or ""):gmatch("%d+") do list[#list + 1] = tonumber(n) end
if #list == 0 then for id = 0, COUNT - 1 do list[#list + 1] = id end end
-- HADRON_DUMP=1 (12.3 c1) : ni captures ni états 2D, le directeur entier à chaque arrivée
-- (map_dump.lua ; dossiers <HADRON_OUT>m<id>/a/ et b/ à créer avant), lignes D;a|b;k;tour.
DUMP = os.getenv("HADRON_DUMP") ~= nil
MAP_FILM_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/map_film.lua")
if DUMP then
  MAP_DUMP_LIBRARY = true
  dofile("C:/hadron/tools/bizhawk-lua/map_dump.lua")
else
  PROBE2D_AT = {}
  for _, id in ipairs(list) do PROBE2D_AT["m" .. id] = { base + PROBE_K } end
  PROBE2D_DIR = OUT .. "probe/"
  PROBE2D_LIBRARY = true
  dofile("C:/hadron/tools/bizhawk-lua/probe2d.lua")
end

-- Le passage d'arrivée : MapTableFindReturnWarp(id, 0). Le passage n° 0 de la carte (cases de
-- 0x20 : +4 nom de la carte visée) mène à une carte S ; parmi les passages de S, le dernier dont
-- la carte visée porte le nom de la carte id (+0 de sa case).
local function entry(id) return TABLE + id * 0x18 end
local function find_by_name(name)
  for id = 0, COUNT - 1 do
    if cstr(u32(entry(id))) == name then return id end
  end
  return 0 -- MapTableEntryByName : la case 0 si aucune
end
local function return_warp(id)
  local e = entry(id)
  if memory.read_s8(e + 0x10, BUS) <= 0 then return 0 end
  local s = entry(find_by_name(cstr(u32(u32(e + 4) + 4))))
  local name, found = cstr(u32(e)), 0
  for k = 0, memory.read_s8(s + 0x10, BUS) - 1 do
    local wp = u32(s + 4) + k * 0x20
    if cstr(u32(wp + 4)) == name then found = wp end
  end
  return found
end

-- Le billet, posé à l'entrée d'AdvDirectorMapLoadStates (en tête de chaque tour), au premier
-- tour où le directeur est libre ; ce même appel traite alors l'état 0x19.
local visit = nil -- { id, warp, posted, tour }
event.on_bus_exec(function()
  if not visit then return end
  visit.tour = visit.tour + 1
  local d = u32(0x02167190)
  if visit.posted then
    -- HADRON_DUMP (12.3 c1) : le directeur entier en tête du premier tour libre de chaque
    -- arrivée (a : la carte visitée ; b : l'autre carte, après le passage à pied).
    if not DUMP then return end
    if s32(d + 0x1CC) == 0 then
      if not visit.dump_a then
        visit.dump_a = true
        MapDump(OUT .. "m" .. visit.id .. "/a/")
        w("D", "a", emu.framecount() - base + 1, visit.tour)
      elseif visit.away and not visit.dump_b then
        visit.dump_b = true
        MapDump(OUT .. "m" .. visit.id .. "/b/")
        w("D", "b", emu.framecount() - base + 1, visit.tour)
      end
    elseif visit.dump_a then
      visit.away = true
    end
    return
  end
  if s32(d + 0x1CC) ~= 0 then return end
  local id = visit.id
  memory.write_s32_le(d + 0x1CC, 0x19, BUS)
  memory.write_s32_le(d + 0x1A0, id, BUS)
  memory.write_s32_le(0x020CEC18, id, BUS)
  memory.write_s32_le(0x020CEC14, id, BUS)
  memory.write_s32_le(u32(0x021671F4), id, BUS) -- MapGetCurrentId
  memory.write_u32_le(d + 0x370, visit.warp, BUS)
  visit.posted = true
  w("B", emu.framecount() - base + 1, visit.tour) -- l'image en cours
end, 0x02137604, "MapsVisitTicket")

-- La croix qui fait faire demi-tour : orientation 0 bas, 1 gauche, 2 droite, 3 haut ; on marche
-- vers l'orientation opposée (3 − f).
local BACK = { [0] = "Up", [1] = "Right", [2] = "Left", [3] = "Down" }

local function director_state()
  local d = u32(0x02167190)
  if d < 0x02000000 or d >= 0x02400000 then return -1 end
  return s32(d + 0x1CC)
end
local function current_map() return u32(u32(0x021671F4)) end

local function run_visit(id)
  savestate.load(STATE)
  local e = entry(id)
  visit = { id = id, warp = return_warp(id), posted = false, tour = 0 }
  FILM_SCENE = "m" .. id
  MAP_FILM_LOG:write("V;", id, "\n")
  w("V", id, hex_name(cstr(u32(e))), cstr(u32(e + 8)), memory.read_s8(e + 0x10, BUS), string.format("%X", visit.warp))
  local dir = OUT .. "m" .. id .. "/"
  local arrived, back_key, back_from, left, landed = nil, nil, nil, nil, nil
  local held = {}
  for k = 1, 900 do
    -- Les touches de cette image (posées avant l'image, à reposer à chaque image).
    if arrived and not back_key and k == arrived + 128 then
      local d = u32(0x02167190)
      local p = d + 0x4C88 + u8(d + 0x2D0) * 0x1F0
      back_key = BACK[s32(p + 0x8C)] or "Up"
      back_from = k
      held = { [back_key] = true }
      w("K", k, back_key)
    end
    if back_key and not left and k == back_from + 150 then
      held = {}
      w("K", k, "")
      w("E", k, current_map(), "aucun départ")
      break
    end
    joypad.set(held)
    emu.frameadvance()
    if not DUMP then client.screenshot(string.format("%s%05d.png", dir, k)) end
    local state = director_state()
    if visit.posted and not arrived and state == 0 then
      arrived = k
      w("A", k, current_map())
    elseif back_key and not left and state ~= 0 then
      left = k
      held = {}
      w("K", k, "")
      w("L", k, current_map())
    elseif left and not landed and state == 0 then
      landed = k
    end
    if landed and k == landed + 64 then
      w("E", k, current_map(), state)
      break
    end
    if k == 900 then w("E", k, current_map(), "bloquée", state) end
  end
  visit = nil
end

local ok, err = pcall(function()
  for _, id in ipairs(list) do run_visit(id) end
end)
if not ok then w("#", "ERREUR", tostring(err)) end
w("#", "fin")
log:close()
client.exit()
