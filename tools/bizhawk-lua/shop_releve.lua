-- Phase 12, étape 12.4, la boutique, partie a : le relevé d'un film du développeur (.bk2). ROM USA.
-- Lancé par l'assistant (shop_releve.sh), BizHawk rejouant le film (--movie), configuration à part.
--
-- Image : le film joue tout seul (ce sont les touches du développeur) ; nous ne faisons que
-- regarder. Avant la première image, une photo de l'état de départ (le directeur de la carte, la
-- partie en mémoire) ; puis la chaîne de story_film.lua : commandes du script, carnet de la carte,
-- argent, et une capture par image (screens.lua).
--
-- Variables : celles de story_film.lua et de screens.lua (HADRON_OUT, HADRON_FRAMES, HADRON_EVERY,
-- HADRON_PROBE…), sans HADRON_KEYS (le film tient les touches).
-- Sortie (<HADRON_OUT>, dossier existant) : celles de story_film.lua, plus
--   director.bin, mapctx.bin, map_dump.log   l'état de la carte au départ (map_dump.lua)
--   game.bin    [0x020CB4E8], 0x56B8 octets  le bloc de partie en mémoire au départ
--   e600.bin    [0x020CA814], 0xCD4 octets   le bloc des fiches de joueur au départ
--   movie.log   #;film;mode;longueur;image de l'émulateur au départ
--   shop_film.log  le carnet des boutiques (shop_film.lua)

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

local info = assert(io.open(DIR .. "movie.log", "w"))
info:write("#;film;", movie.filename(), ";", movie.mode(), ";", movie.length(), ";", emu.framecount(), "\n")
info:close()

MAP_DUMP_LIBRARY = true
dofile("C:/hadron/tools/bizhawk-lua/map_dump.lua")
MapDump(DIR)

local function dump(path, addr, len)
  local block = memory.read_bytes_as_array(addr, len, BUS)
  local bytes = {}
  for k = 1, len do bytes[k] = string.char(block[k]) end
  local f = assert(io.open(DIR .. path, "wb"))
  f:write(table.concat(bytes))
  f:close()
end
dump("game.bin", 0x020CB4E8, 0x56B8)
dump("e600.bin", 0x020CA814, 0xCD4)

-- 12.5, partie B : le carnet du concours de nettoyage (HADRON_BRUSH=1, brush_film.lua).
if os.getenv("HADRON_BRUSH") == "1" then
  dofile("C:/hadron/tools/bizhawk-lua/brush_film.lua")
end
-- Le carnet des boutiques (partie c), puis la chaîne de l'histoire.
dofile("C:/hadron/tools/bizhawk-lua/shop_film.lua")
dofile("C:/hadron/tools/bizhawk-lua/story_film.lua")
