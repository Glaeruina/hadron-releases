-- Phase 12, étape 12.4 (EXP-073, méthode « par commande ») : le relevé d'une scène après la
-- téléportation (teleport.lua, HADRON_NEXT). ROM USA. Lancé par l'assistant (teleport.sh).
--
-- Image : comme shop_releve.lua, mais les touches viennent d'un fichier (le pilote les a notées au
-- premier passage) : la photo de l'état de départ (le directeur, la partie en mémoire), puis la
-- chaîne de story_film.lua (commandes du script, carnet de la carte, captures).
--
-- Variables : celles de story_film.lua et de screens.lua (HADRON_OUT, HADRON_KEYS, HADRON_FRAMES,
-- HADRON_EVERY…). Sortie (<HADRON_OUT>) : celles de story_film.lua, plus director.bin, mapctx.bin,
-- map_dump.log (map_dump.lua), game.bin (bloc de partie, 0x56B8 octets), e600.bin (0xCD4 octets).

local BUS = "ARM9 System Bus"
local DIR = assert(os.getenv("HADRON_OUT"), "HADRON_OUT absente")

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

-- HADRON_SHOP=1 (M6-c0, lot g) : le carnet des boutiques en plus (shop_film.lua).
if os.getenv("HADRON_SHOP") == "1" then dofile("C:/hadron/tools/bizhawk-lua/shop_film.lua") end

-- HADRON_FILM (12.5, les missions) : un autre carnet que story_film.lua ; npc_film.lua relève aussi
-- l'écran d'avant-combat et le combat (teleport_fight.sh), avec la carte (FILM_WITH_MAP : ici
-- HADRON_MAP est le n° de la carte, pas le drapeau de garage_film.lua).
local film = os.getenv("HADRON_FILM")
FILM_WITH_MAP = film ~= nil
if film then
  -- Les photos de la partie (blocks.log, toutes les 250 images et à la dernière), puis le carnet.
  BLOCK_DUMP_NEXT = film
  film = "block_dump.lua"
end
dofile("C:/hadron/tools/bizhawk-lua/" .. (film or "story_film.lua"))
